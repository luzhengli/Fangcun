use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::time::Duration;

use fangcun_core::Kernel;
use fangcun_core::error::ErrorPayload;
use fangcun_core::scanner::CheckupReport;
use fangcun_core::settings::Settings;
use fangcun_core::watcher::{KernelEvent, Watcher};
use tauri::{Emitter, Manager};

use crate::{tray, window};

/// 应用级状态：全应用共用一个内核。设置页切换只读模式后换一个新内核（7.5）。
pub struct AppState {
    kernel: RwLock<Arc<Kernel>>,
    /// 文件监听（M1-15）。登记了项目、应用了计划后按新的目录重设。
    watcher: Mutex<Option<Watcher>>,
    /// 正在进行的「重新体检」个数。大于 0 时菜单栏写「正在扫描」。
    scans: AtomicUsize,
    /// 这次运行里已经处理过第一次关窗的说明。
    close_hint_said: AtomicBool,
}

/// 计数在丢弃时减回去，扫描中途出错也一样。
struct ScanInProgress<'a>(&'a AtomicUsize);

impl<'a> ScanInProgress<'a> {
    fn begin(count: &'a AtomicUsize) -> Self {
        count.fetch_add(1, Ordering::AcqRel);
        Self(count)
    }
}

impl Drop for ScanInProgress<'_> {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::AcqRel);
    }
}

/// 内核事件发给界面的事件名。界面收到后让对应的查询失效。
pub const KERNEL_EVENT: &str = "kernel-event";

/// 启动时延后上游检查的秒数：避免冷启动瞬间与首次扫描及 WebView 渲染争抢 CPU/IO。
const UPSTREAM_STARTUP_DELAY: Duration = Duration::from_secs(3);

impl AppState {
    pub fn new(kernel: Kernel) -> Self {
        Self {
            kernel: RwLock::new(Arc::new(kernel)),
            watcher: Mutex::new(None),
            scans: AtomicUsize::new(0),
            close_hint_said: AtomicBool::new(false),
        }
    }

    pub fn scanning(&self) -> bool {
        self.scans.load(Ordering::Acquire) > 0
    }

    /// 「重新体检」：重新扫描全盘，期间菜单栏写「正在扫描」，完成后刷新菜单栏。
    pub async fn rescan(app: &tauri::AppHandle) -> Result<CheckupReport, ErrorPayload> {
        let state = app.state::<AppState>();
        let in_progress = ScanInProgress::begin(&state.scans);
        tray::refresh(app);
        let report = state.run(|kernel| kernel.rescan()).await;
        drop(in_progress);
        tray::refresh(app);
        report
    }

    /// 菜单栏点「重新体检」：已经在扫就不再排一次；扫完让界面重读。
    pub fn rescan_from_tray(app: &tauri::AppHandle) {
        if app.state::<AppState>().scanning() {
            return;
        }
        let handle = app.clone();
        tauri::async_runtime::spawn(async move {
            if Self::rescan(&handle).await.is_ok() {
                let _ = handle.emit(KERNEL_EVENT, KernelEvent::JournalChanged);
            }
        });
    }

    /// 第一次关窗要不要让界面说明。记在 `settings.toml`（只读模式下不写）。
    pub fn take_close_hint(&self) -> bool {
        window::first_close_hint(&self.close_hint_said, || {
            Settings::take_close_hint(self.current().home())
        })
    }

    /// 启动时在后台立即预热首次扫描，与 WebView 初始化并行；扫完后刷新菜单栏托盘状态。
    pub fn warmup_scan(app: &tauri::AppHandle) {
        let handle = app.clone();
        tauri::async_runtime::spawn_blocking(move || {
            let kernel = handle.state::<AppState>().current();
            kernel.warmup_scan();
            tray::refresh(&handle);
        });
    }

    /// 按现在登记的项目在后台重设文件监听：不阻塞主线程启动；有变化时按变更路径增量检测漂移，
    /// 新的漂移推给界面（F4：五秒内出提示）并刷新菜单栏托盘与可选本机通知（D-45）。
    pub fn watch(app: &tauri::AppHandle) {
        let handle = app.clone();
        tauri::async_runtime::spawn_blocking(move || {
            let state = handle.state::<AppState>();
            let kernel = state.current();
            let specs = kernel.watch_specs();
            let cb_handle = handle.clone();
            let started = Watcher::start_with_specs(
                specs,
                Arc::new(move |changed| {
                    let kernel = cb_handle.state::<AppState>().current();
                    if let Ok(events) = kernel.refresh_drift_paths(&changed) {
                        tray::maybe_notify_drift(&kernel, &events);
                        for event in events {
                            let _ = cb_handle.emit(KERNEL_EVENT, event);
                        }
                        tray::refresh(&cb_handle);
                    }
                }),
            );
            let active = started.is_ok();
            if let Ok(mut guard) = state.watcher.lock() {
                *guard = started.ok();
            }
            kernel.set_watcher_active(active);
            if active && let Ok(events) = kernel.refresh_drift() {
                for event in events {
                    let _ = handle.emit(KERNEL_EVENT, event);
                }
            }
            tray::refresh(&handle);
        });
    }

    /// 启动时在后台做一次上游检查（9.3：启动时一次 + 手动），错开首帧启动窗口，查到新版本就让界面与托盘刷新。
    pub fn check_upstream_in_background(app: &tauri::AppHandle) {
        let handle = app.clone();
        std::thread::spawn(move || {
            std::thread::sleep(UPSTREAM_STARTUP_DELAY);
            run_upstream_check(&handle);
        });
    }

    /// 窗口重新聚焦时在后台轻量校准清单/锁与本地修改（§6.1 #7），有变更才推事件给界面。
    pub fn recheck_on_focus(app: &tauri::AppHandle) {
        let handle = app.clone();
        tauri::async_runtime::spawn_blocking(move || {
            let kernel = handle.state::<AppState>().current();
            if let Ok(events) = kernel.recheck_project(None)
                && !events.is_empty()
            {
                tray::maybe_notify_drift(&kernel, &events);
                for event in events {
                    let _ = handle.emit(KERNEL_EVENT, event);
                }
                tray::refresh(&handle);
            }
        });
    }

    /// 托盘菜单点击「检查更新」时立即在后台做一次上游检查。
    pub fn check_upstream_now(app: &tauri::AppHandle) {
        let handle = app.clone();
        std::thread::spawn(move || {
            run_upstream_check(&handle);
        });
    }

    pub fn current(&self) -> Arc<Kernel> {
        match self.kernel.read() {
            Ok(guard) => Arc::clone(&guard),
            Err(poisoned) => Arc::clone(&poisoned.into_inner()),
        }
    }

    /// 按设置重新打开内核。旧内核里没应用的计划随之作废。
    pub fn reopen(&self) -> Result<(), ErrorPayload> {
        let kernel = Kernel::open_configured(false).map_err(|error| ErrorPayload::from(&error))?;
        let watching = self
            .watcher
            .lock()
            .ok()
            .is_some_and(|guard| guard.is_some());
        kernel.set_watcher_active(watching);
        match self.kernel.write() {
            Ok(mut guard) => *guard = Arc::new(kernel),
            Err(poisoned) => *poisoned.into_inner() = Arc::new(kernel),
        }
        Ok(())
    }

    /// 在阻塞线程里跑一个内核用例。
    ///
    /// 内核是同步的，会做磁盘 IO。直接在命令里调会卡住界面，所以统一从这里走。
    pub async fn run<T, F>(&self, use_case: F) -> Result<T, ErrorPayload>
    where
        T: Send + 'static,
        F: FnOnce(&Kernel) -> fangcun_core::Result<T> + Send + 'static,
    {
        let kernel = self.current();
        tauri::async_runtime::spawn_blocking(move || use_case(&kernel))
            .await
            .map_err(|join_error| ErrorPayload::internal(join_error.to_string()))?
            .map_err(|error| ErrorPayload::from(&error))
    }
}

fn run_upstream_check(handle: &tauri::AppHandle) {
    let kernel = handle.state::<AppState>().current();
    if let Ok(report) = kernel.check_upstream()
        && !report.items.is_empty()
    {
        let _ = handle.emit(KERNEL_EVENT, KernelEvent::JournalChanged);
    }
    tray::refresh(handle);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scanning_count_returns_to_zero_when_the_scans_end() {
        let count = AtomicUsize::new(0);
        let first = ScanInProgress::begin(&count);
        let second = ScanInProgress::begin(&count);
        assert_eq!(count.load(Ordering::Acquire), 2);
        drop(first);
        assert_eq!(count.load(Ordering::Acquire), 1);
        drop(second);
        assert_eq!(count.load(Ordering::Acquire), 0);
    }
}
