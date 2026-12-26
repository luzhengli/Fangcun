//! 方寸桌面应用的外壳。
//!
//! 这一层只做三件事：打开内核、把内核的用例暴露成 Tauri 命令、把内核事件转发给界面。
//! 业务逻辑一律放在 `fangcun-core`。

// 发布版在 Windows 上不弹控制台窗口。
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod commands;
mod startup;
mod state;
mod tray;
mod window;

use fangcun_core::Kernel;
use tauri::{Emitter, Manager};

use crate::state::AppState;

fn main() {
    let built = tauri::Builder::default()
        // 只给外壳用（`commands::pick_directory`、启动失败的错误窗口），capabilities 里不开它的权限，
        // 界面调不到。
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            // 菜单先挂上：启动失败时也要能 ⌘Q。菜单和菜单栏图标挂不上不影响主窗口。
            if let Err(error) = add_app_menu(app) {
                eprintln!("应用菜单没有挂上：{error}");
            }
            // 默认可写；设置里开了只读模式、或设置文件读不出来时只读（7.5）。
            match Kernel::open_configured(false) {
                Ok(kernel) => start(app, kernel),
                Err(error) => startup::show_failure(app.handle(), &error),
            }
            Ok(())
        })
        // 原生菜单快捷键转发给界面（6.1、全局导航与面板切换）。
        .on_menu_event(|app, event| match event.id().as_ref() {
            SETTINGS_MENU => {
                let _ = app.emit("open-settings", ());
            }
            PALETTE_MENU => {
                let _ = app.emit("open-palette", ());
            }
            SIDEBAR_MENU => {
                let _ = app.emit("toggle-sidebar", ());
            }
            _ => {}
        })
        .on_window_event(|window, event| {
            // 启动失败时内核没有打开，下面两件事都不做，关窗按系统默认。
            if window.app_handle().try_state::<AppState>().is_none() {
                return;
            }
            match event {
                // 窗口重新聚焦时轻量校准外部编辑器对 fangcun.toml/fangcun.lock 或受管文件的改动（§6.1 #7）。
                tauri::WindowEvent::Focused(true) => {
                    AppState::recheck_on_focus(window.app_handle());
                }
                // 红色按钮、⌘W 只隐藏（6.1）。
                tauri::WindowEvent::CloseRequested { api, .. }
                    if window.label() == window::MAIN_WINDOW =>
                {
                    api.prevent_close();
                    window::hide_instead_of_close(window);
                }
                _ => {}
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::tools,
            commands::overview,
            commands::projects,
            commands::checkup,
            commands::rescan,
            commands::effective_context,
            commands::why,
            commands::global_overview,
            commands::library_overview,
            commands::activity,
            commands::plan_sync,
            commands::suggest_mode,
            commands::plan_init,
            commands::plan_adopt,
            commands::plan_rollback,
            commands::plan_rollback_record,
            commands::apply_plan,
            commands::pick_directory,
            commands::reveal_settings,
            commands::settings,
            commands::save_settings,
            commands::history,
            commands::manifest_view,
            commands::plan_finding,
            commands::plan_drift,
            commands::check_upstream,
            commands::plan_remove_global,
            commands::plan_demote_global,
            commands::plan_adopt_and_remove_global,
            commands::plan_unregister_project,
            commands::plan_release_all,
            commands::plan_add_custom_mcp,
            commands::secret_finding_status,
            commands::plan_secret_migrate,
            commands::secrets,
            commands::local_sources,
            commands::scan_local_dir,
            commands::plan_add_from_dir,
            commands::add_local_source,
            commands::bind_asset_source,
            commands::inspect_observed,
            commands::recheck_project,
            commands::search_assets,
            commands::plan_add,
            commands::unregistered_targets,
            commands::last_upstream_check,
            commands::upstream_errors,
            commands::settings_issue,
        ])
        .build(tauri::generate_context!());
    match built {
        Ok(app) => app.run(|_app, _event| {
            // 点 Dock 图标恢复隐藏的窗口。
            #[cfg(target_os = "macos")]
            if let tauri::RunEvent::Reopen { .. } = _event {
                window::show_main_window(_app);
            }
        }),
        Err(error) => {
            // 连窗口都建不起来，只能写到标准错误。
            eprintln!("启动方寸失败：{error}");
            std::process::exit(1);
        }
    }
}

fn start(app: &tauri::App, kernel: Kernel) {
    app.manage(AppState::new(kernel));
    if let Err(error) = tray::init(app) {
        eprintln!("菜单栏图标没有挂上：{error}");
    }
    AppState::warmup_scan(app.handle());
    AppState::watch(app.handle());
    AppState::check_upstream_in_background(app.handle());
}

const SETTINGS_MENU: &str = "settings";
const PALETTE_MENU: &str = "palette";
const SIDEBAR_MENU: &str = "toggle-sidebar";

#[cfg(target_os = "macos")]
const SIDEBAR_ACCEL: &str = "Ctrl+Cmd+S";
#[cfg(not(target_os = "macos"))]
const SIDEBAR_ACCEL: &str = "Ctrl+Shift+S";

/// 界面、Dock、菜单栏里的名字（9.3「包标识与显示名」）。`.app` 文件名和命令行仍是 ASCII 的 Fangcun、fangcun。
const DISPLAY_NAME: &str = "方寸";

/// 应用菜单。照 Tauri 的默认菜单（`Menu::default`）搭，但条目用中文、名字用显示名「方寸」，
/// 「关于」下面加「设置…」，快捷键 ⌘,（macOS 标准位置，6.1）。
fn add_app_menu(app: &tauri::App) -> tauri::Result<()> {
    use tauri::menu::{
        AboutMetadata, HELP_SUBMENU_ID, Menu, MenuItem, PredefinedMenuItem, Submenu,
        WINDOW_SUBMENU_ID,
    };
    let h = app.handle();
    let about = AboutMetadata {
        name: Some(DISPLAY_NAME.to_owned()),
        version: Some(app.package_info().version.to_string()),
        ..Default::default()
    };
    let sep = || PredefinedMenuItem::separator(h);
    let app_menu = Submenu::with_items(
        h,
        DISPLAY_NAME,
        true,
        &[
            &PredefinedMenuItem::about(h, Some(&format!("关于{DISPLAY_NAME}")), Some(about))?,
            &sep()?,
            &MenuItem::with_id(h, SETTINGS_MENU, "设置…", true, Some("CmdOrCtrl+,"))?,
            &sep()?,
            &PredefinedMenuItem::services(h, Some("服务"))?,
            &sep()?,
            &PredefinedMenuItem::hide(h, Some(&format!("隐藏{DISPLAY_NAME}")))?,
            &PredefinedMenuItem::hide_others(h, Some("隐藏其他"))?,
            &PredefinedMenuItem::show_all(h, Some("全部显示"))?,
            &sep()?,
            &PredefinedMenuItem::quit(h, Some(&format!("退出{DISPLAY_NAME}")))?,
        ],
    )?;
    let file = Submenu::with_items(
        h,
        "文件",
        true,
        &[&PredefinedMenuItem::close_window(h, Some("关闭窗口"))?],
    )?;
    let edit = Submenu::with_items(
        h,
        "编辑",
        true,
        &[
            &PredefinedMenuItem::undo(h, Some("撤销"))?,
            &PredefinedMenuItem::redo(h, Some("重做"))?,
            &sep()?,
            &PredefinedMenuItem::cut(h, Some("剪切"))?,
            &PredefinedMenuItem::copy(h, Some("拷贝"))?,
            &PredefinedMenuItem::paste(h, Some("粘贴"))?,
            &PredefinedMenuItem::select_all(h, Some("全选"))?,
        ],
    )?;
    let view = Submenu::with_items(
        h,
        "显示",
        true,
        &[
            &MenuItem::with_id(h, PALETTE_MENU, "命令面板…", true, Some("CmdOrCtrl+K"))?,
            &sep()?,
            &MenuItem::with_id(h, SIDEBAR_MENU, "显示或隐藏侧栏", true, Some(SIDEBAR_ACCEL))?,
            &sep()?,
            &PredefinedMenuItem::fullscreen(h, Some("进入全屏幕"))?,
        ],
    )?;
    let window = Submenu::with_id_and_items(
        h,
        WINDOW_SUBMENU_ID,
        "窗口",
        true,
        &[
            &PredefinedMenuItem::minimize(h, Some("最小化"))?,
            &PredefinedMenuItem::maximize(h, Some("缩放"))?,
        ],
    )?;
    let help = Submenu::with_id_and_items(h, HELP_SUBMENU_ID, "帮助", true, &[])?;
    let menu = Menu::with_items(h, &[&app_menu, &file, &edit, &view, &window, &help])?;
    app.set_menu(menu)?;
    Ok(())
}
