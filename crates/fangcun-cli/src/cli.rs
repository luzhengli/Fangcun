//! 命令行的参数定义。命令和选项照设计文档第 5 节「配套：命令行」，不多不少。
//! 要加命令或选项，先改设计文档。

use std::path::PathBuf;

use clap::{Parser, Subcommand};

#[derive(Debug, Parser)]
#[command(
    name = "fangcun",
    version,
    about = "方寸：Agent 上下文的包管理器与环境管理器"
)]
pub struct Cli {
    /// 只读模式：拒绝一切写入，和设置里的「只读模式」一样（7.5）
    #[arg(long, global = true)]
    pub read_only: bool,

    /// 不问，直接应用变更计划（第 5 节）
    #[arg(long, global = true)]
    pub yes: bool,

    /// 机器可读 JSON 输出，直接序列化内核数据（D-44）
    #[arg(long, global = true)]
    pub json: bool,

    #[command(subcommand)]
    pub command: Command,
}

#[derive(Debug, Subcommand)]
pub enum Command {
    /// 只读体检
    Doctor,

    /// 登记项目，生成清单与锁
    Init {
        /// 从目录现状反推清单与锁
        #[arg(long)]
        from_existing: bool,
    },

    /// 当前项目的同步状态与本地改动
    Status,
    /// 当前项目的本地改动：不写资产时列出全部；写了资产、不写动作时看差异；写了动作时出计划（F4、6.9）
    Drift {
        /// 资产
        asset: Option<String>,
        /// 写回源仓库 / 还原锁定版 / 转为独立文件
        #[arg(value_enum, requires = "asset")]
        action: Option<DriftAction>,
    },

    /// 加入清单
    Add {
        /// 资产
        asset: String,
    },

    /// 从全局层移除（只对已收录进资产库的项，6.6、7.5）；加 --move-to 同步下沉到指定项目（D-43）
    Remove {
        /// 资产，可以写几个，名字可以带 * 通配（加 --move-to 时指定一项）
        #[arg(required = true)]
        assets: Vec<String>,

        /// 从全局层移除。目前只支持这一种
        #[arg(long, required = true)]
        global: bool,

        /// 只动这个工具的全局层，例如 claude-code。不写时是全部完整支持的工具
        #[arg(long)]
        tool: Option<String>,

        /// 下沉到指定项目（项目名或路径，可多次传入或逗号分隔）：写入项目清单并同步，再从全局移除（D-43）
        #[arg(long, value_delimiter = ',')]
        move_to: Vec<String>,
    },

    /// 在指定项目清单里停用全局资产并同步（写入 [disable]，D-44）
    Disable {
        /// 资产名称，可带 * 通配
        asset: String,

        /// 项目目录，默认当前目录所在的 Git 仓库根
        #[arg(long)]
        project: Option<PathBuf>,
    },

    /// 在指定项目清单里恢复已停用的全局资产并同步（从 [disable] 移除，D-44）
    Enable {
        /// 资产名称
        asset: String,

        /// 项目目录，默认当前目录所在的 Git 仓库根
        #[arg(long)]
        project: Option<PathBuf>,
    },

    /// 收录进本机资产库
    Adopt {
        /// 资产
        asset: String,
    },

    /// 重新解析清单，更新锁
    Lock,

    /// 导出成别的工具的格式
    Export {
        #[command(subcommand)]
        format: ExportFormat,
    },

    /// 按清单与锁同步写入工具配置
    Sync {
        /// CI 用：锁与清单不一致就失败
        #[arg(long)]
        frozen: bool,
    },

    /// 检查并升级
    Update {
        /// 资产。不写表示全部
        asset: Option<String>,

        /// 只看差异
        #[arg(long)]
        dry_run: bool,

        /// 指定项目
        #[arg(long, value_delimiter = ',')]
        projects: Vec<String>,
    },

    /// 回滚到某个快照
    Rollback {
        /// 快照编号
        snapshot: u32,
    },

    /// 查看活动记录
    Log,

    /// 解释一项资产为何生效、来自哪一层
    Why {
        /// 资产
        asset: String,

        /// 看全局层
        #[arg(long)]
        global: bool,
    },

    /// 管理钥匙串里的密钥（F6）。值只在终端里输入，不回显、不记录
    Secret {
        #[command(subcommand)]
        action: SecretAction,
    },
}

/// `fangcun drift` 的三个动作，顺序固定：写回源仓库、还原锁定版、转为项目独立文件。
#[derive(Debug, Clone, Copy, clap::ValueEnum)]
pub enum DriftAction {
    /// 写回源仓库（只对本地来源）
    Promote,
    /// 还原锁定版，本地修改存入快照
    Discard,
    /// 转为项目独立文件，清单和锁里去掉这一项
    Fork,
}

/// `fangcun secret` 的三个动作。
#[derive(Debug, Subcommand)]
pub enum SecretAction {
    /// 存入或替换。终端里输入，不回显；不在终端里时从标准输入读一行
    Set {
        /// 名称，即清单里 secret:<名称> 的那个
        name: String,
    },
    /// 删除
    Rm {
        /// 名称
        name: String,
    },
    /// 列出已登记项目引用的密钥和钥匙串里存着的，不显示值
    Ls,
}

/// `fangcun export` 能导出的格式。
#[derive(Debug, Subcommand)]
pub enum ExportFormat {
    /// 把锁导出成 skills-lock.json，与 skills 命令行互通
    SkillsLock,
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::CommandFactory;

    #[test]
    fn definition_is_consistent() {
        Cli::command().debug_assert();
    }

    /// 设计文档第 5 节「配套：命令行」列出的命令，顺序一致。
    #[test]
    fn subcommands_match_the_design_doc() {
        let names: Vec<String> = Cli::command()
            .get_subcommands()
            .map(|c| c.get_name().to_owned())
            .collect();
        assert_eq!(
            names,
            [
                "doctor", "init", "status", "drift", "add", "remove", "disable", "enable", "adopt",
                "lock", "export", "sync", "update", "rollback", "log", "why", "secret"
            ]
        );
    }

    #[test]
    fn documented_invocations_parse() {
        for line in [
            "fangcun doctor",
            "fangcun --json doctor",
            "fangcun init --from-existing",
            "fangcun status",
            "fangcun status --json",
            "fangcun drift",
            "fangcun drift project-harness",
            "fangcun drift project-harness promote",
            "fangcun drift project-harness discard",
            "fangcun drift project-harness fork",
            "fangcun add tdd",
            "fangcun adopt project-harness",
            "fangcun remove lark-* --global",
            "fangcun remove frontend-design context7 --global --tool claude-code",
            "fangcun remove lark-doc --global --move-to evals_studio,client-acme",
            "fangcun remove lark-doc --global --move-to evals_studio --move-to client-acme",
            "fangcun disable lark-*",
            "fangcun disable playwright --project /tmp/demo --yes",
            "fangcun enable lark-* --project /tmp/demo",
            "fangcun lock",
            "fangcun export skills-lock",
            "fangcun sync",
            "fangcun sync --frozen",
            "fangcun update",
            "fangcun update tdd --dry-run --projects evals_studio,client-acme",
            "fangcun rollback 126",
            "fangcun log",
            "fangcun log --json",
            "fangcun why tdd",
            "fangcun why lark-doc --global",
            "fangcun secret set github-token",
            "fangcun secret rm github-token",
            "fangcun secret ls",
            "fangcun secret ls --json",
        ] {
            Cli::try_parse_from(line.split_whitespace())
                .unwrap_or_else(|e| panic!("`{line}` 应能解析：{e}"));
        }
    }
}
