//! 「这台机器装没装这个工具」：按适配器的 `[detect]` 查目录和命令。只查文件，绝不运行命令。

use std::path::{Path, PathBuf};

use super::schema::Adapter;

/// 一个工具的检测结果。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Detection {
    Detected,
    NotDetected,
    /// 适配器没写 `[detect]`，判断不了。
    Undeclared,
}

/// 到哪些目录找命令：`PATH`，加上从访达启动的应用 `PATH` 里常缺的三个。
pub fn command_dirs(user_home: &Path) -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = std::env::var_os("PATH")
        .map(|path| std::env::split_paths(&path).collect())
        .unwrap_or_default();
    dirs.push(PathBuf::from("/opt/homebrew/bin"));
    dirs.push(PathBuf::from("/usr/local/bin"));
    dirs.push(user_home.join(".local/bin"));
    dirs
}

pub fn detect(adapter: &Adapter, user_home: &Path, command_dirs: &[PathBuf]) -> Detection {
    let Some(declared) = &adapter.detect else {
        return Detection::Undeclared;
    };
    let has_dir = declared
        .dirs
        .iter()
        .filter_map(|dir| super::expand(dir, user_home, None))
        .any(|dir| dir.is_dir());
    let has_command = || {
        declared.commands.iter().any(|name| {
            command_dirs
                .iter()
                .any(|dir| dir.is_absolute() && is_executable(&dir.join(name)))
        })
    };
    if has_dir || has_command() {
        Detection::Detected
    } else {
        Detection::NotDetected
    }
}

fn is_executable(file: &Path) -> bool {
    let Ok(meta) = std::fs::metadata(file) else {
        return false;
    };
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        meta.is_file() && meta.permissions().mode() & 0o111 != 0
    }
    #[cfg(not(unix))]
    {
        meta.is_file()
    }
}
