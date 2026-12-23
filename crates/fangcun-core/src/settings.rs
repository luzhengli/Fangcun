//! 本机设置 `~/.fangcun/settings.toml`。不提交，只影响这台机器。
//!
//! 只读模式（7.5）和快照保留期（6.7）。界面在主窗口的「设置」页（6.1，M1-24），也可以手改这个文件。

use std::fmt;
use std::fs;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::paths::FangcunHome;
use crate::{Error, Result};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case", deny_unknown_fields)]
pub struct Settings {
    /// 只读模式：打开后一切写入用例直接拒绝，和 M0 一样只写 `~/.fangcun/journal`。默认关闭。
    #[serde(default)]
    pub read_only: bool,
    /// 快照保留几天（6.7），默认 30。
    #[serde(default = "default_snapshot_days")]
    pub snapshot_days: u32,
    /// 每个项目（和全局层）至少保留最近几个快照，过期了也留（6.7），默认 20。
    #[serde(default = "default_snapshot_keep")]
    pub snapshot_keep: u32,
    /// 文件监听发现新漂移时是否发送本机系统通知（D-45），默认关闭。
    #[serde(default)]
    pub notify_drift: bool,
    /// 第一次关窗的说明（6.1）是否已经显示过。由外壳记录，设置页没有这一项。
    #[serde(default)]
    pub close_hint_shown: bool,
}

fn default_snapshot_days() -> u32 {
    30
}

fn default_snapshot_keep() -> u32 {
    20
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            read_only: false,
            snapshot_days: default_snapshot_days(),
            snapshot_keep: default_snapshot_keep(),
            notify_drift: false,
            close_hint_shown: false,
        }
    }
}

/// 设置页的表单：和 [`Settings`] 一样的四项，字段名按界面的写法（IPC 用 camelCase，文件用 kebab-case）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct SettingsForm {
    pub read_only: bool,
    pub snapshot_days: u32,
    pub snapshot_keep: u32,
    #[serde(default)]
    pub notify_drift: bool,
}

impl From<&Settings> for SettingsForm {
    fn from(s: &Settings) -> Self {
        Self {
            read_only: s.read_only,
            snapshot_days: s.snapshot_days,
            snapshot_keep: s.snapshot_keep,
            notify_drift: s.notify_drift,
        }
    }
}

/// 设置文件读不出来。只说是哪个文件、第几行，不带文件内容。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SettingsIssue {
    pub path: PathBuf,
    /// 读不了整个文件（权限、编码）时为空。
    pub line: Option<usize>,
}

impl SettingsIssue {
    fn what(&self) -> String {
        self.line.map_or_else(
            || "读不了这个文件".to_owned(),
            |n| format!("第 {n} 行解析失败"),
        )
    }
}

impl fmt::Display for SettingsIssue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "设置文件 {} {}", self.path.display(), self.what())
    }
}

impl Settings {
    /// 写回 `~/.fangcun/settings.toml`。这是方寸自己的文件，不经变更计划；只读模式下也能写，
    /// 不然关不掉只读模式。保留期至少 1 天、每个项目至少留 1 个。
    pub fn save(home: &FangcunHome, form: &SettingsForm) -> Result<Self> {
        if form.snapshot_days == 0 || form.snapshot_keep == 0 {
            return Err(Error::Parse {
                origin: "设置".into(),
                message: "快照保留天数和每个项目至少保留的个数都至少是 1".into(),
            });
        }
        // 现有的文件读不懂时不覆盖它：里面是用户写的东西。
        let old = Self::load_checked(home)
            .map_err(|issue| Error::Blocked(format!("{issue}，没有覆盖它。改好后再保存")))?;
        let settings = Self {
            close_hint_shown: old.close_hint_shown,
            read_only: form.read_only,
            snapshot_days: form.snapshot_days,
            snapshot_keep: form.snapshot_keep,
            notify_drift: form.notify_drift,
        };
        let text = format!(
            "{HEADER}{}",
            toml::to_string(&settings).map_err(|e| Error::Parse {
                origin: "设置".into(),
                message: e.to_string(),
            })?
        );
        write_file(home, &text)?;
        Ok(settings)
    }

    /// 第一次关窗时调用：返回这次要不要说明「关窗只是隐藏」，要说明就记下已经说过。
    /// 只改这一个键，手写的注释和别的项原样保留。只读模式下不写文件；
    /// 设置文件读不出来时返回错误，也不写。
    pub fn take_close_hint(home: &FangcunHome) -> Result<bool> {
        let current = Self::load(home)?;
        if current.close_hint_shown {
            return Ok(false);
        }
        if current.read_only {
            return Ok(true);
        }
        let file = home.settings_file();
        let text = match fs::read_to_string(&file) {
            Ok(text) => text,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => HEADER.to_owned(),
            Err(source) => return Err(Error::Io { path: file, source }),
        };
        let mut doc: toml_edit::DocumentMut =
            text.parse()
                .map_err(|_: toml_edit::TomlError| Error::Parse {
                    origin: file.display().to_string(),
                    message: "解析失败".into(),
                })?;
        doc["close-hint-shown"] = toml_edit::value(true);
        write_file(home, &doc.to_string())?;
        Ok(true)
    }

    /// 文件不存在时用默认值。
    pub fn load(home: &FangcunHome) -> Result<Self> {
        Self::load_checked(home).map_err(|issue| Error::Parse {
            origin: issue.path.display().to_string(),
            message: issue.what(),
        })
    }

    /// 同 [`Settings::load`]，出错时返回结构化的位置。
    pub fn load_checked(home: &FangcunHome) -> std::result::Result<Self, SettingsIssue> {
        let file = home.settings_file();
        let text = match fs::read_to_string(&file) {
            Ok(text) => text,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Self::default()),
            Err(_) => {
                return Err(SettingsIssue {
                    path: file,
                    line: None,
                });
            }
        };
        toml::from_str(&text).map_err(|e| SettingsIssue {
            path: file,
            // toml 的报错原文带着那一行的内容，这里只取行号。
            line: e
                .span()
                .and_then(|span| text.get(..span.start))
                .map(|before| before.matches('\n').count() + 1),
        })
    }
}

const HEADER: &str = "# 方寸的本机设置。界面「设置」页会改写这个文件，也可以手改。\n";

fn write_file(home: &FangcunHome, text: &str) -> Result<()> {
    let file = home.settings_file();
    if let Some(dir) = file.parent() {
        fs::create_dir_all(dir).map_err(|source| Error::Io {
            path: dir.to_path_buf(),
            source,
        })?;
    }
    crate::materializer::write_atomic(&file, text.as_bytes(), None)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_file_means_writable_and_the_switch_is_read() {
        let root = std::env::temp_dir().join(format!("fangcun-settings-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let home = FangcunHome::at(&root);
        assert!(!Settings::load(&home).unwrap().read_only);
        fs::create_dir_all(&root).unwrap();
        fs::write(home.settings_file(), "read-only = true\n").unwrap();
        assert!(Settings::load(&home).unwrap().read_only);
        assert_eq!(Settings::load(&home).unwrap().snapshot_days, 30);
        fs::write(
            home.settings_file(),
            "snapshot-days = 7\nsnapshot-keep = 3\n",
        )
        .unwrap();
        let settings = Settings::load(&home).unwrap();
        assert_eq!((settings.snapshot_days, settings.snapshot_keep), (7, 3));
        assert!(!settings.notify_drift, "旧配置缺少 notify-drift 时默认关闭");
        let _ = fs::remove_dir_all(&root);
    }

    fn temp_home(name: &str) -> (PathBuf, FangcunHome) {
        let root = std::env::temp_dir().join(format!("fangcun-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let home = FangcunHome::at(&root);
        (root, home)
    }

    #[test]
    fn close_hint_is_taken_once_and_keeps_hand_written_lines() {
        let (root, home) = temp_home("close-hint");
        // 没有设置文件：提示一次并记下。
        assert!(Settings::take_close_hint(&home).unwrap());
        assert!(!Settings::take_close_hint(&home).unwrap());
        assert!(Settings::load(&home).unwrap().close_hint_shown);

        // 旧的设置文件没有这个字段：照样能读，记下时保留手写的注释和别的项。
        fs::write(home.settings_file(), "# 我自己的备注\nsnapshot-days = 7").unwrap();
        assert!(Settings::take_close_hint(&home).unwrap());
        let text = fs::read_to_string(home.settings_file()).unwrap();
        assert!(text.contains("# 我自己的备注"), "{text}");
        assert_eq!(Settings::load(&home).unwrap().snapshot_days, 7);
        assert!(!Settings::take_close_hint(&home).unwrap());

        // 显式写着 false 时改成 true，不写出两个同名键。
        fs::write(home.settings_file(), "close-hint-shown = false\n").unwrap();
        assert!(Settings::take_close_hint(&home).unwrap());
        assert!(Settings::load(&home).unwrap().close_hint_shown);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn close_hint_does_not_write_in_read_only_or_over_a_broken_file() {
        let (root, home) = temp_home("close-hint-ro");
        fs::create_dir_all(&root).unwrap();
        for text in ["read-only = true\n", "read-only = \n"] {
            fs::write(home.settings_file(), text).unwrap();
            let _ = Settings::take_close_hint(&home);
            assert_eq!(fs::read_to_string(home.settings_file()).unwrap(), text);
        }
        assert!(Settings::take_close_hint(&home).is_err());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn saving_the_form_keeps_the_close_hint_flag() {
        let (root, home) = temp_home("close-hint-save");
        assert!(Settings::take_close_hint(&home).unwrap());
        let form = SettingsForm::from(&Settings::load(&home).unwrap());
        Settings::save(&home, &form).unwrap();
        assert!(Settings::load(&home).unwrap().close_hint_shown);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn saving_writes_the_file_that_load_reads_back() {
        let root =
            std::env::temp_dir().join(format!("fangcun-settings-save-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let home = FangcunHome::at(&root);
        let form = SettingsForm {
            read_only: true,
            snapshot_days: 14,
            snapshot_keep: 5,
            notify_drift: true,
        };
        Settings::save(&home, &form).unwrap();
        assert_eq!(SettingsForm::from(&Settings::load(&home).unwrap()), form);
        let zero = SettingsForm {
            snapshot_days: 0,
            ..form
        };
        assert!(Settings::save(&home, &zero).is_err());
        let _ = fs::remove_dir_all(&root);
    }
}
