//! 菜单栏托盘图标与菜单（6.1、D-29、D-45）。
//!
//! - 图标遵循 D-29 规范：36×36（18pt@2x）单色模板图「方中之方」（圆角外框 + 实心内方），
//!   `icon_as_template(true)` 自动适配 macOS 浅色/深色菜单栏；有待处理项时右上角加小圆点，不放数字。
//! - 点击菜单里的待处理项时唤起主窗口并派发 `"navigate"` 事件（payload 为前端路由字符串，如
//!   `"/activity?record=<id>"`），直达对应决定卡片。
//! - 漂移系统通知默认关闭（`settings.notify_drift == false`），仅在用户手动开启时于本机触发。

use fangcun_core::Kernel;
use fangcun_core::journal::{Record, RecordFilter, RecordStatus};
use fangcun_core::watcher::KernelEvent;
use tauri::image::Image;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::TrayIconBuilder;
use tauri::{AppHandle, Emitter, Manager};

use crate::state::AppState;

const TRAY_ID: &str = "fangcun-tray";
const MENU_HEADER: &str = "tray-header";
const MENU_PENDING_PREFIX: &str = "tray-pending:";
const MENU_ALL_PENDING: &str = "tray-all-pending";
const MENU_OPEN: &str = "tray-open";
const MENU_CHECKUP: &str = "tray-checkup";
const MENU_UPSTREAM: &str = "tray-upstream";
const MENU_QUIT: &str = "tray-quit";

/// 托盘菜单里最多展开多少条待处理直达项。
const MAX_PENDING_ITEMS: usize = 6;

/// 托盘图标边长（18pt @2x Retina）。
const ICON_SIZE: u32 = 36;

/// 派发给前端路由的导航事件名（payload 为路由路径字符串）。
pub const NAVIGATE_EVENT: &str = "navigate";

/// 在 `.setup()` 中挂载菜单栏图标。初始状态零磁盘 IO，后续由后台扫描/监听异步刷新。
pub fn init(app: &tauri::App) -> tauri::Result<()> {
    let h = app.handle();
    let menu = build_menu(h, &[])?;
    let icon = tray_image(false);
    TrayIconBuilder::with_id(TRAY_ID)
        .icon(icon)
        .icon_as_template(true)
        .tooltip("方寸")
        .menu(&menu)
        .show_menu_on_left_click(true)
        .on_menu_event(|app, event| handle_menu_event(app, event.id().as_ref()))
        .build(app)?;
    Ok(())
}

/// 在后台读取当前待处理列表，并切回主线程原子刷新托盘图标与菜单。
pub fn refresh(app: &AppHandle) {
    let handle = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let kernel = handle.state::<AppState>().current();
        let pending: Vec<Record> = kernel
            .log(&RecordFilter::default())
            .unwrap_or_default()
            .into_iter()
            .filter(|r| r.status == RecordStatus::Pending)
            .collect();
        let ui_handle = handle.clone();
        let _ = handle.run_on_main_thread(move || {
            let Some(tray) = ui_handle.tray_by_id(TRAY_ID) else {
                return;
            };
            let has_pending = !pending.is_empty();
            if let Ok(menu) = build_menu(&ui_handle, &pending) {
                let _ = tray.set_menu(Some(menu));
            }
            let _ = tray.set_icon(Some(tray_image(has_pending)));
            let _ = tray.set_icon_as_template(true);
            let tooltip = if has_pending {
                format!("方寸 · 待处理 {} 项", pending.len())
            } else {
                "方寸".to_owned()
            };
            let _ = tray.set_tooltip(Some(&tooltip));
        });
    });
}

/// 仅当用户在设置中主动开启 `notify_drift` 时，对文件监听新发现的漂移发送一条本机通知（零联网）。
pub fn maybe_notify_drift(kernel: &Kernel, events: &[KernelEvent]) {
    let drifts: Vec<(&str, &str)> = events
        .iter()
        .filter_map(|event| match event {
            KernelEvent::DriftDetected { project, asset } => {
                Some((project.0.as_str(), asset.as_str()))
            }
            KernelEvent::JournalChanged | KernelEvent::ManifestChanged { .. } => None,
        })
        .collect();
    if drifts.is_empty() {
        return;
    }
    if !kernel.settings().ok().is_some_and(|s| s.notify_drift) {
        return;
    }
    let body = if drifts.len() == 1 {
        let (project, asset) = drifts[0];
        let project_name = std::path::Path::new(project)
            .file_name()
            .map_or(project, |n| n.to_str().unwrap_or(project));
        format!("{project_name} · {asset} 与锁定版本不一致")
    } else {
        format!("检测到 {} 处本地改动，请打开方寸审阅处理", drifts.len())
    };
    send_local_notification("检测到本地改动", &body);
}

#[cfg(target_os = "macos")]
fn send_local_notification(subtitle: &str, body: &str) {
    let subtitle = subtitle.to_owned();
    let body = body.to_owned();
    std::thread::spawn(move || {
        // 通过 argv 传参，绝不拼接 AppleScript 字符串。
        let script = r#"on run argv
display notification (item 1 of argv) with title "方寸" subtitle (item 2 of argv)
end run"#;
        let _ = std::process::Command::new("osascript")
            .arg("-e")
            .arg(script)
            .arg(&body)
            .arg(&subtitle)
            .status();
    });
}

#[cfg(not(target_os = "macos"))]
fn send_local_notification(_subtitle: &str, _body: &str) {}

fn handle_menu_event(app: &AppHandle, id: &str) {
    if let Some(record_id) = id.strip_prefix(MENU_PENDING_PREFIX) {
        show_main_window(app);
        let route = pending_record_route(record_id);
        let _ = app.emit(NAVIGATE_EVENT, route);
        return;
    }
    match id {
        MENU_ALL_PENDING => {
            show_main_window(app);
            let _ = app.emit(NAVIGATE_EVENT, "/activity");
        }
        MENU_OPEN => {
            show_main_window(app);
        }
        MENU_CHECKUP => {
            show_main_window(app);
            let _ = app.emit(NAVIGATE_EVENT, "/checkup");
        }
        MENU_UPSTREAM => {
            AppState::check_upstream_now(app);
        }
        MENU_QUIT => {
            app.exit(0);
        }
        _ => {}
    }
}

fn show_main_window(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
    }
}

fn build_menu(app: &AppHandle, pending: &[Record]) -> tauri::Result<Menu<tauri::Wry>> {
    let menu = Menu::new(app)?;
    let header_text = if pending.is_empty() {
        "一切正常".to_owned()
    } else {
        format!("待处理 · {} 项", pending.len())
    };
    let header = MenuItem::with_id(app, MENU_HEADER, &header_text, false, None::<&str>)?;
    menu.append(&header)?;

    for record in pending.iter().take(MAX_PENDING_ITEMS) {
        let label = format_pending_label(record);
        let id = format!("{MENU_PENDING_PREFIX}{}", record.id);
        let item = MenuItem::with_id(app, &id, &label, true, None::<&str>)?;
        menu.append(&item)?;
    }
    if pending.len() > MAX_PENDING_ITEMS {
        let all = MenuItem::with_id(app, MENU_ALL_PENDING, "查看全部待处理…", true, None::<&str>)?;
        menu.append(&all)?;
    }

    menu.append(&PredefinedMenuItem::separator(app)?)?;
    menu.append(&MenuItem::with_id(
        app,
        MENU_OPEN,
        "打开方寸",
        true,
        None::<&str>,
    )?)?;
    menu.append(&MenuItem::with_id(
        app,
        MENU_CHECKUP,
        "重新体检",
        true,
        None::<&str>,
    )?)?;
    menu.append(&MenuItem::with_id(
        app,
        MENU_UPSTREAM,
        "检查更新",
        true,
        None::<&str>,
    )?)?;
    menu.append(&PredefinedMenuItem::separator(app)?)?;
    menu.append(&MenuItem::with_id(
        app,
        MENU_QUIT,
        "退出方寸",
        true,
        None::<&str>,
    )?)?;
    Ok(menu)
}

fn format_pending_label(record: &Record) -> String {
    let raw = if record.project_label.is_empty() {
        format!("● {}", record.title)
    } else {
        format!("● {} · {}", record.project_label, record.title)
    };
    let mut chars = raw.chars();
    let head: String = chars.by_ref().take(42).collect();
    if chars.next().is_some() {
        format!("{head}…")
    } else {
        head
    }
}

/// 构造待处理项深链路由：`/activity?record=<percent-encoded-id>`。
pub fn pending_record_route(record_id: &str) -> String {
    let mut encoded = String::with_capacity(record_id.len());
    for byte in record_id.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                encoded.push(char::from(byte));
            }
            _ => {
                use std::fmt::Write;
                let _ = write!(encoded, "%{byte:02X}");
            }
        }
    }
    format!("/activity?record={encoded}")
}

fn tray_image(has_pending: bool) -> Image<'static> {
    Image::new_owned(render_tray_rgba(has_pending), ICON_SIZE, ICON_SIZE)
}

/// 生成 36×36（18pt@2x）单色模板图 RGBA：
/// - 「方中之方」（D-29）：圆角描边外方 + 实心圆角内方
/// - `has_pending` 时右上角切出清晰留白并画实心小圆点
/// - 4×4 超采样抗锯齿，RGB 全 0、通过 Alpha 表达轮廓，交由 macOS 模板着色适配深浅色。
fn render_tray_rgba(has_pending: bool) -> Vec<u8> {
    let size = ICON_SIZE as usize;
    let mut rgba = vec![0u8; size * size * 4];
    let center = ICON_SIZE as f32 * 0.5;
    // 外方：28×28 px (14pt)，圆角 5.5px，描边 3.0px (1.5pt)。
    let outer_half = 12.5_f32;
    let outer_radius = 5.5_f32;
    let stroke_half = 1.5_f32;
    // 内方：10×10 px (5pt)，圆角 2.0px，实心。
    let inner_half = 5.0_f32;
    let inner_radius = 2.0_f32;
    // 右上角待处理小圆点与切角留白。
    let dot_cx = 31.0_f32;
    let dot_cy = 5.0_f32;
    let dot_r = 3.4_f32;
    let cutout_r = 5.2_f32;

    for y in 0..size {
        for x in 0..size {
            let mut hits = 0u32;
            for sy in 0..4 {
                for sx in 0..4 {
                    let px = x as f32 + (sx as f32 + 0.5) * 0.25;
                    let py = y as f32 + (sy as f32 + 0.5) * 0.25;
                    let dx = (px - center).abs();
                    let dy = (py - center).abs();

                    let outer_sd = rounded_box_sdf(dx, dy, outer_half, outer_radius);
                    let in_outer = outer_sd.abs() <= stroke_half;
                    let inner_sd = rounded_box_sdf(dx, dy, inner_half, inner_radius);
                    let in_inner = inner_sd <= 0.0;

                    let mut painted = in_outer || in_inner;
                    if has_pending {
                        let ddx = px - dot_cx;
                        let ddy = py - dot_cy;
                        let dist_sq = ddx * ddx + ddy * ddy;
                        if dist_sq <= cutout_r * cutout_r {
                            painted = false;
                        }
                        if dist_sq <= dot_r * dot_r {
                            painted = true;
                        }
                    }
                    if painted {
                        hits += 1;
                    }
                }
            }
            let alpha = ((hits * 255 + 8) / 16) as u8;
            let idx = (y * size + x) * 4;
            rgba[idx + 3] = alpha;
        }
    }
    rgba
}

fn rounded_box_sdf(abs_x: f32, abs_y: f32, half: f32, radius: f32) -> f32 {
    let qx = abs_x - (half - radius);
    let qy = abs_y - (half - radius);
    let outside = (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt();
    let inside = qx.max(qy).min(0.0);
    outside + inside - radius
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tray_template_icons_are_monochrome_and_distinguish_pending_dot() {
        let normal = render_tray_rgba(false);
        let pending = render_tray_rgba(true);
        assert_eq!(normal.len(), (ICON_SIZE * ICON_SIZE * 4) as usize);
        assert_eq!(pending.len(), normal.len());
        // 模板图 RGB 全部为 0，仅用 alpha。
        for pixels in [normal.as_chunks::<4>().0, pending.as_chunks::<4>().0] {
            for &[r, g, b, _] in pixels {
                assert_eq!((r, g, b), (0, 0, 0));
            }
        }
        // 中心实心内方应当全不透明。
        let center_idx = (18 * ICON_SIZE as usize + 18) * 4;
        assert_eq!(normal[center_idx + 3], 255);
        assert_eq!(pending[center_idx + 3], 255);
        // 右上角圆点中心：normal 透明，pending 不透明。
        let dot_idx = (5 * ICON_SIZE as usize + 31) * 4;
        assert_eq!(normal[dot_idx + 3], 0);
        assert_eq!(pending[dot_idx + 3], 255);
    }

    #[test]
    fn pending_route_percent_encodes_special_chars() {
        assert_eq!(
            pending_record_route("drift-2026-12-13T08:00:00Z-1-tdd"),
            "/activity?record=drift-2026-12-13T08%3A00%3A00Z-1-tdd"
        );
    }
}
