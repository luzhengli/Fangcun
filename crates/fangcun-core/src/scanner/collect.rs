//! 按适配器找出一个工具在某个范围内会读到的全部东西。
//!
//! 体检、生效上下文、全局页都从这里取原料。这里只描述「磁盘上有什么、工具会不会读」，
//! 同名时谁生效、状态是什么，由上层判断。

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock};

use super::fsutil::{
    DirHashCache, canonical, frontmatter, frontmatter_value, hash_bytes, link_target,
    list_files_reporting, lookup, read_config,
};
use crate::adapter::{
    Adapter, FileFormat, IncludeSyntax, InstructionLocation, LockFormat, McpLocation,
    ObservedLocation, Pick, PluginStateIndex, Requirement, RuleTriggerMode, RulesLocation,
    SwitchShape, expand, walk_dirs,
};
use crate::estimator::{estimate_text, skill_listing};
use crate::model::{ContentHash, ObservedKind, RuleTrigger, Scope, TokenEstimate, ToolId};
use crate::secrets::{
    SecretValue, args_contain_secret, looks_like_secret, looks_like_secret_in_container,
    oauth_secrets,
};

type ConfigCache = RwLock<HashMap<(PathBuf, bool), Option<Arc<serde_json::Value>>>>;

/// 从 `SKILL.md` frontmatter 读到的元数据，同 `real_dir` 跨适配器只读一次。
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SkillDocMeta {
    pub description: Option<String>,
    pub disable_model_invocation: bool,
}

/// 单次扫描内共享的只读缓存：配置文件只解析一次、`canonicalize` 记忆化、
/// 同 `real_dir` 的 `SKILL.md` 只读一次，并支持延迟合并并行目录哈希。
pub(crate) struct ScanContext {
    dir_hashes: Arc<DirHashCache>,
    configs: ConfigCache,
    canonicals: RwLock<HashMap<PathBuf, PathBuf>>,
    /// `real_dir` → `Some(meta)` 表示有有效 `SKILL.md`，`None` 表示不含或读不到。
    skill_docs: RwLock<HashMap<PathBuf, Option<SkillDocMeta>>>,
    /// 在那里但读不出来的文件 → 原因。原因是固定的几句，不带文件内容。
    unreadable: RwLock<BTreeMap<PathBuf, &'static str>>,
    defer_hash: bool,
}

impl ScanContext {
    pub(crate) fn immediate(dir_hashes: Arc<DirHashCache>) -> Self {
        Self {
            dir_hashes,
            configs: RwLock::new(HashMap::new()),
            canonicals: RwLock::new(HashMap::new()),
            skill_docs: RwLock::new(HashMap::new()),
            unreadable: RwLock::new(BTreeMap::new()),
            defer_hash: false,
        }
    }

    pub(crate) fn deferred(dir_hashes: Arc<DirHashCache>) -> Self {
        Self {
            defer_hash: true,
            ..Self::immediate(dir_hashes)
        }
    }

    pub(crate) fn canonical(&self, path: &Path) -> PathBuf {
        if let Some(hit) = self
            .canonicals
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .get(path)
        {
            return hit.clone();
        }
        let real = canonical(path);
        self.canonicals
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .insert(path.to_path_buf(), real.clone());
        real
    }

    pub(crate) fn read_config(
        &self,
        path: &Path,
        toml_format: bool,
    ) -> Option<Arc<serde_json::Value>> {
        let key = (path.to_path_buf(), toml_format);
        if let Some(hit) = self
            .configs
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .get(&key)
        {
            return hit.clone();
        }
        let parsed = read_config(path, toml_format).map(Arc::new);
        if parsed.is_none() {
            match fs::read_to_string(path) {
                // 空文件不算坏：里面本来就没有要读的。
                Ok(text) if text.trim().is_empty() => {}
                Ok(_) => self.mark_unreadable(path, "格式解析失败"),
                Err(e) => self.mark_read_error(path, &e),
            }
        }
        self.configs
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .insert(key, parsed.clone());
        parsed
    }

    fn mark_unreadable(&self, path: &Path, reason: &'static str) {
        self.unreadable
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .insert(path.to_path_buf(), reason);
    }

    /// 读文件出错时记下原因。不存在的不记，除非它是一个指向不了任何东西的软链。
    fn mark_read_error(&self, path: &Path, error: &std::io::Error) {
        use std::io::ErrorKind;
        let linked = fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_symlink());
        let reason = match error.kind() {
            ErrorKind::NotFound if linked => "软链指向的位置不存在",
            ErrorKind::NotFound | ErrorKind::NotADirectory | ErrorKind::IsADirectory => return,
            ErrorKind::InvalidData => "不是 UTF-8 文本",
            ErrorKind::PermissionDenied => "没有读取权限",
            _ if linked => "软链成环或打不开",
            _ => "读取失败",
        };
        self.mark_unreadable(path, reason);
    }

    fn read_text(&self, path: &Path) -> Option<String> {
        fs::read_to_string(path)
            .map_err(|e| self.mark_read_error(path, &e))
            .ok()
    }

    pub(crate) fn take_unreadable(&self) -> BTreeMap<PathBuf, &'static str> {
        std::mem::take(
            &mut *self
                .unreadable
                .write()
                .unwrap_or_else(std::sync::PoisonError::into_inner),
        )
    }

    /// 读一个已规范化目录的 `SKILL.md` 元数据，同 `real_dir` 跨适配器只读一次。
    pub(crate) fn skill_meta(&self, real_dir: &Path) -> Option<SkillDocMeta> {
        if let Some(hit) = self
            .skill_docs
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .get(real_dir)
        {
            return hit.clone();
        }
        let parsed = self
            .read_text(&real_dir.join("SKILL.md"))
            .map(|text| SkillDocMeta {
                description: frontmatter_value(&text, "description"),
                disable_model_invocation: frontmatter_value(&text, "disable-model-invocation")
                    .is_some_and(|v| v.trim().eq_ignore_ascii_case("true")),
            });
        self.skill_docs
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .insert(real_dir.to_path_buf(), parsed.clone());
        parsed
    }

    /// 读一个已规范化目录的 `SKILL.md` 的 `description`，同 `real_dir` 跨适配器只读一次。
    pub(crate) fn skill_description(&self, real_dir: &Path) -> Option<Option<String>> {
        self.skill_meta(real_dir).map(|m| m.description)
    }

    pub(crate) fn hash_and_inspect(&self, dir: &Path, real_dir: &Path) -> (ContentHash, bool) {
        if self.defer_hash {
            return (ContentHash(String::new()), false);
        }
        self.dir_hashes.hash_and_inspect_canonical(dir, real_dir)
    }

    pub(crate) fn dir_hashes(&self) -> &DirHashCache {
        &self.dir_hashes
    }
}

/// 磁盘上的一个 skill 目录。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SkillCopy {
    pub tool: ToolId,
    pub scope: Scope,
    pub name: String,
    /// 工具读到它的位置，可能是软链。
    pub dir: PathBuf,
    /// 跟随软链后的实际位置。多处指向同一个实际位置时只算一份。
    pub real_dir: PathBuf,
    pub link_target: Option<PathBuf>,
    pub hash: ContentHash,
    pub description: Option<String>,
    pub resident: TokenEstimate,
    pub has_scripts: bool,
    /// 锁文件里记的来源，例如 `obra/superpowers`。
    pub source: Option<String>,
    /// 被配置里的开关停用时，写明是哪份配置。
    pub disabled_by: Option<String>,
    /// 项目层时是项目根目录。
    pub project: Option<PathBuf>,
    /// `SKILL.md` 声明了 `disable-model-invocation: true` 且当前工具遵循该字段：仅手动 `/name` 触发，常驻 0。
    pub disable_model_invocation: bool,
}

/// 一份会被加载的指令文件。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstructionFile {
    pub tool: ToolId,
    pub scope: Scope,
    /// 列表里显示的名字：相对项目根目录的路径，或文件名。
    pub name: String,
    pub path: PathBuf,
    pub real_path: PathBuf,
    pub link_target: Option<PathBuf>,
    pub hash: Option<ContentHash>,
    pub bytes: u64,
    pub resident: TokenEstimate,
    /// 因为没有首选文件，退而读取的。例如 Claude Code 没有 CLAUDE.md 时读 AGENTS.md。
    pub fallback: bool,
    /// 只在碰到匹配的文件时才加载，不常驻。例如带 `paths` 的规则或 `glob`/`manual` 规则。
    pub on_demand: bool,
    /// 超出工具的大小上限（合并上限或单文件上限）。
    pub truncated: bool,
    /// 单文件本身超出工具单文件上限（例如 Antigravity 24,000 B，按行截断后仍加载前半段）。
    pub file_truncated: bool,
    /// 触发单文件截断时的上限字节数。
    pub max_file_bytes: Option<u64>,
    /// 在项目根目录上面的目录里。
    pub above_root: bool,
    /// 整个文件只是一行对另一个文件的引用（`@AGENTS.md` 或 `@[label](path)`）时，引用的目标。
    pub mirror_of: Option<String>,
    /// 通过引用语法一起带进来的文件。常驻里已经算上它们。
    pub imports: Vec<PathBuf>,
    /// Antigravity 规则四态触发方式；普通指令文件或 Claude 规则为 `None`。
    pub rule_trigger: Option<RuleTrigger>,
    /// `trigger: glob` 时的 glob 模式。
    pub rule_globs: Option<String>,
    /// `trigger: model_decision` 时的描述文本。
    pub rule_description: Option<String>,
    /// `rule_trigger == Some(RuleTrigger::Invalid)` 时的具体排障说明。
    pub invalid_reason: Option<String>,
    pub project: Option<PathBuf>,
}

/// 一个 MCP 服务的配置。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct McpEntry {
    pub tool: ToolId,
    pub scope: Scope,
    pub name: String,
    pub file: PathBuf,
    /// 在配置文件里的键，例如 `mcpServers.github`。
    pub key: String,
    pub command: Option<String>,
    pub args: Vec<String>,
    /// 环境变量的名字与值。值只在内核里用来检查明文密钥，不出内核。
    pub env: Vec<(String, String)>,
    /// HTTP 请求头所在的表（`headers` 或 `http_headers`）、名字与值。值只在内核里检查明文密钥，
    /// 不出内核。
    pub headers: Vec<(&'static str, String, String)>,
    /// `oauth` 里像明文密钥的字段（不只 `clientSecret`）：字段路径与值。仅内核内部检测，值用
    /// `SecretValue` 包装防止 Debug 泄漏。
    pub oauth_client_secret: Option<Vec<(String, SecretValue)>>,
    pub url: Option<String>,
    pub enabled: bool,
    /// 被别处的开关停用时，写明是哪份配置，例如 `~/.claude.json`。
    pub disabled_by: Option<String>,
    /// 这一条自己写了哪些字段：command、args、env、url、enabled。按字段合并时用。
    pub defines: Vec<&'static str>,
    /// 工具不读这份配置的原因，例如项目没有标为受信任。为空表示会读。
    pub inactive: Option<String>,
    /// 显式标了 `tools.<name>.eager = true` 的工具名（Antigravity）。
    pub eager_tools: Vec<String>,
    /// 该工具是否默认懒加载 MCP 工具定义（Antigravity）。
    pub lazy_by_default: bool,
    pub hash: ContentHash,
    pub project: Option<PathBuf>,
}

impl McpEntry {
    /// 找出这条 MCP 配置里疑似明文密钥的位置，只返回 `(字段路径, 键名)`，绝不返回明文值（规则 9 / B09）。
    ///
    /// 与 `materializer::secret_migrate`、`global_remove`、`snapshot` 共用
    /// `crate::secrets::looks_like_secret_in_container` 唯一判定规则，覆盖 `env`、`headers` 与 `oauth`。
    pub fn plaintext_secret_fields(&self) -> Vec<(String, String)> {
        let mut out = Vec::new();
        for (name, value) in &self.env {
            if looks_like_secret_in_container("env", name, value) {
                out.push((format!("env.{name}"), name.clone()));
            }
        }
        for (table, name, value) in &self.headers {
            if looks_like_secret_in_container("headers", name, value) {
                out.push((format!("{table}.{name}"), name.clone()));
            }
        }
        for (path, _) in self.oauth_client_secret.iter().flatten() {
            let key = path.rsplit('.').next().unwrap_or(path);
            out.push((path.clone(), key.to_owned()));
        }
        out
    }

    pub fn has_plaintext_secret(&self) -> bool {
        !self.plaintext_secret_fields().is_empty()
    }

    /// 启动参数和地址里的明文凭据。只返回字段位置（`args[1]`、`url`），绝不返回值。
    /// 密钥迁移动不了这两处，所以和 [`McpEntry::plaintext_secret_fields`] 分开。
    pub fn inline_secret_fields(&self) -> Vec<String> {
        let mut found = BTreeSet::new();
        for (index, arg) in self.args.iter().enumerate() {
            if args_contain_secret(std::slice::from_ref(arg)) || url_has_secret(arg) {
                found.insert(index);
            } else if let Some(next) = self.args.get(index + 1)
                && !args_contain_secret(std::slice::from_ref(next))
                && args_contain_secret(&self.args[index..=index + 1])
            {
                found.insert(index + 1);
            }
        }
        let mut out: Vec<String> = found.into_iter().map(|i| format!("args[{i}]")).collect();
        if self.url.as_deref().is_some_and(url_has_secret) {
            out.push("url".to_owned());
        }
        out
    }
}

/// 地址里带账号口令，或查询串里有密钥。
fn url_has_secret(url: &str) -> bool {
    if !url.contains("://") {
        return false;
    }
    let query = url.split_once('?').map_or("", |(_, q)| q);
    let query = query.split('#').next().unwrap_or_default();
    looks_like_secret("url", url)
        || query
            .split('&')
            .filter_map(|pair| pair.split_once('='))
            .any(|(key, value)| looks_like_secret(key, value))
}

/// 「其他加载项」里的一项。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ObservedEntry {
    pub tool: ToolId,
    pub kind: ObservedKind,
    pub scope: Scope,
    pub name: String,
    pub note: Option<String>,
    pub location: PathBuf,
}

/// 一个工具在一个范围内读到的全部东西。
#[derive(Debug, Clone, Default)]
pub struct Collected {
    pub skills: Vec<SkillCopy>,
    pub instructions: Vec<InstructionFile>,
    pub mcp: Vec<McpEntry>,
    pub observed: Vec<ObservedEntry>,
    /// 项目层、个人层配置里的 skill 开关，按读到的顺序。全局层的 skill 也要过一遍（按项目停用，7.4）。
    pub project_switches: Vec<SwitchRule>,
    /// 项目层、个人层配置里按名字停用的 MCP 服务，作用于全局层这几份（7.4）。
    pub mcp_off: Vec<McpOff>,
}

/// 一条 skill 开关：按 SKILL.md 的路径或按名字匹配。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SwitchRule {
    pub path: Option<PathBuf>,
    pub name: Option<String>,
    pub enabled: bool,
    /// 哪份配置，例如 `.claude/settings.json`。
    pub label: String,
}

/// 一条按项目停用 MCP 的记录。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct McpOff {
    pub name: String,
    pub applies_to: Vec<Scope>,
    pub label: String,
}

impl Collected {
    /// 全局层这份按项目的开关改过之后的样子：项目里停用的全局 skill、全局 MCP 标成停用。
    pub fn with_project_switches(&self, project: &Collected) -> Collected {
        let mut out = self.clone();
        apply_rules(&project.project_switches, &mut out.skills);
        for entry in &mut out.mcp {
            if let Some(off) = project
                .mcp_off
                .iter()
                .find(|o| o.name == entry.name && o.applies_to.contains(&entry.scope))
            {
                entry.enabled = false;
                entry.disabled_by = Some(off.label.clone());
            }
        }
        out
    }
}

/// 一份 skill 锁文件读出来的内容。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LockInfo {
    pub path: PathBuf,
    /// 锁管的 skill 目录。
    pub dir: PathBuf,
    /// 名称 → 来源。
    pub sources: BTreeMap<String, String>,
    pub modified: Option<crate::model::Timestamp>,
}

/// 范围：全局层，或某个项目的项目层与个人层。
#[derive(Debug, Clone, Copy)]
pub enum Reach<'a> {
    Global,
    Project(&'a Path),
}

impl Reach<'_> {
    fn includes(self, scope: Scope) -> bool {
        match self {
            Reach::Global => scope == Scope::Global,
            Reach::Project(_) => matches!(scope, Scope::Project | Scope::Personal),
        }
    }
}

/// 读全部适配器声明的锁文件。
pub fn read_locks<'a>(adapters: impl Iterator<Item = &'a Adapter>, home: &Path) -> Vec<LockInfo> {
    let ctx = ScanContext::immediate(Arc::new(DirHashCache::new()));
    read_locks_with_ctx(adapters, home, &ctx)
}

/// 同 [`read_locks`]，读不出来的锁文件记进 `ctx`。
pub(crate) fn read_locks_with_ctx<'a>(
    adapters: impl Iterator<Item = &'a Adapter>,
    home: &Path,
    ctx: &ScanContext,
) -> Vec<LockInfo> {
    let mut locks: Vec<LockInfo> = Vec::new();
    for adapter in adapters {
        for location in &adapter.skills {
            let Some(lock) = &location.lock else { continue };
            let (Some(path), Some(dir)) = (
                expand(&lock.path, home, None),
                expand(&location.path, home, None),
            ) else {
                continue;
            };
            if locks.iter().any(|l| l.path == path) {
                continue;
            }
            let Some(value) = ctx.read_config(&path, false) else {
                continue;
            };
            let sources = match lock.format {
                LockFormat::SkillsCli => value
                    .get("skills")
                    .and_then(|s| s.as_object())
                    .map(|skills| {
                        skills
                            .iter()
                            .map(|(name, entry)| {
                                let source = entry
                                    .get("source")
                                    .and_then(|s| s.as_str())
                                    .unwrap_or_default()
                                    .to_owned();
                                (name.clone(), source)
                            })
                            .collect()
                    })
                    .unwrap_or_default(),
            };
            let modified = fs::metadata(&path)
                .and_then(|m| m.modified())
                .ok()
                .map(crate::model::Timestamp::from_system_time);
            locks.push(LockInfo {
                path,
                dir: canonical(&dir),
                sources,
                modified,
            });
        }
    }
    locks
}

/// 找出一个工具在某个范围内读到的全部东西。
pub fn collect(adapter: &Adapter, home: &Path, reach: Reach<'_>, locks: &[LockInfo]) -> Collected {
    let ctx = ScanContext::immediate(Arc::new(DirHashCache::new()));
    collect_with_ctx(adapter, home, reach, locks, &ctx)
}

/// 带共享扫描上下文的收集：配置文件只解析一次、按 `real_dir` 去重 `SKILL.md` 与哈希。
pub(crate) fn collect_with_ctx(
    adapter: &Adapter,
    home: &Path,
    reach: Reach<'_>,
    locks: &[LockInfo],
    ctx: &ScanContext,
) -> Collected {
    let project = match reach {
        Reach::Global => None,
        Reach::Project(root) => Some(root),
    };
    let tool = adapter.tool.id.clone();
    let mut out = Collected::default();

    let honors_dmi = adapter
        .capabilities
        .as_ref()
        .and_then(|c| c.disable_model_invocation)
        == Some(true);

    for location in adapter.skills.iter().filter(|l| reach.includes(l.scope)) {
        let dirs: Vec<PathBuf> = match project {
            None => expand(&location.path, home, None).into_iter().collect(),
            Some(root) => walk_dirs(location.walk, root)
                .into_iter()
                .map(|dir| dir.join(&location.path))
                .collect(),
        };
        for dir in dirs {
            read_skill_dir(
                &dir,
                home,
                &tool,
                location.scope,
                location.source.as_deref(),
                honors_dmi,
                project,
                locks,
                ctx,
                &mut out.skills,
            );
        }
    }

    // 全局层的指令文件。项目层往上找时可能走到主目录，碰到同一个文件（例如 ~/.claude/CLAUDE.md），
    // 那份只算在全局层。
    let global_files: Vec<PathBuf> = adapter
        .instructions
        .iter()
        .filter(|l| l.scope == Scope::Global)
        .flat_map(|l| l.names.iter())
        .filter_map(|n| expand(n, home, None))
        .map(|p| ctx.canonical(&p))
        .collect();
    for location in adapter
        .instructions
        .iter()
        .filter(|l| reach.includes(l.scope))
    {
        read_instructions(
            location,
            &tool,
            home,
            project,
            &global_files,
            ctx,
            &mut out.instructions,
        );
    }
    for location in adapter.rules.iter().filter(|l| reach.includes(l.scope)) {
        read_rules(location, &tool, home, project, ctx, &mut out.instructions);
    }

    for location in adapter.mcp.iter().filter(|l| reach.includes(l.scope)) {
        read_mcp(adapter, location, &tool, home, project, ctx, &mut out.mcp);
    }

    for location in adapter.observed.iter().filter(|l| reach.includes(l.scope)) {
        read_observed(location, &tool, home, project, ctx, &mut out.observed);
    }

    // 全局层的开关对所有项目生效；项目层、个人层的排在后面，后面的赢。
    let global_rules = switch_rules(adapter, home, project, ctx, |scope| scope == Scope::Global);
    apply_rules(&global_rules, &mut out.skills);
    if project.is_some() {
        out.project_switches =
            switch_rules(adapter, home, project, ctx, |scope| scope != Scope::Global);
        apply_rules(&out.project_switches, &mut out.skills);
        out.mcp_off = mcp_off(adapter, home, project, ctx);
    }
    out
}

/// 读出一组开关，按适配器里写的顺序。
fn switch_rules(
    adapter: &Adapter,
    home: &Path,
    project: Option<&Path>,
    ctx: &ScanContext,
    wanted: impl Fn(Scope) -> bool,
) -> Vec<SwitchRule> {
    let mut rules = Vec::new();
    for switches in adapter.skill_switches.iter().filter(|s| wanted(s.scope)) {
        if switches
            .requires
            .as_ref()
            .is_some_and(|req| !requirement_met_with_ctx(req, home, project, ctx))
        {
            continue;
        }
        let Some(file) = expand(&switches.file, home, project) else {
            continue;
        };
        let Some(config) = ctx.read_config(&file, switches.format == FileFormat::Toml) else {
            continue;
        };
        let Some(node) = lookup(&config, &switches.key) else {
            continue;
        };
        let label = super::fsutil::display_path(&file, home);
        match switches.shape {
            SwitchShape::List => {
                for entry in node.as_array().into_iter().flatten() {
                    let field = |f: &Option<String>| {
                        f.as_ref()
                            .and_then(|f| entry.get(f))
                            .and_then(|v| v.as_str())
                    };
                    rules.push(SwitchRule {
                        path: field(&switches.path_field).and_then(|p| expand(p, home, project)),
                        name: field(&switches.name_field).map(str::to_owned),
                        enabled: switches
                            .enabled_field
                            .as_ref()
                            .and_then(|f| entry.get(f))
                            .and_then(|v| v.as_bool())
                            .unwrap_or(true),
                        label: label.clone(),
                    });
                }
            }
            SwitchShape::Map => {
                for (name, value) in node.as_object().into_iter().flatten() {
                    let off = value
                        .as_str()
                        .is_some_and(|v| switches.off_values.iter().any(|o| o == v));
                    rules.push(SwitchRule {
                        path: None,
                        name: Some(name.clone()),
                        enabled: !off,
                        label: label.clone(),
                    });
                }
            }
            SwitchShape::StringList => {
                for entry in node
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|v| v.as_str())
                {
                    let trimmed = entry.trim();
                    if trimmed.is_empty() {
                        continue;
                    }
                    if trimmed.contains('/') {
                        let resolved = expand(trimmed, home, project).map(|p| {
                            if p.file_name().is_some_and(|n| n == "SKILL.md") {
                                p
                            } else {
                                p.join("SKILL.md")
                            }
                        });
                        rules.push(SwitchRule {
                            path: resolved,
                            name: None,
                            enabled: false,
                            label: label.clone(),
                        });
                    } else {
                        rules.push(SwitchRule {
                            path: None,
                            name: Some(trimmed.to_owned()),
                            enabled: false,
                            label: label.clone(),
                        });
                    }
                }
            }
        }
    }
    rules
}

/// 按顺序把开关用到 skill 上，后面的赢。
fn apply_rules(rules: &[SwitchRule], skills: &mut [SkillCopy]) {
    for skill in skills.iter_mut() {
        let skill_md = skill.dir.join("SKILL.md");
        let real_md = skill.real_dir.join("SKILL.md");
        for rule in rules {
            let by_path = rule
                .path
                .as_ref()
                .is_some_and(|p| *p == skill_md || *p == real_md);
            let by_name = rule.name.as_deref() == Some(skill.name.as_str());
            if by_path || by_name {
                skill.disabled_by = (!rule.enabled).then(|| rule.label.clone());
            }
        }
    }
}

/// 项目里按名字停用的 MCP 服务，例如 Claude Code `~/.claude.json` 里这个项目的 `disabledMcpServers`。
fn mcp_off(
    adapter: &Adapter,
    home: &Path,
    project: Option<&Path>,
    ctx: &ScanContext,
) -> Vec<McpOff> {
    let Some(root) = project else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for switches in &adapter.mcp_switches {
        let Some(file) = expand(&switches.file, home, project) else {
            continue;
        };
        let Some(config) = ctx.read_config(&file, switches.format == FileFormat::Toml) else {
            continue;
        };
        let key: Vec<String> = switches
            .key
            .iter()
            .map(|segment| segment.replace("{project}", &root.to_string_lossy()))
            .collect();
        let label = super::fsutil::display_path(&file, home);
        for name in lookup(&config, &key)
            .and_then(|v| v.as_array())
            .into_iter()
            .flatten()
            .filter_map(|v| v.as_str())
        {
            out.push(McpOff {
                name: name.to_owned(),
                applies_to: switches.applies_to.clone(),
                label: label.clone(),
            });
        }
    }
    out
}

/// 找出文本里按 `syntax` 引用的文件，递归到 `depth` 层。代码块和反引号里的不算。
/// - `BareAt`：裸 `@路径`（Claude Code）。
/// - `MarkdownAtLink`：`@[label](path)`（Antigravity）；裸 `@路径` 不内联。
fn collect_imports_with_syntax(
    file: &Path,
    text: &str,
    home: &Path,
    depth: u32,
    syntax: IncludeSyntax,
    out: &mut Vec<PathBuf>,
) {
    if depth == 0 {
        return;
    }
    let dir = file.parent().unwrap_or(Path::new("/"));
    let mut in_fence = false;
    for line in text.lines() {
        if line.trim_start().starts_with("```") {
            in_fence = !in_fence;
            continue;
        }
        if in_fence {
            continue;
        }
        let mut in_code = false;
        let mut prev = ' ';
        let chars: Vec<char> = line.chars().collect();
        let mut i = 0;
        while i < chars.len() {
            let c = chars[i];
            if c == '`' {
                in_code = !in_code;
            } else if c == '@' && !in_code {
                match syntax {
                    IncludeSyntax::BareAt if prev.is_whitespace() => {
                        let token: String = chars[i + 1..]
                            .iter()
                            .take_while(|c| {
                                !c.is_whitespace() && **c != '`' && **c != ')' && **c != ','
                            })
                            .collect();
                        if token.contains('/') || token.contains('.') {
                            try_follow_import(file, dir, &token, home, depth, syntax, out);
                        }
                        i += token.chars().count();
                    }
                    IncludeSyntax::MarkdownAtLink if i + 1 < chars.len() && chars[i + 1] == '[' => {
                        if let Some((token, consumed)) = parse_markdown_at_link(&chars[i..]) {
                            try_follow_import(file, dir, &token, home, depth, syntax, out);
                            i += consumed.saturating_sub(1);
                        }
                    }
                    _ => {}
                }
            }
            prev = c;
            i += 1;
        }
    }
}

fn try_follow_import(
    file: &Path,
    dir: &Path,
    token: &str,
    home: &Path,
    depth: u32,
    syntax: IncludeSyntax,
    out: &mut Vec<PathBuf>,
) {
    let token = token.trim();
    if token.is_empty() {
        return;
    }
    let target = if let Some(rest) = token.strip_prefix("~/") {
        home.join(rest)
    } else if token.starts_with('/') {
        PathBuf::from(token)
    } else {
        dir.join(token)
    };
    if target.is_file() && !out.contains(&target) && target != file {
        out.push(target.clone());
        if let Ok(more) = fs::read_to_string(&target) {
            collect_imports_with_syntax(&target, &more, home, depth - 1, syntax, out);
        }
    }
}

/// 解析以 `@[` 开头的 `@[label](path)`，返回 `(path, 消耗字符数)`。
fn parse_markdown_at_link(slice: &[char]) -> Option<(String, usize)> {
    if slice.len() < 5 || slice[0] != '@' || slice[1] != '[' {
        return None;
    }
    let close_bracket = slice[2..].iter().position(|&c| c == ']')? + 2;
    if close_bracket + 1 >= slice.len() || slice[close_bracket + 1] != '(' {
        return None;
    }
    let path_start = close_bracket + 2;
    let close_paren = slice[path_start..].iter().position(|&c| c == ')')? + path_start;
    let target: String = slice[path_start..close_paren].iter().collect();
    let trimmed = target.trim();
    if trimmed.is_empty() {
        return None;
    }
    Some((trimmed.to_owned(), close_paren + 1))
}

/// 剥离文件开头的 YAML frontmatter（`--- ... ---`），用于 Antigravity 内联展开与正文长度计算。
fn strip_frontmatter(text: &str) -> &str {
    let rest = text
        .strip_prefix("---\n")
        .or_else(|| text.strip_prefix("---\r\n"));
    let Some(rest) = rest else {
        return text;
    };
    let mut offset = 0usize;
    for line in rest.split_inclusive('\n') {
        let trimmed = line.trim_end_matches(['\r', '\n']);
        offset += line.len();
        if trimmed == "---" {
            return &rest[offset..];
        }
    }
    text
}

/// 按行边界截断至最多 `max_bytes` 字节（Antigravity 单文件 24,000 B 截断语义）。
fn truncate_at_line_boundary(text: &str, max_bytes: usize) -> &str {
    if text.len() <= max_bytes {
        return text;
    }
    let mut end = max_bytes;
    while end > 0 && !text.is_char_boundary(end) {
        end -= 1;
    }
    let slice = &text[..end];
    match slice.rfind('\n') {
        Some(nl) if nl > 0 => &slice[..nl],
        _ => slice,
    }
}

/// 收集并拼接内联引用的文本。`MarkdownAtLink` 按 Antigravity 规则剥离目标文件的 YAML frontmatter。
fn collect_imported_text(
    path: &Path,
    text: &str,
    home: &Path,
    depth: u32,
    syntax: IncludeSyntax,
) -> (Vec<PathBuf>, String) {
    let mut imports = Vec::new();
    let mut imported_text = String::new();
    if depth > 0 {
        collect_imports_with_syntax(path, text, home, depth, syntax, &mut imports);
        for import in &imports {
            if let Ok(more) = fs::read_to_string(import) {
                let piece = match syntax {
                    IncludeSyntax::MarkdownAtLink => strip_frontmatter(&more),
                    IncludeSyntax::BareAt => more.as_str(),
                };
                if !imported_text.is_empty() {
                    imported_text.push('\n');
                }
                imported_text.push_str(piece);
            }
        }
    }
    (imports, imported_text)
}

#[allow(clippy::too_many_arguments)]
fn read_skill_dir(
    dir: &Path,
    home: &Path,
    tool: &ToolId,
    scope: Scope,
    fallback_source: Option<&str>,
    honors_dmi: bool,
    project: Option<&Path>,
    locks: &[LockInfo],
    ctx: &ScanContext,
    out: &mut Vec<SkillCopy>,
) {
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(e) => {
            ctx.mark_read_error(dir, &e);
            return;
        }
    };
    let mut entries: Vec<_> = entries.flatten().collect();
    entries.sort_by_key(|e| e.file_name());
    let dir_real = ctx.canonical(dir);
    // B04：如果全局技能父目录链在主目录下包含软链（如 ~/.agents/skills -> ~/proj/.agents/skills），
    // 子目录虽然最后一级不是软链，实质仍通过软链落在外部真实目录，记作 link_target 防止被当作独立全局实体删改。
    let parent_is_symlink =
        scope == Scope::Global && super::fsutil::dir_has_symlink_ancestor(dir, home);
    for entry in entries {
        let path = entry.path();
        // 指不到东西的软链（成环、目标没了）：列出来，不静默丢。
        if entry.file_type().is_ok_and(|t| t.is_symlink())
            && let Err(e) = fs::metadata(&path)
        {
            ctx.mark_read_error(&path, &e);
            continue;
        }
        let real_dir = ctx.canonical(&path);
        let Some(meta) = ctx.skill_meta(&real_dir) else {
            continue;
        };
        let name = entry.file_name().to_string_lossy().into_owned();
        let source = locks
            .iter()
            .find_map(|lock| {
                let in_lock_dir =
                    real_dir.parent() == Some(lock.dir.as_path()) || dir_real == lock.dir;
                if in_lock_dir {
                    lock.sources.get(&name).cloned()
                } else {
                    None
                }
            })
            .or_else(|| fallback_source.map(str::to_owned));
        let (hash, has_scripts) = ctx.hash_and_inspect(&path, &real_dir);
        let manual_only = honors_dmi && meta.disable_model_invocation;
        let resident = if manual_only {
            TokenEstimate(0)
        } else {
            estimate_text(&skill_listing(&name, meta.description.as_deref()))
        };
        out.push(SkillCopy {
            tool: tool.clone(),
            scope,
            resident,
            description: meta.description,
            hash,
            has_scripts,
            link_target: link_target(&path).or_else(|| parent_is_symlink.then(|| real_dir.clone())),
            real_dir,
            dir: path,
            name,
            source,
            disabled_by: None,
            project: project.map(Path::to_path_buf),
            disable_model_invocation: manual_only,
        });
    }
}

fn read_instructions(
    location: &InstructionLocation,
    tool: &ToolId,
    home: &Path,
    project: Option<&Path>,
    global_files: &[PathBuf],
    ctx: &ScanContext,
    out: &mut Vec<InstructionFile>,
) {
    let found = |names: &[String]| -> Vec<(PathBuf, String, bool)> {
        let mut found = Vec::new();
        match project {
            None => {
                let candidates: Vec<(PathBuf, String)> = names
                    .iter()
                    .filter_map(|n| expand(n, home, None).map(|p| (p, n.clone())))
                    .collect();
                pick(&candidates, location.pick, ctx, &mut found, false);
            }
            Some(root) => {
                for dir in walk_dirs(location.walk, root) {
                    let above = dir != root && root.starts_with(&dir);
                    let candidates: Vec<(PathBuf, String)> = names
                        .iter()
                        .map(|n| {
                            let path = dir.join(n);
                            let label = path
                                .strip_prefix(root)
                                .map(|p| p.display().to_string())
                                .unwrap_or_else(|_| super::fsutil::display_path(&path, home));
                            (path, label)
                        })
                        .collect();
                    pick(&candidates, location.pick, ctx, &mut found, above);
                }
            }
        }
        found
    };

    let mut names = location.names.clone();
    if let Some(extra) = &location.extra_names
        && let Some(file) = expand(&extra.file, home, project)
        && let Some(config) = ctx.read_config(&file, extra.format == FileFormat::Toml)
        && let Some(list) = lookup(&config, &extra.key).and_then(|v| v.as_array())
    {
        names.extend(list.iter().filter_map(|v| v.as_str().map(str::to_owned)));
    }
    let mut files = found(&names);
    let mut fallback = false;
    if files.is_empty() && !location.fallback.is_empty() {
        files = found(&location.fallback);
        fallback = true;
    }

    let mut total: u64 = 0;
    for (path, name, above_root) in files {
        let real_path = ctx.canonical(&path);
        if location.scope != Scope::Global && global_files.contains(&real_path) {
            continue;
        }
        if out.iter().any(|existing| existing.real_path == real_path) {
            continue;
        }
        let Some(text) = ctx.read_text(&path) else {
            continue;
        };
        let (imports, imported_text) = collect_imported_text(
            &path,
            &text,
            home,
            location.import_depth,
            location.include_syntax,
        );
        let combined: Cow<'_, str> = if imported_text.is_empty() {
            Cow::Borrowed(text.as_str())
        } else {
            Cow::Owned(format!("{text}{imported_text}"))
        };
        let bytes = text.len() as u64;
        let expanded_bytes = combined.len() as u64;
        total += bytes;
        let file_truncated = location
            .max_file_bytes
            .is_some_and(|max| expanded_bytes > max);
        let merged_truncated = location.max_bytes.is_some_and(|max| total > max);
        let truncated = file_truncated || merged_truncated;
        let loaded_text = match location.max_file_bytes {
            Some(max) if expanded_bytes > max => {
                truncate_at_line_boundary(combined.as_ref(), max as usize)
            }
            _ => combined.as_ref(),
        };
        let file_name = path.file_name().map(|n| n.to_string_lossy().into_owned());
        let scope = if file_name
            .as_ref()
            .is_some_and(|n| location.personal.iter().any(|p| p.ends_with(n.as_str())))
        {
            Scope::Personal
        } else {
            location.scope
        };
        let trimmed = text.trim();
        let mirror_of = match location.include_syntax {
            IncludeSyntax::BareAt => trimmed
                .strip_prefix('@')
                .filter(|rest| !rest.contains(char::is_whitespace) && !rest.starts_with('['))
                .map(str::to_owned),
            IncludeSyntax::MarkdownAtLink => {
                let chars: Vec<char> = trimmed.chars().collect();
                parse_markdown_at_link(&chars)
                    .filter(|(_, consumed)| *consumed == chars.len())
                    .map(|(target, _)| target)
            }
        };
        let link = link_target(&path);
        let hash = Some(hash_bytes(text.as_bytes()));
        out.push(InstructionFile {
            tool: tool.clone(),
            scope,
            name,
            real_path,
            mirror_of: mirror_of.or_else(|| {
                link.as_ref()
                    .and_then(|l| l.file_name())
                    .map(|n| n.to_string_lossy().into_owned())
            }),
            link_target: link,
            hash,
            bytes,
            resident: estimate_text(loaded_text),
            imports,
            fallback,
            on_demand: false,
            truncated,
            file_truncated,
            max_file_bytes: file_truncated.then_some(location.max_file_bytes).flatten(),
            above_root,
            rule_trigger: None,
            rule_globs: None,
            rule_description: None,
            invalid_reason: None,
            project: project.map(Path::to_path_buf),
            path,
        });
    }
}

fn read_rules(
    location: &RulesLocation,
    tool: &ToolId,
    home: &Path,
    project: Option<&Path>,
    ctx: &ScanContext,
    out: &mut Vec<InstructionFile>,
) {
    let dirs: Vec<PathBuf> = match project {
        None => expand(&location.dir, home, None).into_iter().collect(),
        Some(root) => walk_dirs(location.walk, root)
            .into_iter()
            .map(|d| d.join(&location.dir))
            .collect(),
    };
    for dir in dirs {
        let mut files = Vec::new();
        list_files_reporting(
            &dir,
            Path::new(""),
            &mut files,
            0,
            location.max_depth,
            &mut |path, error| {
                // 打不开的目录，或指不到东西的规则文件软链。
                if path == dir
                    || path.is_dir()
                    || path
                        .extension()
                        .is_some_and(|e| e == location.extension.as_str())
                {
                    ctx.mark_read_error(path, error);
                }
            },
        );
        files.sort();
        for rel in files.into_iter().filter(|f| {
            f.extension()
                .is_some_and(|e| e == location.extension.as_str())
        }) {
            let path = dir.join(&rel);
            let real_path = ctx.canonical(&path);
            if out.iter().any(|existing| existing.real_path == real_path) {
                continue;
            }
            let Some(text) = ctx.read_text(&path) else {
                continue;
            };
            let name = match project {
                Some(root) => path
                    .strip_prefix(root)
                    .map(|p| p.display().to_string())
                    .unwrap_or_else(|_| {
                        format!(
                            "{}/{}",
                            location.dir.trim_start_matches("~/"),
                            rel.display()
                        )
                    }),
                None => format!(
                    "{}/{}",
                    location.dir.trim_start_matches("~/"),
                    rel.display()
                ),
            };
            let hash = Some(hash_bytes(text.as_bytes()));
            let link = link_target(&path);

            match location.trigger_mode {
                RuleTriggerMode::Paths => {
                    let on_demand = frontmatter_value(&text, "paths").is_some();
                    out.push(InstructionFile {
                        tool: tool.clone(),
                        scope: location.scope,
                        name,
                        real_path,
                        link_target: link,
                        hash,
                        bytes: text.len() as u64,
                        resident: estimate_text(&text),
                        fallback: false,
                        on_demand,
                        truncated: false,
                        file_truncated: false,
                        max_file_bytes: None,
                        above_root: false,
                        mirror_of: None,
                        imports: Vec::new(),
                        rule_trigger: None,
                        rule_globs: None,
                        rule_description: None,
                        invalid_reason: None,
                        project: project.map(Path::to_path_buf),
                        path,
                    });
                }
                RuleTriggerMode::Antigravity => {
                    let parsed = parse_antigravity_rule(&path, &name, &text, home, location);
                    out.push(InstructionFile {
                        tool: tool.clone(),
                        scope: location.scope,
                        name,
                        real_path,
                        link_target: link,
                        hash,
                        bytes: text.len() as u64,
                        resident: parsed.resident,
                        fallback: false,
                        on_demand: parsed.on_demand,
                        truncated: parsed.file_truncated,
                        file_truncated: parsed.file_truncated,
                        max_file_bytes: parsed.max_file_bytes,
                        above_root: false,
                        mirror_of: None,
                        imports: parsed.imports,
                        rule_trigger: Some(parsed.trigger),
                        rule_globs: parsed.globs,
                        rule_description: parsed.description,
                        invalid_reason: parsed.invalid_reason,
                        project: project.map(Path::to_path_buf),
                        path,
                    });
                }
            }
        }
    }
}

struct ParsedAntigravityRule {
    trigger: RuleTrigger,
    resident: TokenEstimate,
    on_demand: bool,
    file_truncated: bool,
    max_file_bytes: Option<u64>,
    imports: Vec<PathBuf>,
    globs: Option<String>,
    description: Option<String>,
    invalid_reason: Option<String>,
}

fn parse_antigravity_rule(
    path: &Path,
    name: &str,
    text: &str,
    home: &Path,
    location: &RulesLocation,
) -> ParsedAntigravityRule {
    let fm = frontmatter(text);
    if fm.is_empty() {
        return ParsedAntigravityRule {
            trigger: RuleTrigger::Invalid,
            resident: TokenEstimate(0),
            on_demand: false,
            file_truncated: false,
            max_file_bytes: None,
            imports: Vec::new(),
            globs: None,
            description: None,
            invalid_reason: Some("缺少 YAML frontmatter 和必填的 trigger 字段".to_owned()),
        };
    }
    let fm_get =
        |key: &str| -> Option<String> { fm.iter().find(|(k, _)| k == key).map(|(_, v)| v.clone()) };
    let Some(raw_trigger) = fm_get("trigger") else {
        return ParsedAntigravityRule {
            trigger: RuleTrigger::Invalid,
            resident: TokenEstimate(0),
            on_demand: false,
            file_truncated: false,
            max_file_bytes: None,
            imports: Vec::new(),
            globs: None,
            description: None,
            invalid_reason: Some("frontmatter 缺少必填的 trigger 字段".to_owned()),
        };
    };
    match raw_trigger.trim() {
        "always_on" => {
            let body = strip_frontmatter(text);
            let (imports, imported_text) = collect_imported_text(
                path,
                body,
                home,
                location.import_depth,
                location.include_syntax,
            );
            let combined: Cow<'_, str> = if imported_text.is_empty() {
                Cow::Borrowed(body)
            } else {
                Cow::Owned(format!("{body}\n{imported_text}"))
            };
            let expanded_bytes = combined.len() as u64;
            let file_truncated = location
                .max_file_bytes
                .is_some_and(|max| expanded_bytes > max);
            let loaded = match location.max_file_bytes {
                Some(max) if expanded_bytes > max => {
                    truncate_at_line_boundary(combined.as_ref(), max as usize)
                }
                _ => combined.as_ref(),
            };
            ParsedAntigravityRule {
                trigger: RuleTrigger::AlwaysOn,
                resident: estimate_text(loaded),
                on_demand: false,
                file_truncated,
                max_file_bytes: file_truncated.then_some(location.max_file_bytes).flatten(),
                imports,
                globs: None,
                description: fm_get("description"),
                invalid_reason: None,
            }
        }
        "model_decision" => {
            let description = fm_get("description");
            let resident = estimate_text(&skill_listing(name, description.as_deref()));
            ParsedAntigravityRule {
                trigger: RuleTrigger::ModelDecision,
                resident,
                on_demand: false,
                file_truncated: false,
                max_file_bytes: None,
                imports: Vec::new(),
                globs: None,
                description,
                invalid_reason: None,
            }
        }
        "glob" => {
            let globs = fm_get("globs").or_else(|| fm_get("glob"));
            ParsedAntigravityRule {
                trigger: RuleTrigger::Glob,
                resident: TokenEstimate(0),
                on_demand: true,
                file_truncated: false,
                max_file_bytes: None,
                imports: Vec::new(),
                globs,
                description: fm_get("description"),
                invalid_reason: None,
            }
        }
        "manual" => ParsedAntigravityRule {
            trigger: RuleTrigger::Manual,
            resident: TokenEstimate(0),
            on_demand: true,
            file_truncated: false,
            max_file_bytes: None,
            imports: Vec::new(),
            globs: None,
            description: fm_get("description"),
            invalid_reason: None,
        },
        other => ParsedAntigravityRule {
            trigger: RuleTrigger::Invalid,
            resident: TokenEstimate(0),
            on_demand: false,
            file_truncated: false,
            max_file_bytes: None,
            imports: Vec::new(),
            globs: None,
            description: None,
            invalid_reason: Some(format!(
                "无法识别的 trigger 值「{other}」，仅支持 always_on / model_decision / glob / manual"
            )),
        },
    }
}

fn pick(
    candidates: &[(PathBuf, String)],
    mode: Pick,
    ctx: &ScanContext,
    found: &mut Vec<(PathBuf, String, bool)>,
    above: bool,
) {
    for (path, label) in candidates {
        let meta = fs::metadata(path).map_err(|e| ctx.mark_read_error(path, &e));
        let non_empty = meta.is_ok_and(|m| m.is_file() && m.len() > 0);
        if !non_empty {
            continue;
        }
        let real = ctx.canonical(path);
        if found.iter().any(|(p, _, _)| ctx.canonical(p) == real) {
            continue;
        }
        found.push((path.clone(), label.clone(), above));
        if mode == Pick::First {
            return;
        }
    }
}

fn read_mcp(
    adapter: &Adapter,
    location: &McpLocation,
    tool: &ToolId,
    home: &Path,
    project: Option<&Path>,
    ctx: &ScanContext,
    out: &mut Vec<McpEntry>,
) {
    let Some(file) = expand(&location.file, home, project) else {
        return;
    };
    let Some(config) = ctx.read_config(&file, location.format == FileFormat::Toml) else {
        return;
    };
    let key: Vec<String> = location
        .key
        .iter()
        .map(|segment| match project {
            Some(root) => segment.replace("{project}", &root.to_string_lossy()),
            None => segment.clone(),
        })
        .collect();
    if key.iter().any(|segment| segment.contains("{project}")) {
        return;
    }
    let Some(servers) = lookup(&config, &key).and_then(|v| v.as_object()) else {
        return;
    };
    let fields = adapter.mcp_fields.as_ref();
    let field = |name: Option<&String>, fallback: &str| -> String {
        name.cloned().unwrap_or_else(|| fallback.to_owned())
    };
    let command_key = field(fields.map(|f| &f.command), "command");
    let args_key = field(fields.map(|f| &f.args), "args");
    let env_key = field(fields.map(|f| &f.env), "env");
    let url_key = field(fields.map(|f| &f.url), "url");
    let url_aliases: Vec<String> = fields.map(|f| f.url_aliases.clone()).unwrap_or_default();
    let enabled_key = fields.and_then(|f| f.enabled.clone());
    let disabled_key = fields.and_then(|f| f.disabled.clone());
    let lazy_by_default = fields.is_some_and(|f| f.lazy_by_default);

    let inactive = location
        .requires
        .as_ref()
        .filter(|req| !requirement_met_with_ctx(req, home, project, ctx))
        .map(|req| req.unmet.clone());
    let key_label = location.key.last().cloned().unwrap_or_default();
    for (name, server) in servers {
        let mut defines = Vec::new();
        for (role, key) in [
            ("command", &command_key),
            ("args", &args_key),
            ("env", &env_key),
        ] {
            if server.get(key).is_some() {
                defines.push(role);
            }
        }
        let url_found = server
            .get(&url_key)
            .and_then(|v| v.as_str())
            .or_else(|| {
                url_aliases
                    .iter()
                    .find_map(|alias| server.get(alias).and_then(|v| v.as_str()))
            })
            .map(str::to_owned);
        if url_found.is_some()
            || server.get(&url_key).is_some()
            || url_aliases.iter().any(|a| server.get(a).is_some())
        {
            defines.push("url");
        }
        let has_enabled = enabled_key
            .as_ref()
            .is_some_and(|k| server.get(k).is_some());
        let has_disabled = disabled_key
            .as_ref()
            .is_some_and(|k| server.get(k).is_some());
        if has_enabled || has_disabled {
            defines.push("enabled");
        }
        let command = server
            .get(&command_key)
            .and_then(|v| v.as_str())
            .map(str::to_owned);
        let args = server
            .get(&args_key)
            .and_then(|v| v.as_array())
            .map(|a| {
                a.iter()
                    .filter_map(|x| x.as_str().map(str::to_owned))
                    .collect()
            })
            .unwrap_or_default();
        let env = server
            .get(&env_key)
            .and_then(|v| v.as_object())
            .map(|o| {
                o.iter()
                    .map(|(k, v)| (k.clone(), v.as_str().unwrap_or_default().to_owned()))
                    .collect()
            })
            .unwrap_or_default();
        // Codex 的静态请求头写在 `http_headers`。
        let headers = ["headers", "http_headers"]
            .into_iter()
            .flat_map(|table| {
                server
                    .get(table)
                    .and_then(|v| v.as_object())
                    .into_iter()
                    .flatten()
                    .map(move |(k, v)| {
                        let value = v.as_str().unwrap_or_default().to_owned();
                        (table, k.clone(), value)
                    })
            })
            .collect();
        let oauth_client_secret = server.get("oauth").map(|oauth| {
            oauth_secrets(oauth)
                .into_iter()
                .map(|(path, value)| (path, SecretValue::new(value)))
                .collect()
        });
        let enabled = if let Some(val) = enabled_key
            .as_ref()
            .and_then(|k| server.get(k))
            .and_then(|v| v.as_bool())
        {
            val
        } else if let Some(disabled_val) = disabled_key
            .as_ref()
            .and_then(|k| server.get(k))
            .and_then(|v| v.as_bool())
        {
            !disabled_val
        } else {
            true
        };
        let eager_tools = server
            .get("tools")
            .and_then(|v| v.as_object())
            .map(|tools| {
                tools
                    .iter()
                    .filter(|(_, cfg)| cfg.get("eager").and_then(|v| v.as_bool()) == Some(true))
                    .map(|(t, _)| t.clone())
                    .collect()
            })
            .unwrap_or_default();
        let canonical_text = serde_json::to_string(server).unwrap_or_default();
        out.push(McpEntry {
            tool: tool.clone(),
            scope: location.scope,
            name: name.clone(),
            file: file.clone(),
            key: format!("{key_label}.{name}"),
            command,
            args,
            env,
            headers,
            oauth_client_secret,
            url: url_found,
            enabled,
            disabled_by: None,
            defines,
            inactive: inactive.clone(),
            eager_tools,
            lazy_by_default,
            hash: super::fsutil::hash_bytes(canonical_text.as_bytes()),
            project: project.map(Path::to_path_buf),
        });
    }
}

/// 插件带了什么：在安装清单里找到它的安装目录，数 `skills/` 下的 SKILL.md 和它声明的 MCP 服务。
fn plugin_note(
    index: &crate::adapter::InstallIndex,
    plugin: &str,
    home: &Path,
    project: Option<&Path>,
    ctx: &ScanContext,
) -> Option<String> {
    let file = expand(&index.file, home, project)?;
    let config = ctx.read_config(&file, index.format == FileFormat::Toml)?;
    let entry = lookup(&config, &index.key)?.get(plugin)?;
    let entry = entry.as_array().and_then(|a| a.first()).unwrap_or(entry);
    let install = PathBuf::from(entry.get(&index.path_field)?.as_str()?);
    let skills = fs::read_dir(install.join(&index.skills_dir))
        .map(|dir| {
            dir.flatten()
                .filter(|e| e.path().join("SKILL.md").is_file())
                .count()
        })
        .unwrap_or(0);
    let mcp = plugin_mcp_servers(index, &install, ctx).len();
    let mut parts = Vec::new();
    if skills > 0 {
        parts.push(format!("{skills} 个 skill"));
    }
    if mcp > 0 {
        parts.push(format!("{mcp} 个 MCP"));
    }
    (!parts.is_empty()).then(|| format!("含 {}", parts.join("、")))
}

/// 插件声明的 MCP 服务名。先读 `.mcp.json`，再读清单的 `mcpServers`，同名的后者替换前者，所以按名字去重。
/// `.mcpb` 包和网址读不到服务名，按路径各算一个。
fn plugin_mcp_servers(
    index: &crate::adapter::InstallIndex,
    install: &Path,
    ctx: &ScanContext,
) -> std::collections::BTreeSet<String> {
    let mut names = std::collections::BTreeSet::new();
    let add_file = |path: &Path, names: &mut std::collections::BTreeSet<String>| {
        if let Some(value) = ctx.read_config(path, false) {
            add_server_map(&value, names);
        }
    };
    if let Some(mcp_file) = &index.mcp_file {
        add_file(&install.join(mcp_file), &mut names);
    }
    let Some(manifest) = index
        .manifest
        .as_ref()
        .and_then(|m| ctx.read_config(&install.join(m), false))
    else {
        return names;
    };
    let Some(declared) = manifest.get("mcpServers") else {
        return names;
    };
    let shapes: Vec<&serde_json::Value> = match declared {
        serde_json::Value::Array(items) => items.iter().collect(),
        other => vec![other],
    };
    for shape in shapes {
        match shape {
            serde_json::Value::Object(map) => {
                names.extend(map.keys().cloned());
            }
            serde_json::Value::String(path) if path.ends_with(".json") => {
                add_file(&install.join(path.trim_start_matches("./")), &mut names);
            }
            serde_json::Value::String(path) => {
                names.insert(path.clone());
            }
            _ => {}
        }
    }
    names
}

/// MCP 配置里的服务名：包在 `mcpServers` 里，或直接放在顶层。
fn add_server_map(value: &serde_json::Value, names: &mut std::collections::BTreeSet<String>) {
    let map = value
        .get("mcpServers")
        .and_then(serde_json::Value::as_object)
        .or_else(|| value.as_object());
    if let Some(map) = map {
        names.extend(
            map.iter()
                .filter(|(_, v)| v.is_object())
                .map(|(k, _)| k.clone()),
        );
    }
}

/// 另一份配置里某个键是否等于要求的值。
pub(crate) fn requirement_met(req: &Requirement, home: &Path, project: Option<&Path>) -> bool {
    let Some(file) = expand(&req.file, home, project) else {
        return false;
    };
    let Some(config) = read_config(&file, req.format == FileFormat::Toml) else {
        return false;
    };
    requirement_matches(&config, req, project)
}

fn requirement_met_with_ctx(
    req: &Requirement,
    home: &Path,
    project: Option<&Path>,
    ctx: &ScanContext,
) -> bool {
    let Some(file) = expand(&req.file, home, project) else {
        return false;
    };
    let Some(config) = ctx.read_config(&file, req.format == FileFormat::Toml) else {
        return false;
    };
    requirement_matches(&config, req, project)
}

fn requirement_matches(
    config: &serde_json::Value,
    req: &Requirement,
    project: Option<&Path>,
) -> bool {
    let key: Vec<String> = req
        .key
        .iter()
        .map(|segment| match project {
            Some(root) => segment.replace("{project}", &root.to_string_lossy()),
            None => segment.clone(),
        })
        .collect();
    lookup(config, &key).and_then(|v| v.as_str()) == Some(req.equals.as_str())
}

fn read_observed(
    location: &ObservedLocation,
    tool: &ToolId,
    home: &Path,
    project: Option<&Path>,
    ctx: &ScanContext,
    out: &mut Vec<ObservedEntry>,
) {
    if let Some(dir) = location
        .dir
        .as_deref()
        .and_then(|d| expand(d, home, project))
    {
        let Ok(entries) = fs::read_dir(&dir) else {
            return;
        };
        let mut entries: Vec<_> = entries.flatten().collect();
        entries.sort_by_key(|e| e.file_name());
        match location.kind {
            ObservedKind::Plugin => {
                read_dir_plugins(&entries, location, tool, home, project, ctx, out);
            }
            ObservedKind::Subagent => {
                for entry in entries {
                    let path = entry.path();
                    if path.is_file() && path.extension().is_some_and(|e| e == "md") {
                        let stem = path
                            .file_stem()
                            .map(|s| s.to_string_lossy().into_owned())
                            .unwrap_or_default();
                        out.push(ObservedEntry {
                            tool: tool.clone(),
                            kind: location.kind,
                            scope: location.scope,
                            name: stem,
                            note: location.note.clone(),
                            location: path,
                        });
                    } else if path.is_dir() {
                        let agent_md = path.join("agent.md");
                        if agent_md.is_file() {
                            let dir_name = entry.file_name().to_string_lossy().into_owned();
                            let name = fs::read_to_string(&agent_md)
                                .ok()
                                .and_then(|t| frontmatter_value(&t, "name"))
                                .filter(|s| !s.trim().is_empty())
                                .unwrap_or(dir_name);
                            out.push(ObservedEntry {
                                tool: tool.clone(),
                                kind: location.kind,
                                scope: location.scope,
                                name,
                                note: location.note.clone(),
                                location: agent_md,
                            });
                        }
                    }
                }
            }
            _ => {
                for entry in entries {
                    let path = entry.path();
                    if path.extension().is_none_or(|e| e != "md") {
                        continue;
                    }
                    let stem = path
                        .file_stem()
                        .map(|s| s.to_string_lossy().into_owned())
                        .unwrap_or_default();
                    let name = match location.kind {
                        ObservedKind::SlashCommand => format!("/{stem}"),
                        _ => stem,
                    };
                    out.push(ObservedEntry {
                        tool: tool.clone(),
                        kind: location.kind,
                        scope: location.scope,
                        name,
                        note: location.note.clone(),
                        location: path,
                    });
                }
            }
        }
        return;
    }

    let Some(file) = location
        .file
        .as_deref()
        .and_then(|f| expand(f, home, project))
    else {
        return;
    };
    let toml_format = location.format == Some(FileFormat::Toml);
    let Some(config) = ctx.read_config(&file, toml_format) else {
        return;
    };
    let Some(object) = lookup(&config, &location.key).and_then(|v| v.as_object()) else {
        return;
    };
    for (key, value) in object {
        match value {
            serde_json::Value::Bool(false) => {}
            serde_json::Value::Array(groups) => {
                // Claude Code Hook：事件名 → [{ matcher, hooks: [{ command }] }]
                for group in groups {
                    let matcher = group.get("matcher").and_then(|m| m.as_str()).unwrap_or("");
                    let name = if matcher.is_empty() {
                        key.clone()
                    } else {
                        format!("{key} · {matcher}")
                    };
                    let runs_command = group
                        .get("hooks")
                        .and_then(|h| h.as_array())
                        .is_some_and(|h| h.iter().any(|x| x.get("command").is_some()));
                    out.push(ObservedEntry {
                        tool: tool.clone(),
                        kind: location.kind,
                        scope: location.scope,
                        name,
                        note: runs_command.then(|| "会执行脚本".to_owned()),
                        location: file.clone(),
                    });
                }
            }
            serde_json::Value::Object(obj) if location.kind == ObservedKind::Hook => {
                // Antigravity 命名式 hooks.json：顶层键为 hook 名，含 enabled 与各事件数组。
                if obj.get("enabled").and_then(|v| v.as_bool()) == Some(false) {
                    continue;
                }
                let mut events = Vec::new();
                let mut runs_command = false;
                for (field, v) in obj {
                    if matches!(field.as_str(), "enabled" | "description" | "name") {
                        continue;
                    }
                    if v.is_array() || v.is_object() {
                        events.push(field.as_str());
                        if json_contains_command(v) {
                            runs_command = true;
                        }
                    }
                }
                let note = match (events.is_empty(), runs_command) {
                    (false, true) => Some(format!("{} · 会执行脚本", events.join("、"))),
                    (false, false) => Some(events.join("、")),
                    (true, true) => Some("会执行脚本".to_owned()),
                    (true, false) => location.note.clone(),
                };
                out.push(ObservedEntry {
                    tool: tool.clone(),
                    kind: location.kind,
                    scope: location.scope,
                    name: key.clone(),
                    note,
                    location: file.clone(),
                });
            }
            _ => out.push(ObservedEntry {
                tool: tool.clone(),
                kind: location.kind,
                scope: location.scope,
                name: key.clone(),
                note: location
                    .install_index
                    .as_ref()
                    .and_then(|index| plugin_note(index, key, home, project, ctx))
                    .or_else(|| location.note.clone()),
                location: file.clone(),
            }),
        }
    }
}

/// 目录型插件扫描（Antigravity `~/.gemini/config/plugins/<dir>/` 与 `.agents/plugins/<dir>/`）。
fn read_dir_plugins(
    entries: &[fs::DirEntry],
    location: &ObservedLocation,
    tool: &ToolId,
    home: &Path,
    project: Option<&Path>,
    ctx: &ScanContext,
    out: &mut Vec<ObservedEntry>,
) {
    for entry in entries {
        let dir = entry.path();
        if !dir.is_dir() {
            continue;
        }
        let manifest_path = [
            dir.join("plugin.json"),
            dir.join(".antigravity-plugin/plugin.json"),
        ]
        .into_iter()
        .find(|p| p.is_file());
        let Some(manifest_path) = manifest_path else {
            continue;
        };
        let manifest = ctx.read_config(&manifest_path, false);
        let dir_name = entry.file_name().to_string_lossy().into_owned();
        let manifest_name = manifest
            .as_ref()
            .and_then(|m| m.get("name"))
            .and_then(|v| v.as_str())
            .filter(|s| !s.trim().is_empty())
            .map(str::to_owned);

        let enabled = plugin_dir_enabled(
            location.plugin_state.as_ref(),
            &dir_name,
            manifest_name.as_deref(),
            manifest.as_deref(),
            home,
            project,
            ctx,
        );
        if !enabled {
            continue;
        }
        let note = dir_plugin_note(&dir, manifest.as_deref(), ctx);
        out.push(ObservedEntry {
            tool: tool.clone(),
            kind: ObservedKind::Plugin,
            scope: location.scope,
            name: manifest_name.unwrap_or(dir_name),
            note,
            location: manifest_path,
        });
    }
}

fn plugin_dir_enabled(
    state: Option<&PluginStateIndex>,
    dir_name: &str,
    manifest_name: Option<&str>,
    manifest: Option<&serde_json::Value>,
    home: &Path,
    project: Option<&Path>,
    ctx: &ScanContext,
) -> bool {
    if let Some(state) = state
        && let Some(file) = expand(&state.file, home, project)
        && let Some(cfg) = ctx.read_config(&file, state.format == FileFormat::Toml)
        && let Some(table) = lookup(&cfg, &state.key).and_then(|v| v.as_object())
    {
        let entry = table
            .get(dir_name)
            .or_else(|| manifest_name.and_then(|n| table.get(n)));
        if let Some(enabled) = entry
            .and_then(|e| e.get(&state.enabled_field))
            .and_then(|v| v.as_bool())
        {
            return enabled;
        }
    }
    if let Some(disabled) = manifest
        .and_then(|m| m.get("disabled"))
        .and_then(|v| v.as_bool())
    {
        return !disabled;
    }
    true
}

fn dir_plugin_note(
    dir: &Path,
    manifest: Option<&serde_json::Value>,
    ctx: &ScanContext,
) -> Option<String> {
    let skills = fs::read_dir(dir.join("skills"))
        .map(|d| {
            d.flatten()
                .filter(|e| e.path().join("SKILL.md").is_file())
                .count()
        })
        .unwrap_or(0);
    let mut mcp_names = BTreeSet::new();
    for candidate in ["mcp_config.json", ".mcp.json"] {
        if let Some(val) = ctx.read_config(&dir.join(candidate), false) {
            add_server_map(&val, &mut mcp_names);
        }
    }
    if let Some(declared) = manifest.and_then(|m| m.get("mcpServers")) {
        match declared {
            serde_json::Value::Object(map) => mcp_names.extend(map.keys().cloned()),
            serde_json::Value::String(rel) => {
                if let Some(val) = ctx.read_config(&dir.join(rel.trim_start_matches("./")), false) {
                    add_server_map(&val, &mut mcp_names);
                }
            }
            _ => {}
        }
    }
    let rules = fs::read_dir(dir.join("rules"))
        .map(|d| {
            d.flatten()
                .filter(|e| e.path().is_file() && e.path().extension().is_some_and(|x| x == "md"))
                .count()
        })
        .unwrap_or(0);
    let agents = fs::read_dir(dir.join("agents"))
        .map(|d| {
            d.flatten()
                .filter(|e| {
                    let p = e.path();
                    (p.is_file() && p.extension().is_some_and(|x| x == "md"))
                        || (p.is_dir() && p.join("agent.md").is_file())
                })
                .count()
        })
        .unwrap_or(0);
    let hooks = ctx
        .read_config(&dir.join("hooks.json"), false)
        .and_then(|v| v.as_object().cloned())
        .map(|map| {
            map.values()
                .filter(|v| v.get("enabled").and_then(|b| b.as_bool()) != Some(false))
                .count()
        })
        .unwrap_or(0);

    let mut parts = Vec::new();
    if skills > 0 {
        parts.push(format!("{skills} 个 skill"));
    }
    if !mcp_names.is_empty() {
        parts.push(format!("{} 个 MCP", mcp_names.len()));
    }
    if rules > 0 {
        parts.push(format!("{rules} 条规则"));
    }
    if agents > 0 {
        parts.push(format!("{agents} 个子代理"));
    }
    if hooks > 0 {
        parts.push(format!("{hooks} 个 Hook"));
    }
    (!parts.is_empty()).then(|| format!("含 {}", parts.join("、")))
}

fn json_contains_command(value: &serde_json::Value) -> bool {
    match value {
        serde_json::Value::Object(map) => {
            map.get("command").and_then(|v| v.as_str()).is_some()
                || map.values().any(json_contains_command)
        }
        serde_json::Value::Array(items) => items.iter().any(json_contains_command),
        _ => false,
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::os::unix::fs::symlink;

    #[test]
    fn b04_global_skill_parent_symlink_marks_copy_as_linked() {
        let base = std::env::temp_dir().join(format!("fangcun-collect-b04-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let home = base.join("home");
        let proj_skill = home.join("proj/.agents/skills/demo");
        fs::create_dir_all(&proj_skill).unwrap();
        fs::write(
            proj_skill.join("SKILL.md"),
            "---\nname: demo\ndescription: demo skill\n---\nbody\n",
        )
        .unwrap();
        fs::create_dir_all(home.join(".agents")).unwrap();
        symlink(
            home.join("proj/.agents/skills"),
            home.join(".agents/skills"),
        )
        .unwrap();

        let adapters = crate::adapter::AdapterRegistry::builtin().unwrap();
        let agy = adapters.get(&ToolId::from(ToolId::ANTIGRAVITY)).unwrap();
        let collected = collect(agy, &home, Reach::Global, &[]);
        let demo = collected
            .skills
            .iter()
            .find(|s| s.name == "demo")
            .expect("should scan demo skill via ~/.agents/skills");
        assert!(
            demo.link_target.is_some(),
            "parent symlink ~/.agents/skills -> ~/proj/.agents/skills must mark copy as linked (B04)"
        );
        let _ = fs::remove_dir_all(&base);
    }
}
