//! 菜单栏托盘图标与菜单（6.1、D-29、D-45）。
//!
//! - 图标遵循 D-29 规范：36×36（18pt@2x）单色模板图「方中之方」（圆角外框 + 实心内方），
//!   `icon_as_template(true)` 自动适配 macOS 浅色/深色菜单栏；有待处理项时右上角加小圆点，不放数字。
//! - 总数读 `overview().pending`，条目是体检里待处理的发现，和收件箱同一个来源。
//! - 点击菜单里的待处理项时唤起主窗口并派发 `"navigate"` 事件（payload 为前端路由字符串，
//!   `"/inbox?finding=<id>"` 或 `"/inbox"`）。
//! - 漂移系统通知默认关闭（`settings.notify_drift == false`），仅在用户手动开启时于本机触发。

use std::sync::atomic::{AtomicU64, Ordering};

use fangcun_core::Kernel;
use fangcun_core::scanner::FindingStatus;
use fangcun_core::settings::SettingsForm;
use fangcun_core::watcher::KernelEvent;
use tauri::image::Image;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::TrayIconBuilder;
use tauri::{AppHandle, Emitter, Manager};

use crate::state::AppState;
use crate::window::show_main_window;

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

/// 收件箱路由。
const INBOX_ROUTE: &str = "/inbox";

/// 菜单栏要显示的内容。
#[derive(Debug, Clone, PartialEq, Eq)]
enum TrayState {
    /// 启动时的扫描或「重新体检」还没完成。
    Scanning,
    /// 内核读不出待处理项。不能说「一切正常」。
    Unavailable,
    Ready {
        pending: u32,
        items: Vec<PendingItem>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct PendingItem {
    finding_id: String,
    title: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Entry {
    Item {
        id: String,
        label: String,
        enabled: bool,
    },
    Separator,
}

/// 在 `.setup()` 中挂载菜单栏图标。初始状态零磁盘 IO，写「正在扫描」，扫完由后台刷新。
pub fn init(app: &tauri::App) -> tauri::Result<()> {
    let h = app.handle();
    let menu = build_menu(h, &TrayState::Scanning)?;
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
    static NEXT: AtomicU64 = AtomicU64::new(1);
    static APPLIED: AtomicU64 = AtomicU64::new(0);
    let ticket = NEXT.fetch_add(1, Ordering::Relaxed);
    let handle = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let state = read_state(&handle);
        let ui_handle = handle.clone();
        let _ = handle.run_on_main_thread(move || {
            if is_latest(&APPLIED, ticket) {
                apply_state(&ui_handle, &state);
            }
        });
    });
}

/// 后发起的刷新先画完时，先发起的那份结果作废。
fn is_latest(applied: &AtomicU64, ticket: u64) -> bool {
    applied.fetch_max(ticket, Ordering::AcqRel) <= ticket
}

fn read_state(app: &AppHandle) -> TrayState {
    let app_state = app.state::<AppState>();
    if app_state.scanning() {
        return TrayState::Scanning;
    }
    let kernel = app_state.current();
    match (kernel.doctor(), kernel.overview()) {
        (Ok(report), Ok(overview)) => ready_state(
            overview.pending,
            report
                .findings
                .iter()
                .map(|f| (f.id.as_str(), f.title.as_str(), f.status)),
        ),
        _ => TrayState::Unavailable,
    }
}

fn ready_state<'a>(
    pending: u32,
    findings: impl Iterator<Item = (&'a str, &'a str, FindingStatus)>,
) -> TrayState {
    let items = findings
        .filter(|&(_, _, status)| status == FindingStatus::Pending)
        .take(if pending == 0 { 0 } else { MAX_PENDING_ITEMS })
        .map(|(id, title, _)| PendingItem {
            finding_id: id.to_owned(),
            title: title.to_owned(),
        })
        .collect();
    TrayState::Ready { pending, items }
}

fn apply_state(app: &AppHandle, state: &TrayState) {
    let Some(tray) = app.tray_by_id(TRAY_ID) else {
        return;
    };
    if let Ok(menu) = build_menu(app, state) {
        let _ = tray.set_menu(Some(menu));
    }
    // 扫描中和读不出时保持原来的图标。
    let TrayState::Ready { pending, .. } = state else {
        return;
    };
    let _ = tray.set_icon(Some(tray_image(*pending > 0)));
    let _ = tray.set_icon_as_template(true);
    let tooltip = if *pending > 0 {
        format!("方寸 · 待处理 {pending} 项")
    } else {
        "方寸".to_owned()
    };
    let _ = tray.set_tooltip(Some(&tooltip));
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
    if !notify_enabled(kernel.settings()) {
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

/// 开关默认关；设置读不出来时也按关。
fn notify_enabled(settings: fangcun_core::Result<SettingsForm>) -> bool {
    settings.is_ok_and(|s| s.notify_drift)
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
    if let Some(route) = route_for(id) {
        show_main_window(app);
        let _ = app.emit(NAVIGATE_EVENT, route);
        if id == MENU_CHECKUP {
            AppState::rescan_from_tray(app);
        }
        return;
    }
    match id {
        MENU_OPEN => show_main_window(app),
        MENU_UPSTREAM => AppState::check_upstream_now(app),
        MENU_QUIT => app.exit(0),
        _ => {}
    }
}

/// 点了哪个菜单项要跳到哪里。
fn route_for(menu_id: &str) -> Option<String> {
    if let Some(finding_id) = menu_id.strip_prefix(MENU_PENDING_PREFIX) {
        return Some(finding_route(finding_id));
    }
    matches!(menu_id, MENU_ALL_PENDING | MENU_CHECKUP).then(|| INBOX_ROUTE.to_owned())
}

fn menu_entries(state: &TrayState) -> Vec<Entry> {
    let item = |id: &str, label: &str| Entry::Item {
        id: id.to_owned(),
        label: label.to_owned(),
        enabled: true,
    };
    let header = match state {
        TrayState::Scanning => "正在扫描…".to_owned(),
        TrayState::Unavailable => "读不到待处理项".to_owned(),
        TrayState::Ready { pending: 0, .. } => "一切正常".to_owned(),
        TrayState::Ready { pending, .. } => format!("待处理 · {pending} 项"),
    };
    let mut entries = vec![Entry::Item {
        id: MENU_HEADER.to_owned(),
        label: header,
        enabled: false,
    }];
    if let TrayState::Ready { pending, items } = state {
        for pending_item in items {
            entries.push(item(
                &format!("{MENU_PENDING_PREFIX}{}", pending_item.finding_id),
                &format_pending_label(&pending_item.title),
            ));
        }
        if *pending as usize > items.len() {
            entries.push(item(MENU_ALL_PENDING, "查看全部待处理…"));
        }
    }
    entries.extend([
        Entry::Separator,
        item(MENU_OPEN, "打开方寸"),
        item(MENU_CHECKUP, "重新体检"),
        item(MENU_UPSTREAM, "检查更新"),
        Entry::Separator,
        item(MENU_QUIT, "退出方寸"),
    ]);
    entries
}

fn build_menu(app: &AppHandle, state: &TrayState) -> tauri::Result<Menu<tauri::Wry>> {
    let menu = Menu::new(app)?;
    for entry in menu_entries(state) {
        match entry {
            Entry::Item { id, label, enabled } => {
                menu.append(&MenuItem::with_id(app, id, label, enabled, None::<&str>)?)?;
            }
            Entry::Separator => menu.append(&PredefinedMenuItem::separator(app)?)?,
        }
    }
    Ok(menu)
}

fn format_pending_label(title: &str) -> String {
    let raw = format!("● {title}");
    let mut chars = raw.chars();
    let head: String = chars.by_ref().take(42).collect();
    if chars.next().is_some() {
        format!("{head}…")
    } else {
        head
    }
}

/// 构造待处理项深链路由：`/inbox?finding=<percent-encoded-id>`。
fn finding_route(finding_id: &str) -> String {
    let mut encoded = String::with_capacity(finding_id.len());
    for byte in finding_id.bytes() {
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
    format!("{INBOX_ROUTE}?finding={encoded}")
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

    fn entry_labels(state: &TrayState) -> Vec<String> {
        menu_entries(state)
            .into_iter()
            .filter_map(|e| match e {
                Entry::Item { label, .. } => Some(label),
                Entry::Separator => None,
            })
            .collect()
    }

    fn state_with(pending: u32, statuses: &[FindingStatus]) -> TrayState {
        let ids: Vec<String> = (0..statuses.len()).map(|i| format!("f{i}")).collect();
        ready_state(
            pending,
            ids.iter()
                .zip(statuses)
                .map(|(id, status)| (id.as_str(), id.as_str(), *status)),
        )
    }

    #[test]
    fn menu_says_scanning_before_the_first_result() {
        let labels = entry_labels(&TrayState::Scanning);
        assert_eq!(labels[0], "正在扫描…");
        assert!(!labels.iter().any(|l| l == "一切正常"));
        assert_eq!(entry_labels(&TrayState::Unavailable)[0], "读不到待处理项");
    }

    #[test]
    fn menu_lists_pending_findings_and_takes_the_total_from_overview() {
        use FindingStatus::{NotScanned, Pending, Resolved};
        let state = state_with(2, &[Resolved, Pending, NotScanned, Pending]);
        assert_eq!(
            entry_labels(&state)[..4],
            ["待处理 · 2 项", "● f1", "● f3", "打开方寸"]
        );
        let many = state_with(9, &[Pending; 9]);
        let labels = entry_labels(&many);
        assert_eq!(labels[0], "待处理 · 9 项");
        assert_eq!(labels[6], "● f5");
        assert_eq!(labels[7], "查看全部待处理…");
        assert_eq!(entry_labels(&state_with(0, &[]))[0], "一切正常");
    }

    #[test]
    fn menu_items_route_to_the_inbox() {
        assert_eq!(
            route_for("tray-pending:detached:/a b/skills-lock.json").as_deref(),
            Some("/inbox?finding=detached%3A%2Fa%20b%2Fskills-lock.json")
        );
        assert_eq!(route_for(MENU_ALL_PENDING).as_deref(), Some("/inbox"));
        assert_eq!(route_for(MENU_CHECKUP).as_deref(), Some("/inbox"));
        for id in [MENU_OPEN, MENU_UPSTREAM, MENU_QUIT, MENU_HEADER] {
            assert_eq!(route_for(id), None);
        }
    }

    #[test]
    fn notifications_stay_off_unless_the_setting_can_be_read_as_on() {
        let form = |notify_drift| SettingsForm {
            read_only: false,
            snapshot_days: 30,
            snapshot_keep: 20,
            notify_drift,
        };
        assert!(notify_enabled(Ok(form(true))));
        assert!(!notify_enabled(Ok(form(false))));
        assert!(!notify_enabled(Err(fangcun_core::Error::NoHomeDir)));
    }

    #[test]
    fn an_older_refresh_never_overwrites_a_newer_one() {
        let applied = AtomicU64::new(0);
        assert!(is_latest(&applied, 1));
        assert!(is_latest(&applied, 3));
        assert!(!is_latest(&applied, 2));
    }
}
