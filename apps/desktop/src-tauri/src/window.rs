//! 主窗口（6.1「关闭窗口」）：红色按钮和 `⌘W` 只隐藏，菜单栏和 Dock 再打开，`⌘Q` 才退出。

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use tauri::{AppHandle, Emitter, Manager};

use crate::state::AppState;

pub const MAIN_WINDOW: &str = "main";

/// 第一次关窗时发给界面的事件，没有载荷。发出时窗口已经隐藏，界面要在下次打开时还看得到。
pub const CLOSE_HINT_EVENT: &str = "close-hint";

/// 等系统退出全屏的动画放完。全屏状态下直接隐藏会留下一块黑屏。
const LEAVE_FULLSCREEN: Duration = Duration::from_millis(900);

/// 恢复并聚焦主窗口。启动失败时内核没有打开，主窗口不该露出来。
pub fn show_main_window(app: &AppHandle) {
    if app.try_state::<AppState>().is_none() {
        return;
    }
    if let Some(window) = app.get_webview_window(MAIN_WINDOW) {
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
    }
}

/// 代替关窗：隐藏主窗口；第一次时让界面说明一次。
pub fn hide_instead_of_close(window: &tauri::Window) {
    if window.is_fullscreen().unwrap_or(false) {
        let _ = window.set_fullscreen(false);
        let window = window.clone();
        std::thread::spawn(move || {
            std::thread::sleep(LEAVE_FULLSCREEN);
            let _ = window.hide();
        });
    } else {
        let _ = window.hide();
    }
    let app = window.app_handle();
    if app.state::<AppState>().take_close_hint() {
        let _ = app.emit(CLOSE_HINT_EVENT, ());
    }
}

/// 这次关窗要不要说明。一次运行最多说一次；设置文件读写不了时仍说明这一次。
pub fn first_close_hint(
    said_this_run: &AtomicBool,
    stored: impl FnOnce() -> fangcun_core::Result<bool>,
) -> bool {
    !said_this_run.swap(true, Ordering::AcqRel) && stored().unwrap_or(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn close_hint_is_said_at_most_once_per_run() {
        let said = AtomicBool::new(false);
        assert!(first_close_hint(&said, || Ok(true)));
        assert!(!first_close_hint(&said, || Ok(true)));
    }

    #[test]
    fn close_hint_follows_the_stored_flag_and_survives_a_broken_file() {
        assert!(!first_close_hint(&AtomicBool::new(false), || Ok(false)));
        assert!(first_close_hint(&AtomicBool::new(false), || Err(
            fangcun_core::Error::NoHomeDir
        )));
    }
}
