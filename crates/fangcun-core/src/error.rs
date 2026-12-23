//! 内核统一的错误类型。

use std::path::PathBuf;

use serde::Serialize;
use ts_rs::TS;

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// 骨架阶段的占位。参数是「模块::函数」，实现后删掉对应的返回。
    #[error("尚未实现：{0}")]
    NotImplemented(&'static str),

    /// 内核以只读方式打开时调用了会写入的用例：设置里开了只读模式，或命令行加了 `--read-only`（7.5）。
    #[error("当前是只读模式，不能执行：{0}")]
    ReadOnly(&'static str),

    /// 要写的路径不在写入范围里（7.5）：方寸目录、已登记项目、工具全局目录以外。
    #[error("不在写入范围里：{}", .0.display())]
    OutOfScope(PathBuf),

    /// 出计划之后磁盘上的文件变了。重新出计划再应用。
    #[error("预览期间文件已变动（{}），未执行任何写入，请重新生成预览", .0.display())]
    StalePlan(PathBuf),

    /// 计划不能应用，例如回滚时有文件被后来的变更改过（6.7 回滚规则第 6 条）。
    #[error("{0}")]
    Blocked(String),

    /// `fangcun sync --frozen`：锁与清单不一致。
    #[error("锁与清单不一致：{0}")]
    Frozen(String),

    /// `fangcun sync --frozen`：按锁应还原的项还原不了。
    #[error("按锁应还原的项没有还原，没有写入任何项目文件：{0}")]
    Unrestored(String),

    /// 别的方寸进程正拿着写锁，等了这么多秒还没放。什么都没写。
    #[error("另一个方寸进程正在写入，等了 {0} 秒还没结束，这次没有写入任何东西。请稍后重试")]
    Busy(u64),

    /// 要应用的计划不是这个内核出的，或者已经应用过。
    #[error("预览计划 #{0} 已过期，未执行任何写入，请重新预览")]
    PlanNotFound(u32),

    /// 资产库索引（SQLite）读写出错。
    #[error("资产库索引 {} 出错：{message}", path.display())]
    Database { path: PathBuf, message: String },

    /// 来源出错：git 拉取失败、版本解析不到、仓库里找不到或找到多个 skill、市场搜索失败。
    #[error("{0}")]
    Source(String),

    #[error("不认识的工具：{0}")]
    UnknownTool(String),

    #[error("没有找到：{0}")]
    NotFound(String),

    #[error("找不到用户主目录")]
    NoHomeDir,

    #[error("读写 {path} 失败：{source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },

    #[error("解析 {origin} 失败：{message}")]
    Parse { origin: String, message: String },

    /// 全局层的移除、降级只对已收录进资产库的项开放（7.5）。参数是未收录的项。
    #[error("{0} 尚未收录进资产库。请先收录（fangcun adopt {0}），再从全局层移除")]
    NotAdopted(String),

    /// 钥匙串出错（F6、M1-17）。信息里只有名称，从不带值。
    #[error("{0}")]
    Secret(String),
}

impl Error {
    /// 给界面和命令行用的稳定错误码，不随文案变化。
    pub fn code(&self) -> &'static str {
        match self {
            Error::NotImplemented(_) => "not-implemented",
            Error::ReadOnly(_) => "read-only",
            Error::OutOfScope(_) => "out-of-scope",
            Error::StalePlan(_) => "stale-plan",
            Error::PlanNotFound(_) => "plan-not-found",
            Error::Blocked(_) => "blocked",
            Error::Frozen(_) | Error::Unrestored(_) => "frozen",
            Error::Busy(_) => "busy",
            Error::Database { .. } => "database",
            Error::Source(_) => "source",
            Error::UnknownTool(_) => "unknown-tool",
            Error::NotFound(_) => "not-found",
            Error::NoHomeDir => "no-home-dir",
            Error::Io { .. } => "io",
            Error::Parse { .. } => "parse",
            Error::NotAdopted(_) => "not-adopted",
            Error::Secret(_) => "secret",
        }
    }
}

/// 错误过 IPC 时的样子。界面按 `code` 分支，`message` 原样展示。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ErrorPayload {
    pub code: String,
    pub message: String,
}

impl ErrorPayload {
    /// 不属于内核的故障，例如外壳的线程出错。
    pub fn internal(message: impl Into<String>) -> Self {
        Self {
            code: "internal".to_owned(),
            message: message.into(),
        }
    }
}

impl From<&Error> for ErrorPayload {
    fn from(error: &Error) -> Self {
        Self {
            code: error.code().to_owned(),
            message: error.to_string(),
        }
    }
}
