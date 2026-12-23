//! 明文密钥一键合规迁移（§6.1 #13、Blocker-4、规则 9）：
//! 把已提交项目 MCP 配置文件（`.mcp.json`、`.codex/config.toml`、`.agents/mcp_config.json`）中的
//! 明文密钥（涵盖 `env`、`headers`、`http_headers`、`oauth.clientSecret`）迁入本机钥匙串，并在提交配置中
//! 改为引用。只改适配器声明了能引用环境变量的字段（`reference-containers`、`env-forward`）；
//! 其余字段一个字不动，计划里列为「需要手动处理」。方寸从不删掉让服务能连上的字段。
//!
//! 安全红线：
//! - 严守规则 9：密钥明文值全程留在 Rust 进程内，绝不过 IPC、日志、快照或 `Change.diff`。
//! - 钥匙串同名值冲突：支持自定义新引用名（仅名称过 IPC，强制经 `secrets::check_name` 校验），
//!   或显式确认不可撤销地覆写现有钥匙串条目。
//! - 未接入项目：通过 `builder.registers(root)` 同笔原子完成项目接入 + 写清单/锁 + 迁入钥匙串 +
//!   写 Claude Code 个人层 `~/.claude.json`，确保 MCP 不断连、绝不撞 `OutOfScope`。
//! - 工具差异照实说：Claude Code 写 `${VAR}` + 个人层 `~/.claude.json`（整条原样）；Codex 的 `env`
//!   写 `env_vars` 并提示终端导出；Antigravity 没有引用写法，全部列为手动处理。
//! - 快照不能带明文：要改写的文件里这次不动的明文，一并备份进钥匙串，快照里换占位。

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::Value;
use ts_rs::TS;

use super::PlanBuilder;
use super::ledger::{KeyKind, Ledger, OwnedKey};
use super::sync::ConfigDoc;
use crate::adapter::{Adapter, AdapterRegistry, EnvReference, FileFormat};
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
    /// 方寸不能自动迁、要手动处理。
    #[serde(default)]
    #[ts(optional, as = "Option<bool>")]
    pub manual: bool,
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
    /// 请求头所在的键（`headers` 或 Codex 的 `http_headers`）和头名。
    Header(&'static str, String),
    OauthClientSecret,
}

impl SecretFieldKind {
    fn label(&self) -> String {
        match self {
            Self::Env(v) => format!("env.{v}"),
            Self::Header(table, h) => format!("{table}.{h}"),
            Self::OauthClientSecret => "oauth.clientSecret".to_owned(),
        }
    }

    /// 适配器 `reference-containers` 里对应的名字。
    fn container(&self) -> &str {
        match self {
            Self::Env(_) => "env",
            Self::Header(table, _) => table,
            Self::OauthClientSecret => "oauth.clientSecret",
        }
    }

    fn slug(&self) -> &str {
        match self {
            Self::Env(v) => v.as_str(),
            Self::Header(_, h) => h.as_str(),
            Self::OauthClientSecret => "oauth-client-secret",
        }
    }
}

/// 这个工具的这个字段能怎么处理。
enum Handling<'a> {
    /// 字段里写环境变量引用。
    Reference(&'a EnvReference),
    /// 从 `env` 里拿掉，改成按名字转发（Codex 的 `env_vars`）。
    Forward(&'a str),
    /// 适配器没有声明引用能力：文件不动。
    Manual,
}

/// 只认适配器声明的能力，没声明的一律当作不支持（K-22）。
fn handling<'a>(adapter: Option<&'a Adapter>, field: &SecretFieldKind) -> Handling<'a> {
    let Some(fields) = adapter.and_then(|a| a.mcp_fields.as_ref()) else {
        return Handling::Manual;
    };
    if let Some(reference) = &fields.env_reference
        && fields
            .reference_containers
            .iter()
            .any(|c| c == field.container())
    {
        return Handling::Reference(reference);
    }
    match (&fields.env_forward, field) {
        (Some(forward), SecretFieldKind::Env(_)) => Handling::Forward(forward),
        _ => Handling::Manual,
    }
}

fn tool_label(adapter: Option<&Adapter>, tool: &ToolId) -> String {
    adapter.map_or_else(|| tool.as_str().to_owned(), |a| a.tool.name.clone())
}

fn manual_reason(tool: &str, field: &SecretFieldKind) -> String {
    format!(
        "需要手动处理：{tool} 没有声明 {} 能引用环境变量，方寸不改 {}",
        field.container(),
        field.label()
    )
}

/// 请求头改成引用时用的变量名：从钥匙串引用名来。
fn variable_name(ref_name: &str) -> String {
    let name: String = ref_name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_uppercase()
            } else {
                '_'
            }
        })
        .collect();
    if name.starts_with(|c: char| c.is_ascii_digit()) {
        format!("_{name}")
    } else {
        name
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
    /// JSON 配置里这个服务改动前的整条，写个人层时照抄。
    original: Option<Value>,
    tool: ToolId,
    field: SecretFieldKind,
    value: SecretValue,
}

/// 从哪里进来的，决定处理哪些服务。
enum Filter<'a> {
    All,
    /// `secret:mcp:<项目根>:<服务名>`：项目页某一行。
    Server {
        root: &'a str,
        name: &'a str,
    },
    /// `secret:<服务名>`，后面带 `:<字段>` 时也按整个服务处理：只迁服务里的一个变量，
    /// 清单声明会漏掉其余变量，下次同步会把它们删掉。
    Named(&'a str),
}

impl<'a> Filter<'a> {
    fn parse(finding_id: &'a str) -> Self {
        let Some(rest) = finding_id
            .strip_prefix("secret:")
            .filter(|rest| !rest.is_empty() && *rest != "mcp")
        else {
            return Self::All;
        };
        match rest.strip_prefix("mcp:").and_then(|r| r.rsplit_once(':')) {
            Some((root, name)) => Self::Server { root, name },
            None => Self::Named(rest),
        }
    }

    fn server(&self, root: &Path, server: &str) -> bool {
        match self {
            Self::All => true,
            Self::Server { root: wanted, name } => {
                *name == server && canonical(Path::new(wanted)) == canonical(root)
            }
            Self::Named(wanted) => {
                *wanted == server
                    || wanted
                        .strip_prefix(server)
                        .is_some_and(|rest| rest.starts_with(':'))
            }
        }
    }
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
    let filter = Filter::parse(finding_id);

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
                if !filter.server(root, &entry.name) {
                    continue;
                }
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

                // `env`、请求头、`oauth.clientSecret` 里的明文（护栏 C，值来自实时文件字节，B09/B10）。
                let mut found: Vec<(SecretFieldKind, &str)> = Vec::new();
                for (var, val) in &live_server.env {
                    if secrets::looks_like_secret_in_container("env", var, val) {
                        found.push((SecretFieldKind::Env(var.clone()), val));
                    }
                }
                for (table, key, val) in &live_server.headers {
                    if secrets::looks_like_secret_in_container("headers", key, val) {
                        found.push((SecretFieldKind::Header(table, key.clone()), val));
                    }
                }
                if let Some(secret) = &live_server.oauth_client_secret
                    && secrets::looks_like_secret_in_container(
                        "oauth.clientSecret",
                        "clientSecret",
                        secret,
                    )
                {
                    found.push((SecretFieldKind::OauthClientSecret, secret));
                }
                for (field, value) in found {
                    let label = field.label();
                    if !seen.insert((canon_file.clone(), entry.key.clone(), label.clone())) {
                        continue;
                    }
                    hits.push(SecretHit {
                        id: format!("{}::{}::{label}", canon_file.display(), entry.key),
                        project_root: root.clone(),
                        file: entry.file.clone(),
                        key_path: key_path.clone(),
                        server: entry.name.clone(),
                        command: live_server.command.clone(),
                        args: live_server.args.clone(),
                        all_env: live_server.env.clone(),
                        original: live_server.original.clone(),
                        tool: tool_id.clone(),
                        field,
                        value: SecretValue::new(value.to_owned()),
                    });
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
    /// （所在的键，头名，值）。
    headers: Vec<(&'static str, String, String)>,
    oauth_client_secret: Option<String>,
    original: Option<Value>,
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
                        .filter_map(|(k, v)| {
                            v.as_str().map(|s| ("headers", k.clone(), s.to_owned()))
                        })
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
                original: Some(entry.clone()),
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
            let headers = ["headers", "http_headers"]
                .into_iter()
                .flat_map(|table| {
                    read_table_pairs(table)
                        .into_iter()
                        .map(move |(k, v)| (table, k, v))
                })
                .collect();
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
                original: None,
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

fn tool_guidance(adapter: Option<&Adapter>, tool: &ToolId, field: &SecretFieldKind) -> String {
    let name = tool_label(adapter, tool);
    let has_personal = adapter.is_some_and(|a| a.mcp.iter().any(|l| l.scope == Scope::Personal));
    match handling(adapter, field) {
        Handling::Reference(_) if has_personal => {
            "将改写为环境变量引用并同步写入本机个人配置 ~/.claude.json，MCP 保持不断连".to_owned()
        }
        Handling::Reference(_) => {
            format!("将改写为环境变量引用；启动 {name} 前请设好这个环境变量")
        }
        Handling::Forward(forward) => {
            format!("将改写为 {forward} 转发并移除明文；启动 {name} 前请在终端导出该环境变量")
        }
        Handling::Manual => manual_reason(&name, field),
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
        let adapter = adapters.get(&hit.tool);
        let suggested_ref = secrets::reference_name(&hit.server, hit.field.slug());
        let manual = matches!(handling(adapter, &hit.field), Handling::Manual);
        let (collision, already_stored_same) = match secrets_store.get(&suggested_ref)? {
            _ if manual => (false, false),
            Some(existing) if existing == hit.value => (false, true),
            Some(_) => (true, false),
            None => (false, false),
        };
        let rel_file = hit
            .file
            .strip_prefix(&hit.project_root)
            .map(|r| r.to_string_lossy().replace('\\', "/"))
            .unwrap_or_else(|_| display_path(&hit.file, user_home));
        let tool_note = tool_guidance(adapter, &hit.tool, &hit.field);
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
            tool_note,
            manual,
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
    // 先记下这些配置此刻的内容，再读它们。没被计划改到的不算数。
    let configs = input.scan.project_items.values().flat_map(|p| p.values());
    for entry in configs.flat_map(|c| c.mcp.iter()) {
        let _ = builder.planned_bytes(&entry.file);
    }
    let (hits, live_docs) = collect_hits_live(input.scan, input.adapters, input.finding_id);
    if hits.is_empty() {
        return Err(nothing_to_migrate(input));
    }
    // 适配器没声明引用能力的字段不动，只在计划里列出来（K-22）。
    let (hits, manual): (Vec<SecretHit>, Vec<SecretHit>) = hits.into_iter().partition(|hit| {
        !matches!(
            handling(input.adapters.get(&hit.tool), &hit.field),
            Handling::Manual
        )
    });
    for hit in &manual {
        let name = tool_label(input.adapters.get(&hit.tool), &hit.tool);
        builder.note(PlanNote::warning(format!(
            "{}（{} · {}）",
            manual_reason(&name, &hit.field),
            display_path(&hit.file, input.user_home),
            hit.server
        )));
    }
    if hits.is_empty() {
        builder.block();
        builder.set_title(format!("{} 处明文密钥需要手动处理", manual.len()));
        return Ok(());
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
    // 收集需要写入 Claude 个人层 `~/.claude.json` 的服务（按 (project_root, tool_id, server) 分组）：
    // 改动前的整条。
    let mut personal_writes: BTreeMap<(PathBuf, ToolId, String), Value> = BTreeMap::new();
    // 收集已处理过的密钥名，避免重复 store_secret 冲突。
    let mut planned_secrets: BTreeMap<String, SecretValue> = BTreeMap::new();
    let mut collision_refs: Vec<String> = Vec::new();
    // （工具名，要在终端导出的变量）。
    let mut forwarded: BTreeSet<(String, String)> = BTreeSet::new();
    let mut header_vars: BTreeSet<String> = BTreeSet::new();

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
        // 这里只改写引用或改成按名字转发，从不删字段。
        let adapter = input.adapters.get(&hit.tool);
        let has_personal =
            adapter.is_some_and(|a| a.mcp.iter().any(|l| l.scope == Scope::Personal));

        if let Some((doc, _orig, rows)) = docs.get_mut(&hit.file) {
            match (handling(adapter, &hit.field), &hit.field) {
                (Handling::Reference(reference), SecretFieldKind::Env(var)) => {
                    let placeholder = reference.render(var);
                    set_doc_value(doc, &hit.key_path, &hit.server, "env", var, &placeholder);
                    rows.push(format!("{} 的 {var} 改为环境变量引用", hit.server));
                }
                (Handling::Reference(reference), SecretFieldKind::Header(table, header)) => {
                    let var = variable_name(&ref_name);
                    let placeholder = reference.render(&var);
                    set_doc_value(doc, &hit.key_path, &hit.server, table, header, &placeholder);
                    rows.push(format!(
                        "{} 的请求头 {header} 改为环境变量引用 {placeholder}",
                        hit.server
                    ));
                    header_vars.insert(var);
                }
                (Handling::Forward(forward), SecretFieldKind::Env(var)) => {
                    remove_doc_env_and_forward(doc, &hit.key_path, &hit.server, var, forward);
                    rows.push(format!("{} 的 {var} 改为 {forward} 转发", hit.server));
                    forwarded.insert((tool_label(adapter, &hit.tool), var.clone()));
                }
                // 能引用的 oauth.clientSecret 还没有哪个工具声明；声明了再写，之前不动文件。
                _ => {}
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

        // 4. 对于有个人层的工具（Claude Code），把带明文的服务整条写进个人层 `~/.claude.json`
        // （9.3），同名时个人层优先，MCP 不断连。本机命令启动的服务用不到请求头和 oauth，不抄；
        // 它们只改了请求头时也就不用写个人层。
        if has_personal
            && let Some(original) = &hit.original
            && (hit.command.is_none() || matches!(hit.field, SecretFieldKind::Env(_)))
        {
            personal_writes
                .entry((
                    hit.project_root.clone(),
                    hit.tool.clone(),
                    hit.server.clone(),
                ))
                .or_insert_with(|| {
                    let mut entry = original.clone();
                    if hit.command.is_some()
                        && let Some(fields) = entry.as_object_mut()
                    {
                        fields.shift_remove("headers");
                        fields.shift_remove("oauth");
                    }
                    entry
                });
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

    // 快照里不能有明文：要改写的文件里这次不动的明文，备份进钥匙串后在快照里换占位。
    let mut backups = Backups::new(input.secrets, &planned_secrets);

    // 5. 写入所有受修改的项目配置文件（护栏 B：JSONC 保注释，拒写并告警）。
    for (file, (doc, orig, rows)) in docs {
        if rows.is_empty() {
            continue;
        }
        backups.cover(&file, orig.as_deref(), input.user_home, builder)?;
        let rendered = match doc.render_preserving(orig.as_deref()) {
            Ok(text) => text,
            Err(reason) => {
                builder.note(PlanNote::warning(format!(
                    "{} 含有注释，无法保留注释编辑（{reason}），已阻止修改以保护原文件",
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
            "会先接入这些项目：{}，再完成密钥迁移",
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
            let _ = builder.planned_bytes(&manifest_file);
            let _ = builder.planned_bytes(&lock_file);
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
                let _ = builder.planned_bytes(&Ledger::file(input.home, &root));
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
    for ((project_root, tool_id, server), original) in personal_writes {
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
            write_personal_server(doc, &key_path, &server, &original);
            rows.push(format!(
                "写入个人层 {server}（{}，密钥取自钥匙串）",
                crate::scanner::project_name(&project_root)
            ));
        }

        // 整条里的每一处明文都记进台账，之后改这个文件时快照里照样换占位。
        let mut secret_refs = BTreeMap::new();
        for (field, value) in entry_secrets(&original) {
            let name = backups.name_for(&server, &field, value, builder)?;
            secret_refs.insert(field, name);
        }

        let ledger = match ledgers.entry(project_root.clone()) {
            std::collections::btree_map::Entry::Occupied(o) => o.into_mut(),
            std::collections::btree_map::Entry::Vacant(v) => {
                let _ = builder.planned_bytes(&Ledger::file(input.home, &project_root));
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
            secrets: secret_refs,
        });
    }
    for (path, (doc, orig, rows)) in personal_docs {
        if rows.is_empty() {
            continue;
        }
        backups.cover(&path, orig.as_deref(), input.user_home, builder)?;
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
            "更新个人层密钥脱敏记录",
        )?;
    }

    backups.note(builder);
    let mut by_tool: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for (tool, var) in &forwarded {
        by_tool.entry(tool).or_default().push(var);
    }
    for (tool, vars) in by_tool {
        builder.note(PlanNote::info(format!(
            "{tool} 项目里没有不提交的配置，已改为 env_vars 转发。启动 {tool} 前请在终端导出：{}",
            vars.join("、")
        )));
    }
    if !header_vars.is_empty() {
        let list: Vec<&str> = header_vars.iter().map(String::as_str).collect();
        builder.note(PlanNote::info(format!(
            "请求头改成了环境变量引用：本机从个人层取原值；别的机器要把 {} 设成完整的请求头值",
            list.join("、")
        )));
    }

    builder.set_title(format!("将 {} 处明文密钥迁入本机钥匙串", hits.len()));
    Ok(())
}

/// 一处也没找到时说明原因：这个服务的明文在全局层、个人层或被 git 忽略的文件里时，迁不了。
fn nothing_to_migrate(input: &MigrateInput<'_>) -> Error {
    let filter = Filter::parse(input.finding_id);
    let project = input
        .scan
        .project_items
        .iter()
        .flat_map(|(root, per_tool)| {
            per_tool
                .values()
                .flat_map(|c| c.mcp.iter())
                .map(move |entry| (Some(root.as_path()), entry))
        });
    let global = input
        .scan
        .global
        .values()
        .flat_map(|c| c.mcp.iter())
        .map(|entry| (None, entry));
    let mut places = BTreeSet::new();
    for (root, entry) in project.chain(global) {
        // 全局层的服务按名字对，项目里的还要对上项目。
        let wanted = match (&filter, root) {
            (Filter::Server { name, .. }, None) => *name == entry.name,
            (_, None) => filter.server(Path::new(""), &entry.name),
            (_, Some(root)) => filter.server(root, &entry.name),
        };
        if !wanted || !entry.has_plaintext_secret() {
            continue;
        }
        let layer = match (entry.scope, root) {
            (Scope::Global, _) => "全局层",
            (Scope::Personal, _) => "个人层",
            (_, Some(root)) if crate::scanner::fsutil::is_gitignored(root, &entry.file) => {
                "被 git 忽略的文件"
            }
            _ => continue,
        };
        places.insert(format!(
            "{}（{layer}，{}）",
            display_path(&entry.file, input.user_home),
            entry.name
        ));
    }
    if places.is_empty() {
        return Error::NotFound("需要迁移的明文密钥配置".to_owned());
    }
    let list: Vec<String> = places.into_iter().collect();
    Error::Blocked(format!(
        "明文在全局层、个人层或不提交的文件里，这里只迁提交进仓库的项目配置，需要手动处理：{}",
        list.join("、")
    ))
}

/// 要进快照的配置文件里，这次不改的明文：备份进钥匙串并登记换占位。
struct Backups<'a> {
    store: &'a dyn SecretStore,
    /// 引用名 → 值：本次计划已经登记过的。
    known: BTreeMap<String, SecretValue>,
    /// 每个文件里另外备份了几处。
    counts: BTreeMap<String, usize>,
}

impl<'a> Backups<'a> {
    fn new(store: &'a dyn SecretStore, planned: &BTreeMap<String, SecretValue>) -> Self {
        Self {
            store,
            known: planned.clone(),
            counts: BTreeMap::new(),
        }
    }

    /// 这个值在钥匙串里叫什么；还没有就排进计划。同名不同值时名字后面加值的指纹。
    fn name_for(
        &mut self,
        server: &str,
        field: &str,
        value: &str,
        builder: &mut PlanBuilder,
    ) -> Result<String> {
        if let Some((name, _)) = self.known.iter().find(|(_, v)| v.expose() == value) {
            return Ok(name.clone());
        }
        let slug = field.rsplit('.').next().unwrap_or(field);
        let mut name = secrets::reference_name(server, slug);
        let secret = SecretValue::new(value.to_owned());
        let stored = self.store.get(&name)?;
        if self.known.contains_key(&name) || stored.as_ref().is_some_and(|v| *v != secret) {
            let mark = super::snapshot::sha256_hex(value.as_bytes());
            name = format!("{name}-{}", &mark[..8]);
        }
        if self.store.get(&name)?.is_none() {
            builder.store_secret(&name, secret.clone());
        }
        builder.redact(&name, secret.clone());
        self.known.insert(name.clone(), secret);
        Ok(name)
    }

    /// 登记 `path` 改动前内容里的全部明文。
    fn cover(
        &mut self,
        path: &Path,
        original: Option<&str>,
        user_home: &Path,
        builder: &mut PlanBuilder,
    ) -> Result<()> {
        let Some(text) = original else {
            return Ok(());
        };
        let known: Vec<(String, SecretValue)> = self
            .known
            .iter()
            .map(|(n, v)| (n.clone(), v.clone()))
            .collect();
        if secrets::find_unredacted_config_secrets(text, path, &known)?.is_empty() {
            return Ok(());
        }
        let parsed: Value = if path.extension().is_some_and(|e| e == "toml") {
            toml::from_str::<toml::Value>(text)
                .ok()
                .and_then(|v| serde_json::to_value(v).ok())
        } else {
            super::jsonc::parse_value(text).ok()
        }
        .ok_or_else(|| {
            Error::Blocked(format!(
                "读不懂 {}，没法确认里面的明文，没有改",
                display_path(path, user_home)
            ))
        })?;
        let mut found = Vec::new();
        walk_secrets(&parsed, "", None, &mut found);
        for (server, field, value) in found {
            if self.known.values().any(|v| v.expose() == value) {
                continue;
            }
            self.name_for(&server, &field, value, builder)?;
            *self
                .counts
                .entry(display_path(path, user_home))
                .or_default() += 1;
        }
        Ok(())
    }

    fn note(&self, builder: &mut PlanBuilder) {
        for (file, count) in &self.counts {
            builder.note(PlanNote::info(format!(
                "{file} 里另有 {count} 处明文这次不改；为了能撤销，也备份进钥匙串（快照里只放占位）"
            )));
        }
    }
}

/// 配置里像明文密钥的值：（所属服务，字段名，值）。容器的认法和快照落盘前的核对一致。
fn walk_secrets<'v>(
    value: &'v Value,
    server: &str,
    container: Option<&'static str>,
    out: &mut Vec<(String, String, &'v str)>,
) {
    match value {
        Value::Object(map) => {
            for (key, child) in map {
                let (next, owner) = match key.as_str() {
                    "env" => (Some("env"), server),
                    "headers" | "http_headers" => (Some("headers"), server),
                    "oauth" => (Some("oauth"), server),
                    _ if container.is_none() => (None, key.as_str()),
                    _ => (container, server),
                };
                match (child, next) {
                    (Value::String(text), Some(c))
                        if secrets::looks_like_secret_in_container(c, key, text) =>
                    {
                        out.push((owner.to_owned(), key.clone(), text));
                    }
                    (Value::String(_), _) => {}
                    _ => walk_secrets(child, owner, next, out),
                }
            }
        }
        Value::Array(items) => {
            for item in items {
                walk_secrets(item, server, container, out);
            }
        }
        _ => {}
    }
}

/// 一个服务整条里的明文：（台账里的字段名，值）。字段名的写法和 [`super::ledger::redactions`] 一致。
fn entry_secrets(entry: &Value) -> Vec<(String, &str)> {
    let mut out = Vec::new();
    for container in ["env", "headers"] {
        for (key, value) in entry
            .get(container)
            .and_then(Value::as_object)
            .into_iter()
            .flatten()
        {
            if let Some(text) = value.as_str()
                && secrets::looks_like_secret_in_container(container, key, text)
            {
                // 请求头带前缀：同步靠它认出这是远程服务迁移时写的条目。
                let field = if container == "headers" {
                    format!("headers.{key}")
                } else {
                    key.clone()
                };
                out.push((field, text));
            }
        }
    }
    for (key, value) in entry
        .get("oauth")
        .and_then(Value::as_object)
        .into_iter()
        .flatten()
    {
        if let Some(text) = value.as_str()
            && secrets::looks_like_secret_in_container("oauth", key, text)
        {
            out.push((format!("oauth.{key}"), text));
        }
    }
    out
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

/// 把整条 `original` 写进个人层；那里已经有同名条目时逐个字段盖过去，多出来的字段留着。
fn write_personal_server(doc: &mut ConfigDoc, key_path: &[String], server: &str, original: &Value) {
    let ConfigDoc::Json(root) = doc else {
        return;
    };
    let mut node = root;
    for seg in key_path.iter().map(String::as_str).chain([server]) {
        if !node.is_object() {
            *node = Value::Object(serde_json::Map::new());
        }
        let Some(map) = node.as_object_mut() else {
            return;
        };
        node = map
            .entry(seg.to_owned())
            .or_insert_with(|| Value::Object(serde_json::Map::new()));
    }
    if !node.is_object() {
        *node = Value::Object(serde_json::Map::new());
    }
    let (Some(fields), Some(source)) = (node.as_object_mut(), original.as_object()) else {
        return;
    };
    for (key, value) in source {
        fields.insert(key.clone(), value.clone());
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

/// 把服务里 `table.key` 的值换成 `new_val`。
fn set_doc_value(
    doc: &mut ConfigDoc,
    key_path: &[String],
    server: &str,
    table: &str,
    key: &str,
    new_val: &str,
) {
    match doc {
        ConfigDoc::Json(root) => {
            if let Some(obj) = json_server_mut(root, key_path, server)
                && let Some(map) = obj.get_mut(table).and_then(Value::as_object_mut)
            {
                map.insert(key.to_owned(), Value::String(new_val.to_owned()));
            }
        }
        ConfigDoc::Toml(doc) => {
            if let Some(tbl) = toml_server_mut(doc, key_path, server)
                && let Some(map) = tbl.get_mut(table).and_then(|e| e.as_table_like_mut())
            {
                map.insert(key, toml_edit::value(new_val));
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
