//! 启动失败时的错误窗口。内核打不开时不崩溃：说明原因，点按钮退出。

use fangcun_core::Error;
use tauri::{AppHandle, Manager};
use tauri_plugin_dialog::{DialogExt, MessageDialogButtons, MessageDialogKind};

use crate::window::MAIN_WINDOW;

pub fn show_failure(app: &AppHandle, error: &Error) {
    eprintln!("方寸启动失败：{}", failure_detail(error));
    if let Some(window) = app.get_webview_window(MAIN_WINDOW) {
        let _ = window.hide();
    }
    let handle = app.clone();
    app.dialog()
        .message(failure_message(error))
        .title("方寸启动失败")
        .kind(MessageDialogKind::Error)
        .buttons(MessageDialogButtons::OkCustom("退出方寸".to_owned()))
        .show(move |_| handle.exit(1));
}

fn failure_message(error: &Error) -> String {
    format!(
        "方寸没能启动，磁盘上的文件没有改动。\n\n{}",
        failure_detail(error)
    )
}

/// 解析错误的原文会带出出错那一行的内容，这里只留第一行（位置）。
fn failure_detail(error: &Error) -> String {
    match error {
        Error::Parse { origin, message } => format!(
            "解析 {origin} 失败：{}",
            message.lines().next().unwrap_or_default()
        ),
        other => other.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn failure_message_names_the_file_without_quoting_its_content() {
        let error = Error::Parse {
            origin: "/x/adapter.toml".to_owned(),
            message: "TOML parse error at line 2, column 9\n  |\n2 | token = \"fake-value\nbad"
                .to_owned(),
        };
        let text = failure_message(&error);
        assert!(text.contains("/x/adapter.toml"));
        assert!(text.contains("line 2"));
        assert!(!text.contains("fake-value"));
    }
}
