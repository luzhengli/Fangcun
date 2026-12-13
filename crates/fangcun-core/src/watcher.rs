//! 监听器（F4、7.2、M1-15）：监听已登记项目的 `.agents/skills` 和资产库正本，发现漂移。
//!
//! 监听器只发现、只记录，不改任何受管文件。验收：Agent 改了 skill，五秒内出现漂移提示。
//! 只在桌面应用里常驻；命令行每次运行时直接比对，不启动监听。

use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::model::ProjectId;
use crate::{Error, Result};

/// 内核主动推给外壳的事件。桌面外壳把它转发给界面，命令行不订阅。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "kebab-case", tag = "type")]
#[ts(export)]
pub enum KernelEvent {
    /// 受管副本被修改。
    DriftDetected { project: ProjectId, asset: String },
    /// 项目的 `fangcun.toml` 或 `fangcun.lock` 被外部编辑（§6.1 #7）。
    ManifestChanged { project: ProjectId },
    /// 活动记录有新增。界面据此刷新待处理数和活动页。
    JournalChanged,
}

/// 一条监听目标：路径与是否递归监听。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WatchSpec {
    pub path: PathBuf,
    pub recursive: bool,
}

/// 事件的接收方。外壳实现它。
pub trait EventSink: Send + Sync {
    fn emit(&self, event: KernelEvent);
}

/// 监听一组目录（递归），有变化时调 `on_change`：一阵变化停下 0.5 秒后调一次，
/// 免得 Agent 连着写几个文件时反复检测。macOS 用 FSEvents（`notify`）。
pub struct Watcher {
    _inner: notify::RecommendedWatcher,
}

impl std::fmt::Debug for Watcher {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Watcher")
    }
}

/// 一阵变化停下多久才算完。
const QUIET: std::time::Duration = std::time::Duration::from_millis(500);

impl Watcher {
    /// 开始监听。不存在的目录跳过。`on_change` 在监听器自己的线程里调。
    pub fn start(paths: Vec<PathBuf>, on_change: Arc<dyn Fn() + Send + Sync>) -> Result<Self> {
        Self::start_with_paths(paths, Arc::new(move |_| on_change()))
    }

    /// 开始监听，并在防抖结束后把这段时间内汇总、去重后的变更路径列表交给 `on_change`，
    /// 让内核只复核受影响的项目或正本，避免盲扫全部项目。
    pub fn start_with_paths(
        paths: Vec<PathBuf>,
        on_change: Arc<dyn Fn(Vec<PathBuf>) + Send + Sync>,
    ) -> Result<Self> {
        let specs = paths
            .into_iter()
            .map(|path| WatchSpec {
                path,
                recursive: true,
            })
            .collect();
        Self::start_with_specs(specs, on_change)
    }

    /// 按显式递归/非递归规格开始监听（用于对项目根目录非递归监听 `fangcun.toml`/`fangcun.lock`）。
    pub fn start_with_specs(
        specs: Vec<WatchSpec>,
        on_change: Arc<dyn Fn(Vec<PathBuf>) + Send + Sync>,
    ) -> Result<Self> {
        use notify::Watcher as _;
        let (tx, rx) = std::sync::mpsc::channel::<notify::Result<notify::Event>>();
        let mut inner = notify::recommended_watcher(tx)
            .map_err(|e| Error::Source(format!("文件监听启动失败：{e}")))?;
        let mut watched: BTreeSet<(PathBuf, bool)> = BTreeSet::new();
        for spec in specs.into_iter().filter(|s| s.path.exists()) {
            let mode = if spec.recursive {
                notify::RecursiveMode::Recursive
            } else {
                notify::RecursiveMode::NonRecursive
            };
            if !watched.insert((spec.path.clone(), spec.recursive)) {
                continue;
            }
            inner
                .watch(&spec.path, mode)
                .map_err(|e| Error::Source(format!("监听 {} 失败：{e}", spec.path.display())))?;
        }
        std::thread::Builder::new()
            .name("fangcun-watcher".to_owned())
            .spawn(move || {
                while let Ok(first) = rx.recv() {
                    let mut changed = BTreeSet::new();
                    if let Ok(event) = first {
                        changed.extend(event.paths);
                    }
                    while let Ok(next) = rx.recv_timeout(QUIET) {
                        if let Ok(event) = next {
                            changed.extend(event.paths);
                        }
                    }
                    on_change(changed.into_iter().collect());
                }
            })
            .map_err(|e| Error::Source(format!("文件监听启动失败：{e}")))?;
        Ok(Self { _inner: inner })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU32, Ordering};

    #[test]
    fn calls_back_once_after_a_burst_of_writes() {
        let dir = std::env::temp_dir().join(format!("fangcun-watch-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let dir = crate::scanner::fsutil::canonical(&dir);
        let calls = Arc::new(AtomicU32::new(0));
        let seen = Arc::clone(&calls);
        let watcher = Watcher::start(
            vec![dir.clone()],
            Arc::new(move || {
                seen.fetch_add(1, Ordering::SeqCst);
            }),
        )
        .unwrap();
        // FSEvents 开始监听要一点时间。
        std::thread::sleep(std::time::Duration::from_millis(300));
        for i in 0..5 {
            std::fs::write(dir.join(format!("f{i}")), "x").unwrap();
        }
        // 验收是五秒内（F4）。
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while calls.load(Ordering::SeqCst) == 0 && std::time::Instant::now() < deadline {
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        assert!(calls.load(Ordering::SeqCst) >= 1);
        drop(watcher);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
