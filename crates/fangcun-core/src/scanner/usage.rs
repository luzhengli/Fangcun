//! 使用数据（7.2、9.3）：只读本机各工具的会话记录，统计每项资产近 30 天
//! 在哪些项目被触发。数据不上传，也不离开内核进程。
//!
//! 同一份会话记录还回答「最近在哪些项目里用过 Agent」，M0 用它发现项目，
//! 不需要先登记（见 DECISIONS 2026-11-14「M0 实现」）。

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs::{self, File};
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use memchr::memmem::Finder;
use rusqlite::OpenFlags;
use serde::{Deserialize, Serialize};

use crate::adapter::{Adapter, AdapterRegistry, FileFormat, SessionFormat, expand};
use crate::model::{AssetKind, Scope, Timestamp, ToolId};

/// 统计窗口，天。全局页的状态、建议、快速选择都按它算。
pub const USAGE_WINDOW_DAYS: u32 = 30;

/// 读会话 JSONL 的缓冲大小（64 KiB），减少系统调用并复用行缓冲。
const BUF_CAPACITY: usize = 64 * 1024;

/// racy-mtime 保护窗口（秒）：刚在最近 2 秒内写过的会话不信缓存，防止同秒追加漏读。
const RACY_SECS: i64 = 2;

/// 持久化缓存格式版本。
const CACHE_VERSION: u32 = 1;

/// 被触发的一项资产。Skill 按目录名，MCP 按服务名。
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct UsageKey {
    pub tool: ToolId,
    pub kind: AssetKind,
    pub name: String,
}

/// 一个项目在窗口内的 Agent 使用情况。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProjectActivity {
    pub last_seen: Timestamp,
    pub sessions: u32,
    pub tools: BTreeSet<ToolId>,
}

#[derive(Debug, Clone, Default)]
pub struct UsageStats {
    /// 资产 → 项目根目录 → 触发次数。
    pub by_asset: BTreeMap<UsageKey, BTreeMap<PathBuf, u32>>,
    /// 窗口内用过 Agent 的项目，按项目根目录。
    pub projects: BTreeMap<PathBuf, ProjectActivity>,
    pub sessions_read: u32,
}

impl UsageStats {
    /// 某项资产在窗口内被哪些项目触发过。
    pub fn projects_using(
        &self,
        tool: &ToolId,
        kind: AssetKind,
        name: &str,
    ) -> BTreeMap<PathBuf, u32> {
        self.by_asset
            .get(&UsageKey {
                tool: tool.clone(),
                kind,
                name: name.to_owned(),
            })
            .cloned()
            .unwrap_or_default()
    }
}

/// 单个会话文件的文件系统指纹。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
struct FileStamp {
    mtime_secs: i64,
    mtime_nanos: u32,
    byte_len: u64,
}

impl FileStamp {
    fn from_meta(meta: &fs::Metadata) -> Option<Self> {
        let modified = meta.modified().ok()?;
        let (mtime_secs, mtime_nanos) = match modified.duration_since(UNIX_EPOCH) {
            Ok(d) => (
                i64::try_from(d.as_secs()).unwrap_or(i64::MAX),
                d.subsec_nanos(),
            ),
            Err(e) => {
                let d = e.duration();
                (
                    -i64::try_from(d.as_secs()).unwrap_or(i64::MAX),
                    d.subsec_nanos(),
                )
            }
        };
        Some(Self {
            mtime_secs,
            mtime_nanos,
            byte_len: meta.len(),
        })
    }

    fn is_racy(self, now_secs: i64) -> bool {
        now_secs.saturating_sub(self.mtime_secs) < RACY_SECS
    }
}

fn unix_now_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| i64::try_from(d.as_secs()).unwrap_or(i64::MAX))
        .unwrap_or(0)
}

fn format_tag(format: SessionFormat) -> u8 {
    match format {
        SessionFormat::ClaudeCodeJsonl => 0,
        SessionFormat::CodexRolloutJsonl => 1,
        SessionFormat::AntigravitySqliteJsonl => 2,
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct CachedTrigger {
    kind: AssetKind,
    name: String,
    project: PathBuf,
    count: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct CachedSession {
    stamp: FileStamp,
    tool: ToolId,
    format: u8,
    /// 该文件内最早的时间戳（为空表示没有带时间戳的有效行）。
    /// 只有 `min_at >= cutoff` 时缓存结果才与全量重读数学等价。
    min_at: String,
    sessions_read: bool,
    projects: Vec<(PathBuf, Timestamp)>,
    triggers: Vec<CachedTrigger>,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct PersistedCache {
    version: u32,
    home: PathBuf,
    entries: HashMap<PathBuf, CachedSession>,
}

/// 会话日志解析缓存：按 `(path, mtime_secs, mtime_nanos, byte_len)` 跳过未变化的历史会话。
///
/// 内存常驻；仅在调用方显式允许持久化时（可写模式且目录已存在）落盘到
/// `~/.fangcun/state/usage-cache.json`，绝不在只读模式或打开内核时建目录。
#[derive(Debug, Default)]
pub struct UsageCache {
    entries: Mutex<HashMap<PathBuf, CachedSession>>,
    loaded_from: Mutex<Option<PathBuf>>,
}

impl UsageCache {
    pub fn new() -> Self {
        Self::default()
    }

    /// 如果磁盘上已有缓存文件且主目录匹配，加载到内存。绝不创建任何文件或目录。
    pub fn load_if_present(&self, file: &Path, home: &Path) {
        let mut loaded = self
            .loaded_from
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if loaded.as_deref() == Some(file) {
            return;
        }
        *loaded = Some(file.to_path_buf());
        drop(loaded);

        let Ok(bytes) = fs::read(file) else {
            return;
        };
        let Ok(parsed) = serde_json::from_slice::<PersistedCache>(&bytes) else {
            return;
        };
        if parsed.version != CACHE_VERSION || parsed.home != home {
            return;
        }
        let mut map = self
            .entries
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if map.is_empty() {
            *map = parsed.entries;
        }
    }

    /// 持久化到 `file`（原子替换）。调用方须确保处于 `Access::ReadWrite` 且允许写方寸状态目录。
    pub fn save(&self, file: &Path, home: &Path) {
        let entries = {
            let map = self
                .entries
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            if map.is_empty() {
                return;
            }
            map.clone()
        };
        let payload = PersistedCache {
            version: CACHE_VERSION,
            home: home.to_path_buf(),
            entries,
        };
        let Ok(bytes) = serde_json::to_vec(&payload) else {
            return;
        };
        if let Some(parent) = file.parent()
            && fs::create_dir_all(parent).is_err()
        {
            return;
        }
        let _ = crate::materializer::write_atomic(file, &bytes, None);
    }

    fn snapshot(&self) -> HashMap<PathBuf, CachedSession> {
        self.entries
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }

    fn update(&self, active_paths: &BTreeSet<PathBuf>, updates: Vec<(PathBuf, CachedSession)>) {
        let mut map = self
            .entries
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        map.retain(|path, _| active_paths.contains(path));
        for (path, entry) in updates {
            map.insert(path, entry);
        }
    }
}

/// 读全部适配器声明的会话记录。
pub fn collect_usage(adapters: &AdapterRegistry, home: &Path, window_days: u32) -> UsageStats {
    collect_usage_with_cache(adapters, home, window_days, None)
}

/// 带缓存地读全部适配器声明的会话记录：命中 `(mtime, size)` 的历史会话零读取，
/// 未命中文件使用 `memchr::memmem` SIMD 预筛 + `std::thread::scope` 并发解析。
pub fn collect_usage_with_cache(
    adapters: &AdapterRegistry,
    home: &Path,
    window_days: u32,
    cache: Option<&UsageCache>,
) -> UsageStats {
    let cutoff = Timestamp::days_ago(window_days);
    let now_secs = unix_now_secs();
    let existing = cache.map(UsageCache::snapshot).unwrap_or_default();

    let mut work: Vec<WorkItem> = Vec::new();
    let mut active_paths: BTreeSet<PathBuf> = BTreeSet::new();
    let mut stats = UsageStats::default();
    let mut dir_exists: HashMap<PathBuf, bool> = HashMap::new();

    for adapter in adapters.iter() {
        let known_mcp = (adapter
            .sessions
            .iter()
            .any(|s| s.format == SessionFormat::AntigravitySqliteJsonl))
        .then(|| std::sync::Arc::new(known_global_mcp_servers(adapter, home)));
        for source in &adapter.sessions {
            let Some(dir) = expand(&source.dir, home, None) else {
                continue;
            };
            if source.format == SessionFormat::AntigravitySqliteJsonl {
                collect_antigravity_work(
                    &dir,
                    &adapter.tool.id,
                    home,
                    &cutoff,
                    now_secs,
                    &existing,
                    known_mcp.clone().unwrap_or_default(),
                    &mut dir_exists,
                    &mut active_paths,
                    &mut stats,
                    &mut work,
                );
                continue;
            }
            let mut files = Vec::new();
            recent_jsonl(&dir, &cutoff, &mut files, 0);
            for (file, stamp) in files {
                active_paths.insert(file.clone());
                let tag = format_tag(source.format);
                if !stamp.is_racy(now_secs)
                    && let Some(hit) = existing.get(&file)
                    && hit.stamp == stamp
                    && hit.tool == adapter.tool.id
                    && hit.format == tag
                    && (hit.min_at.is_empty() || hit.min_at.as_str() >= cutoff.as_str())
                    && hit
                        .projects
                        .iter()
                        .all(|(p, _)| *dir_exists.entry(p.clone()).or_insert_with(|| p.is_dir()))
                {
                    apply_cached(&mut stats, hit);
                    continue;
                }
                work.push(WorkItem {
                    file,
                    tool: adapter.tool.id.clone(),
                    format: source.format,
                    stamp,
                    antigravity: None,
                });
            }
        }
    }

    if work.is_empty() {
        if let Some(cache) = cache {
            cache.update(&active_paths, Vec::new());
        }
        return stats;
    }

    // 按字节数降序轮询分桶（LPT 负载均衡），避免超大单文件拖尾。
    work.sort_by(|a, b| {
        b.stamp
            .byte_len
            .cmp(&a.stamp.byte_len)
            .then_with(|| a.file.cmp(&b.file))
    });
    let n_threads = std::thread::available_parallelism()
        .map(std::num::NonZeroUsize::get)
        .unwrap_or(4)
        .min(work.len());
    let mut buckets: Vec<Vec<WorkItem>> = (0..n_threads).map(|_| Vec::new()).collect();
    for (idx, item) in work.into_iter().enumerate() {
        buckets[idx % n_threads].push(item);
    }

    let cutoff_ref = &cutoff;
    let results: Vec<(UsageStats, Vec<(PathBuf, CachedSession)>)> = std::thread::scope(|scope| {
        let handles: Vec<_> = buckets
            .into_iter()
            .map(|bucket| scope.spawn(move || process_bucket(bucket, home, cutoff_ref, now_secs)))
            .collect();
        handles.into_iter().filter_map(|h| h.join().ok()).collect()
    });

    let mut cache_updates = Vec::new();
    for (part, updates) in results {
        merge_stats(&mut stats, part);
        cache_updates.extend(updates);
    }
    if let Some(cache) = cache {
        cache.update(&active_paths, cache_updates);
    }
    stats
}

struct AntigravityWork {
    roots: Vec<PathBuf>,
    last_modified: Timestamp,
    known_mcp: std::sync::Arc<BTreeSet<String>>,
}

struct WorkItem {
    file: PathBuf,
    tool: ToolId,
    format: SessionFormat,
    stamp: FileStamp,
    antigravity: Option<AntigravityWork>,
}

struct Finders<'a> {
    timestamp: Finder<'a>,
    cwd: Finder<'a>,
    claude_skill: Finder<'a>,
    claude_mcp: Finder<'a>,
    claude_cmd: Finder<'a>,
    codex_session_meta: Finder<'a>,
    codex_turn_context: Finder<'a>,
    codex_skill_md: Finder<'a>,
    codex_mcp: Finder<'a>,
    codex_mcp_end: Finder<'a>,
    codex_fn_call: Finder<'a>,
    codex_custom_call: Finder<'a>,
    codex_shell_call: Finder<'a>,
    agy_created_at: Finder<'a>,
    agy_read_file: Finder<'a>,
    agy_view_file: Finder<'a>,
    agy_user_input: Finder<'a>,
    agy_call_mcp: Finder<'a>,
    agy_mcp_prefix: Finder<'a>,
}

impl Finders<'static> {
    fn new() -> Self {
        Self {
            timestamp: Finder::new(b"\"timestamp\":\""),
            cwd: Finder::new(b"\"cwd\":\""),
            claude_skill: Finder::new(b"\"name\":\"Skill\""),
            claude_mcp: Finder::new(b"\"name\":\"mcp__"),
            claude_cmd: Finder::new(b"<command-name>/"),
            codex_session_meta: Finder::new(b"\"type\":\"session_meta\""),
            codex_turn_context: Finder::new(b"\"type\":\"turn_context\""),
            codex_skill_md: Finder::new(b"SKILL.md"),
            codex_mcp: Finder::new(b"mcp__"),
            codex_mcp_end: Finder::new(b"\"mcp_tool_call_end\""),
            codex_fn_call: Finder::new(b"\"function_call\""),
            codex_custom_call: Finder::new(b"\"custom_tool_call\""),
            codex_shell_call: Finder::new(b"\"local_shell_call\""),
            agy_created_at: Finder::new(b"\"created_at\":\""),
            agy_read_file: Finder::new(b"read_file"),
            agy_view_file: Finder::new(b"view_file"),
            agy_user_input: Finder::new(b"USER_INPUT"),
            agy_call_mcp: Finder::new(b"call_mcp_tool"),
            agy_mcp_prefix: Finder::new(b"mcp_"),
        }
    }
}

struct FileOutcome {
    sessions_read: bool,
    projects: Vec<(PathBuf, Timestamp)>,
    triggers: Vec<CachedTrigger>,
    min_at: String,
    saw_pre_cutoff: bool,
}

fn process_bucket(
    bucket: Vec<WorkItem>,
    home: &Path,
    cutoff: &Timestamp,
    now_secs: i64,
) -> (UsageStats, Vec<(PathBuf, CachedSession)>) {
    let finders = Finders::new();
    let mut roots = RootCache::new(home);
    let mut buf = Vec::with_capacity(BUF_CAPACITY);
    let mut stats = UsageStats::default();
    let mut updates = Vec::new();

    for item in bucket {
        let outcome = match item.format {
            SessionFormat::ClaudeCodeJsonl => {
                read_claude(&item.file, cutoff, &finders, &mut roots, &mut buf)
            }
            SessionFormat::CodexRolloutJsonl => {
                read_codex(&item.file, cutoff, &finders, &mut roots, &mut buf)
            }
            SessionFormat::AntigravitySqliteJsonl => item
                .antigravity
                .as_ref()
                .and_then(|meta| read_antigravity(&item.file, meta, cutoff, &finders, &mut buf)),
        };
        let Some(outcome) = outcome else {
            continue;
        };
        if outcome.sessions_read {
            stats.sessions_read += 1;
        }
        for (root, last_at) in &outcome.projects {
            note_session(&mut stats, root, &item.tool, last_at.as_str());
        }
        for trig in &outcome.triggers {
            bump_n(
                &mut stats,
                &item.tool,
                trig.kind,
                &trig.name,
                &trig.project,
                trig.count,
            );
        }
        if !outcome.saw_pre_cutoff && !item.stamp.is_racy(now_secs) {
            updates.push((
                item.file,
                CachedSession {
                    stamp: item.stamp,
                    tool: item.tool,
                    format: format_tag(item.format),
                    min_at: outcome.min_at,
                    sessions_read: outcome.sessions_read,
                    projects: outcome.projects,
                    triggers: outcome.triggers,
                },
            ));
        }
    }
    (stats, updates)
}

fn apply_cached(stats: &mut UsageStats, hit: &CachedSession) {
    if hit.sessions_read {
        stats.sessions_read += 1;
    }
    for (root, last_at) in &hit.projects {
        note_session(stats, root, &hit.tool, last_at.as_str());
    }
    for trig in &hit.triggers {
        bump_n(
            stats,
            &hit.tool,
            trig.kind,
            &trig.name,
            &trig.project,
            trig.count,
        );
    }
}

fn merge_stats(dst: &mut UsageStats, src: UsageStats) {
    dst.sessions_read += src.sessions_read;
    for (key, projects) in src.by_asset {
        let target = dst.by_asset.entry(key).or_default();
        for (root, count) in projects {
            *target.entry(root).or_insert(0) += count;
        }
    }
    for (root, activity) in src.projects {
        dst.projects
            .entry(root)
            .and_modify(|entry| {
                entry.sessions += activity.sessions;
                entry.tools.extend(activity.tools.iter().cloned());
                if activity.last_seen > entry.last_seen {
                    entry.last_seen = activity.last_seen.clone();
                }
            })
            .or_insert(activity);
    }
}

/// 窗口内改过的 `.jsonl` 文件及其文件系统指纹。
fn recent_jsonl(dir: &Path, cutoff: &Timestamp, out: &mut Vec<(PathBuf, FileStamp)>, depth: u32) {
    if depth > 5 {
        return;
    }
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(meta) = entry.metadata() else { continue };
        if meta.is_dir() {
            recent_jsonl(&path, cutoff, out, depth + 1);
        } else if path.extension().is_some_and(|e| e == "jsonl") {
            let recent = meta
                .modified()
                .map(|m| Timestamp::from_system_time(m) >= *cutoff)
                .unwrap_or(false);
            if recent && let Some(stamp) = FileStamp::from_meta(&meta) {
                out.push((path, stamp));
            }
        }
    }
}

/// 工作目录 → 项目根目录。往上找 `.git`，找不到就用工作目录本身。
/// 主目录本身、临时目录、已经不存在的目录不算项目。
struct RootCache<'a> {
    home: &'a Path,
    cache: HashMap<String, Option<PathBuf>>,
}

impl<'a> RootCache<'a> {
    fn new(home: &'a Path) -> Self {
        Self {
            home,
            cache: HashMap::new(),
        }
    }

    fn root(&mut self, cwd: &str) -> Option<PathBuf> {
        if let Some(hit) = self.cache.get(cwd) {
            return hit.clone();
        }
        let root = project_root(Path::new(cwd), self.home);
        self.cache.insert(cwd.to_owned(), root.clone());
        root
    }
}

const TEMP_PREFIXES: &[&str] = &["/tmp", "/private/", "/var/folders"];

pub fn project_root(cwd: &Path, home: &Path) -> Option<PathBuf> {
    if cwd == home || !cwd.is_dir() {
        return None;
    }
    // 主目录里的路径不算临时目录，哪怕主目录本身在临时目录下（测试就是这样）。
    let text = cwd.to_string_lossy();
    if !cwd.starts_with(home) && TEMP_PREFIXES.iter().any(|p| text.starts_with(p)) {
        return None;
    }
    // 方寸自己和各工具的配置目录不算项目。
    if let Ok(rest) = cwd.strip_prefix(home)
        && rest
            .components()
            .next()
            .is_some_and(|c| c.as_os_str().to_string_lossy().starts_with('.'))
    {
        return None;
    }
    let git_root = cwd
        .ancestors()
        .take_while(|dir| *dir != home && dir.parent().is_some())
        .find(|dir| dir.join(".git").exists());
    Some(git_root.unwrap_or(cwd).to_path_buf())
}

/// 从一行 JSON 字节里用预编译 SIMD `Finder` 取字符串字段值，零堆分配。只用在不含转义的字段上。
fn quick_field_bytes<'l>(line: &'l [u8], finder: &Finder<'_>) -> Option<&'l str> {
    let pos = finder.find(line)?;
    let start = pos + finder.needle().len();
    let rest = &line[start..];
    let end = memchr::memchr(b'"', rest)?;
    std::str::from_utf8(&rest[..end]).ok()
}

fn note_session(stats: &mut UsageStats, root: &Path, tool: &ToolId, at: &str) {
    let entry = stats
        .projects
        .entry(root.to_path_buf())
        .or_insert_with(|| ProjectActivity {
            last_seen: Timestamp(at.to_owned()),
            sessions: 0,
            tools: BTreeSet::new(),
        });
    entry.sessions += 1;
    entry.tools.insert(tool.clone());
    if at > entry.last_seen.as_str() {
        entry.last_seen = Timestamp(at.to_owned());
    }
}

fn bump_n(
    stats: &mut UsageStats,
    tool: &ToolId,
    kind: AssetKind,
    name: &str,
    root: &Path,
    count: u32,
) {
    let key = UsageKey {
        tool: tool.clone(),
        kind,
        name: name.to_owned(),
    };
    *stats
        .by_asset
        .entry(key)
        .or_default()
        .entry(root.to_path_buf())
        .or_insert(0) += count;
}

fn record_trigger(
    triggers: &mut HashMap<(AssetKind, String, PathBuf), u32>,
    kind: AssetKind,
    name: &str,
    root: &Path,
) {
    if let Some(count) = triggers.get_mut(&(kind, name.to_owned(), root.to_path_buf())) {
        *count += 1;
    } else {
        triggers.insert((kind, name.to_owned(), root.to_path_buf()), 1);
    }
}

fn track_min_at(min_at: &mut String, at: &str) {
    if !at.is_empty() && (min_at.is_empty() || at < min_at.as_str()) {
        min_at.clear();
        min_at.push_str(at);
    }
}

/// `mcp__<服务>__<工具>` → 服务名。
fn mcp_server(tool_name: &str) -> Option<&str> {
    let rest = tool_name.strip_prefix("mcp__")?;
    rest.rsplit_once("__").map(|(server, _)| server)
}

/// Claude Code：每行带 `cwd` 与 `timestamp`。
fn read_claude(
    file: &Path,
    cutoff: &Timestamp,
    finders: &Finders<'_>,
    roots: &mut RootCache<'_>,
    buf: &mut Vec<u8>,
) -> Option<FileOutcome> {
    let handle = File::open(file).ok()?;
    let mut reader = BufReader::with_capacity(BUF_CAPACITY, handle);
    let mut session_root = false;
    let mut last_at = String::new();
    let mut min_at = String::new();
    let mut saw_pre_cutoff = false;
    let mut seen_projects: BTreeSet<PathBuf> = BTreeSet::new();
    let mut triggers: HashMap<(AssetKind, String, PathBuf), u32> = HashMap::new();
    let mut last_cwd = String::new();
    let mut last_root: Option<PathBuf> = None;

    loop {
        buf.clear();
        match reader.read_until(b'\n', buf) {
            Ok(0) | Err(_) => break,
            Ok(_) => {}
        }
        let Some(at) = quick_field_bytes(buf, &finders.timestamp) else {
            continue;
        };
        track_min_at(&mut min_at, at);
        if at < cutoff.as_str() {
            saw_pre_cutoff = true;
            continue;
        }
        let Some(cwd) = quick_field_bytes(buf, &finders.cwd) else {
            continue;
        };
        let root_opt = if cwd == last_cwd {
            last_root.as_ref()
        } else {
            last_cwd.clear();
            last_cwd.push_str(cwd);
            last_root = roots.root(cwd);
            last_root.as_ref()
        };
        let Some(root) = root_opt else {
            continue;
        };
        last_at.clear();
        last_at.push_str(at);
        if !seen_projects.contains(root) {
            seen_projects.insert(root.clone());
        }
        session_root = true;

        let interesting = finders.claude_skill.find(buf).is_some()
            || finders.claude_mcp.find(buf).is_some()
            || finders.claude_cmd.find(buf).is_some();
        if !interesting {
            continue;
        }
        let Ok(line) = std::str::from_utf8(buf) else {
            continue;
        };
        let Ok(value) = serde_json::from_str::<serde_json::Value>(line) else {
            continue;
        };
        let Some(content) = value.pointer("/message/content") else {
            continue;
        };
        match content {
            serde_json::Value::Array(blocks) => {
                for block in blocks {
                    if block.get("type").and_then(|t| t.as_str()) != Some("tool_use") {
                        continue;
                    }
                    let name = block.get("name").and_then(|n| n.as_str()).unwrap_or("");
                    if name == "Skill" {
                        if let Some(skill) = block.pointer("/input/skill").and_then(|s| s.as_str())
                        {
                            record_trigger(
                                &mut triggers,
                                AssetKind::Skill,
                                skill.trim_start_matches('/'),
                                root,
                            );
                        }
                    } else if let Some(server) = mcp_server(name) {
                        record_trigger(&mut triggers, AssetKind::Mcp, server, root);
                    }
                }
            }
            serde_json::Value::String(text) => {
                // 用户输入 `/<skill>` 直接调用。
                if let Some(start) = text.find("<command-name>/") {
                    let rest = &text[start + "<command-name>/".len()..];
                    if let Some(end) = rest.find('<') {
                        record_trigger(&mut triggers, AssetKind::Skill, &rest[..end], root);
                    }
                }
            }
            _ => {}
        }
    }

    let ts = Timestamp(last_at);
    let projects = seen_projects
        .into_iter()
        .map(|root| (root, ts.clone()))
        .collect();
    let triggers = triggers
        .into_iter()
        .map(|((kind, name, project), count)| CachedTrigger {
            kind,
            name,
            project,
            count,
        })
        .collect();
    Some(FileOutcome {
        sessions_read: session_root,
        projects,
        triggers,
        min_at,
        saw_pre_cutoff,
    })
}

/// Codex：`session_meta`、`turn_context` 带 `cwd`，工具调用在 `response_item` 里。
fn read_codex(
    file: &Path,
    cutoff: &Timestamp,
    finders: &Finders<'_>,
    roots: &mut RootCache<'_>,
    buf: &mut Vec<u8>,
) -> Option<FileOutcome> {
    let handle = File::open(file).ok()?;
    let mut reader = BufReader::with_capacity(BUF_CAPACITY, handle);
    let mut root: Option<PathBuf> = None;
    let mut last_at = String::new();
    let mut min_at = String::new();
    let mut saw_pre_cutoff = false;
    let mut seen_projects: BTreeSet<PathBuf> = BTreeSet::new();
    let mut triggers: HashMap<(AssetKind, String, PathBuf), u32> = HashMap::new();

    loop {
        buf.clear();
        match reader.read_until(b'\n', buf) {
            Ok(0) | Err(_) => break,
            Ok(_) => {}
        }
        let at = quick_field_bytes(buf, &finders.timestamp).unwrap_or("");
        if finders.codex_session_meta.find(buf).is_some()
            || finders.codex_turn_context.find(buf).is_some()
        {
            if let Some(cwd) = quick_field_bytes(buf, &finders.cwd) {
                root = roots.root(cwd);
            }
            continue;
        }
        let Some(current) = root.as_ref() else {
            continue;
        };
        track_min_at(&mut min_at, at);
        if at < cutoff.as_str() {
            saw_pre_cutoff = true;
            continue;
        }
        last_at.clear();
        last_at.push_str(at);
        if !seen_projects.contains(current) {
            seen_projects.insert(current.clone());
        }

        let has_skill = finders.codex_skill_md.find(buf).is_some();
        let has_mcp =
            finders.codex_mcp.find(buf).is_some() || finders.codex_mcp_end.find(buf).is_some();
        if !has_skill && !has_mcp {
            continue;
        }
        // 预筛 payload.type，砍掉正文/日志中提到 `SKILL.md` 的 ~85% 误报大行反序列化。
        let is_call = finders.codex_fn_call.find(buf).is_some()
            || finders.codex_custom_call.find(buf).is_some()
            || finders.codex_shell_call.find(buf).is_some()
            || finders.codex_mcp_end.find(buf).is_some();
        if !is_call {
            continue;
        }
        let Ok(line) = std::str::from_utf8(buf) else {
            continue;
        };
        let Ok(value) = serde_json::from_str::<serde_json::Value>(line) else {
            continue;
        };
        let Some(payload) = value.get("payload") else {
            continue;
        };
        let kind = payload.get("type").and_then(|t| t.as_str()).unwrap_or("");
        match kind {
            "function_call" | "custom_tool_call" | "local_shell_call" => {
                let name = payload.get("name").and_then(|n| n.as_str()).unwrap_or("");
                if let Some(server) = mcp_server(name) {
                    record_trigger(&mut triggers, AssetKind::Mcp, server, current);
                }
                if has_skill {
                    let text = payload
                        .get("input")
                        .or_else(|| payload.get("arguments"))
                        .or_else(|| payload.get("action"))
                        .map(|v| match v {
                            serde_json::Value::String(s) => s.clone(),
                            other => other.to_string(),
                        })
                        .unwrap_or_default();
                    for skill in skills_read(&text) {
                        record_trigger(&mut triggers, AssetKind::Skill, &skill, current);
                    }
                }
            }
            "mcp_tool_call_end" => {
                if let Some(server) = payload
                    .pointer("/invocation/server")
                    .and_then(|s| s.as_str())
                {
                    record_trigger(&mut triggers, AssetKind::Mcp, server, current);
                }
            }
            _ => {}
        }
    }

    let sessions_read = !seen_projects.is_empty();
    let ts = Timestamp(last_at);
    let projects = seen_projects
        .into_iter()
        .map(|project| (project, ts.clone()))
        .collect();
    let triggers = triggers
        .into_iter()
        .map(|((kind, name, project), count)| CachedTrigger {
            kind,
            name,
            project,
            count,
        })
        .collect();
    Some(FileOutcome {
        sessions_read,
        projects,
        triggers,
        min_at,
        saw_pre_cutoff,
    })
}

/// 命令文本里读到的 `…/skills/<名称>/SKILL.md`。插件缓存里的 skill 不算，它们不在全局层。
fn skills_read(text: &str) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    let mut rest = text;
    while let Some(pos) = rest.find("/SKILL.md") {
        let before = &rest[..pos];
        let start = before
            .rfind(|c: char| c == '/' || c.is_whitespace() || c == '"' || c == '\'')
            .map_or(0, |i| i + 1);
        let name = &before[start..];
        let path_start = before
            .rfind(|c: char| c.is_whitespace() || c == '"' || c == '\'')
            .map_or(0, |i| i + 1);
        let path = &before[path_start..];
        if !name.is_empty() && !path.contains("/plugins/") {
            out.insert(name.to_owned());
        }
        rest = &rest[pos + "/SKILL.md".len()..];
    }
    out
}

/// 收集适配器全局 MCP 配置里已知的服务名，用于精确拆分 Antigravity 单下划线 `mcp_<server>_<tool>`。
fn known_global_mcp_servers(adapter: &Adapter, home: &Path) -> BTreeSet<String> {
    let mut names = BTreeSet::new();
    for location in adapter.mcp.iter().filter(|l| l.scope == Scope::Global) {
        let Some(file) = expand(&location.file, home, None) else {
            continue;
        };
        let Some(cfg) = super::fsutil::read_config(&file, location.format == FileFormat::Toml)
        else {
            continue;
        };
        if let Some(map) = super::fsutil::lookup(&cfg, &location.key).and_then(|v| v.as_object()) {
            names.extend(map.keys().cloned());
        }
    }
    names
}

/// 只读查询 Antigravity `conversation_summaries.db`，把窗口内的对话与工作区映射并入扫描队列。
#[allow(clippy::too_many_arguments)]
fn collect_antigravity_work(
    dir: &Path,
    tool: &ToolId,
    home: &Path,
    cutoff: &Timestamp,
    now_secs: i64,
    existing: &HashMap<PathBuf, CachedSession>,
    known_mcp: std::sync::Arc<BTreeSet<String>>,
    dir_exists: &mut HashMap<PathBuf, bool>,
    active_paths: &mut BTreeSet<PathBuf>,
    stats: &mut UsageStats,
    work: &mut Vec<WorkItem>,
) {
    let db_path = dir.join("conversation_summaries.db");
    if !db_path.is_file() {
        return;
    }
    let Ok(conn) = rusqlite::Connection::open_with_flags(
        &db_path,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    ) else {
        return;
    };
    let Ok(mut stmt) = conn.prepare(
        "SELECT conversation_id, last_modified_time, workspace_uris FROM conversation_summaries",
    ) else {
        return;
    };
    let Ok(rows) = stmt.query_map([], |row| {
        let id: String = row.get(0)?;
        let modified = timestamp_from_sqlite(row.get_ref(1)?);
        let uris: Option<String> = row.get(2).ok();
        Ok((id, modified, uris))
    }) else {
        return;
    };

    let mut root_cache = RootCache::new(home);
    let tag = format_tag(SessionFormat::AntigravitySqliteJsonl);
    for row in rows.flatten() {
        let (conv_id, Some(last_modified), uris_raw) = row else {
            continue;
        };
        if last_modified.as_str() < cutoff.as_str() {
            continue;
        }
        let roots = resolve_workspace_uris(uris_raw.as_deref(), &mut root_cache);
        if roots.is_empty() {
            continue;
        }
        let transcript = dir
            .join("brain")
            .join(&conv_id)
            .join(".system_generated/logs/transcript.jsonl");
        let Ok(meta) = fs::metadata(&transcript) else {
            // 对话存在但尚无日志：仍记为该项目活跃过一次会话。
            stats.sessions_read += 1;
            for root in &roots {
                note_session(stats, root, tool, last_modified.as_str());
            }
            continue;
        };
        let Some(stamp) = FileStamp::from_meta(&meta) else {
            continue;
        };
        active_paths.insert(transcript.clone());
        let expected_projects: BTreeSet<&PathBuf> = roots.iter().collect();
        if !stamp.is_racy(now_secs)
            && let Some(hit) = existing.get(&transcript)
            && hit.stamp == stamp
            && hit.tool == *tool
            && hit.format == tag
            && (hit.min_at.is_empty() || hit.min_at.as_str() >= cutoff.as_str())
            && hit.projects.len() == expected_projects.len()
            && hit.projects.iter().all(|(p, _)| {
                expected_projects.contains(p)
                    && *dir_exists.entry(p.clone()).or_insert_with(|| p.is_dir())
            })
        {
            apply_cached(stats, hit);
            continue;
        }
        work.push(WorkItem {
            file: transcript,
            tool: tool.clone(),
            format: SessionFormat::AntigravitySqliteJsonl,
            stamp,
            antigravity: Some(AntigravityWork {
                roots,
                last_modified,
                known_mcp: known_mcp.clone(),
            }),
        });
    }
}

fn timestamp_from_sqlite(val: rusqlite::types::ValueRef<'_>) -> Option<Timestamp> {
    match val {
        rusqlite::types::ValueRef::Text(bytes) => {
            let s = std::str::from_utf8(bytes).ok()?.trim();
            if s.is_empty() {
                return None;
            }
            // 规范化 `YYYY-MM-DD HH:MM:SS` 为 RFC 3339 以便字符串比较。
            if s.len() >= 19 && s.as_bytes().get(10) == Some(&b' ') {
                let mut norm = s.replacen(' ', "T", 1);
                if !norm.ends_with('Z') && !norm[19..].contains(['+', '-']) {
                    norm.push('Z');
                }
                Some(Timestamp(norm))
            } else {
                Some(Timestamp(s.to_owned()))
            }
        }
        rusqlite::types::ValueRef::Integer(n) => {
            // 毫秒时间戳 > 1e12 时换算成秒。
            let secs = if n.abs() > 1_000_000_000_000 {
                n / 1_000
            } else {
                n
            };
            Some(Timestamp::from_unix(secs))
        }
        rusqlite::types::ValueRef::Real(f) => {
            let n = f as i64;
            let secs = if n.abs() > 1_000_000_000_000 {
                n / 1_000
            } else {
                n
            };
            Some(Timestamp::from_unix(secs))
        }
        _ => None,
    }
}

fn resolve_workspace_uris(raw: Option<&str>, roots: &mut RootCache<'_>) -> Vec<PathBuf> {
    let Some(raw) = raw else {
        return Vec::new();
    };
    let uris: Vec<String> = match serde_json::from_str::<serde_json::Value>(raw) {
        Ok(serde_json::Value::Array(arr)) => arr
            .into_iter()
            .filter_map(|v| v.as_str().map(str::to_owned))
            .collect(),
        Ok(serde_json::Value::String(s)) => vec![s],
        _ => vec![raw.to_owned()],
    };
    let mut out = BTreeSet::new();
    for uri in uris {
        let Some(path) = file_uri_to_path(&uri) else {
            continue;
        };
        if let Some(root) = roots.root(&path) {
            out.insert(root);
        }
    }
    out.into_iter().collect()
}

fn file_uri_to_path(uri: &str) -> Option<String> {
    let trimmed = uri.trim();
    let stripped = trimmed
        .strip_prefix("file://localhost")
        .or_else(|| trimmed.strip_prefix("file://"))
        .unwrap_or(trimmed);
    if !stripped.starts_with('/') {
        return None;
    }
    Some(percent_decode(stripped))
}

fn percent_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && let (Some(h), Some(l)) = (hex_nibble(bytes[i + 1]), hex_nibble(bytes[i + 2]))
        {
            out.push((h << 4) | l);
            i += 3;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn hex_nibble(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

/// Antigravity Eager MCP 工具名：`mcp_<server>_<tool>`（单下划线）；兼容双下划线 `mcp__<server>__<tool>`。
fn antigravity_mcp_server(tool_name: &str, known: &BTreeSet<String>) -> Option<String> {
    if tool_name.starts_with("mcp__") {
        return mcp_server(tool_name).map(str::to_owned);
    }
    let rest = tool_name.strip_prefix("mcp_")?;
    // 优先按最长已知服务名做前缀匹配，避免服务名自身含下划线被错误截断。
    if let Some(matched) = known
        .iter()
        .filter(|s| {
            rest.len() > s.len() + 1
                && rest.starts_with(s.as_str())
                && rest.as_bytes()[s.len()] == b'_'
        })
        .max_by_key(|s| s.len())
    {
        return Some(matched.clone());
    }
    rest.split_once('_')
        .filter(|(server, tool)| !server.is_empty() && !tool.is_empty())
        .map(|(server, _)| server.to_owned())
}

/// 从 `USER_INPUT` 内容提取手动触发的 `/<skill>` 名。排除路径（含 `/`）与空白。
fn extract_slash_skill(value: &serde_json::Value) -> Option<String> {
    let text = match value {
        serde_json::Value::String(s) => s.as_str(),
        serde_json::Value::Array(parts) => parts.iter().find_map(|p| {
            p.as_str()
                .or_else(|| p.get("text").and_then(|t| t.as_str()))
        })?,
        _ => return None,
    };
    let trimmed = text.trim_start();
    let rest = trimmed.strip_prefix('/')?;
    let token = rest.split_whitespace().next()?;
    if token.is_empty()
        || token.contains('/')
        || !token
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | ':'))
    {
        return None;
    }
    Some(token.to_owned())
}

/// Antigravity：流式扫 `brain/<id>/.system_generated/logs/transcript.jsonl`，
/// 统计 `read_file`/`view_file` 命中 `SKILL.md`、`/skill` 用户输入、`call_mcp_tool` 与 `mcp_<server>_<tool>`。
fn read_antigravity(
    file: &Path,
    meta: &AntigravityWork,
    cutoff: &Timestamp,
    finders: &Finders<'_>,
    buf: &mut Vec<u8>,
) -> Option<FileOutcome> {
    let handle = File::open(file).ok()?;
    let mut reader = BufReader::with_capacity(BUF_CAPACITY, handle);
    let mut last_at = meta.last_modified.0.clone();
    let mut min_at = String::new();
    let mut saw_pre_cutoff = false;
    let mut triggers: HashMap<(AssetKind, String, PathBuf), u32> = HashMap::new();

    loop {
        buf.clear();
        match reader.read_until(b'\n', buf) {
            Ok(0) | Err(_) => break,
            Ok(_) => {}
        }
        if let Some(at) = quick_field_bytes(buf, &finders.agy_created_at) {
            track_min_at(&mut min_at, at);
            if at < cutoff.as_str() {
                saw_pre_cutoff = true;
                continue;
            }
            if at > last_at.as_str() {
                last_at.clear();
                last_at.push_str(at);
            }
        }
        let has_read =
            finders.agy_read_file.find(buf).is_some() || finders.agy_view_file.find(buf).is_some();
        let has_skill_md = finders.codex_skill_md.find(buf).is_some();
        let has_user_input = finders.agy_user_input.find(buf).is_some();
        let has_call_mcp = finders.agy_call_mcp.find(buf).is_some();
        let has_eager_mcp = finders.agy_mcp_prefix.find(buf).is_some();
        if !((has_read && has_skill_md) || has_user_input || has_call_mcp || has_eager_mcp) {
            continue;
        }
        let Ok(line) = std::str::from_utf8(buf) else {
            continue;
        };
        let Ok(value) = serde_json::from_str::<serde_json::Value>(line) else {
            continue;
        };

        if value.get("type").and_then(|t| t.as_str()) == Some("USER_INPUT")
            && let Some(content) = value.get("content")
            && let Some(skill) = extract_slash_skill(content)
        {
            for root in &meta.roots {
                record_trigger(&mut triggers, AssetKind::Skill, &skill, root);
            }
        }

        if let Some(calls) = value.get("tool_calls").and_then(|c| c.as_array()) {
            for call in calls {
                let name = call.get("name").and_then(|n| n.as_str()).unwrap_or("");
                let args = call.get("args");
                if name == "read_file" || name == "view_file" {
                    let path = args.and_then(|a| {
                        a.get("Path")
                            .or_else(|| a.get("AbsolutePath"))
                            .or_else(|| a.get("path"))
                            .and_then(|v| v.as_str())
                    });
                    if let Some(p) = path {
                        for skill in skills_read(p) {
                            for root in &meta.roots {
                                record_trigger(&mut triggers, AssetKind::Skill, &skill, root);
                            }
                        }
                    }
                } else if name == "call_mcp_tool" {
                    let server = args.and_then(|a| {
                        a.get("ServerName")
                            .or_else(|| a.get("serverName"))
                            .or_else(|| a.get("server_name"))
                            .and_then(|v| v.as_str())
                    });
                    if let Some(server) = server
                        && !server.is_empty()
                    {
                        for root in &meta.roots {
                            record_trigger(&mut triggers, AssetKind::Mcp, server, root);
                        }
                    }
                } else if let Some(server) = antigravity_mcp_server(name, &meta.known_mcp) {
                    for root in &meta.roots {
                        record_trigger(&mut triggers, AssetKind::Mcp, &server, root);
                    }
                }
            }
        }
    }

    let ts = Timestamp(last_at);
    let projects = meta
        .roots
        .iter()
        .map(|root| (root.clone(), ts.clone()))
        .collect();
    let triggers = triggers
        .into_iter()
        .map(|((kind, name, project), count)| CachedTrigger {
            kind,
            name,
            project,
            count,
        })
        .collect();
    Some(FileOutcome {
        sessions_read: true,
        projects,
        triggers,
        min_at,
        saw_pre_cutoff,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mcp_tool_names_split_at_the_last_double_underscore() {
        assert_eq!(
            mcp_server("mcp__claude_ai_Claude_Docs__update"),
            Some("claude_ai_Claude_Docs")
        );
        assert_eq!(mcp_server("mcp__github__create_issue"), Some("github"));
        assert_eq!(mcp_server("Read"), None);
    }

    #[test]
    fn finds_skills_read_by_a_command() {
        let text = "cat /Users/me/.agents/skills/tdd/SKILL.md && cat ~/.codex/plugins/cache/x/skills/pdf/SKILL.md";
        let found: Vec<String> = skills_read(text).into_iter().collect();
        assert_eq!(found, ["tdd"]);
    }

    #[test]
    fn quick_field_reads_plain_string_values() {
        let line = br#"{"timestamp":"2026-11-14T06:26:27.740Z","cwd":"/Users/me/p"}"#;
        let f_cwd = Finder::new(b"\"cwd\":\"");
        let f_missing = Finder::new(b"\"missing\":\"");
        assert_eq!(quick_field_bytes(line, &f_cwd), Some("/Users/me/p"));
        assert_eq!(quick_field_bytes(line, &f_missing), None);
    }

    #[test]
    fn usage_cache_roundtrip_matches_uncached_and_respects_racy_guard() {
        let base = std::env::temp_dir().join(format!("fangcun-usage-cache-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let home = base.join("home");
        let proj = home.join("proj");
        let sessions = home.join(".claude/projects/p");
        fs::create_dir_all(proj.join(".git")).unwrap();
        fs::create_dir_all(&sessions).unwrap();

        let now = Timestamp::now().0;
        let line = format!(
            r#"{{"timestamp":"{now}","cwd":"{}","message":{{"content":[{{"type":"tool_use","name":"Skill","input":{{"skill":"tdd"}}}},{{"type":"tool_use","name":"mcp__github__search","input":{{}}}}]}}}}"#,
            proj.display()
        );
        let file = sessions.join("s1.jsonl");
        fs::write(&file, format!("{line}\n")).unwrap();

        let adapters = AdapterRegistry::builtin().unwrap();
        let uncached = collect_usage(&adapters, &home, USAGE_WINDOW_DAYS);
        assert_eq!(uncached.sessions_read, 1);
        assert_eq!(
            uncached
                .projects_using(&ToolId::from(ToolId::CLAUDE_CODE), AssetKind::Skill, "tdd")
                .get(&proj),
            Some(&1)
        );
        assert_eq!(
            uncached
                .projects_using(&ToolId::from(ToolId::CLAUDE_CODE), AssetKind::Mcp, "github")
                .get(&proj),
            Some(&1)
        );

        // 刚写的文件处于 2 秒 racy 窗口内，缓存后立即修改内容也能立即读到新触发。
        let cache = UsageCache::new();
        let first = collect_usage_with_cache(&adapters, &home, USAGE_WINDOW_DAYS, Some(&cache));
        assert_eq!(first.by_asset, uncached.by_asset);
        fs::write(&file, format!("{line}\n{line}\n")).unwrap();
        let second = collect_usage_with_cache(&adapters, &home, USAGE_WINDOW_DAYS, Some(&cache));
        assert_eq!(
            second
                .projects_using(&ToolId::from(ToolId::CLAUDE_CODE), AssetKind::Skill, "tdd")
                .get(&proj),
            Some(&2)
        );

        // 手动回填一个已过 racy 窗口的缓存并持久化再读回，结果与未缓存完全一致。
        let stamp = FileStamp::from_meta(&fs::metadata(&file).unwrap()).unwrap();
        let old_stamp = FileStamp {
            mtime_secs: stamp.mtime_secs - 10,
            ..stamp
        };
        let cache_file = base.join("state/usage-cache.json");
        cache.entries.lock().unwrap().insert(
            file.clone(),
            CachedSession {
                stamp: old_stamp,
                tool: ToolId::from(ToolId::CLAUDE_CODE),
                format: 0,
                min_at: now.clone(),
                sessions_read: true,
                projects: vec![(proj.clone(), Timestamp(now))],
                triggers: vec![CachedTrigger {
                    kind: AssetKind::Skill,
                    name: "tdd".to_owned(),
                    project: proj.clone(),
                    count: 2,
                }],
            },
        );
        cache.save(&cache_file, &home);
        assert!(cache_file.is_file());
        let reloaded = UsageCache::new();
        reloaded.load_if_present(&cache_file, &home);
        assert_eq!(reloaded.snapshot().len(), 1);
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn antigravity_mcp_server_handles_single_underscore_and_known_names() {
        let known: BTreeSet<String> = ["my_custom_srv".to_owned(), "github".to_owned()]
            .into_iter()
            .collect();
        assert_eq!(
            antigravity_mcp_server("mcp_github_create_issue", &known).as_deref(),
            Some("github")
        );
        assert_eq!(
            antigravity_mcp_server("mcp_my_custom_srv_run_query", &known).as_deref(),
            Some("my_custom_srv")
        );
        assert_eq!(
            antigravity_mcp_server("mcp_unknown_do_work", &known).as_deref(),
            Some("unknown")
        );
        assert_eq!(antigravity_mcp_server("read_file", &known), None);
    }

    #[test]
    fn file_uri_decodes_spaces() {
        assert_eq!(
            file_uri_to_path("file:///Users/me/my%20repo").as_deref(),
            Some("/Users/me/my repo")
        );
    }

    #[test]
    fn antigravity_sqlite_and_transcript_usage_scan_and_cache() {
        let base = std::env::temp_dir().join(format!("fangcun-agy-usage-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let home = base.join("home");
        let proj = home.join("code/demo");
        fs::create_dir_all(proj.join(".git")).unwrap();
        let agy_dir = home.join(".gemini/antigravity");
        let config_dir = home.join(".gemini/config");
        fs::create_dir_all(&agy_dir).unwrap();
        fs::create_dir_all(&config_dir).unwrap();

        // 全局 mcp_config.json 声明带下划线的服务名 my_sql_srv，验证单下划线精确拆分。
        fs::write(
            config_dir.join("mcp_config.json"),
            r#"{"mcpServers":{"my_sql_srv":{"command":"node"},"context7":{"command":"npx"}}}"#,
        )
        .unwrap();

        let now = Timestamp::now().0;
        let conv_id = "conv-1234";
        let db = rusqlite::Connection::open(agy_dir.join("conversation_summaries.db")).unwrap();
        db.execute(
            "CREATE TABLE conversation_summaries (conversation_id TEXT PRIMARY KEY, last_modified_time TEXT, workspace_uris TEXT)",
            [],
        )
        .unwrap();
        let uris = serde_json::json!([format!("file://{}", proj.display())]).to_string();
        db.execute(
            "INSERT INTO conversation_summaries (conversation_id, last_modified_time, workspace_uris) VALUES (?1, ?2, ?3)",
            rusqlite::params![conv_id, now, uris],
        )
        .unwrap();
        drop(db);

        let log_dir = agy_dir
            .join("brain")
            .join(conv_id)
            .join(".system_generated/logs");
        fs::create_dir_all(&log_dir).unwrap();
        let transcript = log_dir.join("transcript.jsonl");
        let lines = [
            serde_json::json!({
                "type": "USER_INPUT",
                "created_at": now,
                "content": "/grill-me review architecture"
            }),
            serde_json::json!({
                "type": "PLANNER_RESPONSE",
                "created_at": now,
                "tool_calls": [
                    { "name": "read_file", "args": { "Path": format!("{}/.agents/skills/tdd/SKILL.md", proj.display()) } },
                    { "name": "view_file", "args": { "AbsolutePath": format!("{}/.gemini/config/skills/tdd/SKILL.md", home.display()) } },
                    { "name": "call_mcp_tool", "args": { "ServerName": "context7", "ToolName": "query" } },
                    { "name": "mcp_my_sql_srv_run_query", "args": {} }
                ]
            }),
        ];
        let text: Vec<String> = lines.iter().map(|v| v.to_string()).collect();
        fs::write(&transcript, format!("{}\n", text.join("\n"))).unwrap();

        let adapters = AdapterRegistry::builtin().unwrap();
        let agy = ToolId::from(ToolId::ANTIGRAVITY);
        let cache = UsageCache::new();
        let stats = collect_usage_with_cache(&adapters, &home, USAGE_WINDOW_DAYS, Some(&cache));
        assert_eq!(stats.sessions_read, 1);
        assert!(stats.projects.contains_key(&proj));
        assert_eq!(
            stats
                .projects_using(&agy, AssetKind::Skill, "tdd")
                .get(&proj),
            Some(&2)
        );
        assert_eq!(
            stats
                .projects_using(&agy, AssetKind::Skill, "grill-me")
                .get(&proj),
            Some(&1)
        );
        assert_eq!(
            stats
                .projects_using(&agy, AssetKind::Mcp, "context7")
                .get(&proj),
            Some(&1)
        );
        assert_eq!(
            stats
                .projects_using(&agy, AssetKind::Mcp, "my_sql_srv")
                .get(&proj),
            Some(&1)
        );
        // 只读打开 SQLite 不得生成 -wal / -shm 副文件。
        assert!(!agy_dir.join("conversation_summaries.db-wal").exists());
        let _ = fs::remove_dir_all(&base);
    }
}
