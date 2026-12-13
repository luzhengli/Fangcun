//! 明文密钥一键合规迁移（§6.1 #13、Blocker-4、规则 9）：
//! 把已提交项目 MCP 配置文件（`.mcp.json`、`.codex/config.toml`、`.agents/mcp_config.json`）中的
//! 明文密钥（涵盖 `env`、`headers`、`oauth.clientSecret`）迁入本机钥匙串，并在提交配置中改为引用或移除。
//!
//! 安全红线：
//! - 严守规则 9：密钥明文值全程留在 Rust 进程内，绝不过 IPC、日志、快照或 `Change.diff`。
//! - 钥匙串同名值冲突：支持自定义新引用名（仅名称过 IPC，强制经 `secrets::check_name` 校验），
//!   或显式确认不可撤销地覆写现有钥匙串条目。
//! - 未接入项目：通过 `builder.registers(root)` 同笔原子完成项目接入 + 写清单/锁 + 迁入钥匙串 +
//!   写 Claude Code 个人层 `~/.claude.json`，确保 MCP 不断连、绝不撞 `OutOfScope`。
//! - 工具差异诚实告知：Claude Code 写 `${VAR}` + 个人层 `~/.claude.json`；Codex 写 `env_vars` 并提示终端导出；
//!   Antigravity 普通配置不支持环境变量展开，移除明文后诚实引导改用 OAuth 或本机全局手动配置。

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::Value;
use ts_rs::TS;

use super::PlanBuilder;
use super::ledger::{KeyKind, Ledger, OwnedKey};
use super::sync::ConfigDoc;
use crate::adapter::{Adapter, AdapterRegistry, FileFormat};
use crate::model::{PlanNote, Scope, Timestamp, ToolId};
use crate::paths::FangcunHome;
use crate::registry::RegisteredProject;
use crate::scanner::fsutil::{canonical, display_path};
use crate::scanner::{McpEntry, Scan};
use crate::secrets::{self, SecretStore, SecretValue};
use crate::{Error, Result};

/// 体检明文密钥项的只读元数据（过 IPC，绝不含密钥值！）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct SecretFindingItem {
    /// 稳定唯一键（前端传回给 `plan_secret_migrate` 用）。
    pub id: String,
    pub project_root: PathBuf,
    pub project_name: String,
    pub registered: bool,
    /// 展示路径（相对项目根或 `~/`）。
    pub file: String,
    pub server: String,
    /// 字段路径，例如 `env.GITHUB_TOKEN`、`headers.Authorization`、`oauth.clientSecret`。
    pub field: String,
    pub tool: ToolId,
    /// 建议存入钥匙串的引用名（仅名称，无值）。
    pub suggested_ref: String,
    /// 钥匙串里已存在同名条目且值不同。
    pub collision: bool,
    /// 钥匙串里已存在同名条目且值相同（可直接复用）。
    pub already_stored_same: bool,
    /// 当前工具的迁移方式说明。
    pub tool_note: String,
}

/// 用户针对某一条明文密钥指定的自定义引用名或覆写确认（过 IPC，绝不含明文值！）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct SecretRefOverride {
    /// 对应 [`SecretFindingItem::id`]。
    pub id: String,
    /// 用户指定的钥匙串引用名（严格经 `secrets::check_name` 校验）。
    pub ref_name: String,
    /// 当 `ref_name` 在钥匙串中已有不同值时，是否显式确认覆写（不可撤销）。
    #[serde(default)]
    pub overwrite: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum SecretFieldKind {
    Env(String),
    Header(String),
    OauthClientSecret,
}

impl SecretFieldKind {
    fn label(&self) -> String {
        match self {
            Self::Env(v) => format!("env.{v}"),
            Self::Header(h) => format!("headers.{h}"),
            Self::OauthClientSecret => "oauth.clientSecret".to_owned(),
        }
    }

    fn slug(&self) -> &str {
        match self {
            Self::Env(v) => v.as_str(),
            Self::Header(h) => h.as_str(),
            Self::OauthClientSecret => "oauth-client-secret",
        }
    }
}

/// 内核内部持有的一处明文命中（含 `SecretValue`，绝不导出）。
struct SecretHit {
    id: String,
    project_root: PathBuf,
    file: PathBuf,
    key_path: Vec<String>,
    server: String,
    command: Option<String>,
    args: Vec<String>,
    all_env: Vec<(String, String)>,
    tool: ToolId,
    field: SecretFieldKind,
    value: SecretValue,
}

/// 扫描并按 `(规范文件路径, 配置键, 字段路径)` 去重收集项目提交配置里的全部明文密钥（QA-11、B09、B10）。
///
/// B10：强制从磁盘实时重读每个目标配置文件，保证提取的明文、修改的文档与 `before` 均源自同一份原始字节，
/// 绝不使用扫描缓存中可能已过期的 `entry.env`。
fn collect_hits_live(
    scan: &Scan,
    adapters: &AdapterRegistry,
    finding_id: &str,
) -> (Vec<SecretHit>, BTreeMap<PathBuf, (ConfigDoc, String)>) {
    let filter_sub = finding_id
        .strip_prefix("secret:")
        .filter(|rest| !rest.is_empty() && *rest != "mcp");

    let mut seen: BTreeSet<(PathBuf, String, String)> = BTreeSet::new();
    let mut hits = Vec::new();
    let mut live_docs: BTreeMap<PathBuf, (ConfigDoc, String)> = BTreeMap::new();

    for (root, per_tool) in &scan.project_items {
        // 优先完整支持的工具（Claude Code / Codex / Antigravity），确保匹配到正确的适配器写入规则。
        let mut tool_ids: Vec<&ToolId> = per_tool.keys().collect();
        tool_ids.sort_by_key(|t| !scan.tools.contains(*t));

        for tool_id in tool_ids {
            let Some(collected) = per_tool.get(tool_id) else {
                continue;
            };
            let Some(adapter) = adapters.get(tool_id) else {
                continue;
            };
            for entry in collected.mcp.iter().filter(|m| m.scope == Scope::Project) {
                // B09：复用与体检报告完全一致的 `.gitignore` 判定。
                if crate::scanner::fsutil::is_gitignored(root, &entry.file) {
                    continue;
                }
                let canon_file = canonical(&entry.file);
                let (format, key_path) = resolve_location(adapter, entry);

                // B10：从磁盘实时读取同一份字节并解析。
                if !live_docs.contains_key(&entry.file) {
                    let Ok(raw_text) = fs::read_to_string(&entry.file) else {
                        continue;
                    };
                    let Ok(doc) = ConfigDoc::parse(format, Some(&raw_text)) else {
                        continue;
                    };
                    live_docs.insert(entry.file.clone(), (doc, raw_text));
                }
                let Some((doc, _)) = live_docs.get(&entry.file) else {
                    continue;
                };
                let Some(live_server) = read_live_server(doc, &key_path, &entry.name) else {
                    continue;
                };

                // 1. `env` 里的明文（来自实时文件字节，B09/B10）
                for (var, val) in &live_server.env {
                    if !secrets::looks_like_secret_in_container("env", var, val) {
                        continue;
                    }
                    let field = SecretFieldKind::Env(var.clone());
                    let field_label = field.label();
                    if let Some(sub) = filter_sub
                        && entry.name != sub
                        && !format!("{}:{}", entry.name, var).contains(sub)
                    {
                        continue;
                    }
                    if !seen.insert((canon_file.clone(), entry.key.clone(), field_label.clone())) {
                        continue;
                    }
                    hits.push(SecretHit {
                        id: format!("{}::{}::{}", canon_file.display(), entry.key, field_label),
                        project_root: root.clone(),
                        file: entry.file.clone(),
                        key_path: key_path.clone(),
                        server: entry.name.clone(),
                        command: live_server.command.clone(),
                        args: live_server.args.clone(),
                        all_env: live_server.env.clone(),
                        tool: tool_id.clone(),
                        field,
                        value: SecretValue::new(val.clone()),
                    });
                }

                // 2. `headers` 里的明文（护栏 C、B09/B10）
                for (h_key, h_val) in &live_server.headers {
                    if !secrets::looks_like_secret_in_container("headers", h_key, h_val) {
                        continue;
                    }
                    let field = SecretFieldKind::Header(h_key.clone());
                    let field_label = field.label();
                    if let Some(sub) = filter_sub
                        && entry.name != sub
                        && !format!("{}:{}", entry.name, field_label).contains(sub)
                    {
                        continue;
                    }
                    if !seen.insert((canon_file.clone(), entry.key.clone(), field_label.clone())) {
                        continue;
                    }
                    hits.push(SecretHit {
                        id: format!("{}::{}::{}", canon_file.display(), entry.key, field_label),
                        project_root: root.clone(),
                        file: entry.file.clone(),
                        key_path: key_path.clone(),
                        server: entry.name.clone(),
                        command: live_server.command.clone(),
                        args: live_server.args.clone(),
                        all_env: live_server.env.clone(),
                        tool: tool_id.clone(),
                        field,
                        value: SecretValue::new(h_val.clone()),
                    });
                }

                // 3. `oauth.clientSecret` 里的明文（护栏 C、B09/B10）
                if let Some(secret) = &live_server.oauth_client_secret
                    && secrets::looks_like_secret_in_container(
                        "oauth.clientSecret",
                        "clientSecret",
                        secret,
                    )
                {
                    let field = SecretFieldKind::OauthClientSecret;
                    let field_label = field.label();
                    let matches_sub = filter_sub.is_none_or(|sub| {
                        entry.name == sub || format!("{}:{}", entry.name, field_label).contains(sub)
                    });
                    if matches_sub
                        && seen.insert((canon_file.clone(), entry.key.clone(), field_label))
                    {
                        hits.push(SecretHit {
                            id: format!(
                                "{}::{}::{}",
                                canon_file.display(),
                                entry.key,
                                field.label()
                            ),
                            project_root: root.clone(),
                            file: entry.file.clone(),
                            key_path: key_path.clone(),
                            server: entry.name.clone(),
                            command: live_server.command.clone(),
                            args: live_server.args.clone(),
                            all_env: live_server.env.clone(),
                            tool: tool_id.clone(),
                            field,
                            value: SecretValue::new(secret.clone()),
                        });
                    }
                }
            }
        }
    }
    (hits, live_docs)
}

struct LiveServerData {
    command: Option<String>,
    args: Vec<String>,
    env: Vec<(String, String)>,
    headers: Vec<(String, String)>,
    oauth_client_secret: Option<String>,
}

fn read_live_server(doc: &ConfigDoc, key_path: &[String], server: &str) -> Option<LiveServerData> {
    match doc {
        ConfigDoc::Json(root) => {
            let mut node = root;
            for seg in key_path {
                node = node.get(seg)?;
            }
            let entry = node.get(server)?;
            let command = entry
                .get("command")
                .and_then(Value::as_str)
                .map(str::to_owned);
            let args = entry
                .get("args")
                .and_then(Value::as_array)
                .map(|arr| {
                    arr.iter()
                        .filter_map(Value::as_str)
                        .map(str::to_owned)
                        .collect()
                })
                .unwrap_or_default();
            let env = entry
                .get("env")
                .and_then(Value::as_object)
                .map(|obj| {
                    obj.iter()
                        .filter_map(|(k, v)| v.as_str().map(|s| (k.clone(), s.to_owned())))
                        .collect()
                })
                .unwrap_or_default();
            let headers = entry
                .get("headers")
                .and_then(Value::as_object)
                .map(|obj| {
                    obj.iter()
                        .filter_map(|(k, v)| v.as_str().map(|s| (k.clone(), s.to_owned())))
                        .collect()
                })
                .unwrap_or_default();
            let oauth_client_secret = entry
                .get("oauth")
                .and_then(|o| o.get("clientSecret"))
                .and_then(Value::as_str)
                .map(str::to_owned);
            Some(LiveServerData {
                command,
                args,
                env,
                headers,
                oauth_client_secret,
            })
        }
        ConfigDoc::Toml(doc) => {
            let mut item = doc.as_item();
            for seg in key_path {
                item = item.get(seg)?;
            }
            let entry = item.get(server)?;
            let command = entry
                .get("command")
                .and_then(|v| v.as_str())
                .map(str::to_owned);
            let args = entry
                .get("args")
                .and_then(|v| v.as_array())
                .map(|arr| {
                    arr.iter()
                        .filter_map(|v| v.as_str().map(str::to_owned))
                        .collect()
                })
                .unwrap_or_default();
            let read_table_pairs = |table_name: &str| -> Vec<(String, String)> {
                let mut pairs = Vec::new();
                if let Some(sub) = entry.get(table_name) {
                    if let Some(t) = sub.as_table() {
                        for (k, v) in t {
                            if let Some(s) = v.as_str() {
                                pairs.push((k.to_owned(), s.to_owned()));
                            }
                        }
                    } else if let Some(t) = sub.as_inline_table() {
                        for (k, v) in t {
                            if let Some(s) = v.as_str() {
                                pairs.push((k.to_owned(), s.to_owned()));
                            }
                        }
                    }
                }
                pairs
            };
            let env = read_table_pairs("env");
            let mut headers = read_table_pairs("headers");
            headers.extend(read_table_pairs("http_headers"));
            let oauth_client_secret = entry
                .get("oauth")
                .and_then(|o| o.get("clientSecret"))
                .and_then(|v| v.as_str())
                .map(str::to_owned);
            Some(LiveServerData {
                command,
                args,
                env,
                headers,
                oauth_client_secret,
            })
        }
    }
}

fn resolve_location(adapter: &Adapter, entry: &McpEntry) -> (FileFormat, Vec<String>) {
    for loc in adapter.mcp.iter().filter(|l| l.scope == Scope::Project) {
        if entry.file.ends_with(&loc.file) {
            return (loc.format, loc.key.clone());
        }
    }
    let format = if entry.file.extension().is_some_and(|e| e == "toml") {
        FileFormat::Toml
    } else {
        FileFormat::Json
    };
    let key_path = entry
        .key
        .rsplit_once('.')
        .map(|(p, _)| p.split('.').map(str::to_owned).collect())
        .unwrap_or_else(|| vec!["mcpServers".to_owned()]);
    (format, key_path)
}

fn tool_guidance(adapter: Option<&Adapter>, field: &SecretFieldKind) -> String {
    let Some(adapter) = adapter else {
        return "移除配置文件里的明文，值存入本机钥匙串".to_owned();
    };
    let is_env = matches!(field, SecretFieldKind::Env(_));
    let has_ref = adapter
        .mcp_fields
        .as_ref()
        .and_then(|f| f.env_reference.as_ref())
        .is_some();
    let has_forward = adapter
        .mcp_fields
        .as_ref()
        .and_then(|f| f.env_forward.as_ref())
        .is_some();
    let has_personal = adapter.mcp.iter().any(|l| l.scope == Scope::Personal);

    if is_env && has_ref && has_personal {
        "将改写为环境变量引用并同步写入本机个人配置 ~/.claude.json，MCP 保持不断连".to_owned()
    } else if is_env && has_forward {
        "将改写为 env_vars 转发并移除明文；启动 Codex 前请在终端导出该环境变量".to_owned()
    } else if adapter.tool.id.as_str() == ToolId::ANTIGRAVITY {
        "Antigravity 普通配置不支持环境变量展开；迁入钥匙串并移除明文后，建议改用远程 OAuth 或在本机全局配置中手动维护".to_owned()
    } else {
        "将移除配置文件里的明文并存入本机钥匙串".to_owned()
    }
}

/// 只读返回体检发现中的明文密钥元数据（含碰撞检测，绝不返回明文值！）。
pub fn inspect_status(
    scan: &Scan,
    adapters: &AdapterRegistry,
    registered: &[RegisteredProject],
    secrets_store: &dyn SecretStore,
    user_home: &Path,
    finding_id: &str,
) -> Result<Vec<SecretFindingItem>> {
    let (hits, _) = collect_hits_live(scan, adapters, finding_id);
    let mut out = Vec::with_capacity(hits.len());
    for hit in hits {
        let suggested_ref = secrets::reference_name(&hit.server, hit.field.slug());
        let (collision, already_stored_same) = match secrets_store.get(&suggested_ref)? {
            Some(existing) if existing == hit.value => (false, true),
            Some(_) => (true, false),
            None => (false, false),
        };
        let rel_file = hit
            .file
            .strip_prefix(&hit.project_root)
            .map(|r| r.to_string_lossy().replace('\\', "/"))
            .unwrap_or_else(|_| display_path(&hit.file, user_home));
        let adapter = adapters.get(&hit.tool);
        out.push(SecretFindingItem {
            id: hit.id,
            project_name: crate::scanner::project_name(&hit.project_root),
            registered: crate::registry::contains(registered, &hit.project_root),
            project_root: hit.project_root,
            file: rel_file,
            server: hit.server,
            field: hit.field.label(),
            tool: hit.tool,
            suggested_ref,
            collision,
            already_stored_same,
            tool_note: tool_guidance(adapter, &hit.field),
        });
    }
    Ok(out)
}

pub struct MigrateInput<'a> {
    pub finding_id: &'a str,
    pub overrides: &'a [SecretRefOverride],
    pub scan: &'a Scan,
    pub adapters: &'a AdapterRegistry,
    pub registered: &'a [RegisteredProject],
    pub home: &'a FangcunHome,
    pub user_home: &'a Path,
    pub secrets: &'a dyn SecretStore,
}

/// 生成明文密钥一键迁移的原子变更计划（未接入项目自动同笔接入并声明 MCP 与锁、写个人层，严守规则 9、B03/B09/B10/B11/B12）。
pub fn plan(input: &MigrateInput<'_>, builder: &mut PlanBuilder) -> Result<()> {
    let (hits, live_docs) = collect_hits_live(input.scan, input.adapters, input.finding_id);
    if hits.is_empty() {
        return Err(Error::NotFound("需要迁移的明文密钥配置".to_owned()));
    }

    let override_map: BTreeMap<&str, &SecretRefOverride> =
        input.overrides.iter().map(|o| (o.id.as_str(), o)).collect();

    // B10：直接复用实时读取的同一份文档和原始字节，避免扫描缓存过期导致覆写用户刚轮换的密钥。
    let mut docs: BTreeMap<PathBuf, (ConfigDoc, Option<String>, Vec<String>)> = live_docs
        .into_iter()
        .map(|(path, (doc, raw))| (path, (doc, Some(raw), Vec::new())))
        .collect();
    // 收集需要原子接入的未登记项目。
    let mut to_register: BTreeSet<PathBuf> = BTreeSet::new();
    // B11：收集每个项目需要写入/同步进 `fangcun.toml` + `fangcun.lock` 的本地 stdio MCP 声明，确保迁移后连续同步幂等。
    let mut manifest_mcps: BTreeMap<PathBuf, BTreeMap<String, crate::manifest::McpDecl>> =
        BTreeMap::new();
    // 收集已写入项目提交配置的 MCP 键，同步进项目台账。
    let mut committed_mcp_keys: BTreeMap<PathBuf, Vec<OwnedKey>> = BTreeMap::new();
    // 收集需要写入 Claude 个人层 `~/.claude.json` 的服务（按 (project_root, tool_id, server) 分组）。
    let mut personal_writes: BTreeMap<(PathBuf, ToolId, String), PersonalMcpWrite> =
        BTreeMap::new();
    // 收集已处理过的密钥名，避免重复 store_secret 冲突。
    let mut planned_secrets: BTreeMap<String, SecretValue> = BTreeMap::new();
    let mut collision_refs: Vec<String> = Vec::new();
    let mut codex_vars: BTreeSet<String> = BTreeSet::new();
    let mut agy_servers: BTreeSet<String> = BTreeSet::new();

    for hit in &hits {
        let ov = override_map.get(hit.id.as_str()).copied();
        let ref_name = match ov {
            Some(o) => {
                let name = o.ref_name.trim();
                secrets::check_name(name)?;
                if secrets::looks_like_secret("ref", name) {
                    return Err(Error::Secret(
                        "引用名称不能填写密钥明文，请填写可读名称（如 github-token-work）"
                            .to_owned(),
                    ));
                }
                name.to_owned()
            }
            None => secrets::reference_name(&hit.server, hit.field.slug()),
        };
        let allow_overwrite = ov.is_some_and(|o| o.overwrite);

        // 1. 校验未接入项目 -> B03 拒绝工具配置目录，其余纳入同笔原子接入。
        if !crate::registry::contains(input.registered, &hit.project_root) {
            if super::scope::is_tool_config_dir(&hit.project_root, input.user_home) {
                builder.block();
                builder.note(PlanNote::danger(format!(
                    "{} 属于工具敏感配置目录，禁止作为项目接入或自动改写",
                    display_path(&hit.project_root, input.user_home)
                )));
                continue;
            }
            to_register.insert(hit.project_root.clone());
            builder.registers(&hit.project_root);
        }

        // 2. 校验钥匙串同名值冲突（先查本次计划内是否冲突，再查钥匙串；B12 记录预期指纹）。
        if let Some(prev) = planned_secrets.get(&ref_name)
            && *prev != hit.value
        {
            builder.block();
            builder.note(PlanNote::danger(format!(
                "本次迁移中有两处不同明文共用引用名 {ref_name}，请为其中一处指定新的引用名称"
            )));
            continue;
        }
        match input.secrets.get(&ref_name)? {
            Some(existing) if existing == hit.value => {
                builder.redact(&ref_name, hit.value.clone());
                planned_secrets.insert(ref_name.clone(), hit.value.clone());
            }
            Some(existing) if allow_overwrite => {
                let expected_hash = Some(super::snapshot::sha256_hex(existing.expose().as_bytes()));
                builder.replace_secret(&ref_name, hit.value.clone(), expected_hash);
                builder.redact(&ref_name, hit.value.clone());
                planned_secrets.insert(ref_name.clone(), hit.value.clone());
            }
            Some(_) => {
                collision_refs.push(ref_name.clone());
                builder.block();
                continue;
            }
            None => {
                if !planned_secrets.contains_key(&ref_name) {
                    builder.store_secret(&ref_name, hit.value.clone());
                }
                builder.redact(&ref_name, hit.value.clone());
                planned_secrets.insert(ref_name.clone(), hit.value.clone());
            }
        }

        // 3. 修改已提交的项目配置文件（直接使用步骤 0 实时读取的同一份 `ConfigDoc`，B10）。
        let adapter = input.adapters.get(&hit.tool);
        let env_ref = adapter
            .and_then(|a| a.mcp_fields.as_ref())
            .and_then(|f| f.env_reference.as_ref());
        let env_forward = adapter
            .and_then(|a| a.mcp_fields.as_ref())
            .and_then(|f| f.env_forward.as_deref());
        let has_personal =
            adapter.is_some_and(|a| a.mcp.iter().any(|l| l.scope == Scope::Personal));

        if let Some((doc, _orig, rows)) = docs.get_mut(&hit.file) {
            match &hit.field {
                SecretFieldKind::Env(var) => {
                    if let Some(env_ref) = env_ref {
                        let placeholder = env_ref.render(var);
                        set_doc_env(doc, &hit.key_path, &hit.server, var, &placeholder);
                        rows.push(format!("{} 的 {var} 改为环境变量引用", hit.server));
                    } else if let Some(forward_field) = env_forward {
                        remove_doc_env_and_forward(
                            doc,
                            &hit.key_path,
                            &hit.server,
                            var,
                            forward_field,
                        );
                        rows.push(format!("{} 的 {var} 改为 {forward_field} 转发", hit.server));
                        codex_vars.insert(var.clone());
                    } else {
                        remove_doc_env(doc, &hit.key_path, &hit.server, var);
                        rows.push(format!(
                            "移除 {} 的明文 {var}（已备份至钥匙串）",
                            hit.server
                        ));
                        agy_servers.insert(hit.server.clone());
                    }
                }
                SecretFieldKind::Header(header_key) => {
                    remove_doc_header(doc, &hit.key_path, &hit.server, header_key);
                    rows.push(format!(
                        "移除 {} 的明文请求头 {header_key}（已备份至钥匙串）",
                        hit.server
                    ));
                    agy_servers.insert(hit.server.clone());
                }
                SecretFieldKind::OauthClientSecret => {
                    remove_doc_oauth_secret(doc, &hit.key_path, &hit.server);
                    rows.push(format!(
                        "移除 {} 的明文 oauth.clientSecret（已备份至钥匙串）",
                        hit.server
                    ));
                    agy_servers.insert(hit.server.clone());
                }
            }
        }

        // B11：收集需同步进项目 `fangcun.toml` 的 MCP 声明（环境变量明文换为 `secret:<ref_name>`）。
        if let SecretFieldKind::Env(var) = &hit.field
            && let Some(command) = &hit.command
        {
            let decl = manifest_mcps
                .entry(hit.project_root.clone())
                .or_default()
                .entry(hit.server.clone())
                .or_insert_with(|| {
                    let non_secret_env: BTreeMap<String, String> = hit
                        .all_env
                        .iter()
                        .filter(|(k, v)| !secrets::looks_like_secret_in_container("env", k, v))
                        .cloned()
                        .collect();
                    crate::manifest::McpDecl {
                        command: command.clone(),
                        args: hit.args.clone(),
                        env: non_secret_env,
                    }
                });
            decl.env
                .insert(var.clone(), format!("{}{ref_name}", secrets::SECRET_PREFIX));

            if let Ok(rel_file) = hit.file.strip_prefix(&hit.project_root) {
                let rel_str = rel_file.to_string_lossy().replace('\\', "/");
                let key_str = format!("{}.{}", hit.key_path.join("."), hit.server);
                let keys = committed_mcp_keys
                    .entry(hit.project_root.clone())
                    .or_default();
                if !keys.iter().any(|k| k.file == rel_str && k.key == key_str) {
                    keys.push(OwnedKey {
                        file: rel_str,
                        key: key_str,
                        asset: hit.server.clone(),
                        kind: KeyKind::Mcp,
                        tool: Some(hit.tool.clone()),
                        path: Vec::new(),
                        secrets: BTreeMap::new(),
                    });
                }
            }
        }

        // 4. 对于有个人层的工具（Claude Code），把带明文的服务同步写进个人层 `~/.claude.json`，确保 MCP 不断连！
        if has_personal
            && let SecretFieldKind::Env(var) = &hit.field
            && let Some(command) = &hit.command
        {
            let entry = personal_writes
                .entry((
                    hit.project_root.clone(),
                    hit.tool.clone(),
                    hit.server.clone(),
                ))
                .or_insert_with(|| PersonalMcpWrite {
                    command: command.clone(),
                    args: hit.args.clone(),
                    env: hit.all_env.iter().cloned().collect(),
                    secret_refs: BTreeMap::new(),
                });
            entry.env.insert(var.clone(), hit.value.expose().to_owned());
            entry.secret_refs.insert(var.clone(), ref_name.clone());
        }
    }

    if !collision_refs.is_empty() {
        collision_refs.sort();
        collision_refs.dedup();
        builder.note(PlanNote::danger(format!(
            "钥匙串中已存在同名且值不同的条目：{}。请为冲突项输入新的引用名称，或明确确认覆写已有条目",
            collision_refs.join("、")
        )));
    }

    // 5. 写入所有受修改的项目配置文件（护栏 B：JSONC 保注释，拒写并告警）。
    for (file, (doc, orig, rows)) in docs {
        if rows.is_empty() {
            continue;
        }
        let rendered = match doc.render_preserving(orig.as_deref()) {
            Ok(text) => text,
            Err(reason) => {
                builder.note(PlanNote::warning(format!(
                    "{} 含有注释且无法安全保注释编辑（{reason}），已阻止修改以保护原文件",
                    display_path(&file, input.user_home)
                )));
                builder.block();
                continue;
            }
        };
        builder.write_file(&file, rendered.into_bytes(), rows.join("；"))?;
    }

    // 6. 为未接入项目原子写入 `projects.toml`，并为全部受迁移项目补齐 `fangcun.toml` + `fangcun.lock` 里的 MCP 声明（B11）。
    if !to_register.is_empty() {
        let roots: Vec<PathBuf> = to_register.iter().cloned().collect();
        let reg_text = crate::registry::with_registered(input.home, &roots, &Timestamp::now())?;
        builder.write_file(
            &input.home.projects_file(),
            reg_text.into_bytes(),
            format!("同步接入 {} 个项目", roots.len()),
        )?;
        let names: Vec<String> = roots
            .iter()
            .map(|r| crate::scanner::project_name(r))
            .collect();
        builder.note(PlanNote::info(format!(
            "将同笔接入未管理的项目：{}，再完成密钥迁移",
            names.join("、")
        )));
    }

    let mut project_roots_for_manifest: BTreeSet<PathBuf> = to_register.clone();
    project_roots_for_manifest.extend(manifest_mcps.keys().cloned());
    for root in project_roots_for_manifest {
        let manifest_file = root.join(crate::paths::MANIFEST_FILE);
        let lock_file = root.join(crate::paths::LOCK_FILE);
        let decls = manifest_mcps.get(&root).cloned().unwrap_or_default();

        if !manifest_file.is_file() {
            let targets: Vec<ToolId> = hits
                .iter()
                .filter(|h| h.project_root == root)
                .map(|h| h.tool.clone())
                .collect::<BTreeSet<_>>()
                .into_iter()
                .collect();
            // B18：含 Antigravity 等不跟随软链工具时默认引导拷入仓库（vendor）。
            let mode = if !input
                .adapters
                .symlink_disallowing_tools(&targets)
                .is_empty()
            {
                crate::model::SyncMode::Vendor
            } else {
                crate::resolver::suggest_mode(&root).mode
            };
            let manifest = crate::manifest::Manifest {
                project: crate::manifest::ProjectSection {
                    targets,
                    mode: Some(mode),
                    ..crate::manifest::ProjectSection::default()
                },
                mcp: decls.clone(),
                ..crate::manifest::Manifest::default()
            };
            builder.write_file(
                &manifest_file,
                crate::manifest::render_manifest(&manifest).into_bytes(),
                if decls.is_empty() {
                    "自动接入项目清单".to_owned()
                } else {
                    format!("自动接入项目清单并声明 {} 个迁移 MCP", decls.len())
                },
            )?;
            let mut lock = crate::manifest::Lock::default();
            for (srv, decl) in &decls {
                lock.mcp.insert(
                    srv.clone(),
                    crate::manifest::LockedMcp {
                        hash: mcp_decl_hash(decl),
                        bundle: None,
                    },
                );
            }
            builder.write_file(&lock_file, lock.to_toml()?.into_bytes(), "初始化项目锁")?;
        } else if !decls.is_empty() {
            // 已存在 `fangcun.toml`：若缺少刚迁移的 MCP 声明（或密钥未改为引用），一并补齐并更新锁，保证后续 sync 幂等（B11）。
            let orig_text = fs::read_to_string(&manifest_file).map_err(|source| Error::Io {
                path: manifest_file.clone(),
                source,
            })?;
            let parsed = crate::manifest::parse_manifest(crate::paths::MANIFEST_FILE, &orig_text)?;
            let mut edited = orig_text.clone();
            let mut added_names = Vec::new();
            let mut lock = crate::manifest::Lock::load(&root)?.unwrap_or_default();
            let mut lock_changed = false;
            for (srv, decl) in &decls {
                if !parsed.mcp.contains_key(srv) {
                    edited =
                        crate::manifest::add_mcp(crate::paths::MANIFEST_FILE, &edited, srv, decl)?;
                    added_names.push(srv.clone());
                }
                let locked = crate::manifest::LockedMcp {
                    hash: mcp_decl_hash(decl),
                    bundle: None,
                };
                if lock.mcp.get(srv) != Some(&locked) {
                    lock.mcp.insert(srv.clone(), locked);
                    lock_changed = true;
                }
            }
            if edited != orig_text {
                builder.write_file(
                    &manifest_file,
                    edited.into_bytes(),
                    format!("清单补录迁移 MCP：{}", added_names.join("、")),
                )?;
            }
            if lock_changed || !lock_file.is_file() {
                builder.write_file(
                    &lock_file,
                    lock.to_toml()?.into_bytes(),
                    "同步更新项目 MCP 锁",
                )?;
            }
        }
    }

    // 7. 写 Claude Code 个人层 `~/.claude.json` 并更新项目台账（确保 MCP 不断连、快照零明文、后续 sync 幂等）。
    let mut personal_docs: BTreeMap<PathBuf, (ConfigDoc, Option<String>, Vec<String>)> =
        BTreeMap::new();
    let mut ledgers: BTreeMap<PathBuf, Ledger> = BTreeMap::new();
    for (root, keys) in committed_mcp_keys {
        let ledger = match ledgers.entry(root.clone()) {
            std::collections::btree_map::Entry::Occupied(o) => o.into_mut(),
            std::collections::btree_map::Entry::Vacant(v) => {
                v.insert(Ledger::load(input.home, &root)?)
            }
        };
        for key in keys {
            if !ledger
                .keys
                .iter()
                .any(|k| k.kind == KeyKind::Mcp && k.file == key.file && k.key == key.key)
            {
                ledger.keys.push(key);
            }
        }
    }
    for ((project_root, tool_id, server), write) in personal_writes {
        let Some(adapter) = input.adapters.get(&tool_id) else {
            continue;
        };
        let Some(location) = adapter.mcp.iter().find(|l| l.scope == Scope::Personal) else {
            continue;
        };
        let Some(path) =
            crate::adapter::expand(&location.file, input.user_home, Some(&project_root))
        else {
            continue;
        };
        if !personal_docs.contains_key(&path) {
            let text = builder
                .planned_bytes(&path)
                .and_then(|b| std::str::from_utf8(b).ok().map(str::to_owned))
                .or_else(|| fs::read_to_string(&path).ok());
            let doc = ConfigDoc::parse(location.format, text.as_deref()).map_err(|message| {
                Error::Parse {
                    origin: path.display().to_string(),
                    message,
                }
            })?;
            personal_docs.insert(path.clone(), (doc, text, Vec::new()));
        }
        let project_str = project_root.to_string_lossy().into_owned();
        let key_path: Vec<String> = location
            .key
            .iter()
            .map(|k| k.replace("{project}", &project_str))
            .collect();
        if let Some((doc, _orig, rows)) = personal_docs.get_mut(&path) {
            write_personal_server(doc, &key_path, &server, &write);
            rows.push(format!(
                "写入个人层 {server}（{}，密钥取自钥匙串）",
                crate::scanner::project_name(&project_root)
            ));
        }

        let ledger = match ledgers.entry(project_root.clone()) {
            std::collections::btree_map::Entry::Occupied(o) => o.into_mut(),
            std::collections::btree_map::Entry::Vacant(v) => {
                v.insert(Ledger::load(input.home, &project_root)?)
            }
        };
        let key_str = format!("{}.{server}", location.key.join("."));
        let mut full = location.key.clone();
        full.push(server.clone());
        ledger.keys.retain(|k| {
            !(k.kind == KeyKind::McpPersonal && k.file == location.file && k.key == key_str)
        });
        ledger.keys.push(OwnedKey {
            file: location.file.clone(),
            key: key_str,
            asset: server,
            kind: KeyKind::McpPersonal,
            tool: Some(tool_id),
            path: full,
            secrets: write.secret_refs,
        });
    }
    for (path, (doc, orig, rows)) in personal_docs {
        if rows.is_empty() {
            continue;
        }
        let rendered = doc
            .render_preserving(orig.as_deref())
            .map_err(|message| Error::Parse {
                origin: path.display().to_string(),
                message,
            })?;
        builder.write_file(&path, rendered.into_bytes(), rows.join("；"))?;
    }
    for (root, ledger) in ledgers {
        builder.write_file(
            &Ledger::file(input.home, &root),
            ledger.to_toml()?.into_bytes(),
            "更新个人层密钥脱敏台账",
        )?;
    }

    if !codex_vars.is_empty() {
        let list: Vec<&str> = codex_vars.iter().map(String::as_str).collect();
        builder.note(PlanNote::info(format!(
            "Codex 不支持不提交的个人层配置，已改为 env_vars 转发。启动 Codex 前请在终端导出：{}",
            list.join("、")
        )));
    }
    if !agy_servers.is_empty() {
        let list: Vec<&str> = agy_servers.iter().map(String::as_str).collect();
        builder.note(PlanNote::warning(format!(
            "Antigravity 普通配置不支持环境变量展开：已将 {} 的明文备份进钥匙串并从项目文件移除，建议改用远程 OAuth 或在本机全局配置中手动维护",
            list.join("、")
        )));
    }

    builder.set_title(format!("将 {} 处明文密钥迁入本机钥匙串", hits.len()));
    Ok(())
}

/// 与 `resolver::lock::mcp_hash` 保持一致的 MCP 声明内容哈希（B11）。
fn mcp_decl_hash(decl: &crate::manifest::McpDecl) -> crate::model::ContentHash {
    let env: BTreeMap<&String, &String> = decl.env.iter().collect();
    let canonical = serde_json::json!({
        "command": decl.command,
        "args": decl.args,
        "env": env,
    });
    crate::library::content::hash_bytes(canonical.to_string().as_bytes())
}

struct PersonalMcpWrite {
    command: String,
    args: Vec<String>,
    env: BTreeMap<String, String>,
    secret_refs: BTreeMap<String, String>,
}

fn write_personal_server(
    doc: &mut ConfigDoc,
    key_path: &[String],
    server: &str,
    write: &PersonalMcpWrite,
) {
    let ConfigDoc::Json(root) = doc else {
        return;
    };
    let mut node = root;
    for seg in key_path {
        if !node.is_object() {
            *node = Value::Object(serde_json::Map::new());
        }
        let Some(map) = node.as_object_mut() else {
            return;
        };
        node = map
            .entry(seg.clone())
            .or_insert_with(|| Value::Object(serde_json::Map::new()));
    }
    if !node.is_object() {
        *node = Value::Object(serde_json::Map::new());
    }
    let Some(servers) = node.as_object_mut() else {
        return;
    };
    let entry = servers
        .entry(server.to_owned())
        .or_insert_with(|| Value::Object(serde_json::Map::new()));
    if !entry.is_object() {
        *entry = Value::Object(serde_json::Map::new());
    }
    let Some(fields) = entry.as_object_mut() else {
        return;
    };
    fields.insert("command".to_owned(), Value::String(write.command.clone()));
    if !write.args.is_empty() {
        fields.insert(
            "args".to_owned(),
            Value::Array(write.args.iter().cloned().map(Value::String).collect()),
        );
    }
    if !write.env.is_empty() {
        let env_map: serde_json::Map<String, Value> = write
            .env
            .iter()
            .map(|(k, v)| (k.clone(), Value::String(v.clone())))
            .collect();
        fields.insert("env".to_owned(), Value::Object(env_map));
    }
}

fn json_server_mut<'a>(
    root: &'a mut Value,
    key_path: &[String],
    server: &str,
) -> Option<&'a mut serde_json::Map<String, Value>> {
    let mut node = root;
    for seg in key_path {
        node = node.get_mut(seg)?;
    }
    node.get_mut(server)?.as_object_mut()
}

fn toml_server_mut<'a>(
    doc: &'a mut toml_edit::DocumentMut,
    key_path: &[String],
    server: &str,
) -> Option<&'a mut dyn toml_edit::TableLike> {
    let mut item = doc.as_item_mut();
    for seg in key_path {
        item = item.get_mut(seg)?;
    }
    item.get_mut(server)?.as_table_like_mut()
}

fn set_doc_env(doc: &mut ConfigDoc, key_path: &[String], server: &str, var: &str, new_val: &str) {
    match doc {
        ConfigDoc::Json(root) => {
            if let Some(obj) = json_server_mut(root, key_path, server)
                && let Some(env) = obj.get_mut("env").and_then(Value::as_object_mut)
            {
                env.insert(var.to_owned(), Value::String(new_val.to_owned()));
            }
        }
        ConfigDoc::Toml(doc) => {
            if let Some(tbl) = toml_server_mut(doc, key_path, server)
                && let Some(env) = tbl.get_mut("env").and_then(|e| e.as_table_like_mut())
            {
                env.insert(var, toml_edit::value(new_val));
            }
        }
    }
}

fn remove_doc_env(doc: &mut ConfigDoc, key_path: &[String], server: &str, var: &str) {
    match doc {
        ConfigDoc::Json(root) => {
            if let Some(obj) = json_server_mut(root, key_path, server) {
                let empty = if let Some(env) = obj.get_mut("env").and_then(Value::as_object_mut) {
                    env.shift_remove(var);
                    env.is_empty()
                } else {
                    false
                };
                if empty {
                    obj.shift_remove("env");
                }
            }
        }
        ConfigDoc::Toml(doc) => {
            if let Some(tbl) = toml_server_mut(doc, key_path, server) {
                let empty =
                    if let Some(env) = tbl.get_mut("env").and_then(|e| e.as_table_like_mut()) {
                        env.remove(var);
                        env.is_empty()
                    } else {
                        false
                    };
                if empty {
                    tbl.remove("env");
                }
            }
        }
    }
}

fn remove_doc_env_and_forward(
    doc: &mut ConfigDoc,
    key_path: &[String],
    server: &str,
    var: &str,
    forward_field: &str,
) {
    remove_doc_env(doc, key_path, server, var);
    match doc {
        ConfigDoc::Json(root) => {
            if let Some(obj) = json_server_mut(root, key_path, server) {
                let arr = obj
                    .entry(forward_field.to_owned())
                    .or_insert_with(|| Value::Array(Vec::new()));
                if let Some(list) = arr.as_array_mut()
                    && !list.iter().any(|v| v.as_str() == Some(var))
                {
                    list.push(Value::String(var.to_owned()));
                }
            }
        }
        ConfigDoc::Toml(doc) => {
            if let Some(tbl) = toml_server_mut(doc, key_path, server) {
                if tbl.get(forward_field).is_none() {
                    tbl.insert(forward_field, toml_edit::value(toml_edit::Array::new()));
                }
                if let Some(list) = tbl.get_mut(forward_field).and_then(|v| v.as_array_mut())
                    && !list.iter().any(|v| v.as_str() == Some(var))
                {
                    list.push(var);
                }
            }
        }
    }
}

fn remove_doc_header(doc: &mut ConfigDoc, key_path: &[String], server: &str, header: &str) {
    let ConfigDoc::Json(root) = doc else {
        return;
    };
    if let Some(obj) = json_server_mut(root, key_path, server) {
        let empty = if let Some(headers) = obj.get_mut("headers").and_then(Value::as_object_mut) {
            headers.shift_remove(header);
            headers.is_empty()
        } else {
            false
        };
        if empty {
            obj.shift_remove("headers");
        }
    }
}

fn remove_doc_oauth_secret(doc: &mut ConfigDoc, key_path: &[String], server: &str) {
    let ConfigDoc::Json(root) = doc else {
        return;
    };
    if let Some(obj) = json_server_mut(root, key_path, server)
        && let Some(oauth) = obj.get_mut("oauth").and_then(Value::as_object_mut)
    {
        oauth.shift_remove("clientSecret");
    }
}
