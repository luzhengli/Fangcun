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
    /// 只读模式：拒绝一切写入，和设置里的「只读模式」一样
    #[arg(long, global = true)]
    pub read_only: bool,

    /// 不问，直接应用变更计划
    #[arg(long, global = true)]
    pub yes: bool,

    /// 机器可读 JSON 输出；出错时也输出 JSON
    #[arg(long, global = true)]
    pub json: bool,

    #[command(subcommand)]
    pub command: Command,
}

#[derive(Debug, Subcommand)]
pub enum Command {
    /// 只读体检
    #[command(after_help = "例子：\n  fangcun doctor")]
    Doctor,

    /// 登记项目，生成清单与锁
    #[command(after_help = "例子：\n  fangcun init --from-existing --mode vendor")]
    Init {
        /// 从目录现状反推清单与锁
        #[arg(long)]
        from_existing: bool,

        /// 同步方式：link 本机软链，vendor 拷入仓库。不写时按项目情况定
        #[arg(long, value_enum)]
        mode: Option<ModeArg>,
    },

    /// 当前项目的同步状态与本地改动
    #[command(after_help = "例子：\n  fangcun status")]
    Status,

    /// 当前项目的本地改动：列出、看差异、处理
    #[command(
        after_help = "不写资产时列出全部；只写资产时看差异；写了动作时出变更计划。\n\n例子：\n  fangcun drift\n  fangcun drift project-harness discard"
    )]
    Drift {
        /// 资产
        asset: Option<String>,
        /// 写回源仓库 / 还原锁定版 / 转为项目独立文件
        #[arg(value_enum, requires = "asset")]
        action: Option<DriftAction>,
    },

    /// 加入清单
    #[command(
        after_help = "资产写 skill 名称、<owner>/<repo>@<名称> 或 local:<来源名>@<名称>。\n\n例子：\n  fangcun add tdd\n  fangcun add context7 --kind mcp"
    )]
    Add {
        /// 资产
        asset: String,
        /// 要加的是 skill 还是 MCP 服务；资产库里同名时用它区分，不写时取 skill
        #[arg(long, value_enum)]
        kind: Option<KindArg>,
    },

    /// 从全局层移除已收录的资产
    #[command(after_help = "例子：\n  fangcun remove lark-doc --global --move-to evals_studio")]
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

        /// 下沉到指定项目（项目名或路径，可多次传入或逗号分隔）：写入项目清单并同步，再从全局移除
        #[arg(long, value_delimiter = ',')]
        move_to: Vec<String>,
    },

    /// 在项目里停用一项全局资产
    #[command(after_help = "例子：\n  fangcun disable 'lark-*'")]
    Disable {
        /// 资产名称，可带 * 通配
        asset: String,

        /// 项目目录，默认当前目录所在的 Git 仓库根
        #[arg(long)]
        project: Option<PathBuf>,
    },

    /// 在项目里恢复停用过的全局资产
    #[command(after_help = "例子：\n  fangcun enable 'lark-*'")]
    Enable {
        /// 资产名称
        asset: String,

        /// 项目目录，默认当前目录所在的 Git 仓库根
        #[arg(long)]
        project: Option<PathBuf>,
    },

    /// 收录进本机资产库
    #[command(after_help = "例子：\n  fangcun adopt project-harness --project ~/Project/demo")]
    Adopt {
        /// 资产
        asset: String,

        /// 只收这个项目里的那一份
        #[arg(long, conflicts_with = "global")]
        project: Option<PathBuf>,

        /// 只收全局层的那一份
        #[arg(long)]
        global: bool,
    },

    /// 把指向资产库的软链换回实体文件
    #[command(
        after_help = "换回后内容不变，卸载方寸后这些位置照常可用；应用后打印撤销命令。\n\n例子：\n  fangcun eject\n  fangcun eject tdd"
    )]
    Eject {
        /// 资产。不写表示全部
        asset: Option<String>,
    },

    /// 重新解析清单，更新锁
    #[command(after_help = "例子：\n  fangcun lock")]
    Lock,

    /// 导出成别的工具的格式
    #[command(after_help = "例子：\n  fangcun export skills-lock")]
    Export {
        #[command(subcommand)]
        format: ExportFormat,
    },

    /// 按清单与锁同步写入工具配置
    #[command(after_help = "例子：\n  fangcun sync\n  fangcun --yes sync --frozen")]
    Sync {
        /// CI 用：锁与清单不一致，或有项还原不了，就失败
        #[arg(long)]
        frozen: bool,
    },

    /// 检查并升级
    #[command(
        after_help = "例子：\n  fangcun update --dry-run\n  fangcun update tdd --projects evals_studio"
    )]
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

    /// 撤销留下某个快照的那次变更
    #[command(
        after_help = "快照号是应用后提示的那个。应用后打印的撤销命令可以直接复制。\n\n例子：\n  fangcun rollback 12\n  fangcun rollback 3 --global"
    )]
    Rollback {
        /// 快照编号
        snapshot: u32,

        /// 全局层的快照。不写时是当前项目的
        #[arg(long)]
        global: bool,
    },

    /// 查看活动记录
    #[command(after_help = "例子：\n  fangcun log")]
    Log,

    /// 解释一项资产为何生效、来自哪一层
    #[command(after_help = "例子：\n  fangcun why tdd --global")]
    Why {
        /// 资产
        asset: String,

        /// 看全局层
        #[arg(long)]
        global: bool,
    },

    /// 管理钥匙串里的密钥
    #[command(
        after_help = "值只在终端里输入，不回显、不记录。\n\n例子：\n  fangcun secret set github-token"
    )]
    Secret {
        #[command(subcommand)]
        action: SecretAction,
    },
}

/// `fangcun init --mode` 的两种同步方式。
#[derive(Debug, Clone, Copy, clap::ValueEnum)]
pub enum ModeArg {
    /// 本机软链
    Link,
    /// 拷入仓库
    Vendor,
}

/// `fangcun add --kind` 的两种资产。
#[derive(Debug, Clone, Copy, clap::ValueEnum)]
pub enum KindArg {
    /// 技能
    Skill,
    /// MCP 服务
    Mcp,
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
    /// 存入或替换一个密钥
    #[command(
        after_help = "终端里输入，不回显；不在终端里时从标准输入读一行。\n\n例子：\n  fangcun secret set github-token"
    )]
    Set {
        /// 名称，即清单里 secret:<名称> 的那个
        name: String,
    },
    /// 删除一个密钥
    #[command(after_help = "例子：\n  fangcun secret rm github-token")]
    Rm {
        /// 名称
        name: String,
    },
    /// 列出密钥和谁在用，不显示值
    #[command(after_help = "例子：\n  fangcun secret ls")]
    Ls,
}

/// `fangcun export` 能导出的格式。
#[derive(Debug, Subcommand)]
pub enum ExportFormat {
    /// 把锁导出成 skills-lock.json，与 skills 命令行互通
    #[command(after_help = "例子：\n  fangcun export skills-lock")]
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

    /// 设计文档第 5 节「配套：命令行」列出的命令，顺序一致；`eject` 是 2026-12-23 裁决新增的。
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
                "eject", "lock", "export", "sync", "update", "rollback", "log", "why", "secret"
            ]
        );
    }

    /// 每个命令（含子命令）在 `--help` 里有一行说明和例子。
    #[test]
    fn every_command_has_a_summary_and_an_example() {
        fn check(command: &clap::Command, path: &str) {
            for sub in command.get_subcommands() {
                let name = format!("{path} {}", sub.get_name());
                let about = sub.get_about().map(ToString::to_string).unwrap_or_default();
                assert!(
                    !about.is_empty() && !about.contains('\n'),
                    "{name}: {about:?}"
                );
                let example = sub
                    .get_after_help()
                    .map(ToString::to_string)
                    .unwrap_or_default();
                assert!(
                    example.contains(&format!("例子：\n  {}", "fangcun")),
                    "{name}"
                );
                check(sub, &name);
            }
        }
        check(&Cli::command(), "fangcun");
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
            "fangcun rollback 3 --global",
            "fangcun init --from-existing --mode vendor",
            "fangcun init --mode link",
            "fangcun adopt tdd --project /tmp/demo",
            "fangcun adopt tdd --global",
            "fangcun eject",
            "fangcun eject tdd",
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
