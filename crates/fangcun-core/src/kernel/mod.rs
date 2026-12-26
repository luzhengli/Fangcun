//! 内核门面。桌面外壳和命令行只调这里，不直接碰下面的模块。
//!
//! 一个用例一个方法。分两组：
//!
//! - **只读用例**：M0 的全部内容。任何访问方式下都能调。
//! - **写入用例**：一律先返回 [`ChangePlan`]，由 [`Kernel::apply`] 落盘。
//!   内核以 [`Access::ReadOnly`] 打开时，这一组直接返回 [`Error::ReadOnly`]。
//!   计划的动作留在内核里，界面和命令行拿回来的只是编号、标题和每一行（M1-04）。
//!
//! 内核是同步的，不依赖异步运行时。桌面外壳在阻塞线程里调它。

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex, RwLock};

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::adapter::{Adapter, AdapterRegistry, ToolInfo};
use crate::global::GlobalOverview;
use crate::journal::{
    FileOp, Journal, Record, RecordFile, RecordFilter, RecordKind, RecordStatus, Trigger,
};
use crate::library::Library;
use crate::library::content::DirHashCache;
use crate::library::source::Sources;
use crate::manifest::Lock;
use crate::materializer::ledger::Adopted;
use crate::materializer::{
    Applied, ApplyContext, ChangePlan, PlanBuilder, SnapshotScope, WriteScope,
};
use crate::model::{AssetState, ProjectId, SnapshotId, Timestamp, ToolId};
use crate::paths::FangcunHome;
use crate::process_lock::{self, WriteLock};
use crate::resolver::{EffectiveContext, Explanation};
use crate::scanner::fsutil::display_path;
use crate::scanner::{CheckupReport, Collected, Reach, Scan, ScanOptions, UsageCache};
use crate::settings::SettingsIssue;
use crate::{Error, Result};

mod drift;
mod item_state;
mod library_ops;
mod pending;
pub use crate::materializer::secret_migrate::{SecretFindingItem, SecretRefOverride};
pub use library_ops::{
    AssetHit, CustomMcpInput, GlobalRemoveScope, HitOrigin, LocalDirScan, LocalDirSkill,
    LocalSourceInfo,
};
mod upstream;
pub use upstream::{Updatable, UpdateBlock, UpstreamReport};
mod library_view;
mod manifest_view;
pub use library_view::{
    LibraryOverview, LibraryRow, LibraryStatus, LibraryVersion, SourceCount, SourceGroup,
    VersionTag, VersionUser,
};
pub use manifest_view::{ManifestFile, ManifestRow, ManifestSection, ManifestView};

/// 内存里最多留多少份没应用的计划。
const PENDING_LIMIT: usize = 64;

/// 内核的访问方式。默认可写；设置里开了只读模式或命令行加了 `--read-only` 时只读（7.5）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Access {
    /// 不写方寸目录以外的任何文件。`~/.fangcun/journal` 照写，记体检（D-15）。
    ReadOnly,
    /// 写入范围见 [`WriteScope`]。
    ReadWrite,
}

/// 侧栏五个导航项旁的数字。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Overview {
    pub projects: u32,
    pub library: u32,
    pub bundles: u32,
    pub global: u32,
    /// 活动页的待处理数，与菜单栏角标一致。
    pub pending: u32,
}

/// 侧栏里的一个项目。
///
/// M0 没有登记：项目是近 30 天会话记录里出现过的工作目录，归到 git 根目录。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ProjectSummary {
    /// 项目根目录的绝对路径。
    pub id: ProjectId,
    pub name: String,
    /// 用 `~` 写的路径。
    pub path: String,
    /// 状态点。M0 没有受管的资产，为空时用灰点。
    pub state: Option<AssetState>,
    pub last_seen: Option<Timestamp>,
    pub sessions: u32,
    pub tools: Vec<ToolId>,
    /// 已登记（F3）。侧栏按它分「已登记项目」「近 30 天的项目」两组（D-28）。
    pub registered: bool,
    /// 项目目录已经不在了（移走或删除）。不显示状态，不计入项目总数，可以取消接入。
    pub missing: bool,
    /// 本项目当前待处理的本地修改与可更新数量（QA-06）。
    pub pending: u32,
}

/// 受限只读观测文件内容（§6.1 #14，严限适配器白名单、<=64KB、脱敏）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ObservedContent {
    pub path: String,
    pub content: String,
    pub truncated: bool,
    pub redacted_count: u32,
}

/// `fangcun status`：当前项目的同步状态与漂移。
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ProjectStatus {
    pub has_manifest: bool,
    pub drifted: Vec<String>,
    pub updatable: Vec<String>,
}

/// `fangcun secret ls` 的一行：一个密钥存没存、谁在用。没有值。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct SecretInfo {
    pub name: String,
    /// 钥匙串里有。
    pub stored: bool,
    pub used_by: Vec<SecretUse>,
}

/// 哪个项目的哪个服务、哪个变量引用了它。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct SecretUse {
    pub project: ProjectId,
    pub project_name: String,
    pub server: String,
    pub var: String,
}

#[derive(Debug, Clone)]
struct CachedScan {
    scan: Arc<Scan>,
    report: Arc<CheckupReport>,
    recorded: bool,
}

/// 进程级内核世代计数（B16）：每次打开/重开内核递增，保证旧内核的计划编号绝不命中新内核。
static NEXT_KERNEL_GEN: AtomicU32 = AtomicU32::new(1);

#[derive(Debug)]
pub struct Kernel {
    home: FangcunHome,
    adapters: AdapterRegistry,
    access: Access,
    user_home: PathBuf,
    origin: Trigger,
    extra_projects: Vec<PathBuf>,
    /// 检测工具时找命令的目录；空时用 `PATH` 加常见位置。测试换掉，不依赖本机装了什么。
    command_dirs: Option<Vec<PathBuf>>,
    /// 最近一次扫描与诊断报告（读多写少，重扫期间不阻塞并发读）。
    scan: RwLock<Option<CachedScan>>,
    /// 串行化冷扫描与重扫构建，不与 `scan` 写锁同时持有整个扫描周期。
    scan_build: Mutex<()>,
    /// 近 30 天会话日志解析缓存（按 mtime+size 校验）。
    usage_cache: UsageCache,
    /// 跨扫描、漂移检测与同步复用的目录内容哈希缓存（stat-tree 校验 + 2s racy 保护）。
    dir_hashes: Arc<DirHashCache>,
    /// 后台文件监听维护的内存漂移缓存。
    drift_cache: RwLock<drift::DriftCache>,
    /// 串行化漂移刷新，避免并发冷启动重复记待处理记录。
    drift_refresh: Mutex<()>,
    /// 串行化写入事务（B16）：覆盖范围检查、状态核对、快照、钥匙串与落盘。
    apply_lock: Mutex<()>,
    /// 等别的进程放开写锁（`process_lock`）的上限。
    lock_timeout: std::time::Duration,
    /// 打开时设置文件读不出来：这时内核按只读方式打开。
    settings_issue: Option<SettingsIssue>,
    /// 已登记项目清单与锁文件的内容指纹缓存，供聚焦校准精确感知同秒编辑与删除（N02）。
    manifest_stamps: RwLock<BTreeMap<PathBuf, [Option<crate::model::ContentHash>; 2]>>,
    /// 文件监听器是否已启动。
    watcher_active: AtomicBool,
    journal: Journal,
    /// 换掉 GitHub 的地址，测试用本地裸仓库。
    github_base: Option<String>,
    /// 出了还没应用的计划，按带世代的编号。
    pending: Mutex<BTreeMap<u32, ChangePlan>>,
    generation: u32,
    next_plan: AtomicU32,
    /// 密钥的存放处（F6、M1-17）：本机是钥匙串，测试换成内存里的。
    secrets: Arc<dyn crate::secrets::SecretStore>,
}

/// 本机是钥匙串；内核自己的测试一律用内存里的，不碰真实的钥匙串。
fn default_secrets() -> Arc<dyn crate::secrets::SecretStore> {
    #[cfg(test)]
    {
        Arc::new(crate::secrets::MemoryStore::default())
    }
    #[cfg(not(test))]
    {
        crate::secrets::default_store()
    }
}

impl Kernel {
    /// 按默认位置打开。只算路径、读适配器，不创建任何目录，也不扫描。
    pub fn open(access: Access) -> Result<Self> {
        Self::with_home(FangcunHome::locate()?, access)
    }

    /// 按设置打开：`~/.fangcun/settings.toml` 里开了只读模式，或 `force_read_only`
    /// （命令行的 `--read-only`）时只读，否则可写（7.5）。只读文件，不创建目录。
    pub fn open_configured(force_read_only: bool) -> Result<Self> {
        Self::open_home_configured(FangcunHome::locate()?, force_read_only)
    }

    /// 同 [`Kernel::open_configured`]，方寸目录由调用方给。
    ///
    /// 设置文件读不出来时不报错：说不清用户有没有开只读，就按只读打开，
    /// 原因从 [`Kernel::settings_issue`] 查。
    pub fn open_home_configured(home: FangcunHome, force_read_only: bool) -> Result<Self> {
        let (read_only, issue) = match crate::settings::Settings::load_checked(&home) {
            Ok(settings) => (force_read_only || settings.read_only, None),
            Err(issue) => (true, Some(issue)),
        };
        let access = if read_only {
            Access::ReadOnly
        } else {
            Access::ReadWrite
        };
        let mut kernel = Self::with_home(home, access)?;
        kernel.settings_issue = issue;
        Ok(kernel)
    }

    pub fn with_home(home: FangcunHome, access: Access) -> Result<Self> {
        let adapters = AdapterRegistry::load(&home)?;
        let user_home = std::env::home_dir().ok_or(Error::NoHomeDir)?;
        let journal = Journal::open(&home);
        Ok(Self {
            home,
            adapters,
            access,
            user_home,
            origin: Trigger::Desktop,
            extra_projects: Vec::new(),
            command_dirs: None,
            scan: RwLock::new(None),
            scan_build: Mutex::new(()),
            usage_cache: UsageCache::new(),
            dir_hashes: Arc::new(DirHashCache::new()),
            drift_cache: RwLock::new(drift::DriftCache::default()),
            drift_refresh: Mutex::new(()),
            apply_lock: Mutex::new(()),
            lock_timeout: process_lock::DEFAULT_TIMEOUT,
            settings_issue: None,
            manifest_stamps: RwLock::new(BTreeMap::new()),
            watcher_active: AtomicBool::new(false),
            journal,
            github_base: None,
            pending: Mutex::new(BTreeMap::new()),
            generation: NEXT_KERNEL_GEN.fetch_add(1, Ordering::Relaxed),
            next_plan: AtomicU32::new(1),
            secrets: default_secrets(),
        })
    }

    /// 换一个用户主目录。测试和回归样例用它指向样例目录。
    #[must_use]
    pub fn with_user_home(mut self, user_home: impl Into<PathBuf>) -> Self {
        self.user_home = user_home.into();
        self
    }

    /// 记录里的触发方。命令行用 [`Trigger::Cli`]。
    #[must_use]
    pub fn with_origin(mut self, origin: Trigger) -> Self {
        self.origin = origin;
        self
    }

    /// 额外要扫的项目目录，例如命令行的当前目录。
    #[must_use]
    pub fn with_project(mut self, root: impl Into<PathBuf>) -> Self {
        self.extra_projects.push(root.into());
        self
    }

    /// 换掉检测工具时找命令的目录（默认 `PATH`、`/opt/homebrew/bin`、`/usr/local/bin`、`~/.local/bin`）。
    #[must_use]
    pub fn with_command_dirs(mut self, dirs: Vec<PathBuf>) -> Self {
        self.command_dirs = Some(dirs);
        self
    }

    /// 换掉密钥的存放处。测试用 [`crate::secrets::MemoryStore`]，不碰真实的钥匙串。
    #[must_use]
    pub fn with_secret_store(mut self, store: Arc<dyn crate::secrets::SecretStore>) -> Self {
        self.secrets = store;
        self
    }

    /// 换掉跨进程写锁的等待上限（默认 10 秒）。
    #[must_use]
    pub fn with_lock_timeout(mut self, timeout: std::time::Duration) -> Self {
        self.lock_timeout = timeout;
        self
    }

    /// 换掉 GitHub 的地址。测试用 `file://` 指向本地的裸仓库。
    #[must_use]
    pub fn with_github_base(mut self, base: impl Into<String>) -> Self {
        self.github_base = Some(base.into());
        self
    }

    /// 一个用例一份：同一个仓库在这一轮里只拉一次（B17 传递只读权限，N01 传递用户主目录做本地来源边界复核）。
    fn sources(&self) -> Sources {
        let mut sources = Sources::open(&self.home)
            .fetching_once()
            .with_user_home(self.user_home.clone());
        if self.access == Access::ReadOnly {
            sources = sources.read_only();
        }
        match &self.github_base {
            Some(base) => sources.with_github_base(base.clone()),
            None => sources,
        }
    }

    /// 干跑预览用：拉取远端/读取本地来源时不往资产库 `objects/` 或 `index.sqlite` 落盘，
    /// 由调用方把延迟入库任务挂进 `PlanBuilder` 在 `apply` 时执行（QA-02）。
    pub(crate) fn sources_preview(&self) -> Sources {
        self.sources().deferring_ingests()
    }

    /// 写入用例只对已登记的项目出计划，免得解析了半天，应用时才发现不在写入范围里。
    ///
    /// 带合法 `fangcun.toml`、还没登记的项目（刚克隆下来的）在这里自动登记（F3）。
    /// 只读模式下不写登记表，只当它已登记。
    fn require_registered(&self, project_root: &Path) -> Result<()> {
        if self.is_registered(project_root)? {
            return Ok(());
        }
        if !self.can_auto_register(project_root)? {
            return Err(self.not_registered(project_root));
        }
        if self.access == Access::ReadWrite {
            let _lock = self.write_lock()?;
            crate::registry::register_found(&self.home, &[project_root.to_path_buf()])?;
        }
        Ok(())
    }

    /// 刚克隆下来、带清单还没登记的项目在这里登记（F3）。只登记，不出同步计划，所以不读密钥、
    /// 不联网。已经登记的什么都不做，登记不了的返回原因；只读模式下不写登记表。
    pub fn register_cloned_project(&self, project_root: &Path) -> Result<()> {
        self.require_registered(project_root)
    }

    fn is_registered(&self, project_root: &Path) -> Result<bool> {
        Ok(crate::registry::contains(
            &crate::registry::load(&self.home)?,
            project_root,
        ))
    }

    fn not_registered(&self, project_root: &Path) -> Error {
        Error::NotFound(format!(
            "{} 还没接入。先运行 fangcun init",
            display_path(project_root, &self.user_home)
        ))
    }

    /// 有清单、清单读得懂，不是主目录或工具配置目录，也没有被取消接入过。
    /// 清单写坏时返回解析错误。
    fn can_auto_register(&self, root: &Path) -> Result<bool> {
        if !root.join(crate::paths::MANIFEST_FILE).is_file() || self.is_reserved_dir(root) {
            return Ok(false);
        }
        let ignored = crate::registry::load_ignored(&self.home)?;
        if crate::registry::is_ignored(&ignored, root) {
            return Ok(false);
        }
        Ok(crate::manifest::project_basics(root)?.is_some())
    }

    /// `/`、用户主目录、`~/.fangcun` 和工具配置目录不能当项目（B03）。
    fn is_reserved_dir(&self, root: &Path) -> bool {
        let canon = crate::scanner::fsutil::canonical(root);
        canon == Path::new("/")
            || canon == crate::scanner::fsutil::canonical(&self.user_home)
            || canon == crate::scanner::fsutil::canonical(self.home.root())
            || crate::materializer::scope::is_tool_config_dir(root, &self.user_home)
    }

    /// 跨进程写锁（C-07）：读改写用户文件或方寸自己的文件时拿着。
    fn write_lock(&self) -> Result<WriteLock> {
        process_lock::acquire(&self.home, self.lock_timeout)
    }

    pub fn home(&self) -> &FangcunHome {
        &self.home
    }

    pub fn access(&self) -> Access {
        self.access
    }

    fn require_write(&self, use_case: &'static str) -> Result<()> {
        match self.access {
            Access::ReadWrite => Ok(()),
            Access::ReadOnly => Err(Error::ReadOnly(use_case)),
        }
    }

    /// 出一份计划：带世代唯一编号（B16）、规范展示路径与脱敏预览后留在内核里等 [`Kernel::apply`]。
    pub(crate) fn issue(&self, builder: PlanBuilder) -> ChangePlan {
        let seq = self.next_plan.fetch_add(1, Ordering::Relaxed) & 0xFFFF;
        let epoch = (self.generation & 0x7FFF).max(1);
        let id = (epoch << 16) | seq;
        let mut plan = builder.build(id);
        crate::materializer::prepare_plan_for_ipc(&mut plan, &self.home, &self.user_home);
        if let Ok(mut pending) = self.pending.lock() {
            pending.insert(id, plan.clone());
            // 界面每次预览都出一份新计划，只留最近的，旧的应用时会报「计划不存在」，重新预览即可。
            while pending.len() > PENDING_LIMIT {
                pending.pop_first();
            }
        }
        plan
    }

    /// 现在的写入范围：方寸目录、已登记的项目、完整支持的工具在主目录下的全局位置。
    fn write_scope(&self) -> Result<WriteScope> {
        let registered = crate::registry::load(&self.home)?;
        Ok(WriteScope::new(
            self.home.root(),
            &self.user_home,
            &self.adapters,
            registered.into_iter().map(|p| p.path),
        ))
    }

    fn adapter(&self, tool: &ToolId) -> Result<&Adapter> {
        self.adapters
            .get(tool)
            .ok_or_else(|| Error::UnknownTool(tool.0.clone()))
    }

    /// 标记后台文件监听器是否在线。桌面外壳启动 `Watcher` 后置为 `true`，
    /// 热读路径直接复用内存漂移缓存；CLI 或无监听环境下保持 `false`。
    pub fn set_watcher_active(&self, active: bool) {
        self.watcher_active.store(active, Ordering::Release);
        if !active {
            self.invalidate_drift_cache();
        }
    }

    /// 启动时后台预热首次扫描，使窗口渲染完成时缓存已就绪。
    pub fn warmup_scan(&self) {
        let _ = self.scan();
    }

    /// 最近一次扫描。还没扫过就先扫一次。
    ///
    /// 桌面应用的第一次扫描就是启动时的体检，记一条；命令行的 `status`、`why` 顺带扫的不记，
    /// 只有 `doctor` 记。
    fn scan(&self) -> Arc<Scan> {
        self.scan_and_record(self.origin != Trigger::Cli).0
    }

    fn scan_and_record(&self, record: bool) -> (Arc<Scan>, Arc<CheckupReport>) {
        // 快路径：共享读锁，所有并发读查询不互相阻塞，也不被后台重扫阻塞。
        {
            let guard = self
                .scan
                .read()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            if let Some(cached) = guard.as_ref()
                && (!record || cached.recorded)
            {
                return (Arc::clone(&cached.scan), Arc::clone(&cached.report));
            }
        }
        // 慢路径：仅冷启动或 CLI 补记体检时串行化构建。
        let _build = self
            .scan_build
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        {
            let guard = self
                .scan
                .read()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            if let Some(cached) = guard.as_ref() {
                if !record || cached.recorded {
                    return (Arc::clone(&cached.scan), Arc::clone(&cached.report));
                }
                // 命令行先跑了别的查询、再 `doctor` 时，补记这一次扫描。
                let scan = Arc::clone(&cached.scan);
                let report = Arc::clone(&cached.report);
                drop(guard);
                self.record_checkup(&scan, &report);
                let mut write = self
                    .scan
                    .write()
                    .unwrap_or_else(std::sync::PoisonError::into_inner);
                if let Some(c) = write.as_mut() {
                    c.recorded = true;
                }
                return (scan, report);
            }
        }
        let cached = self.build_scan(record);
        let out = (Arc::clone(&cached.scan), Arc::clone(&cached.report));
        *self
            .scan
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(cached);
        out
    }

    fn rescan_inner(&self) -> (Arc<Scan>, Arc<CheckupReport>) {
        // 在 `scan` 读锁外完成构建，只在最后纳秒级替换指针，重扫期间不阻塞并发读。
        let _build = self
            .scan_build
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let cached = self.build_scan(true);
        let out = (Arc::clone(&cached.scan), Arc::clone(&cached.report));
        *self
            .scan
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(cached);
        self.invalidate_drift_cache();
        out
    }

    /// 静默增量刷新内存扫描缓存（QA-05）：复用既有 30 天会话统计，重扫项目/全局配置与锁，
    /// 写时复制替换 `Arc<Scan>`，绝不写 `Checkup` 活动记录，也不阻塞并发读。
    pub(crate) fn refresh_scan_silently(&self) {
        let _build = self
            .scan_build
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let prev = {
            let guard = self
                .scan
                .read()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            guard
                .as_ref()
                .map(|c| (Arc::clone(&c.scan), c.recorded, c.report.since.clone()))
        };
        let Some((prev_scan, recorded, since)) = prev else {
            // 尚未冷扫描过时无需提前扫，下一次查询自然读取最新磁盘状态。
            return;
        };
        let registered = crate::registry::load(&self.home).unwrap_or_default();
        let options = ScanOptions {
            project_roots: self.scan_roots(&registered),
        };
        let scan = Arc::new(crate::scanner::refresh_scan(
            &self.adapters,
            &self.user_home,
            &options,
            prev_scan.usage.clone(),
            Arc::clone(&self.dir_hashes),
        ));
        let mut report = self.diagnose(&scan);
        report.since = since;
        let report = Arc::new(report);
        *self
            .scan
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(CachedScan {
            scan,
            report,
            recorded,
        });
    }

    /// 扫一次全盘，`record` 时记一条体检记录。调用方持有 `scan_build` 锁。
    fn build_scan(&self, record: bool) -> CachedScan {
        // 登记表读不了时照常扫描，只是少了近 30 天没用过的已登记项目。
        let registered = crate::registry::load(&self.home).unwrap_or_default();
        let options = ScanOptions {
            project_roots: self.scan_roots(&registered),
        };
        let usage_cache_file = self.home.state_dir().join("usage-cache.json");
        self.usage_cache
            .load_if_present(&usage_cache_file, &self.user_home);
        let scan = Arc::new(crate::scanner::scan_with_caches(
            &self.adapters,
            &self.user_home,
            &options,
            Some(&self.usage_cache),
            Arc::clone(&self.dir_hashes),
        ));
        // 仅在可写模式且 `~/.fangcun/state` 目录已存在时落盘缓存，避免冷启动零点击在空目录下新建 `state/`。
        if self.access == Access::ReadWrite && self.home.state_dir().is_dir() {
            self.usage_cache.save(&usage_cache_file, &self.user_home);
        }
        self.register_found(&scan, &registered);
        self.record_manifest_stamps();
        let mut report = self.diagnose(&scan);
        report.since = self.journal.read_snapshot().ok().and_then(|snapshot| {
            snapshot
                .records
                .iter()
                .find(|r| r.kind == RecordKind::Checkup)
                .map(|r| r.id.clone())
        });
        if record {
            report.since = Some(self.record_checkup(&scan, &report));
        }
        let report = Arc::new(report);
        CachedScan {
            scan,
            report,
            recorded: record,
        }
    }

    /// 带 `fangcun.toml` 的仓库一经发现就自动登记（F3）。只读模式、工具配置目录（B03）或已在 `[[ignored]]` 的不登记。
    fn register_found(&self, scan: &Scan, registered: &[crate::registry::RegisteredProject]) {
        if self.access != Access::ReadWrite {
            return;
        }
        let ignored = crate::registry::load_ignored(&self.home).unwrap_or_default();
        let found: Vec<PathBuf> = scan
            .projects
            .iter()
            .filter(|p| p.root.join(crate::paths::MANIFEST_FILE).is_file())
            .filter(|p| !crate::materializer::scope::is_tool_config_dir(&p.root, &self.user_home))
            .filter(|p| !crate::registry::contains(registered, &p.root))
            .filter(|p| !crate::registry::is_ignored(&ignored, &p.root))
            .map(|p| p.root.clone())
            .collect();
        // 写不进 `~/.fangcun` 时不登记，下次扫描再试。
        let _ = crate::registry::register_found(&self.home, &found);
    }

    /// 记一条体检记录，返回它的编号。
    fn record_checkup(&self, scan: &Scan, report: &CheckupReport) -> String {
        let record = self.checkup_record(scan, report);
        let id = record.id.clone();
        // 写不进 `~/.fangcun` 时记录留在内存里，体检照常。
        let _ = self.journal.record(record);
        id
    }

    fn checkup_record(&self, scan: &Scan, report: &CheckupReport) -> Record {
        // 以前运行留下过体检记录，就不算首次。
        let first = !self.journal.has_kind(RecordKind::Checkup);
        let trigger = if first && self.origin == Trigger::Desktop {
            Trigger::FirstLaunch
        } else {
            self.origin
        };
        let title = format!(
            "{}：扫描 {} 个工具、{} 个项目目录",
            if first { "首次体检" } else { "体检" },
            report.tools_scanned,
            report.project_dirs_scanned
        );
        let mut files = Vec::new();
        for (tool, collected) in scan.global.iter().filter(|(t, _)| scan.tools.contains(t)) {
            let dirs: std::collections::BTreeSet<String> = collected
                .skills
                .iter()
                .filter_map(|s| s.dir.parent().map(|p| display_path(p, &scan.home)))
                .chain(
                    collected
                        .mcp
                        .iter()
                        .map(|m| display_path(&m.file, &scan.home)),
                )
                .chain(
                    collected
                        .instructions
                        .iter()
                        .map(|i| display_path(&i.path, &scan.home)),
                )
                .collect();
            for dir in dirs {
                files.push(RecordFile {
                    op: FileOp::Read,
                    path: dir,
                    note: Some(scan.tool_name(tool).to_owned()),
                });
            }
        }
        let pending = pending::pending_of(&self.live_report(scan, report)).count();
        Record {
            // 同一秒里可能重扫，编号加上已有记录的条数，保证唯一。
            id: format!("checkup-{}-{}", scan.scanned_at.0, self.journal.count()),
            at: scan.scanned_at.clone(),
            kind: RecordKind::Checkup,
            title,
            project: None,
            project_label: "全局层".to_owned(),
            trigger,
            snapshot: None,
            snapshots: Vec::new(),
            reverts: None,
            status: RecordStatus::ReadOnly,
            summary: format!(
                "只读扫描，未改动任何文件。发现 {} 项资产、{} 条待处理，读了近 30 天的 {} 份会话记录。",
                report.assets_found, pending, report.sessions_read
            ),
            files,
            command: Some("fangcun doctor".to_owned()),
            output: Some(format!("{pending} 条发现 · 只读")),
            subject: None,
            finding: None,
            irrevocable_reason: None,
            revert_hint: None,
        }
    }

    /// 每个工具在这个项目读到的 skill 与 MCP 名字（全局层加项目层，停用的也算），
    /// 同步时展开 `[disable]` 的通配用（7.4）。
    fn visible_names(
        &self,
        root: &Path,
        tools: &[ToolId],
    ) -> BTreeMap<ToolId, crate::materializer::sync::Visible> {
        let scan = self.scan();
        let mut out = BTreeMap::new();
        for tool in tools {
            let Ok(project) = self.project_collected(&scan, root, tool) else {
                continue;
            };
            let empty = Collected::default();
            let global = scan.global.get(tool).unwrap_or(&empty);
            let mut skills: Vec<String> = global
                .skills
                .iter()
                .chain(project.skills.iter())
                .map(|s| s.name.clone())
                .collect();
            let mut mcp: Vec<String> = global
                .mcp
                .iter()
                .chain(project.mcp.iter())
                .map(|m| m.name.clone())
                .collect();
            skills.sort();
            skills.dedup();
            mcp.sort();
            mcp.dedup();
            out.insert(
                tool.clone(),
                crate::materializer::sync::Visible { skills, mcp },
            );
        }
        out
    }

    fn project_collected(&self, scan: &Scan, root: &Path, tool: &ToolId) -> Result<Collected> {
        if let Some(found) = scan.project_items.get(root).and_then(|p| p.get(tool)) {
            return Ok(found.clone());
        }
        let adapter = self.adapter(tool)?;
        Ok(crate::scanner::collect(
            adapter,
            &scan.home,
            Reach::Project(root),
            &scan.locks,
        ))
    }

    // ───────────── 只读用例（M0） ─────────────

    /// 活动记录文件里读不出来、被跳过的行数。
    pub fn journal_skipped_lines(&self) -> Result<u32> {
        let skipped = self.journal.skipped_lines()?;
        Ok(u32::try_from(skipped).unwrap_or(u32::MAX))
    }

    /// 设置文件有问题时的说明（路径和行号，不含内容）。有问题时内核是只读的。
    pub fn settings_issue(&self) -> Option<&SettingsIssue> {
        self.settings_issue.as_ref()
    }

    /// 设置页（6.1、M1-24）：读 `~/.fangcun/settings.toml`，没有时是默认值。
    pub fn settings(&self) -> Result<crate::settings::SettingsForm> {
        Ok((&crate::settings::Settings::load(&self.home)?).into())
    }

    /// 设置页保存。只读模式下也能保存（不然关不掉）；只读开关要重开内核才生效，由外壳负责。
    pub fn save_settings(
        &self,
        form: &crate::settings::SettingsForm,
    ) -> Result<crate::settings::SettingsForm> {
        Ok((&crate::settings::Settings::save(&self.home, form)?).into())
    }

    /// 已知的工具，供目标工具分段控件使用。
    pub fn tools(&self) -> Vec<ToolInfo> {
        let detected = self.detected_tools();
        self.adapters
            .iter()
            .map(|adapter| ToolInfo {
                detected: detected.contains(&adapter.tool.id),
                ..adapter.tool.clone()
            })
            .collect()
    }

    /// `fangcun doctor`、体检报告页。用最近一次扫描，还没扫过就先扫。
    pub fn doctor(&self) -> Result<CheckupReport> {
        let (scan, report) = self.scan_and_record(true);
        Ok(self.live_report(&scan, &report))
    }

    /// 「重新体检」：重新扫描全盘，换掉缓存。
    pub fn rescan(&self) -> Result<CheckupReport> {
        let (scan, report) = self.rescan_inner();
        Ok(self.live_report(&scan, &report))
    }

    pub fn overview(&self) -> Result<Overview> {
        let (scan, report) = self.scan_and_record(self.origin != Trigger::Cli);
        let mut global = std::collections::BTreeSet::new();
        let full = scan
            .global
            .iter()
            .filter(|(tool, _)| scan.tools.contains(tool));
        for (_, collected) in full {
            for skill in &collected.skills {
                global.insert(format!("skill:{}", skill.name));
            }
            for entry in &collected.mcp {
                global.insert(format!("mcp:{}", entry.name));
            }
            for file in &collected.instructions {
                global.insert(format!("instruction:{}", file.real_path.display()));
            }
        }
        let library = self
            .library_overview()
            .map(|o| u32::try_from(o.rows.len()).unwrap_or(u32::MAX))
            .unwrap_or(0);
        Ok(Overview {
            projects: u32::try_from(scan.projects.iter().filter(|p| p.root.is_dir()).count())
                .unwrap_or(u32::MAX),
            library,
            bundles: 0,
            global: u32::try_from(global.len()).unwrap_or(u32::MAX),
            pending: pending::count_u32(
                pending::pending_of(&self.live_report(&scan, &report)).count(),
            ),
        })
    }

    pub fn projects(&self) -> Result<Vec<ProjectSummary>> {
        let (scan, report) = self.scan_and_record(self.origin != Trigger::Cli);
        let report = self.live_report(&scan, &report);
        let registered = crate::registry::load(&self.home)?;
        let drifts = self.ensure_drifts_for_read().unwrap_or_default();
        let upstream = upstream::UpstreamState::load(&self.home).unwrap_or_default();
        let library = (!upstream.entries.is_empty())
            .then(|| Library::open(&self.home).ok())
            .flatten();
        let mut locks = upstream::LockCache::default();
        Ok(scan
            .projects
            .iter()
            .map(|p| {
                let is_registered = crate::registry::contains(&registered, &p.root);
                let missing = !p.root.is_dir();
                let id = ProjectId(p.root.display().to_string());
                let pending = pending::count_u32(
                    pending::pending_of(&report)
                        .filter(|f| f.projects.contains(&id))
                        .count(),
                );
                let state = if is_registered && !missing {
                    let canon = crate::scanner::fsutil::canonical(&p.root);
                    let drift_count: usize = drifts
                        .iter()
                        .filter(|(proj, _)| crate::scanner::fsutil::canonical(proj) == canon)
                        .map(|(_, list)| list.len())
                        .sum();
                    let mut update_count = 0usize;
                    let mut script_changed = false;
                    if !upstream.entries.is_empty()
                        && let Ok(Some(lock)) = Lock::load(&p.root)
                    {
                        let names: Vec<String> = lock.skills.keys().cloned().collect();
                        locks.insert(&p.root, Some(lock));
                        for asset in &names {
                            if let Some(info) = self.update_info_with(
                                &p.root,
                                asset,
                                &upstream,
                                library.as_ref(),
                                &mut locks,
                            ) {
                                update_count += 1;
                                if info.scripts {
                                    script_changed = true;
                                }
                            }
                        }
                    }
                    if script_changed {
                        Some(AssetState::ScriptChanged)
                    } else if drift_count > 0 {
                        Some(AssetState::Drifted)
                    } else if update_count > 0 {
                        Some(AssetState::Updatable)
                    } else {
                        Some(AssetState::Synced)
                    }
                } else {
                    None
                };
                ProjectSummary {
                    id,
                    name: p.name.clone(),
                    path: display_path(&p.root, &scan.home),
                    state,
                    last_seen: p.last_seen.clone(),
                    sessions: p.sessions,
                    tools: p.tools.clone(),
                    registered: is_registered,
                    missing,
                    pending,
                }
            })
            .collect())
    }

    /// 记录所有已登记项目当前 `fangcun.toml` / `fangcun.lock` 的内容指纹（N02）。
    fn record_manifest_stamps(&self) {
        let registered = crate::registry::load(&self.home).unwrap_or_default();
        let mut map = BTreeMap::new();
        for reg in registered {
            let stamp = read_manifest_stamp(&reg.path);
            map.insert(crate::scanner::fsutil::canonical(&reg.path), stamp);
        }
        *self
            .manifest_stamps
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = map;
    }

    /// 窗口重新聚焦或外部编辑 `fangcun.toml`/`fangcun.lock` 后的快速校准（§6.1 #7、N02）。
    /// 按存在性与内容哈希指纹比对，精确检出同秒编辑与文件删除，避免 `mtime` 秒级误报。
    pub fn recheck_project(
        &self,
        project_root: Option<&Path>,
    ) -> Result<Vec<crate::watcher::KernelEvent>> {
        if let Some(root) = project_root {
            self.dir_hashes.invalidate_prefix(root);
        }
        self.invalidate_drift_cache();
        let mut events = self.refresh_drift()?;

        let registered = crate::registry::load(&self.home).unwrap_or_default();
        let mut manifest_changed: Vec<PathBuf> = Vec::new();
        {
            let mut stamps = self
                .manifest_stamps
                .write()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            for reg in &registered {
                let canon = crate::scanner::fsutil::canonical(&reg.path);
                if let Some(only) = project_root
                    && canon != crate::scanner::fsutil::canonical(only)
                {
                    continue;
                }
                let current = read_manifest_stamp(&reg.path);
                match stamps.get(&canon) {
                    Some(prev) if *prev != current => {
                        stamps.insert(canon, current);
                        manifest_changed.push(reg.path.clone());
                    }
                    None => {
                        stamps.insert(canon, current);
                    }
                    _ => {}
                }
            }
        }
        if !manifest_changed.is_empty() {
            self.refresh_scan_silently();
            for root in manifest_changed {
                events.push(crate::watcher::KernelEvent::ManifestChanged {
                    project: ProjectId(root.to_string_lossy().into_owned()),
                });
            }
        }
        Ok(events)
    }

    /// 受限只读查看 Hook / 插件 / 命令 / 子代理 / 规则 / 指令文件内容（§6.1 #14、B01、B05）。
    ///
    /// 安全护栏：
    /// - 校验 `project_root` 属于已知扫描/登记项目，且白名单路径解析后仍留在对应的可信根目录内，
    ///   拒绝任何目录或文件自身的软链逃逸（B01）；
    /// - 打开文件描述符后二次核验 `(dev, ino)` 与规范路径，缩小 TOCTOU 窗口；
    /// - 最多读取 64 KiB，超出部分安全截断；
    /// - 对 JSON/JSONC/TOML 结构化脱敏（含已知钥匙串密钥），无法可靠脱敏的配置文件拒绝返回（B05）。
    pub fn inspect_observed(
        &self,
        project_root: Option<&Path>,
        path: &Path,
    ) -> Result<ObservedContent> {
        use std::io::Read;

        const MAX_OBSERVED_BYTES: usize = 64 * 1024;

        // B01：校验调用方传入的 project_root 必须是已知项目，不盲信任意路径。
        let trusted_project = match project_root {
            Some(root) => Some(self.resolve_trusted_project(root)?),
            None => None,
        };

        let raw_str = path.to_string_lossy();
        let resolved = if let Some(rest) = raw_str.strip_prefix("~/") {
            self.user_home.join(rest)
        } else if path.is_absolute() {
            path.to_path_buf()
        } else if let Some(root) = trusted_project.as_deref() {
            root.join(path)
        } else {
            return Err(Error::Blocked(
                "相对路径必须指定所属项目根目录，不能读取任意文件".to_owned(),
            ));
        };

        if !resolved.is_file() {
            return Err(Error::NotFound(display_path(&resolved, &self.user_home)));
        }
        let canon_target = std::fs::canonicalize(&resolved).map_err(|source| Error::Io {
            path: resolved.clone(),
            source,
        })?;
        let pre_meta = std::fs::symlink_metadata(&canon_target).map_err(|source| Error::Io {
            path: canon_target.clone(),
            source,
        })?;
        if !pre_meta.is_file() {
            return Err(Error::Blocked("目标不是常规文件，已拒绝读取".to_owned()));
        }
        if !self.is_observed_whitelisted(&canon_target, trusted_project.as_deref()) {
            return Err(Error::Blocked(format!(
                "{} 不在方寸的只读观测白名单内，已拒绝读取",
                display_path(&resolved, &self.user_home)
            )));
        }

        let file = std::fs::File::open(&canon_target).map_err(|source| Error::Io {
            path: canon_target.clone(),
            source,
        })?;
        // B01：防校验与打开之间的路径替换（TOCTOU）。
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            let fd_meta = file.metadata().map_err(|source| Error::Io {
                path: canon_target.clone(),
                source,
            })?;
            if fd_meta.dev() != pre_meta.dev() || fd_meta.ino() != pre_meta.ino() {
                return Err(Error::Blocked(
                    "目标文件在读取瞬间发生变化，已中止读取".to_owned(),
                ));
            }
        }
        if std::fs::canonicalize(&resolved).ok().as_deref() != Some(canon_target.as_path()) {
            return Err(Error::Blocked(
                "目标路径在读取瞬间发生变化，已中止读取".to_owned(),
            ));
        }

        const MAX_STRUCTURED_READ_BYTES: usize = 1024 * 1024;
        let is_structured = matches!(
            canon_target
                .extension()
                .and_then(|e| e.to_str())
                .map(str::to_ascii_lowercase)
                .as_deref(),
            Some("json" | "jsonc" | "toml")
        );
        let read_cap = if is_structured {
            MAX_STRUCTURED_READ_BYTES
        } else {
            MAX_OBSERVED_BYTES + 4096
        };
        let mut buf = Vec::new();
        file.take((read_cap + 1) as u64)
            .read_to_end(&mut buf)
            .map_err(|source| Error::Io {
                path: canon_target.clone(),
                source,
            })?;
        if is_structured && buf.len() > MAX_STRUCTURED_READ_BYTES {
            return Err(Error::Blocked(format!(
                "{} 超过 1 MB，无法可靠完整解析以完成密钥脱敏，已拒绝展示原始内容",
                display_path(&resolved, &self.user_home)
            )));
        }
        let raw_truncated = !is_structured && buf.len() > read_cap;
        if raw_truncated {
            buf.truncate(read_cap);
        }
        let text = String::from_utf8_lossy(&buf).into_owned();
        // B05：先完整解析并脱敏（防止 64KB 截断破坏 JSON/TOML 语法或把边界密钥截成半截），再按 UTF-8 边界截断至 64KB。
        let known = self.load_known_secrets_for_redaction();
        let (redacted, redacted_count) =
            crate::secrets::redact_structured_text(&text, Some(&canon_target), &known).ok_or_else(
                || {
                    Error::Blocked(format!(
                        "{} 格式无法可靠解析以完成密钥脱敏，已拒绝展示原始内容",
                        display_path(&resolved, &self.user_home)
                    ))
                },
            )?;
        let (content, output_truncated) = if redacted.len() > MAX_OBSERVED_BYTES {
            let mut end = MAX_OBSERVED_BYTES;
            while end > 0 && !redacted.is_char_boundary(end) {
                end -= 1;
            }
            (redacted[..end].to_owned(), true)
        } else {
            (redacted, false)
        };
        Ok(ObservedContent {
            path: display_path(&resolved, &self.user_home),
            content,
            truncated: raw_truncated || output_truncated,
            redacted_count,
        })
    }

    fn load_known_secrets_for_redaction(&self) -> Vec<(String, crate::secrets::SecretValue)> {
        let Ok(names) = self.secrets.names() else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for name in names {
            if let Ok(Some(val)) = self.secrets.get(&name) {
                out.push((name, val));
            }
        }
        out
    }

    fn resolve_trusted_project(&self, root: &Path) -> Result<PathBuf> {
        let wanted = std::fs::canonicalize(root).map_err(|_| {
            Error::Blocked(format!(
                "{} 不是受信任的已知项目根目录",
                display_path(root, &self.user_home)
            ))
        })?;
        if crate::materializer::scope::is_tool_config_dir(&wanted, &self.user_home) {
            return Err(Error::Blocked("工具配置目录不能作为观测项目根".to_owned()));
        }
        if let Ok(registered) = crate::registry::load(&self.home) {
            for reg in registered {
                if std::fs::canonicalize(&reg.path).ok().as_deref() == Some(wanted.as_path()) {
                    return Ok(wanted);
                }
            }
        }
        let scan = self.scan();
        for p in &scan.projects {
            if std::fs::canonicalize(&p.root).ok().as_deref() == Some(wanted.as_path()) {
                return Ok(wanted);
            }
        }
        for extra in &self.extra_projects {
            if std::fs::canonicalize(extra).ok().as_deref() == Some(wanted.as_path()) {
                return Ok(wanted);
            }
        }
        Err(Error::Blocked(format!(
            "{} 不是受信任的已知项目根目录",
            display_path(root, &self.user_home)
        )))
    }

    fn is_observed_whitelisted(&self, canon_target: &Path, trusted_project: Option<&Path>) -> bool {
        let canon_home = std::fs::canonicalize(&self.user_home)
            .unwrap_or_else(|_| crate::scanner::fsutil::canonical(&self.user_home));
        let canon_own = std::fs::canonicalize(self.home.root())
            .unwrap_or_else(|_| crate::scanner::fsutil::canonical(self.home.root()));

        // B01：始终拒绝凭据目录、方寸内部目录以及工具敏感配置文件。
        if canon_target.starts_with(&canon_own) {
            return false;
        }
        const ALWAYS_BLOCKED_HOME: &[&str] = &[
            ".ssh",
            ".gnupg",
            ".aws",
            ".kube",
            ".gemini/config/config.json",
            ".gemini/antigravity/mcp_oauth_tokens.json",
            ".gemini/antigravity-cli/settings.json",
            ".claude.json",
        ];
        for rel in ALWAYS_BLOCKED_HOME {
            let blocked = canon_home.join(rel);
            if canon_target == blocked || canon_target.starts_with(&blocked) {
                return false;
            }
        }

        let mut allowed_files: Vec<PathBuf> = Vec::new();
        let mut allowed_dirs: Vec<PathBuf> = Vec::new();

        let expand_spec = |adapter: &Adapter, spec: &str, base: Option<&Path>| -> Option<PathBuf> {
            if let Some(rest) = spec.strip_prefix('$') {
                let (var, tail) = rest.split_once('/')?;
                let val = std::env::var(var)
                    .ok()
                    .filter(|v| !v.is_empty())
                    .or_else(|| adapter.path_vars.get(var).cloned())?;
                let expanded = crate::adapter::expand(&val, &self.user_home, base)?;
                return Some(expanded.join(tail));
            }
            crate::adapter::expand(spec, &self.user_home, base)
        };

        // B01：白名单条目自身解析后必须仍留在对应的可信根目录（全局限定在主目录同工具配置子树内；项目限定在项目真实根内）。
        let push_checked = |list: &mut Vec<PathBuf>, lexical: PathBuf, expected_root: &Path| {
            let Ok(canon) = std::fs::canonicalize(&lexical) else {
                return;
            };
            if !canon.starts_with(expected_root) || canon == expected_root {
                return;
            }
            list.push(canon);
        };

        let global_anchor = |lexical: &Path| -> Option<PathBuf> {
            let rel = lexical
                .strip_prefix(&self.user_home)
                .or_else(|_| lexical.strip_prefix(&canon_home))
                .ok()?;
            let first = rel.components().next()?;
            Some(canon_home.join(first))
        };

        let mut project_roots: Vec<PathBuf> = Vec::new();
        if let Some(root) = trusted_project {
            project_roots.push(root.to_path_buf());
        } else {
            let scan = self.scan();
            for p in &scan.projects {
                if let Ok(canon_root) = std::fs::canonicalize(&p.root)
                    && canon_target.starts_with(&canon_root)
                {
                    project_roots.push(canon_root);
                }
            }
            if let Ok(registered) = crate::registry::load(&self.home) {
                for reg in registered {
                    if let Ok(canon_root) = std::fs::canonicalize(&reg.path)
                        && canon_target.starts_with(&canon_root)
                        && !project_roots.contains(&canon_root)
                    {
                        project_roots.push(canon_root);
                    }
                }
            }
        }

        for adapter in self.adapters.iter() {
            // 1. [[observed]]（只看 dir 和 file，绝不包含 plugin-state 的 config.json）
            for obs in &adapter.observed {
                match obs.scope {
                    crate::model::Scope::Global => {
                        if let Some(dir) = &obs.dir
                            && let Some(p) = expand_spec(adapter, dir, None)
                            && let Some(anchor) = global_anchor(&p)
                        {
                            push_checked(&mut allowed_dirs, p, &anchor);
                        }
                        if let Some(file) = &obs.file
                            && let Some(p) = expand_spec(adapter, file, None)
                            && let Some(anchor) = global_anchor(&p)
                        {
                            push_checked(&mut allowed_files, p, &anchor);
                        }
                    }
                    crate::model::Scope::Project | crate::model::Scope::Personal => {
                        for root in &project_roots {
                            if let Some(dir) = &obs.dir
                                && let Some(p) = expand_spec(adapter, dir, Some(root))
                            {
                                push_checked(&mut allowed_dirs, p, root);
                            }
                            if let Some(file) = &obs.file
                                && let Some(p) = expand_spec(adapter, file, Some(root))
                            {
                                push_checked(&mut allowed_files, p, root);
                            }
                        }
                    }
                    crate::model::Scope::Bundle => {}
                }
            }
            // 2. [[rules]]
            for rule in &adapter.rules {
                match rule.scope {
                    crate::model::Scope::Global => {
                        if let Some(p) = expand_spec(adapter, &rule.dir, None)
                            && let Some(anchor) = global_anchor(&p)
                        {
                            push_checked(&mut allowed_dirs, p, &anchor);
                        }
                    }
                    crate::model::Scope::Project | crate::model::Scope::Personal => {
                        for root in &project_roots {
                            for dir in crate::adapter::walk_dirs(rule.walk, root) {
                                // B01：仅允许落在可信项目根内的目录，不向上越出项目根读父级。
                                let Ok(canon_dir) = std::fs::canonicalize(&dir) else {
                                    continue;
                                };
                                if !canon_dir.starts_with(root) {
                                    continue;
                                }
                                if let Some(p) = expand_spec(adapter, &rule.dir, Some(&canon_dir)) {
                                    push_checked(&mut allowed_dirs, p, root);
                                }
                            }
                        }
                    }
                    crate::model::Scope::Bundle => {}
                }
            }
            // 3. [[instructions]]
            for inst in &adapter.instructions {
                let all_names = inst
                    .names
                    .iter()
                    .chain(inst.fallback.iter())
                    .chain(inst.personal.iter());
                match inst.scope {
                    crate::model::Scope::Global => {
                        for name in all_names {
                            if let Some(p) = expand_spec(adapter, name, None)
                                && let Some(anchor) = global_anchor(&p)
                            {
                                push_checked(&mut allowed_files, p, &anchor);
                            }
                        }
                    }
                    crate::model::Scope::Project | crate::model::Scope::Personal => {
                        for root in &project_roots {
                            for dir in crate::adapter::walk_dirs(inst.walk, root) {
                                let Ok(canon_dir) = std::fs::canonicalize(&dir) else {
                                    continue;
                                };
                                if !canon_dir.starts_with(root) {
                                    continue;
                                }
                                for name in all_names.clone() {
                                    if let Some(p) = expand_spec(adapter, name, Some(&canon_dir)) {
                                        push_checked(&mut allowed_files, p, root);
                                    }
                                }
                            }
                        }
                    }
                    crate::model::Scope::Bundle => {}
                }
            }
        }

        if allowed_files.iter().any(|f| f == canon_target) {
            return true;
        }
        allowed_dirs
            .iter()
            .any(|d| canon_target.starts_with(d) && canon_target != d)
    }

    /// 项目页的生效上下文。
    pub fn effective_context(
        &self,
        project_root: &Path,
        tool: &ToolId,
    ) -> Result<EffectiveContext> {
        let scan = self.scan();
        let adapter = self.adapter(tool)?;
        let project = self.project_collected(&scan, project_root, tool)?;
        let mut context =
            crate::resolver::effective_context(&scan, adapter, &project, project_root);
        // 项目预算写在 `fangcun.toml`，没写时用默认值（D-22）。项目卡片要物化方式与目标工具（6.3）。
        if let Some(basics) = crate::manifest::project_basics(project_root)? {
            if let Some(budget) = basics.budget {
                context.budget.limit = crate::model::TokenEstimate(budget);
            }
            context.mode = Some(basics.mode.unwrap_or(crate::model::SyncMode::Link));
            context.targets = basics.targets;
            // 只有已登记、有清单的项目能在本项目停用（6.3 全局税、7.4）。
            crate::resolver::attach_disable(&mut context, adapter, &basics.disable);
        }
        // 检查器的「写入了哪些文件」「最近活动」、密钥的显示（M1-17、M1-32、M1-33）。
        let ledger = crate::materializer::ledger::Ledger::load(&self.home, project_root)?;
        let snapshot = self.journal.read_snapshot()?;
        item_state::attach(
            &mut context,
            adapter,
            &ledger,
            &snapshot,
            project_root,
            &self.home.library_dir(),
        );
        let adopted = Adopted::load(&self.home).unwrap_or_default();
        item_state::recognize_adopted(&mut context, &adopted);
        let empty = Collected::default();
        let global = scan.global.get(tool).unwrap_or(&empty);
        item_state::mark_in_library(
            &mut context,
            &ledger,
            project_root,
            &Library::open(&self.home)?,
            global.mcp.iter().chain(project.mcp.iter()),
        );
        item_state::attach_locked(&mut context, project_root, &self.home);
        self.attach_drift_update(&mut context, project_root);
        Ok(context)
    }

    /// 项目页的清单页签（6.3、M1-31）：三份文件的结构化视图与源文件。只读。没有清单时为空。
    pub fn manifest_view(&self, project_root: &Path) -> Result<Option<ManifestView>> {
        let Some(project) = crate::manifest::load_project(project_root, &self.home)? else {
            return Ok(None);
        };
        let lock = Lock::load(project_root)?;
        manifest_view::build(
            &project,
            lock.as_ref(),
            self.secrets.as_ref(),
            &self.adapters,
        )
        .map(Some)
    }

    /// `fangcun status`。
    pub fn status(&self, project_root: &Path) -> Result<ProjectStatus> {
        let _ = self.refresh_drift();
        let drifted = self
            .drifts(project_root)
            .map(|d| d.into_iter().map(|d| d.asset).collect())
            .unwrap_or_default();
        let state = upstream::UpstreamState::load(&self.home).unwrap_or_default();
        let updatable = Lock::load(project_root)
            .ok()
            .flatten()
            .map(|lock| {
                let mut locks = upstream::LockCache::default();
                let skill_names: Vec<String> = lock.skills.keys().cloned().collect();
                locks.insert(project_root, Some(lock));
                skill_names
                    .into_iter()
                    .filter_map(|asset| {
                        let e = state.for_project_cached(project_root, &asset, &mut locks)?;
                        Some(format!(
                            "{asset} {} → {}",
                            crate::scanner::short_hash(
                                e.from_commit.as_deref().unwrap_or_default()
                            ),
                            crate::scanner::short_hash(&e.to_commit)
                        ))
                    })
                    .collect()
            })
            .unwrap_or_default();
        Ok(ProjectStatus {
            has_manifest: project_root.join(crate::paths::MANIFEST_FILE).is_file(),
            drifted,
            updatable,
        })
    }

    /// `fangcun why <资产>`：每个读到它的工具各一条。`project_root` 为空时只看全局层。
    pub fn why(&self, project_root: Option<&Path>, asset: &str) -> Result<Vec<Explanation>> {
        let scan = self.scan();
        let adopted = Adopted::load(&self.home).unwrap_or_default();
        let mut out = Vec::new();
        for tool in &scan.tools {
            let adapter = self.adapter(tool)?;
            let (project, root) = match project_root {
                Some(root) => (self.project_collected(&scan, root, tool)?, root),
                None => (Collected::default(), scan.home.as_path()),
            };
            let mut context = crate::resolver::effective_context(&scan, adapter, &project, root);
            item_state::recognize_adopted(&mut context, &adopted);
            if let Some(explanation) = crate::resolver::explain(&context, &adapter.tool.name, asset)
            {
                out.push(explanation);
            }
        }
        if out.is_empty() {
            return Err(Error::NotFound(asset.to_owned()));
        }
        Ok(out)
    }

    /// 全局页。
    pub fn global_overview(&self, tool: &ToolId) -> Result<GlobalOverview> {
        let scan = self.scan();
        let adapter = self.adapter(tool)?;
        let mut overview = crate::global::overview(&scan, &self.adapters, adapter);
        self.mark_in_library(&mut overview);
        let snapshot = self.journal.read_snapshot()?;
        for row in &mut overview.rows {
            let mut names = row.members.clone();
            names.push(row.name.clone());
            row.recent = item_state::recent_named(&names, &snapshot);
        }
        Ok(overview)
    }

    /// `fangcun log`、活动页。
    /// 活动记录。先保证漂移状态最新（新的记成待处理），待处理的按现状结算（6.7）。
    pub fn log(&self, filter: &RecordFilter) -> Result<Vec<Record>> {
        let drifts = self.ensure_drifts_for_read()?;
        let mut records = self.journal.read(filter)?;
        self.settle_pending_with(&mut records, Some(&drifts));
        Ok(records)
    }

    /// 项目页「历史」页签（6.3、M1-14）：这个项目的快照，从新到旧，标出当前磁盘状态。
    /// 跨项目的记录也算（它给每个项目各留一个快照）。快照的范围按真实路径比。
    pub fn history(&self, project_root: &Path) -> Result<Vec<crate::journal::HistoryEntry>> {
        let snapshot = self.journal.read_snapshot()?;
        let root = crate::scanner::fsutil::canonical(project_root);
        let canon_cache: std::cell::RefCell<std::collections::HashMap<String, PathBuf>> =
            std::cell::RefCell::new(std::collections::HashMap::new());
        Ok(crate::journal::history_of(&snapshot.records, |p| {
            let mut cache = canon_cache.borrow_mut();
            if let Some(hit) = cache.get(&p.0) {
                return *hit == root;
            }
            let real = crate::scanner::fsutil::canonical(Path::new(&p.0));
            let eq = real == root;
            cache.insert(p.0.clone(), real);
            eq
        }))
    }

    /// `fangcun sync --frozen`：锁与清单不一致，或有项不能按锁还原，就失败。本身不改项目文件。
    ///
    /// 资产库里缺正本时会按锁去来源取（可能联网）。结果在本机记一条「校验」（6.7）：一致是「已记录」，不一致是「失败」。
    pub fn verify_frozen(&self, project_root: &Path) -> Result<()> {
        let (project, lock) = self.manifest_and_lock(project_root)?;
        let mismatches = crate::resolver::lock_mismatches(&project, &lock);
        // 锁和清单一致时再看按锁能不能全部还原。要出一遍预览（可能联网取来源到本机缓存），只读模式下不做。
        let unrestored = if mismatches.is_empty() && self.access == Access::ReadWrite {
            self.unrestored(&project, &lock)?
        } else {
            Vec::new()
        };
        let name = crate::scanner::project_name(project_root);
        let ok = mismatches.is_empty() && unrestored.is_empty();
        let at = Timestamp::now();
        let record = Record {
            id: format!("verify-{}-{}", at.0, self.journal.count()),
            at,
            kind: RecordKind::Verify,
            title: if ok {
                "校验通过：锁与清单一致".to_owned()
            } else if unrestored.is_empty() {
                "校验失败：锁与清单不一致".to_owned()
            } else {
                "校验失败：有项不能按锁还原".to_owned()
            },
            project: Some(ProjectId(project_root.display().to_string())),
            project_label: name,
            trigger: self.origin,
            snapshot: None,
            snapshots: Vec::new(),
            reverts: None,
            status: if ok {
                RecordStatus::Recorded
            } else {
                RecordStatus::Failed
            },
            summary: if ok {
                "没有写入文件。".to_owned()
            } else {
                format!(
                    "没有写入文件。{}",
                    mismatches
                        .iter()
                        .chain(&unrestored)
                        .cloned()
                        .collect::<Vec<_>>()
                        .join("；")
                )
            },
            files: vec![
                RecordFile {
                    op: FileOp::Read,
                    path: crate::paths::MANIFEST_FILE.to_owned(),
                    note: None,
                },
                RecordFile {
                    op: FileOp::Read,
                    path: crate::paths::LOCK_FILE.to_owned(),
                    note: None,
                },
            ],
            command: Some("fangcun sync --frozen".to_owned()),
            output: Some(if ok {
                "一致".to_owned()
            } else if unrestored.is_empty() {
                format!("{} 处不一致", mismatches.len())
            } else {
                "有项没有还原".to_owned()
            }),
            subject: None,
            finding: None,
            irrevocable_reason: None,
            revert_hint: None,
        };
        let _ = self.journal.record(record);
        if ok {
            Ok(())
        } else if unrestored.is_empty() {
            Err(Error::Frozen(mismatches.join("；")))
        } else {
            Err(Error::Unrestored(unrestored.join("；")))
        }
    }

    /// 按锁应还原、这次同步却还原不了的项，后面跟着失败原因。空表示都能还原。
    ///
    /// 出一份不留下来的同步计划：计划会写它，或磁盘上已经是锁定的内容，才算还原得了。
    /// 开发模式的项指向本机目录，不在锁的保证里。缺密钥的 MCP 目前不算（和非 frozen 同样只提示）。
    fn unrestored(&self, project: &crate::manifest::Project, lock: &Lock) -> Result<Vec<String>> {
        let library = Library::open(&self.home)?;
        let sources = self.sources_preview();
        let root = project.root.as_path();
        let mut builder = PlanBuilder::new(
            String::new(),
            RecordKind::Sync,
            SnapshotScope::Project(root.to_path_buf()),
        );
        self.sync_into(&mut builder, project, lock, &library, &sources, &[])?;
        let local = project.local_declarations();
        let mut out = Vec::new();
        for (name, locked) in &lock.skills {
            if local.dev.contains(name) {
                continue;
            }
            let path = root
                .join(crate::materializer::sync::SHARED_SKILLS)
                .join(name);
            let on_disk = path.is_dir() && self.dir_hashes.hash_dir(&path) == locked.hash;
            // 链接已经指对了、正本要在应用时才写进资产库：计划里没有这个路径的动作。
            let link_waits_for_library = std::fs::read_link(&path)
                .is_ok_and(|target| target == library.object_path(&locked.hash))
                && sources.deferred_files(&locked.hash).is_some();
            if !builder.touches(&path) && !on_disk && !link_waits_for_library {
                out.push(format!("{name}（{}）", locked.source));
            }
        }
        for canonical in lock.instructions.keys() {
            if !root.join(canonical).is_file() {
                out.push(format!("指令正本 {canonical}（不在项目里）"));
            }
        }
        // 同步计划里写的原因（本机没有来源、保护本地修改而跳过）跟在项后面，CI 日志里能直接看到。
        if !out.is_empty() {
            let reasons = builder
                .notes()
                .iter()
                .filter(|n| {
                    n.tone == crate::model::NoteTone::Danger
                        || lock.skills.keys().any(|name| {
                            n.text.starts_with(name.as_str()) && n.text.contains("本地修改")
                        })
                })
                .map(|n| n.text.clone());
            out.extend(reasons);
        }
        Ok(out)
    }

    /// 已登记项目的清单与锁，缺了就说下一步该运行什么。
    fn manifest_and_lock(&self, project_root: &Path) -> Result<(crate::manifest::Project, Lock)> {
        self.require_registered(project_root)?;
        let project =
            crate::manifest::load_project(project_root, &self.home)?.ok_or_else(|| {
                Error::NotFound(format!(
                    "{} 没有 fangcun.toml。先运行 fangcun init",
                    display_path(project_root, &self.user_home)
                ))
            })?;
        let lock = Lock::load(project_root)?.ok_or_else(|| {
            Error::NotFound(format!(
                "{} 没有 fangcun.lock。先运行 fangcun lock",
                display_path(project_root, &self.user_home)
            ))
        })?;
        Ok((project, lock))
    }

    // ───────────── 写入用例（M1）：先出计划，再 apply ─────────────

    /// 登记时建议的物化方式（9.2、B18）：个人项目默认链接；多人协作（>=2 位提交者）或项目目标包含
    /// `follows-symlinks = false` 工具（如 Antigravity）时建议拷入仓库（vendor）。
    pub fn suggest_mode(&self, project_root: &Path) -> crate::resolver::ModeSuggestion {
        let mut suggestion = crate::resolver::suggest_mode(project_root);
        let targets: Vec<ToolId> =
            if let Ok(Some(basics)) = crate::manifest::project_basics(project_root) {
                basics.targets
            } else {
                let scan = self.scan();
                let used = scan
                    .project(project_root)
                    .map(|p| p.tools.clone())
                    .unwrap_or_default();
                self.adapters
                    .iter()
                    .filter(|a| a.tool.support == crate::adapter::SupportLevel::Full)
                    .filter(|a| {
                        used.contains(&a.tool.id)
                            || self
                                .project_collected(&scan, project_root, &a.tool.id)
                                .is_ok_and(|c| {
                                    !c.skills.is_empty()
                                        || !c.mcp.is_empty()
                                        || !c.instructions.is_empty()
                                        || !c.observed.is_empty()
                                })
                    })
                    .map(|a| a.tool.id.clone())
                    .collect()
            };
        if !self.adapters.symlink_disallowing_tools(&targets).is_empty() {
            suggestion.mode = crate::model::SyncMode::Vendor;
        }
        suggestion
    }

    /// `fangcun init`、检查器「登记」、侧栏「添加项目…」（F3）：登记项目，生成清单与锁。
    ///
    /// - 已有 `fangcun.toml`：按现有清单登记，缺锁时补锁，不再反推。
    /// - `from_existing`：从目录现状反推清单（规则见 `resolver::infer`），GitHub 来源会联网找提交。
    /// - 否则只写 `[project]`。
    ///
    /// `mode` 是登记时问的物化方式（9.2），为空时取 [`Kernel::suggest_mode`] 的建议，写进新清单。
    /// 计划写三个文件：清单、锁、登记表。查不出来源的项不进清单，写在计划的提示里。
    pub fn plan_init(
        &self,
        project_root: &Path,
        from_existing: bool,
        mode: Option<crate::model::SyncMode>,
    ) -> Result<ChangePlan> {
        self.require_write("init")?;
        let root = project_root;
        if !root.is_dir() {
            return Err(Error::NotFound(format!(
                "目录 {}",
                display_path(root, &self.user_home)
            )));
        }
        // B03：拒绝将 `/`、用户主目录、`~/.fangcun` 或任何工具配置目录（`~/.gemini`/`~/.codex`/`~/.claude` 等）登记为项目。
        let canon_root = crate::scanner::fsutil::canonical(root);
        let canon_home = crate::scanner::fsutil::canonical(&self.user_home);
        if canon_root == Path::new("/")
            || canon_root == canon_home
            || crate::materializer::scope::is_tool_config_dir(root, &self.user_home)
        {
            return Err(Error::Blocked(format!(
                "{} 是系统/主目录或工具配置目录，不能作为项目接入方寸",
                display_path(root, &self.user_home)
            )));
        }
        let name = crate::scanner::project_name(root);
        let registered = crate::registry::load(&self.home)?;
        let already = crate::registry::contains(&registered, root);
        let manifest_file = root.join(crate::paths::MANIFEST_FILE);
        let lock_file = root.join(crate::paths::LOCK_FILE);
        let has_manifest = manifest_file.is_file();
        let command = if from_existing {
            "fangcun init --from-existing"
        } else {
            "fangcun init"
        };
        let scope = SnapshotScope::Project(root.to_path_buf());
        if already && has_manifest && lock_file.is_file() {
            let builder = PlanBuilder::new(format!("{name} 已经接入"), RecordKind::Sync, scope)
                .command(command);
            return Ok(self.issue(builder));
        }

        let title = if already {
            format!("为 {name} 补上清单与锁")
        } else {
            format!("接入 {name}")
        };
        let mut builder = PlanBuilder::new(title, RecordKind::Sync, scope).command(command);
        // 清单和锁是这份计划的依据：先记下它们现在的内容，再读。
        if has_manifest {
            builder.depends_on(&manifest_file);
        }
        let _ = builder.planned_bytes(&lock_file);
        let _ = builder.planned_bytes(&self.home.sources_file());

        let library = Library::open(&self.home)?;
        let sources = self.sources_preview();
        let mut notes = Vec::new();
        // 反推时改写成 `secret:` 引用的明文，一并存进钥匙串（9.3）。
        let mut migrate = BTreeMap::new();
        let (project, seed, new_manifest) = if has_manifest {
            notes.push(crate::model::PlanNote::info(
                "已有 fangcun.toml，按现有清单接入，不再反推",
            ));
            let project = crate::manifest::load_project(root, &self.home)?
                .ok_or_else(|| Error::NotFound(crate::paths::MANIFEST_FILE.to_owned()))?;
            (project, Lock::load(root)?, None)
        } else {
            let scan = self.scan();
            let mut collected = BTreeMap::new();
            for tool in &scan.tools {
                collected.insert(tool.clone(), self.project_collected(&scan, root, tool)?);
            }
            let used = scan
                .project(root)
                .map(|p| p.tools.clone())
                .unwrap_or_default();
            let input = crate::resolver::InferInput {
                root,
                user_home: &self.user_home,
                fangcun_root: self.home.root(),
                adapters: &self.adapters,
                collected: &collected,
                used: &used,
            };
            let (mut manifest, seed) = if from_existing {
                let inferred = crate::resolver::infer_project(&input, &sources, &library)?;
                notes.extend(inferred.notes);
                if inferred.blocked {
                    builder.block();
                }
                migrate = inferred.secrets;
                (inferred.manifest, Some(inferred.seed))
            } else {
                let manifest = crate::manifest::Manifest {
                    project: crate::manifest::ProjectSection {
                        targets: crate::resolver::infer_targets(&input),
                        ..crate::manifest::ProjectSection::default()
                    },
                    ..crate::manifest::Manifest::default()
                };
                (manifest, None)
            };
            let disallow = self
                .adapters
                .symlink_disallowing_tools(&manifest.project.targets);
            let chosen_mode = mode.unwrap_or_else(|| {
                if !disallow.is_empty() {
                    crate::model::SyncMode::Vendor
                } else {
                    crate::resolver::suggest_mode(root).mode
                }
            });
            if chosen_mode == crate::model::SyncMode::Link && !disallow.is_empty() {
                notes.push(crate::model::PlanNote::warning(format!(
                    "目标工具 {} 不跟随仓库外软链，选择本机软链（link）模式可能导致技能无法加载，建议改用拷入仓库（vendor）",
                    disallow.join("、")
                )));
            }
            manifest.project.mode = Some(chosen_mode);
            let project = crate::manifest::Project {
                root: root.to_path_buf(),
                manifest: manifest.clone(),
                local: None,
                bundles: Vec::new(),
            };
            (project, seed, Some(manifest))
        };
        let lock = crate::resolver::resolve_lock(&project, seed.as_ref(), &sources, &library)?;

        builder.registers(root);
        if let Some(manifest) = &new_manifest {
            builder.write_file(
                &manifest_file,
                crate::manifest::render_manifest(manifest).into_bytes(),
                manifest_summary(manifest),
            )?;
        }
        let lock_text = lock.to_toml()?;
        if std::fs::read(&lock_file).ok().as_deref() != Some(lock_text.as_bytes()) {
            let previous = if new_manifest.is_some() {
                None
            } else {
                Lock::load(root)?
            };
            let detail = match &previous {
                Some(previous) => lock_summary(Some(previous), &lock),
                None => lock_counts(&lock),
            };
            builder.write_file(&lock_file, lock_text.into_bytes(), detail)?;
        }
        if let Some((names, text)) = sources.take_bound()? {
            builder.write_file(
                &self.home.sources_file(),
                text.into_bytes(),
                format!("记下本机来源 {}", names.join("、")),
            )?;
        }
        if !already {
            let _ = builder.planned_bytes(&self.home.projects_file());
            let text = crate::registry::with_registered(
                &self.home,
                &[root.to_path_buf()],
                &Timestamp::now(),
            )?;
            builder.write_file(
                &self.home.projects_file(),
                text.into_bytes(),
                format!("接入 {}", display_path(root, &self.user_home)),
            )?;
        }
        for (secret, value) in migrate {
            match self.secrets.get(&secret) {
                Ok(Some(existing)) if existing == value => {}
                Ok(Some(_)) => notes.push(crate::model::PlanNote::warning(format!(
                    "钥匙串里已经有 {secret}，值和项目里的不同，没有替换。要换用 fangcun secret set {secret}"
                ))),
                Ok(None) => builder.store_secret(&secret, value),
                Err(e) => notes.push(crate::model::PlanNote::warning(format!(
                    "{e}。{secret} 没有存进钥匙串，之后用 fangcun secret set {secret}"
                ))),
            }
        }
        builder.defer_ingests(sources.take_deferred());
        for note in notes {
            builder.note(note);
        }
        Ok(self.issue(builder))
    }

    /// 取消接入项目（§6.1 #12）：从 `projects.toml` 移出并记入 `[[ignored]]`（防 `register_found` 扫回），
    /// 绝不删除项目目录里的 `fangcun.toml`、`fangcun.lock` 或任何工具配置。
    pub fn plan_unregister_project(&self, project_root: &Path) -> Result<ChangePlan> {
        self.require_write("unregister")?;
        // 这里不自动登记：没接入的项目没有可取消的。
        if !self.is_registered(project_root)? {
            return Err(self.not_registered(project_root));
        }
        let name = crate::scanner::project_name(project_root);
        let mut builder = PlanBuilder::new(
            format!("将 {name} 移出管理列表"),
            RecordKind::Sync,
            SnapshotScope::Project(project_root.to_path_buf()),
        );
        // 先记下登记表现在的内容，再读它算新内容。
        let _ = builder.planned_bytes(&self.home.projects_file());
        let text = crate::registry::with_unregistered(&self.home, project_root, &Timestamp::now())?;
        builder.write_file(
            &self.home.projects_file(),
            text.into_bytes(),
            format!(
                "从管理列表移除 {}，重新体检时不再自动加入",
                display_path(project_root, &self.user_home)
            ),
        )?;
        builder.note(crate::model::PlanNote::info(
            "只从管理列表移除，重新体检时不再自动扫回；不会删除项目目录中的 fangcun.toml、fangcun.lock 或任何工具配置。后续仍可随时重新接入。",
        ));
        Ok(self.issue(builder))
    }

    // ───────────── 密钥（F6、M1-17） ─────────────

    /// `fangcun secret ls`：已登记项目的清单与个人覆盖里引用的密钥，加上钥匙串里存着的。
    /// 只有名称和用处，从不读值。
    pub fn secrets(&self) -> Result<Vec<SecretInfo>> {
        let stored = self.secrets.names()?;
        let mut out: BTreeMap<String, SecretInfo> = stored
            .iter()
            .map(|name| {
                (
                    name.clone(),
                    SecretInfo {
                        name: name.clone(),
                        stored: true,
                        used_by: Vec::new(),
                    },
                )
            })
            .collect();
        for registered in crate::registry::load(&self.home)? {
            let Ok(Some(project)) = crate::manifest::load_project(&registered.path, &self.home)
            else {
                continue;
            };
            for (server, item) in &project.local_declarations().mcp {
                for (var, value) in &item.decl.env {
                    let Some(name) = crate::secrets::reference(value) else {
                        continue;
                    };
                    let info = out.entry(name.to_owned()).or_insert_with(|| SecretInfo {
                        name: name.to_owned(),
                        stored: false,
                        used_by: Vec::new(),
                    });
                    info.used_by.push(SecretUse {
                        project: ProjectId(registered.path.to_string_lossy().into_owned()),
                        project_name: crate::scanner::project_name(&registered.path),
                        server: server.clone(),
                        var: var.clone(),
                    });
                }
            }
        }
        Ok(out.into_values().collect())
    }

    /// `fangcun secret set <名称>`：存入或替换，记一条密钥记录（只记名称和位置，9.3）。
    /// 值不过 IPC：只有命令行调它，桌面应用给出命令（9.3）。
    pub fn secret_set(
        &self,
        name: &str,
        value: &crate::secrets::SecretValue,
    ) -> Result<crate::materializer::SecretOp> {
        use crate::materializer::SecretOp;
        self.require_write("secret set")?;
        crate::secrets::check_name(name)?;
        if value.expose().is_empty() {
            return Err(Error::Secret("值是空的，没有存".to_owned()));
        }
        // 和应用计划里的钥匙串核对、写入串行。
        let _lock = self.write_lock()?;
        let existed = self.secrets.get(name)?;
        if existed.as_ref() == Some(value) {
            return Ok(SecretOp::Replace);
        }
        self.secrets.set(name, value)?;
        let (op, title) = if existed.is_some() {
            (SecretOp::Replace, format!("替换钥匙串里的 {name}"))
        } else {
            (SecretOp::Store, format!("{name} 存入钥匙串"))
        };
        self.record_secret(op, name, title);
        Ok(op)
    }

    /// `fangcun secret rm <名称>`：删掉钥匙串里的条目。本来没有时返回 `false`，不记录。
    pub fn secret_remove(&self, name: &str) -> Result<bool> {
        use crate::materializer::SecretOp;
        self.require_write("secret rm")?;
        crate::secrets::check_name(name)?;
        let _lock = self.write_lock()?;
        let removed = self.secrets.delete(name)?;
        if removed {
            self.record_secret(SecretOp::Delete, name, format!("删除钥匙串里的 {name}"));
        }
        Ok(removed)
    }

    /// 只有一个项目用到这个密钥时，记录挂在那个项目下。
    fn record_secret(&self, op: crate::materializer::SecretOp, name: &str, title: String) {
        let users: Vec<PathBuf> = self
            .secrets()
            .map(|all| {
                let mut roots: Vec<PathBuf> = all
                    .into_iter()
                    .filter(|s| s.name == name)
                    .flat_map(|s| s.used_by)
                    .map(|u| PathBuf::from(u.project.0))
                    .collect();
                roots.sort();
                roots.dedup();
                roots
            })
            .unwrap_or_default();
        let project = match users.as_slice() {
            [one] => Some(one.as_path()),
            _ => None,
        };
        let record = crate::materializer::secret_record(op, name, title, project, self.origin);
        let _ = self.journal.record(record);
    }

    /// `fangcun lock`：重新解析清单，更新锁。
    ///
    /// 约束没变的项沿用锁里的版本，新增的、换了约束的重新解析（会联网拉 git 来源，
    /// 拉到的版本存进资产库）。锁的内容没变时，计划里没有变更。
    pub fn plan_lock(&self, project_root: &Path) -> Result<ChangePlan> {
        self.require_write("lock")?;
        self.require_registered(project_root)?;
        let project =
            crate::manifest::load_project(project_root, &self.home)?.ok_or_else(|| {
                Error::NotFound(format!(
                    "{} 没有 fangcun.toml。先运行 fangcun init",
                    display_path(project_root, &self.user_home)
                ))
            })?;
        let file = project_root.join(crate::paths::LOCK_FILE);
        let mut builder = PlanBuilder::new(
            String::new(),
            RecordKind::Sync,
            SnapshotScope::Project(project_root.to_path_buf()),
        )
        .command("fangcun lock");
        Self::depends_on_declarations(&mut builder, project_root);
        builder.depends_on(&file);
        let previous = Lock::load(project_root)?;
        let library = Library::open(&self.home)?;
        // 只有 `fangcun lock` 把本地来源的新内容带进锁。
        let sources = self.sources_preview().refreshing_local();
        let lock = crate::resolver::resolve_lock(&project, previous.as_ref(), &sources, &library)?;
        let text = lock.to_toml()?;
        let name = project_root.file_name().map_or_else(
            || project_root.display().to_string(),
            |n| n.to_string_lossy().into_owned(),
        );
        let current = std::fs::read(&file).ok();
        let changed = current.as_deref() != Some(text.as_bytes());
        let title = if changed {
            format!("更新 {name} 的锁")
        } else {
            format!("{name} 的锁已是最新")
        };
        builder.set_title(title);
        if changed {
            builder.write_file(
                &file,
                text.into_bytes(),
                lock_summary(previous.as_ref(), &lock),
            )?;
        }
        for note in sources.take_notes() {
            builder.note(crate::model::PlanNote::info(note));
        }
        builder.defer_ingests(sources.take_deferred());
        Ok(self.issue(builder))
    }

    /// `fangcun export skills-lock`（M1-08）：把锁里 GitHub 来源的 skill 导出成项目根目录的
    /// `skills-lock.json`，和 `skills` 命令行互通。原文件里方寸不管的项原样留下。
    pub fn plan_export_skills_lock(&self, project_root: &Path) -> Result<ChangePlan> {
        self.require_write("export")?;
        self.require_registered(project_root)?;
        let lock = Lock::load(project_root)?.ok_or_else(|| {
            Error::NotFound(format!(
                "{} 没有 fangcun.lock。先运行 fangcun lock",
                display_path(project_root, &self.user_home)
            ))
        })?;
        // 位置从适配器查：项目层 skill 目录配套的 skills 命令行锁。
        let (file, installed) = self
            .adapters
            .iter()
            .flat_map(|a| a.skills.iter())
            .filter(|l| l.scope == crate::model::Scope::Project)
            .find_map(|l| {
                let lock = l.lock.as_ref()?;
                Some((
                    crate::adapter::expand(&lock.path, &self.user_home, Some(project_root))?,
                    crate::adapter::expand(&l.path, &self.user_home, Some(project_root))?,
                ))
            })
            .ok_or_else(|| {
                Error::NotFound("适配器里没有项目层的 skills-lock.json 位置".to_owned())
            })?;
        let mut builder = PlanBuilder::new(
            String::new(),
            RecordKind::Sync,
            SnapshotScope::Project(project_root.to_path_buf()),
        )
        .command("fangcun export skills-lock");
        let _ = builder.planned_bytes(&file);
        let exported = crate::manifest::export_skills_lock(&lock, &file, &installed)?;
        let name = crate::scanner::project_name(project_root);
        let changed = std::fs::read(&file).ok().as_deref() != Some(exported.text.as_bytes());
        let title = if changed {
            format!("导出 {name} 的 skills-lock.json")
        } else {
            format!("{name} 的 skills-lock.json 已是最新")
        };
        builder.set_title(title);
        if changed {
            let mut detail = format!("{} 个 skill", exported.exported.len());
            if !exported.kept.is_empty() {
                detail.push_str(&format!("，留下原有的 {} 项", exported.kept.len()));
            }
            builder.write_file(&file, exported.text.into_bytes(), detail)?;
        }
        if !exported.skipped.is_empty() {
            builder.note(crate::model::PlanNote::info(format!(
                "{} 项不是 GitHub 来源，skills-lock.json 记不了，没有导出：{}",
                exported.skipped.len(),
                exported.skipped.join("、")
            )));
        }
        Ok(self.issue(builder))
    }

    /// `fangcun sync`：按清单与锁物化。
    ///
    /// 锁和清单不一致时不出计划，要先 `fangcun lock`。资产库里没有的正本会按锁联网取回。
    pub fn plan_sync(&self, project_root: &Path) -> Result<ChangePlan> {
        self.plan_sync_with(project_root, &[])
    }

    /// 「同步 · N」带上界面暂存的清单改动（6.8）：先改 `fangcun.toml`，再按改过的清单物化，
    /// 一份计划、一个快照。例如检查器里的「在本项目停用」（6.3、7.4）。
    pub fn plan_sync_with(
        &self,
        project_root: &Path,
        edits: &[crate::manifest::ManifestEdit],
    ) -> Result<ChangePlan> {
        self.require_write("sync")?;
        // 只做升级的计划和 `fangcun update` 记成同一种记录，时光机里能认出升了什么。
        let only_upgrades = !edits.is_empty()
            && edits
                .iter()
                .all(|e| matches!(e, crate::manifest::ManifestEdit::Upgrade { .. }));
        let mut builder = PlanBuilder::new(
            String::new(),
            if only_upgrades {
                RecordKind::Upgrade
            } else {
                RecordKind::Sync
            },
            SnapshotScope::Project(project_root.to_path_buf()),
        )
        .command(match edits {
            [crate::manifest::ManifestEdit::Upgrade { asset, .. }] => {
                format!("fangcun update {asset}")
            }
            _ => "fangcun sync".to_owned(),
        });
        Self::depends_on_declarations(&mut builder, project_root);
        builder.depends_on(&project_root.join(crate::paths::LOCK_FILE));
        let (mut project, mut lock) = self.manifest_and_lock(project_root)?;
        let library = Library::open(&self.home)?;
        let sources = self.sources_preview();
        let upgrades: Vec<(&String, &Vec<ProjectId>)> = edits
            .iter()
            .filter_map(|e| match e {
                crate::manifest::ManifestEdit::Upgrade { asset, projects } => {
                    Some((asset, projects))
                }
                _ => None,
            })
            .collect();
        // 要升的项全部被跳过时返回错误，不出空计划。
        let (mut upgraded, mut skipped) = (0usize, Vec::new());
        let mut upgraded_assets = BTreeSet::new();
        let mut upgraded_projects = 0usize;
        // 清单真的改了：标题写改了什么。
        let mut edited_manifest = false;
        if !edits.is_empty() {
            let file = project_root.join(crate::paths::MANIFEST_FILE);
            let text = std::fs::read_to_string(&file).map_err(|source| Error::Io {
                path: file.clone(),
                source,
            })?;
            let origin = crate::paths::MANIFEST_FILE;
            let original_lock = lock.clone();
            let mut edited = crate::manifest::apply_edits(origin, &text, edits)?;
            // 升级（6.3「可更新」）：pin 的项改清单，锁换到上游那一版。
            let mut assets: Vec<String> = Vec::new();
            for (asset, _) in &upgrades {
                if !assets.contains(asset) {
                    assets.push((*asset).clone());
                }
            }
            let outcome = self.upgrade_lock(
                &mut builder,
                project_root,
                &project,
                &mut edited,
                &mut lock,
                &assets,
            )?;
            upgraded += outcome.rows.len();
            upgraded_projects += usize::from(!outcome.rows.is_empty());
            upgraded_assets.extend(outcome.assets);
            skipped.extend(outcome.skipped);
            let rows = outcome.rows;
            if edited != text {
                edited_manifest = true;
                project.manifest = crate::manifest::parse_manifest(origin, &edited)?;
                let detail = edits
                    .iter()
                    .map(crate::manifest::ManifestEdit::describe)
                    .collect::<Vec<_>>()
                    .join("；");
                builder.write_file(&file, edited.into_bytes(), detail)?;
            }
            // 清单改了版本策略或移除了资产（D-44）时，按新清单重算锁，保持清单与锁同笔同步。
            let needs_relock = edits.iter().any(|e| {
                matches!(
                    e,
                    crate::manifest::ManifestEdit::SetVersion { .. }
                        | crate::manifest::ManifestEdit::Remove { .. }
                )
            });
            if needs_relock {
                lock = crate::resolver::resolve_lock(&project, Some(&lock), &sources, &library)?;
            }
            let lock_text = lock.to_toml()?;
            let lock_file = project_root.join(crate::paths::LOCK_FILE);
            if lock != original_lock
                || std::fs::read(&lock_file).ok().as_deref() != Some(lock_text.as_bytes())
            {
                let detail = if !rows.is_empty() && !needs_relock {
                    format!("升级 {}", rows.join("、"))
                } else {
                    lock_summary(Some(&original_lock), &lock)
                };
                builder.write_file(&lock_file, lock_text.into_bytes(), detail)?;
            }
        }
        self.sync_into(&mut builder, &project, &lock, &library, &sources, &[])?;
        // 一起升级的其他项目：各自的清单、锁、同步，各留一个快照。
        let wanted = crate::scanner::fsutil::canonical(project_root);
        // 同一个项目的几项合成一次：分开做时后一次从磁盘重读，会盖掉前一次的清单和锁。
        let mut elsewhere: Vec<(PathBuf, PathBuf, Vec<String>)> = Vec::new();
        for (asset, others) in &upgrades {
            for other in *others {
                let root = PathBuf::from(&other.0);
                let real = crate::scanner::fsutil::canonical(&root);
                if real == wanted {
                    continue;
                }
                match elsewhere.iter_mut().find(|(r, ..)| *r == real) {
                    Some((.., assets)) if assets.contains(asset) => {}
                    Some((.., assets)) => assets.push((*asset).clone()),
                    None => elsewhere.push((real, root, vec![(*asset).clone()])),
                }
            }
        }
        for (_, root, assets) in &elsewhere {
            let outcome = self.upgrade_project(&mut builder, root, assets, &library, &sources)?;
            upgraded += outcome.rows.len();
            upgraded_projects += usize::from(!outcome.rows.is_empty());
            upgraded_assets.extend(outcome.assets);
            skipped.extend(outcome.skipped);
        }
        if upgraded == 0 && only_upgrades {
            return Err(Error::Blocked(format!(
                "没有升级任何项。{}",
                skipped.join("；")
            )));
        }
        if let [(asset, _)] = upgrades.as_slice() {
            builder.subject((*asset).clone(), None);
        }
        // 同步写的标题只有「同步 N 处变更」，在时光机里认不出是哪一次。
        if only_upgrades {
            let names = upgraded_assets.into_iter().collect::<Vec<_>>().join("、");
            builder.set_title(match upgraded_projects {
                1 => format!("升级 {names}"),
                n => format!("升级 {names}（{n} 个项目）"),
            });
        } else if edited_manifest && let [edit] = edits {
            let text = edit.describe();
            // 去掉写给变更清单看的 `[project]` 这类段名。
            let text = text
                .split_once("] ")
                .map_or(text.as_str(), |(_, rest)| rest);
            builder.set_title(text);
        }
        for note in sources.take_notes() {
            builder.note(crate::model::PlanNote::info(note));
        }
        builder.defer_ingests(sources.take_deferred());
        Ok(self.issue(builder))
    }

    /// `fangcun disable` / `fangcun enable`（D-44）：按项目清单或全局层扫描结果推断目标资产种类。
    pub fn infer_disable_kind(
        &self,
        project_root: &Path,
        asset: &str,
        enable: bool,
    ) -> Result<crate::model::AssetKind> {
        use crate::model::{AssetKind, Scope};
        if enable && let Some(basics) = crate::manifest::project_basics(project_root)? {
            if basics.disable.mcp.iter().any(|p| p == asset) {
                return Ok(AssetKind::Mcp);
            }
            if basics.disable.skills.iter().any(|p| p == asset) {
                return Ok(AssetKind::Skill);
            }
        }
        let scan = self.scan();
        let mut is_skill = false;
        let mut is_mcp = false;
        for tool in &scan.tools {
            let Some(global) = scan.global.get(tool) else {
                continue;
            };
            if global
                .skills
                .iter()
                .any(|s| s.scope == Scope::Global && crate::manifest::glob(asset, &s.name))
            {
                is_skill = true;
            }
            if global
                .mcp
                .iter()
                .any(|m| m.scope == Scope::Global && crate::manifest::glob(asset, &m.name))
            {
                is_mcp = true;
            }
        }
        if is_mcp && !is_skill {
            Ok(AssetKind::Mcp)
        } else {
            Ok(AssetKind::Skill)
        }
    }

    /// 清单和个人覆盖是出计划的依据。要在读它们之前调用。
    fn depends_on_declarations(builder: &mut PlanBuilder, root: &Path) {
        builder.depends_on(&root.join(crate::paths::MANIFEST_FILE));
        builder.depends_on(&root.join(crate::paths::LOCAL_MANIFEST_FILE));
    }

    /// 按（可能改过的）清单与锁把同步填进计划。漂移处理、升级也用它（M1-15、M1-16）。
    pub(crate) fn sync_into(
        &self,
        builder: &mut PlanBuilder,
        project: &crate::manifest::Project,
        lock: &Lock,
        library: &Library,
        sources: &Sources,
        forked: &[String],
    ) -> Result<()> {
        let root = project.root.as_path();
        // 台账读了再改：先记下它现在的内容。
        let _ = builder.planned_bytes(&crate::materializer::ledger::Ledger::file(&self.home, root));
        let visible = self.visible_names(root, &project.manifest.project.targets);
        crate::materializer::sync::plan(
            &crate::materializer::sync::SyncInput {
                root,
                visible: &visible,
                home: &self.home,
                user_home: &self.user_home,
                adapters: &self.adapters,
                project,
                lock,
                library,
                sources,
                secrets: self.secrets.as_ref(),
                forked,
                dir_hashes: Some(&self.dir_hashes),
            },
            builder,
        )
    }

    /// `fangcun rollback <快照>`：撤销给项目留下快照 #N 的那条记录，也就是应用时提示
    /// 「已留快照 #N」里的那个 N。
    pub fn plan_rollback(&self, project_root: &Path, snapshot: SnapshotId) -> Result<ChangePlan> {
        self.require_write("rollback")?;
        self.plan_rollback_numbered(
            &SnapshotScope::Project(project_root.to_path_buf()),
            snapshot,
        )
    }

    /// 同 [`Kernel::plan_rollback`]，撤销给全局层留下快照 #N 的那条记录。
    pub fn plan_rollback_global(&self, snapshot: SnapshotId) -> Result<ChangePlan> {
        self.require_write("rollback")?;
        self.plan_rollback_numbered(&SnapshotScope::Global, snapshot)
    }

    fn plan_rollback_numbered(
        &self,
        scope: &SnapshotScope,
        snapshot: SnapshotId,
    ) -> Result<ChangePlan> {
        use crate::materializer::rollback::scopes_of;

        let wanted = scope.normalized();
        let journal_snap = self.journal.read_snapshot()?;
        let record = journal_snap
            .records
            .iter()
            .find(|r| {
                scopes_of(r)
                    .iter()
                    .any(|(s, id)| *id == snapshot && s.normalized() == wanted)
            })
            .ok_or_else(|| missing_snapshot(&journal_snap.records, &wanted, snapshot))?;
        self.rollback_plan(&record.id, Some(snapshot))
    }

    /// 活动页、历史页签的「回滚到此之前…」：撤销一条记录（6.7）。
    pub fn plan_rollback_record(&self, record_id: &str) -> Result<ChangePlan> {
        self.require_write("rollback")?;
        self.rollback_plan(record_id, None)
    }

    /// `numbered`：按快照号点名时，标题里写明撤销的是哪条记录。
    fn rollback_plan(&self, record_id: &str, numbered: Option<SnapshotId>) -> Result<ChangePlan> {
        use crate::materializer::rollback;
        use crate::materializer::snapshot;

        let record = self
            .journal
            .find(record_id)?
            .ok_or_else(|| Error::NotFound(format!("记录 {record_id}")))?;
        let snapshots = rollback::check(&self.home, &record)?;
        let before = |id: u32| match (id.saturating_sub(1), record.kind) {
            (0, RecordKind::Adopt) => "收录前".to_owned(),
            (0, _) => "接入前".to_owned(),
            (n, _) => format!("快照 #{n}"),
        };
        let label = scope_label;
        let title = match snapshots.as_slice() {
            [(scope, snap)] => format!("把 {} 回滚到{}", label(scope), before(snap.id)),
            many => format!(
                "把 {} 个范围回滚到{}",
                many.len(),
                many.iter()
                    .map(|(_, snap)| before(snap.id))
                    .collect::<Vec<_>>()
                    .join(" · ")
            ),
        };
        let title = match numbered {
            Some(id) => format!("{title}（撤销快照 #{}「{}」）", id.0, record.title),
            None => title,
        };
        let (primary, first) = &snapshots[0];
        let mut builder = PlanBuilder::new(title, RecordKind::Rollback, primary.clone());
        if let SnapshotScope::Project(_) = primary {
            builder = builder.command(format!("fangcun rollback {}", first.id));
        }
        // 后来哪个快照也动过这个路径：报给人先回滚那一条。
        let journal_snap = self.journal.read_snapshot()?;
        let records = &journal_snap.records;
        let later = |scope: &SnapshotScope, path: &Path, after: u32| -> Option<(String, u32)> {
            let ids = snapshot::list(&self.home, scope);
            ids.iter().rev().filter(|id| id.0 > after).find_map(|id| {
                let snap = snapshot::load(&self.home, scope, *id).ok()?;
                snap.entries.iter().any(|e| e.path == path).then(|| {
                    let title = records
                        .iter()
                        .find(|r| {
                            rollback::scopes_of(r)
                                .iter()
                                .any(|(s, i)| i == id && s.normalized() == scope.normalized())
                        })
                        .map_or_else(|| snap.title.clone(), |r| r.title.clone());
                    (title, id.0)
                })
            })
        };
        let write_scope = self.write_scope()?;
        rollback::plan(
            &self.home,
            self.secrets.as_ref(),
            &write_scope,
            &record,
            &snapshots,
            &later,
            &mut builder,
        )?;
        Ok(self.issue(builder))
    }

    /// 应用一份计划。写入只发生在这里。
    ///
    /// 只认这个内核出过、还没应用的计划，按编号找回动作；传进来的标题和每一行不参与执行。
    /// 应用失败时计划作废，要重新预览。
    pub fn apply(&self, plan: &ChangePlan) -> Result<Applied> {
        self.require_write("apply")?;
        // B16：串行化整个写事务（取计划、范围检查、状态核对、快照、钥匙串、写盘、补偿与缓存刷新）。
        let _tx = self
            .apply_lock
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        // C-07：进程间也串行。拿锁排在取计划前面：等超时的话计划还在，可以再点一次。
        let lock = self.write_lock().map_err(crate::materializer::unchanged)?;
        let issued = self
            .pending
            .lock()
            .ok()
            .and_then(|mut pending| pending.remove(&plan.id))
            .ok_or(Error::PlanNotFound(plan.id))?;
        let scope = self.write_scope()?;
        let applied = crate::materializer::apply(
            &issued,
            &ApplyContext {
                home: &self.home,
                user_home: &self.user_home,
                scope: &scope,
                journal: &self.journal,
                trigger: self.origin,
                secrets: self.secrets.as_ref(),
            },
        )?;
        // 快照保留期（6.7）：清理失败不影响这次应用。清理也在写锁里，不会删掉别人正在用的备份。
        if let Ok(settings) = crate::settings::Settings::load(&self.home) {
            let keep = usize::try_from(settings.snapshot_keep).unwrap_or(usize::MAX);
            let _ = crate::materializer::snapshot::prune(&self.home, settings.snapshot_days, keep);
        }
        drop(lock);
        // 写入落盘后失效受影响路径的目录哈希缓存与漂移缓存，并静默增量刷新内存扫描缓存与清单指纹（QA-05、N02）。
        if let Some(body) = &issued.body {
            for action in &body.actions {
                self.dir_hashes.invalidate_prefix(&action.path);
            }
        }
        self.invalidate_drift_cache();
        self.refresh_scan_silently();
        self.record_manifest_stamps();
        Ok(applied)
    }
}

fn scope_label(scope: &SnapshotScope) -> String {
    match scope {
        SnapshotScope::Project(root) => crate::scanner::project_name(root),
        SnapshotScope::Global => "全局层".to_owned(),
    }
}

/// 按号找不到记录时的说法：这个范围现在最新是几号；别的范围有同号的也说出来。
fn missing_snapshot(records: &[Record], wanted: &SnapshotScope, id: SnapshotId) -> Error {
    let mut latest = None;
    let mut elsewhere = std::collections::BTreeSet::new();
    for (scope, other) in records
        .iter()
        .flat_map(crate::materializer::rollback::scopes_of)
    {
        let scope = scope.normalized();
        if scope == *wanted {
            latest = latest.max(Some(other));
        } else if other == id {
            elsewhere.insert(scope_label(&scope));
        }
    }
    let name = scope_label(wanted);
    let gap = if name.ends_with(|c: char| c.is_ascii()) {
        " "
    } else {
        ""
    };
    let mut text = format!("{name} 的快照 #{}。", id.0);
    text.push_str(&match latest {
        Some(latest) => format!("{name}{gap}现在最新的快照是 #{}", latest.0),
        None => format!("{name}{gap}还没有快照"),
    });
    if !elsewhere.is_empty() {
        let list: Vec<String> = elsewhere.into_iter().collect();
        text.push_str(&format!(
            "。#{} 是另一个范围的快照：{}",
            id.0,
            list.join("、")
        ));
    }
    Error::NotFound(text)
}

fn read_manifest_stamp(root: &Path) -> [Option<crate::model::ContentHash>; 2] {
    let hash_file = |name: &str| -> Option<crate::model::ContentHash> {
        let bytes = std::fs::read(root.join(name)).ok()?;
        Some(crate::library::content::hash_bytes(&bytes))
    };
    [
        hash_file(crate::paths::MANIFEST_FILE),
        hash_file(crate::paths::LOCK_FILE),
    ]
}

/// 新清单的说明，例如「清单：2 个目标工具、21 个 skill、1 个 MCP、正本 AGENTS.md」。
fn manifest_summary(manifest: &crate::manifest::Manifest) -> String {
    let mut parts = vec![format!("{} 个目标工具", manifest.project.targets.len())];
    if !manifest.skills.is_empty() {
        parts.push(format!("{} 个 skill", manifest.skills.len()));
    }
    if !manifest.mcp.is_empty() {
        parts.push(format!("{} 个 MCP", manifest.mcp.len()));
    }
    if let Some(instructions) = &manifest.instructions {
        parts.push(format!("正本 {}", instructions.canonical));
    }
    format!("清单：{}", parts.join("、"))
}

/// 新锁的说明，例如「锁：21 个 skill、1 个 MCP、1 份指令」。
fn lock_counts(lock: &Lock) -> String {
    let mut parts = Vec::new();
    for (count, label) in [
        (lock.skills.len(), "个 skill"),
        (lock.mcp.len(), "个 MCP"),
        (lock.instructions.len(), "份指令"),
    ] {
        if count > 0 {
            parts.push(format!("{count} {label}"));
        }
    }
    if parts.is_empty() {
        "锁：还没有资产".to_owned()
    } else {
        format!("锁：{}", parts.join("、"))
    }
}

/// 锁的变更说明，例如「新增 tdd；更新 skill-b；去掉 old」。
fn lock_summary(previous: Option<&Lock>, next: &Lock) -> String {
    fn names<T: PartialEq>(
        old: Option<&std::collections::BTreeMap<String, T>>,
        new: &std::collections::BTreeMap<String, T>,
        added: &mut Vec<String>,
        updated: &mut Vec<String>,
        removed: &mut Vec<String>,
    ) {
        for (name, item) in new {
            match old.and_then(|o| o.get(name)) {
                None => added.push(name.clone()),
                Some(before) if before != item => updated.push(name.clone()),
                Some(_) => {}
            }
        }
        if let Some(old) = old {
            removed.extend(old.keys().filter(|k| !new.contains_key(*k)).cloned());
        }
    }
    let (mut added, mut updated, mut removed) = (Vec::new(), Vec::new(), Vec::new());
    names(
        previous.map(|p| &p.skills),
        &next.skills,
        &mut added,
        &mut updated,
        &mut removed,
    );
    names(
        previous.map(|p| &p.mcp),
        &next.mcp,
        &mut added,
        &mut updated,
        &mut removed,
    );
    names(
        previous.map(|p| &p.instructions),
        &next.instructions,
        &mut added,
        &mut updated,
        &mut removed,
    );
    let mut parts = Vec::new();
    for (label, list) in [("新增", added), ("更新", updated), ("去掉", removed)] {
        if !list.is_empty() {
            parts.push(format!("{label} {}", list.join("、")));
        }
    }
    if parts.is_empty() {
        "重写格式".to_owned()
    } else {
        parts.join("；")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kernel(access: Access) -> Kernel {
        kernel_at(FangcunHome::at("/nonexistent/fangcun-test"), access)
    }

    fn kernel_at(home: FangcunHome, access: Access) -> Kernel {
        Kernel::with_home(home, access)
            .expect("打开内核不应碰磁盘")
            .with_user_home("/nonexistent/fangcun-test-home")
    }

    /// 每个测试一个空的临时 `~/.fangcun`。
    fn temp_home(name: &str) -> FangcunHome {
        let root = std::env::temp_dir().join(format!("fangcun-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        FangcunHome::at(root)
    }

    #[test]
    fn secret_set_records_names_only_and_cannot_be_rolled_back() {
        use crate::materializer::SecretOp;
        let home = temp_home("secret-set");
        let kernel = kernel_at(home, Access::ReadWrite);
        let value = crate::secrets::SecretValue::new("tok_abcdefghijkl");
        assert_eq!(kernel.secret_set("gh", &value).unwrap(), SecretOp::Store);
        let other = crate::secrets::SecretValue::new("tok_zzzzzzzzzzzz");
        assert_eq!(kernel.secret_set("gh", &other).unwrap(), SecretOp::Replace);
        assert!(kernel.secret_set("bad name", &value).is_err());
        let listed = kernel.secrets().unwrap();
        assert_eq!(listed.len(), 1);
        assert!(listed[0].stored);
        assert!(kernel.secret_remove("gh").unwrap());
        assert!(!kernel.secret_remove("gh").unwrap());
        let records = kernel.log(&RecordFilter::default()).unwrap();
        let titles: Vec<&str> = records.iter().map(|r| r.title.as_str()).collect();
        assert_eq!(
            titles,
            ["删除钥匙串里的 gh", "替换钥匙串里的 gh", "gh 存入钥匙串"]
        );
        assert!(!serde_json::to_string(&records).unwrap().contains("tok_"));
        assert!(matches!(
            kernel.plan_rollback_record(&records[0].id),
            Err(Error::Blocked(_))
        ));
    }

    #[test]
    fn opening_does_not_create_the_home_directory() {
        let kernel = kernel(Access::ReadOnly);
        assert!(!kernel.home().root().exists());
    }

    #[test]
    fn read_only_kernel_refuses_every_write_use_case() {
        let kernel = kernel(Access::ReadOnly);
        let root = Path::new("/nonexistent/project");
        let plan = ChangePlan {
            id: 0,
            title: String::new(),
            changes: Vec::new(),
            notes: Vec::new(),
            blocked: false,
            writes_keychain: false,
            irrevocable: false,
            external_paths: Vec::new(),
            body: None,
        };

        let refusals = [
            kernel.plan_init(root, true, None).err(),
            kernel.plan_unregister_project(root).err(),
            kernel.plan_add(root, "tdd").err(),
            kernel.plan_adopt("tdd").err(),
            kernel.plan_adopt_with_scope("tdd", true).err(),
            kernel.plan_finding("duplicate:tdd").err(),
            kernel.plan_finding("secret:mcp").err(),
            kernel.plan_secret_migrate("secret:mcp", &[]).err(),
            kernel
                .plan_remove_global(
                    None,
                    &[crate::global::GlobalItemRef {
                        kind: None,
                        name: "tdd".to_owned(),
                    }],
                )
                .err(),
            kernel
                .plan_adopt_and_remove_global(
                    GlobalRemoveScope::AllFullTools,
                    &[crate::global::GlobalItemRef {
                        kind: None,
                        name: "tdd".to_owned(),
                    }],
                )
                .err(),
            kernel
                .plan_demote_global(&["tdd".to_owned()], &[root.to_path_buf()])
                .err(),
            kernel
                .plan_add_custom_mcp(
                    root,
                    &CustomMcpInput {
                        name: "demo".to_owned(),
                        command: "npx".to_owned(),
                        args: Vec::new(),
                        env: BTreeMap::new(),
                    },
                )
                .err(),
            kernel.add_local_source("mine", root).err(),
            kernel
                .bind_asset_source("tdd", crate::model::AssetKind::Skill, "local:mine")
                .err(),
            kernel.check_upstream().err(),
            kernel.plan_lock(root).err(),
            kernel.plan_export_skills_lock(root).err(),
            kernel.plan_sync(root).err(),
            kernel.plan_update(None, &[]).err(),
            kernel.plan_rollback(root, SnapshotId(1)).err(),
            kernel.plan_rollback_record("rec-1").err(),
            kernel.apply(&plan).err(),
            kernel
                .secret_set("t", &crate::secrets::SecretValue::new("x"))
                .err(),
            kernel.secret_remove("t").err(),
        ];
        for refusal in refusals {
            assert!(
                matches!(refusal, Some(Error::ReadOnly(_))),
                "得到的是 {refusal:?}"
            );
        }
    }

    #[test]
    fn concurrent_queries_scan_once() {
        let home = temp_home("concurrent");
        let kernel = kernel_at(home.clone(), Access::ReadOnly);
        std::thread::scope(|scope| {
            for _ in 0..6 {
                scope.spawn(|| kernel.overview().expect("概览"));
            }
        });
        let records = kernel.log(&RecordFilter::default()).expect("读记录");
        assert_eq!(records.len(), 1, "并发查询只应扫一次：{records:?}");
        kernel.rescan().expect("重扫");
        let ids: std::collections::BTreeSet<String> = kernel
            .log(&RecordFilter::default())
            .expect("读记录")
            .into_iter()
            .map(|r| r.id)
            .collect();
        assert_eq!(ids.len(), 2, "每条体检记录的编号都不同");
        let _ = std::fs::remove_dir_all(home.root());
    }

    #[test]
    fn checkups_are_kept_in_the_journal_across_runs() {
        let home = temp_home("journal");
        let first = kernel_at(home.clone(), Access::ReadOnly);
        first.overview().expect("概览");
        let records = first.log(&RecordFilter::default()).expect("读记录");
        assert_eq!(records[0].trigger, Trigger::FirstLaunch);
        assert!(records[0].title.starts_with("首次体检"));
        assert!(
            home.journal_dir()
                .join(crate::journal::RECORDS_FILE)
                .is_file()
        );

        // 再开一次：读得到上次的记录，这次不算首次。
        let second = kernel_at(home.clone(), Access::ReadOnly);
        second.rescan().expect("重扫");
        let records = second.log(&RecordFilter::default()).expect("读记录");
        assert_eq!(records.len(), 2);
        assert_eq!(records[0].trigger, Trigger::Desktop);
        assert!(records[0].title.starts_with("体检"));
        // 只写了 journal 一个子目录。
        let entries: Vec<_> = std::fs::read_dir(home.root()).expect("列目录").collect();
        assert_eq!(entries.len(), 1);
        let _ = std::fs::remove_dir_all(home.root());
    }

    #[test]
    fn cli_records_only_explicit_checkups() {
        let home = temp_home("cli");
        let cli = kernel_at(home.clone(), Access::ReadOnly).with_origin(Trigger::Cli);
        cli.overview().expect("概览");
        assert!(
            cli.log(&RecordFilter::default())
                .expect("读记录")
                .is_empty()
        );
        assert!(!home.root().exists(), "顺带的扫描不写记录");
        cli.doctor().expect("体检");
        let records = cli.log(&RecordFilter::default()).expect("读记录");
        assert_eq!(records.len(), 1);
        assert_eq!(records[0].trigger, Trigger::Cli);
        let _ = std::fs::remove_dir_all(home.root());
    }

    #[test]
    fn first_two_tools_are_fully_supported_and_the_rest_scan_only() {
        let tools = kernel(Access::ReadOnly).tools();
        let full: Vec<&str> = tools
            .iter()
            .filter(|t| t.support == crate::adapter::SupportLevel::Full)
            .map(|t| t.id.as_str())
            .collect();
        assert_eq!(
            full,
            [ToolId::ANTIGRAVITY, ToolId::CLAUDE_CODE, ToolId::CODEX]
        );
        // 完整支持 Antigravity、Claude Code、Codex，其余 6 个工具只读扫描。
        assert_eq!(tools.len(), 9);
    }

    #[test]
    fn read_only_usage_cache_never_writes_to_disk() {
        let base = std::env::temp_dir().join(format!("fangcun-usage-ro-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let user_home = base.join("user");
        let proj = user_home.join("work/demo");
        let sessions = user_home.join(".claude/projects/demo");
        std::fs::create_dir_all(&proj).unwrap();
        std::fs::create_dir_all(&sessions).unwrap();
        let now = Timestamp::now().0;
        let line = format!(
            r#"{{"timestamp":"{now}","cwd":"{}","message":{{"content":[{{"type":"tool_use","name":"Skill","input":{{"skill":"tdd"}}}}]}}}}"#,
            proj.display()
        );
        let session_file = sessions.join("s1.jsonl");
        std::fs::write(&session_file, format!("{line}\n")).unwrap();

        // 只读 + CLI：顺带查询不建任何目录，显式 doctor 也只建 journal/，绝不写 state/usage-cache.json。
        let ro_home = FangcunHome::at(base.join("fc-ro"));
        let ro = Kernel::with_home(ro_home.clone(), Access::ReadOnly)
            .unwrap()
            .with_origin(Trigger::Cli)
            .with_user_home(&user_home);
        let ov = ro.overview().unwrap();
        assert_eq!(ov.projects, 1);
        assert!(!ro_home.root().exists(), "只读顺带扫描不应建方寸目录");
        ro.doctor().unwrap();
        let entries: Vec<_> = std::fs::read_dir(ro_home.root()).unwrap().collect();
        assert_eq!(
            entries.len(),
            1,
            "只读模式只能写 journal/，不能落盘 usage-cache.json"
        );
        assert!(!ro_home.state_dir().join("usage-cache.json").exists());

        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn concurrent_rescan_and_readers_never_deadlock() {
        let home = temp_home("concurrent-rescan");
        let kernel = kernel_at(home.clone(), Access::ReadOnly);
        // 先完成冷扫描，让所有读者路径命中 RwLock 读路径。
        kernel.overview().expect("冷概览");
        std::thread::scope(|scope| {
            scope.spawn(|| {
                for _ in 0..4 {
                    kernel.rescan().expect("并发重扫");
                }
            });
            for _ in 0..6 {
                scope.spawn(|| {
                    for _ in 0..10 {
                        let _ = kernel.overview().expect("概览");
                        let _ = kernel.projects().expect("项目");
                        let _ = kernel.doctor().expect("体检");
                        let _ = kernel.log(&RecordFilter::default()).expect("日志");
                    }
                });
            }
        });
        let _ = std::fs::remove_dir_all(home.root());
    }

    #[test]
    fn watcher_drift_cache_and_incremental_refresh_paths_track_edits() {
        use crate::materializer::ledger::{Ledger, OwnedPath, PathKind};
        use crate::watcher::KernelEvent;

        let base = std::env::temp_dir().join(format!("fangcun-drift-cache-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let home = FangcunHome::at(base.join("fc"));
        let proj = base.join("proj");
        let skill_dir = proj.join(".agents/skills/demo");
        std::fs::create_dir_all(&skill_dir).unwrap();
        let skill_md = skill_dir.join("SKILL.md");
        std::fs::write(&skill_md, "---\nname: demo\n---\nv1\n").unwrap();

        let original_hash = crate::library::content::hash_dir(&skill_dir);
        crate::registry::register_found(&home, std::slice::from_ref(&proj)).unwrap();
        let ledger = Ledger {
            project: proj.clone(),
            mode: Some(crate::model::SyncMode::Vendor),
            paths: vec![OwnedPath {
                path: ".agents/skills/demo".to_owned(),
                kind: PathKind::SkillDir,
                asset: "demo".to_owned(),
                target: None,
                hash: Some(original_hash.0.clone()),
            }],
            keys: Vec::new(),
        };
        let ledger_file = Ledger::file(&home, &proj);
        std::fs::create_dir_all(ledger_file.parent().unwrap()).unwrap();
        std::fs::write(&ledger_file, ledger.to_toml().unwrap()).unwrap();

        let kernel = Kernel::with_home(home.clone(), Access::ReadWrite)
            .unwrap()
            .with_user_home(base.join("user"));
        kernel.set_watcher_active(true);
        assert!(kernel.refresh_drift().unwrap().is_empty());
        assert_eq!(kernel.overview().unwrap().pending, 0);

        // 修改 vendor 目录内的文件，通过增量路径刷新立即发现漂移。
        std::fs::write(&skill_md, "---\nname: demo\n---\nv2-edited\n").unwrap();
        let events = kernel
            .refresh_drift_paths(std::slice::from_ref(&skill_md))
            .unwrap();
        assert!(
            events
                .iter()
                .any(|e| matches!(e, KernelEvent::DriftDetected { asset, .. } if asset == "demo")),
            "应增量检出 demo 漂移：{events:?}"
        );
        assert_eq!(kernel.overview().unwrap().pending, 1);

        // 还原后通过增量路径刷新结算为 0 待处理。
        std::fs::write(&skill_md, "---\nname: demo\n---\nv1\n").unwrap();
        let events = kernel
            .refresh_drift_paths(std::slice::from_ref(&skill_md))
            .unwrap();
        assert!(events.is_empty());
        assert_eq!(kernel.overview().unwrap().pending, 0);

        let _ = std::fs::remove_dir_all(&base);
    }
}
