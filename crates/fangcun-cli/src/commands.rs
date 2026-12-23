//! 每个命令对应内核的一个用例。这里只做参数转换和打印。
//!
//! 输出是给人看的中文纯文本，路径、哈希原样打印。估算值一律标「估算」。

use std::collections::BTreeSet;
use std::io::Write;
use std::path::{Path, PathBuf};

use fangcun_core::error::ErrorPayload;
use fangcun_core::global::GlobalItemRef;
use fangcun_core::journal::{FileOp, Record, RecordFilter, RecordStatus, Trigger};
use fangcun_core::kernel::{ProjectSummary, Updatable, UpstreamReport};
use fangcun_core::library::diff::DiffKind;
use fangcun_core::manifest::{Lock, ManifestEdit};
use fangcun_core::materializer::drift::DriftChoice;
use fangcun_core::model::{
    AssetKind, ProjectId, Scope, SnapshotId, SyncMode, TokenEstimate, ToolId,
};
use fangcun_core::resolver::{DriftInfo, EffectiveContext, Explanation, scope_name};
use fangcun_core::scanner::{CheckupReport, Finding, FindingCategory, FindingStatus, format_k};
use fangcun_core::{Error, Kernel, Result};
use serde::Serialize;

use crate::apply::{Ctx, confirm_and_apply, release};
use crate::cli::{Cli, Command, DriftAction, ExportFormat, ModeArg, SecretAction};
use crate::names;
use crate::status::status;

/// `fangcun drift --json` 列表项。
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct DriftJson {
    asset: String,
    #[serde(flatten)]
    info: DriftInfo,
}

/// `fangcun secret set/rm --json` 输出（绝不包含密钥值）。
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct SecretMutation<'a> {
    name: &'a str,
    op: &'static str,
    changed: bool,
}

pub fn write_json<T: Serialize>(out: &mut dyn Write, value: &T) -> Result<()> {
    let text = serde_json::to_string_pretty(value).map_err(|e| Error::Parse {
        origin: "json".to_owned(),
        message: e.to_string(),
    })?;
    writeln!(out, "{text}").map_err(|source| Error::Io {
        path: PathBuf::from("<stdout>"),
        source,
    })
}

/// 出错时要不要补一句「去哪处理」：只能在桌面应用里做的事。
pub fn hint(message: &str) -> Option<&'static str> {
    if message.contains("本机没有来源") || message.contains("本机路径") {
        Some("命令行不能添加本地来源。在桌面应用「全局与技能库 → 技能库」里点「添加本地来源」。")
    } else if message.contains("来源未知") || message.contains("绑定来源") {
        Some("命令行不能绑定来源。在桌面应用「全局与技能库 → 技能库」里点这一项的「绑定来源」。")
    } else {
        None
    }
}

/// `--json` 出错时 stdout 上的那一份。
#[derive(Serialize)]
pub struct ErrorJson<'a> {
    pub error: ErrorBody<'a>,
}

#[derive(Serialize)]
pub struct ErrorBody<'a> {
    #[serde(flatten)]
    pub payload: ErrorPayload,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hint: Option<&'a str>,
}

/// 记下有没有往外写过：写过 JSON 的命令出错时不能再补一份。
struct Tracked<W> {
    inner: W,
    written: bool,
}

impl<W: Write> Write for Tracked<W> {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.written = true;
        self.inner.write(buf)
    }

    fn flush(&mut self) -> std::io::Result<()> {
        self.inner.flush()
    }
}

pub fn run(cli: Cli) -> Result<()> {
    let json = cli.json;
    let mut out = Tracked {
        inner: std::io::stdout().lock(),
        written: false,
    };
    let result = open_and_execute(cli, &mut out);
    if json
        && !out.written
        && let Err(error) = &result
    {
        let payload = ErrorPayload::from(error);
        let hint = hint(&payload.message);
        write_json(
            &mut out,
            &ErrorJson {
                error: ErrorBody { payload, hint },
            },
        )?;
    }
    result
}

fn open_and_execute(cli: Cli, out: &mut dyn Write) -> Result<()> {
    let cwd = current_project()?;
    // 默认可写；`--read-only` 或设置里的只读模式打开时只读（7.5）。
    let kernel = Kernel::open_configured(cli.read_only)?
        .with_origin(Trigger::Cli)
        .with_project(&cwd);
    // 设置文件坏了时内核按只读打开；命令行直接报哪个文件坏了，免得看到的是「只读模式」。
    if let Some(issue) = kernel.settings_issue() {
        let what = issue.line.map_or_else(
            || "读不了这个文件".to_owned(),
            |line| format!("第 {line} 行写法不对"),
        );
        return Err(Error::Parse {
            origin: format!("设置文件 {}", issue.path.display()),
            message: format!("{what}。改好或删掉这个文件后再运行"),
        });
    }
    execute(&kernel, &cwd, cli, out)
}

fn execute(kernel: &Kernel, cwd: &Path, cli: Cli, out: &mut dyn Write) -> Result<()> {
    let json = cli.json;
    let yes = cli.yes;
    let ctx = Ctx {
        kernel,
        root: project_root_of(cwd),
        yes,
        json,
    };
    let root = ctx.root.as_path();

    match cli.command {
        Command::Doctor => {
            let report = kernel.doctor()?;
            if json {
                write_json(out, &report)?;
            } else {
                print_doctor(&report);
                print_missing_projects(&kernel.projects()?);
            }
        }
        Command::Init {
            from_existing,
            mode,
        } => {
            let has_manifest = root.join(fangcun_core::paths::MANIFEST_FILE).is_file();
            if mode.is_some() && has_manifest && !json {
                println!(
                    "! 已有 fangcun.toml，--mode 不改现有清单的同步方式。要改就改清单里的 mode，再运行 fangcun sync。"
                );
            }
            let mode = mode
                .map(|m| match m {
                    ModeArg::Link => SyncMode::Link,
                    ModeArg::Vendor => SyncMode::Vendor,
                })
                .or_else(|| ask_mode(kernel, root, yes || json));
            confirm_and_apply(&ctx, &|| kernel.plan_init(root, from_existing, mode), out)?;
        }
        Command::Status => status(kernel, root, json, out)?,
        Command::Drift { asset, action } => {
            if let Some(asset) = &asset {
                names::reject_path(asset, "fangcun drift project-harness")?;
            }
            match (asset, action) {
                (Some(asset), Some(action)) => {
                    let choice = match action {
                        DriftAction::Promote => DriftChoice::Promote,
                        DriftAction::Discard => DriftChoice::Discard,
                        DriftAction::Fork => DriftChoice::Fork,
                    };
                    confirm_and_apply(&ctx, &|| kernel.plan_drift(root, &asset, choice), out)?;
                }
                (asset, _) => {
                    let report = kernel.drift_report(root, asset.as_deref())?;
                    if json {
                        let items: Vec<DriftJson> = report
                            .into_iter()
                            .map(|(asset, info)| DriftJson { asset, info })
                            .collect();
                        write_json(out, &items)?;
                    } else {
                        print_drift(&report);
                    }
                }
            }
        }
        Command::Add { asset } => {
            confirm_and_apply(&ctx, &|| kernel.plan_add(root, &asset), out)?;
        }
        Command::Remove {
            assets,
            global: _,
            tool,
            move_to,
        } => {
            for asset in &assets {
                names::reject_path(asset, "fangcun remove lark-doc --global")?;
            }
            if move_to.is_empty() {
                let items: Vec<GlobalItemRef> = assets
                    .into_iter()
                    .map(|name| GlobalItemRef { kind: None, name })
                    .collect();
                let tool = tool.map(ToolId);
                confirm_and_apply(
                    &ctx,
                    &|| kernel.plan_remove_global(tool.as_ref(), &items),
                    out,
                )?;
            } else {
                let targets = resolve_target_projects(kernel, cwd, &move_to)?;
                confirm_and_apply(&ctx, &|| kernel.plan_demote_global(&assets, &targets), out)?;
            }
        }
        Command::Disable { asset, project } => {
            names::reject_path(&asset, "fangcun disable lark-doc")?;
            let root = resolve_project_arg(project.as_deref(), cwd);
            require_global_asset(kernel, &asset)?;
            confirm_and_apply(&ctx, &|| plan_switch(kernel, &root, &asset, false), out)?;
        }
        Command::Enable { asset, project } => {
            names::reject_path(&asset, "fangcun enable lark-doc")?;
            let root = resolve_project_arg(project.as_deref(), cwd);
            require_disabled(kernel, &root, &asset)?;
            confirm_and_apply(&ctx, &|| plan_switch(kernel, &root, &asset, true), out)?;
        }
        Command::Adopt {
            asset,
            project,
            global,
        } => {
            names::reject_path(&asset, "fangcun adopt project-harness")?;
            let project = project.map(|dir| resolve_project_arg(Some(&dir), cwd));
            confirm_and_apply(
                &ctx,
                &|| kernel.plan_adopt_in(&asset, project.as_deref(), global),
                out,
            )?;
        }
        Command::Eject { asset } => {
            if let Some(asset) = &asset {
                names::reject_path(asset, "fangcun eject tdd")?;
            }
            release(&ctx, asset.as_deref(), out)?;
        }
        Command::Lock => {
            confirm_and_apply(&ctx, &|| kernel.plan_lock(root), out)?;
        }
        Command::Export {
            format: ExportFormat::SkillsLock,
        } => {
            confirm_and_apply(&ctx, &|| kernel.plan_export_skills_lock(root), out)?;
        }
        Command::Sync { frozen } => {
            confirm_and_apply(
                &ctx,
                &|| {
                    // CI 用：先校验锁与清单一致、能全部还原，不行就失败，不写任何文件。
                    if frozen {
                        kernel.verify_frozen(root)?;
                        if !json {
                            println!("锁与清单一致。");
                        }
                    }
                    kernel.plan_sync(root)
                },
                out,
            )?;
        }
        Command::Update {
            asset,
            dry_run,
            projects,
        } => update(&ctx, cwd, asset.as_deref(), dry_run, &projects, out)?,
        Command::Rollback { snapshot, global } => {
            let id = SnapshotId(snapshot);
            confirm_and_apply(
                &ctx,
                &|| {
                    if global {
                        kernel.plan_rollback_global(id)
                    } else {
                        kernel.plan_rollback(root, id)
                    }
                },
                out,
            )?;
        }
        Command::Log => {
            let records = kernel.log(&RecordFilter::default())?;
            let skipped = kernel.journal_skipped_lines()?;
            if json {
                write_json(out, &records)?;
            } else {
                print_log(&records);
            }
            if skipped > 0 {
                // `--json` 的 stdout 只放记录本身。
                let note = format!("! 活动记录里有 {skipped} 行记录读不出来，已跳过。");
                if json {
                    eprintln!("{note}");
                } else {
                    println!("{note}");
                }
            }
        }
        Command::Why { asset, global } => {
            names::reject_path(&asset, "fangcun why tdd")?;
            let project = if global { None } else { Some(root) };
            let explanations = kernel.why(project, &asset)?;
            if json {
                write_json(out, &explanations)?;
            } else {
                print_why(&explanations);
            }
        }
        Command::Secret { action } => secret(kernel, action, yes, json, out)?,
    }

    Ok(())
}

fn plan_switch(
    kernel: &Kernel,
    root: &Path,
    asset: &str,
    enable: bool,
) -> Result<fangcun_core::materializer::ChangePlan> {
    let kind = kernel.infer_disable_kind(root, asset, enable)?;
    let names = vec![asset.to_owned()];
    let edit = if enable {
        ManifestEdit::Enable { kind, names }
    } else {
        ManifestEdit::Disable { kind, names }
    };
    kernel.plan_sync_with(root, &[edit])
}

/// 恢复的必须是这个项目停用着的一项。全局层里真有、只是没停用的照常放行，计划里没有要写的。
fn require_disabled(kernel: &Kernel, root: &Path, asset: &str) -> Result<()> {
    let disabled: BTreeSet<String> = fangcun_core::manifest::project_basics(root)?
        .map(|b| b.disable.skills.into_iter().chain(b.disable.mcp).collect())
        .unwrap_or_default();
    if disabled.contains(asset) || require_global_asset(kernel, asset).is_ok() {
        return Ok(());
    }
    Err(names::unknown(
        format!("这个项目里已停用的资产 {asset}"),
        asset,
        &disabled,
    ))
}

/// 停用的必须是某个工具全局层里真有的 skill 或 MCP（名字可带 `*`）。
fn require_global_asset(kernel: &Kernel, asset: &str) -> Result<()> {
    let mut known = BTreeSet::new();
    for tool in kernel.tools() {
        let Ok(overview) = kernel.global_overview(&tool.id) else {
            continue;
        };
        for row in overview.rows {
            if !matches!(row.kind, AssetKind::Skill | AssetKind::Mcp) {
                continue;
            }
            if row.members.is_empty() {
                known.insert(row.name);
            } else {
                known.extend(row.members);
            }
        }
    }
    if known
        .iter()
        .any(|name| fangcun_core::manifest::glob(asset, name))
    {
        return Ok(());
    }
    Err(names::unknown(
        format!("全局层里叫 {asset} 的 skill 或 MCP"),
        asset,
        &known,
    ))
}

/// 命令行给的目录：相对路径按当前目录算。
fn absolute(cwd: &Path, dir: &Path) -> PathBuf {
    let joined = cwd.join(dir);
    std::fs::canonicalize(&joined).unwrap_or(joined)
}

fn resolve_project_arg(project: Option<&Path>, cwd: &Path) -> PathBuf {
    let Some(dir) = project else {
        return project_root_of(cwd);
    };
    let dir = absolute(cwd, dir);
    if dir.join(fangcun_core::paths::MANIFEST_FILE).is_file() {
        dir
    } else {
        project_root_of(&dir)
    }
}

fn resolve_target_projects(kernel: &Kernel, cwd: &Path, specs: &[String]) -> Result<Vec<PathBuf>> {
    let mut all: Option<Vec<ProjectSummary>> = None;
    let mut out = Vec::with_capacity(specs.len());
    for spec in specs {
        let candidate = absolute(cwd, Path::new(spec));
        if candidate.is_dir() {
            out.push(candidate);
            continue;
        }
        let projects = match &all {
            Some(list) => list,
            None => {
                let loaded = kernel.projects()?;
                all.insert(loaded)
            }
        };
        let found = projects
            .iter()
            .find(|p| p.registered && (p.name == *spec || p.id.0 == *spec))
            .ok_or_else(|| Error::NotFound(format!("已接入的项目 {spec}")))?;
        if found.missing {
            return Err(Error::NotFound(format!(
                "项目 {spec} 记录的目录不存在（{}）",
                found.path
            )));
        }
        out.push(PathBuf::from(&found.id.0));
    }
    Ok(out)
}

/// `--json` 下没有可升级项时的输出。
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct UpToDate<'a> {
    plan: Option<()>,
    applied: Option<()>,
    up_to_date: bool,
    errors: &'a [String],
}

/// 这些项目的锁里有哪些 skill。
fn locked_skills<'a>(roots: impl IntoIterator<Item = &'a PathBuf>) -> BTreeSet<String> {
    roots
        .into_iter()
        .filter_map(|root| Lock::load(root).ok().flatten())
        .flat_map(|lock| lock.skills.into_keys())
        .collect()
}

/// `fangcun update`（F6、第 5 节）：先做上游检查（联网），`--dry-run` 只列差异，否则出升级计划。
/// `--projects` 写项目名或目录；不写时是当前项目。写了时只列这些项目的更新。
///
/// 都是最新时正常退出；有可升的但全部被跳过时，内核返回错误，原因写在里面。
fn update(
    ctx: &Ctx,
    cwd: &Path,
    asset: Option<&str>,
    dry_run: bool,
    projects: &[String],
    out: &mut dyn Write,
) -> Result<()> {
    let (kernel, json) = (ctx.kernel, ctx.json);
    if let Some(asset) = asset {
        names::reject_path(asset, "fangcun update tdd")?;
    }
    let targets = if projects.is_empty() {
        vec![ctx.root.clone()]
    } else {
        resolve_target_projects(kernel, cwd, projects)?
    };
    // 名字写错时不联网，直接说。目标项目可能还没登记，它的锁也算进来。
    if let Some(asset) = asset {
        let registered = fangcun_core::registry::load(kernel.home())?;
        let known = locked_skills(
            registered
                .iter()
                .map(|p| &p.path)
                .chain(&targets)
                .chain([&ctx.root]),
        );
        if !known.contains(asset) {
            return Err(names::unknown(
                format!("已接入项目的锁里叫 {asset} 的 skill"),
                asset,
                &known,
            ));
        }
    }
    // 刚克隆下来的项目先登记，不然上游检查看不到它。登记不了的由后面报。
    for target in &targets {
        let _ = kernel.register_cloned_project(target);
    }
    let report = kernel.check_upstream()?;
    let errors = report.errors;
    let items: Vec<_> = report
        .items
        .into_iter()
        .filter(|i| asset.is_none_or(|a| a == i.asset))
        .collect();
    if dry_run && json && projects.is_empty() {
        return write_json(out, &UpstreamReport { items, errors });
    }
    if !json {
        for error in &errors {
            println!("! 没查到：{error}");
        }
    }
    if dry_run && projects.is_empty() {
        if items.is_empty() {
            println!("{}", nothing_new(&errors));
            return Ok(());
        }
        print_updatable(&items, true);
        return Ok(());
    }

    // 没登记或没有锁的项目先说清缺什么，免得当成「都是最新」。
    let registered = fangcun_core::registry::load(kernel.home())?;
    let mut locked = Vec::with_capacity(targets.len());
    for target in &targets {
        if !fangcun_core::registry::contains(&registered, target) {
            return Err(Error::NotFound(format!(
                "{} 还没接入。先运行 fangcun init",
                target.display()
            )));
        }
        locked.push(Lock::load(target)?.ok_or_else(|| {
            Error::NotFound(format!(
                "{} 没有 fangcun.lock。先运行 fangcun lock",
                target.display()
            ))
        })?);
    }
    if let Some(asset) = asset
        && !locked.iter().any(|l| l.skills.contains_key(asset))
    {
        let names = |roots: &mut dyn Iterator<Item = &PathBuf>| {
            roots
                .map(|t| fangcun_core::scanner::project_name(t))
                .collect::<Vec<_>>()
                .join("、")
        };
        let users = names(
            &mut registered
                .iter()
                .map(|p| &p.path)
                .filter(|path| locked_skills([*path]).contains(asset)),
        );
        return Err(Error::NotFound(format!(
            "{} 的锁里的 {asset}。用到它的项目：{users}。用 --projects 指定",
            names(&mut targets.iter())
        )));
    }
    // 只列这几个项目里的：各自的起始版本和差异按目录取，不从状态文字里反推。
    let mut mine = kernel.updatable_in(&targets)?;
    mine.retain(|i| asset.is_none_or(|a| a == i.asset));
    if dry_run {
        if json {
            return write_json(
                out,
                &UpstreamReport {
                    items: mine,
                    errors,
                },
            );
        }
        if mine.is_empty() {
            println!("{}", nothing_new(&errors));
        } else {
            print_updatable(&mine, true);
        }
        return Ok(());
    }
    if mine.is_empty() {
        if json {
            return write_json(
                out,
                &UpToDate {
                    plan: None,
                    applied: None,
                    up_to_date: errors.is_empty(),
                    errors: &errors,
                },
            );
        }
        println!("{}", nothing_new(&errors));
        if projects.is_empty() && !items.is_empty() {
            let elsewhere: Vec<String> = items
                .iter()
                .map(|i| format!("{}（{}）", i.asset, i.projects.join("、")))
                .collect();
            println!(
                "别的项目有可更新的项：{}。用 --projects 指定。",
                elsewhere.join("、")
            );
        }
        return Ok(());
    }
    if !json {
        print_updatable(&mine, false);
    }
    let ids: Vec<ProjectId> = targets
        .iter()
        .map(|p| ProjectId(p.to_string_lossy().into_owned()))
        .collect();
    confirm_and_apply(ctx, &|| kernel.plan_update(asset, &ids), out)
}

fn nothing_new(errors: &[String]) -> &'static str {
    if errors.is_empty() {
        "都是最新，没有可更新的项。"
    } else {
        "查到的来源里没有可更新的项；上面没查到的，不能确认是不是最新。"
    }
}

fn print_updatable(items: &[Updatable], lines: bool) {
    for item in items {
        println!(
            "{}  {} → {}  {}{}",
            item.asset,
            item.from,
            item.to,
            item.projects.join("、"),
            if item.scripts {
                "  ‼ 含脚本变更"
            } else {
                ""
            }
        );
        for file in &item.files {
            let mark = match file.op {
                FileOp::Add => "+",
                FileOp::Remove => "−",
                _ => "~",
            };
            let script = if file.script { "  ‼ 脚本" } else { "" };
            println!(
                "  {mark} {}  +{} −{}{script}",
                file.path, file.added, file.removed
            );
            if lines {
                for line in &file.lines {
                    let prefix = match line.kind {
                        DiffKind::Hunk => "",
                        DiffKind::Context => "    ",
                        DiffKind::Add => "  + ",
                        DiffKind::Remove => "  - ",
                    };
                    println!("    {prefix}{}", line.text);
                }
            }
        }
    }
}

/// `fangcun secret`（F6、9.3）：值只从终端或标准输入读，不打印、不进记录。
fn secret(
    kernel: &Kernel,
    action: SecretAction,
    yes: bool,
    json: bool,
    out: &mut dyn Write,
) -> Result<()> {
    use fangcun_core::materializer::SecretOp;
    use std::io::{BufRead, IsTerminal};

    match action {
        SecretAction::Set { name } => {
            fangcun_core::secrets::check_name(&name)?;
            let value = read_secret(&name)?;
            let op = kernel.secret_set(&name, &value)?;
            if json {
                let op_name = match op {
                    SecretOp::Store => "store",
                    SecretOp::Replace => "replace",
                    SecretOp::Delete => "delete",
                };
                return write_json(
                    out,
                    &SecretMutation {
                        name: &name,
                        op: op_name,
                        changed: true,
                    },
                );
            }
            match op {
                SecretOp::Store => println!("已存入钥匙串：{name}。值不记录。"),
                _ => println!("已替换钥匙串里的 {name}。值不记录。"),
            }
            println!("用到它的项目运行 fangcun sync 后生效。");
        }
        SecretAction::Rm { name } => {
            fangcun_core::secrets::check_name(&name)?;
            if !yes {
                if json || !std::io::stdin().is_terminal() {
                    if json {
                        return write_json(
                            out,
                            &SecretMutation {
                                name: &name,
                                op: "delete",
                                changed: false,
                            },
                        );
                    }
                    println!("没有删除：不在终端里运行。确认后加 --yes 再运行一次。");
                    return Ok(());
                }
                print!("删除钥匙串里的 {name}？用到它的服务下次同步时不再写明文。[y/N] ");
                let _ = std::io::stdout().flush();
                let mut answer = String::new();
                let _ = std::io::stdin().lock().read_line(&mut answer);
                if !matches!(answer.trim(), "y" | "Y" | "yes") {
                    println!("没有删除。");
                    return Ok(());
                }
            }
            let removed = kernel.secret_remove(&name)?;
            if json {
                return write_json(
                    out,
                    &SecretMutation {
                        name: &name,
                        op: "delete",
                        changed: removed,
                    },
                );
            }
            if removed {
                println!("已删除钥匙串里的 {name}。");
            } else {
                println!("钥匙串里本来就没有 {name}。");
            }
        }
        SecretAction::Ls => {
            let all = kernel.secrets()?;
            if json {
                return write_json(out, &all);
            }
            if all.is_empty() {
                println!(
                    "没有密钥：已接入项目的清单里没有 secret: 引用，钥匙串里也没有方寸的条目。"
                );
            }
            for info in all {
                let state = if info.stored {
                    "● 在钥匙串"
                } else {
                    "○ 钥匙串里没有"
                };
                println!("{}  {state}", info.name);
                for used in &info.used_by {
                    println!("  {} · {} 的 {}", used.project_name, used.server, used.var);
                }
                if !info.stored {
                    println!("  存入：fangcun secret set {}", info.name);
                }
            }
        }
    }
    Ok(())
}

/// 读密钥的值。终端里关掉回显再读；不在终端里时读标准输入的第一行。
fn read_secret(name: &str) -> Result<fangcun_core::secrets::SecretValue> {
    use std::io::{BufRead, IsTerminal, Write};
    use std::process::{Command as Process, Stdio};

    let tty = std::io::stdin().is_terminal();
    let stty = |arg: &str| {
        let _ = Process::new("stty")
            .arg(arg)
            .stdin(Stdio::inherit())
            .status();
    };
    if tty {
        print!("{name} 的值（输入不回显）：");
        let _ = std::io::stdout().flush();
        stty("-echo");
    }
    let mut line = String::new();
    let read = std::io::stdin().lock().read_line(&mut line);
    if tty {
        stty("echo");
        println!();
    }
    read.map_err(|source| Error::Io {
        path: PathBuf::from("<stdin>"),
        source,
    })?;
    let value = line.trim_end_matches(['\n', '\r']).to_owned();
    Ok(fangcun_core::secrets::SecretValue::new(value))
}

/// 登记时问一次物化方式（9.2），回车取建议的那个。已有清单、`--yes`、不在终端里时不问，
/// 由内核取建议。
fn ask_mode(kernel: &Kernel, root: &Path, yes: bool) -> Option<SyncMode> {
    use std::io::{BufRead, IsTerminal, Write};

    if yes || !std::io::stdin().is_terminal() || root.join("fangcun.toml").is_file() {
        return None;
    }
    let suggestion = kernel.suggest_mode(root);
    let (hint, default) = match suggestion.mode {
        SyncMode::Vendor => (
            format!("{} 位提交者，多人协作建议拷入仓库", suggestion.committers),
            "v",
        ),
        SyncMode::Link => ("个人项目建议本机软链".to_owned(), "l"),
    };
    print!(
        "同步方式：本机软链（l，软链到资产库）或拷入仓库（v，实体文件随 Git 提交）。{hint} [{default}] "
    );
    let _ = std::io::stdout().flush();
    let mut answer = String::new();
    let _ = std::io::stdin().lock().read_line(&mut answer);
    match answer.trim() {
        "l" | "L" | "link" => Some(SyncMode::Link),
        "v" | "V" | "vendor" => Some(SyncMode::Vendor),
        _ => Some(suggestion.mode),
    }
}

/// 「当前项目」就是当前目录。
fn current_project() -> Result<PathBuf> {
    std::env::current_dir().map_err(|source| Error::Io {
        path: PathBuf::from("."),
        source,
    })
}

/// 往上找 git 根目录，找不到就用当前目录。和内核发现项目的规则一致。
fn project_root_of(cwd: &Path) -> PathBuf {
    cwd.ancestors()
        .find(|dir| dir.join(".git").exists())
        .unwrap_or(cwd)
        .to_path_buf()
}

/// 按序列化名称认类别：内核以后加了新类别，这里照样能编译、能显示。
fn category_key(category: FindingCategory) -> String {
    serde_json::to_value(category)
        .ok()
        .and_then(|v| v.as_str().map(str::to_owned))
        .unwrap_or_default()
}

fn category_name(key: &str) -> &'static str {
    match key {
        "duplicate" => "重复",
        "global-tax" => "全局税",
        "inconsistent" => "不一致",
        "detached" => "脱节",
        "secret" => "密钥",
        "invalid-rule" => "规则配置有误",
        "drift" => "本地已改",
        "update" => "可更新",
        "conflict" => "同名冲突",
        "truncated" => "超长截断",
        "unreadable" => "读不出来",
        _ => "其他",
    }
}

/// 还不能一键处理的发现，命令行这边能做什么、要去桌面应用哪里做。
fn finding_next(finding: &Finding, key: &str) -> String {
    let action = &finding.action;
    if let Some(command) = &finding.command {
        return match key {
            "update" => format!("{action}（{command} 看差异）"),
            "conflict" => format!("{action}（{command} 看哪一份生效；在桌面应用「收件箱」里处理）"),
            _ => format!("{action}（运行 {command}）"),
        };
    }
    match key {
        "global-tax" => format!(
            "{action}（可用 fangcun remove <资产> --global，或在桌面应用「全局与技能库」里清理）"
        ),
        // 参数和地址里的凭据迁移动不了。
        "secret" if finding.id.starts_with("secret-inline:") => {
            format!("手动改上面列出的位置：{}", finding.foot)
        }
        "truncated" => format!("{action}（打开上面列出的文件）"),
        "unreadable" => format!("按上面的原因修好文件：{}", finding.foot),
        "secret" => format!(
            "{action}：在桌面应用「收件箱」里点「迁入钥匙串」。命令行的 fangcun secret set 只存值，不改配置里的明文"
        ),
        "invalid-rule" => format!("{action}（打开上面列出的规则文件修改）"),
        "drift" => format!("{action}（在项目目录里运行 fangcun drift）"),
        "duplicate" if finding.id != "duplicate:repos" => {
            "暂不能用 fangcun adopt 收录，原因见上".to_owned()
        }
        _ => format!("{action}（在桌面应用「收件箱」里查看或处理）"),
    }
}

fn print_doctor(report: &CheckupReport) {
    println!("体检报告 · 只读扫描完成，未改动任何文件");
    println!(
        "扫描了 {} 个工具、{} 个项目目录，发现 {} 项资产。重复副本 {}，来源未知 {}。",
        report.tools_scanned,
        report.project_dirs_scanned,
        report.assets_found,
        report.duplicate_copies,
        report.unknown_source
    );
    println!(
        "「用到」依据本机近 30 天的 {} 份会话记录，不上传。",
        report.sessions_read
    );
    println!(
        "处理进度 {} / {}",
        report.progress.handled, report.progress.total
    );
    println!();
    if report.findings.is_empty() {
        println!("没有发现。");
        return;
    }
    for finding in &report.findings {
        #[allow(unreachable_patterns)]
        let state = match finding.status {
            FindingStatus::Pending => "待处理",
            FindingStatus::Resolved => "已处理",
            FindingStatus::NotScanned => "尚未扫描",
            _ => "待处理",
        };
        let key = category_key(finding.category);
        println!("● {}  {}  [{state}]", category_name(&key), finding.title);
        println!("  {}", finding.intro);
        for location in &finding.locations {
            println!(
                "    {}  {}  {}",
                location.path, location.detail, location.note
            );
        }
        if matches!(finding.status, FindingStatus::Resolved) {
            println!("  已处理 · 已留快照");
        } else {
            println!("  → {}", finding_next(finding, &key));
        }
        println!();
    }
}

fn print_missing_projects(projects: &[ProjectSummary]) {
    let missing: Vec<&ProjectSummary> = projects.iter().filter(|p| p.missing).collect();
    if missing.is_empty() {
        return;
    }
    println!("已接入但目录不存在的项目 {} 个：", missing.len());
    for project in missing {
        println!("  ○ {}  {}  目录不存在", project.name, project.path);
    }
    println!(
        "  移走了的在新位置运行 fangcun init；不用了的在桌面应用里打开这个项目，点「移出管理列表」。"
    );
}

/// `fangcun drift`：每项本地改动一段，差异照活动页的样子，加号减号打头（第 5 节、6.9）。
fn print_drift(report: &[(String, DriftInfo)]) {
    if report.is_empty() {
        println!("没有本地改动：受管文件与锁定的版本一致。");
        return;
    }
    let single = report.len() == 1;
    for (asset, info) in report {
        println!("● 本地已改  {asset}（锁定 {}）", info.locked);
        println!("  {}", info.summary);
        if !info.others.is_empty() {
            println!("  同样用它的项目：{}", info.others.join("、"));
        }
        if single {
            for file in &info.files {
                println!();
                println!("  {}  +{} −{}", file.path, file.added, file.removed);
                for line in &file.lines {
                    let mark = match line.kind {
                        DiffKind::Hunk => "  ",
                        DiffKind::Context => "   ",
                        DiffKind::Add => "  +",
                        DiffKind::Remove => "  −",
                    };
                    println!("{mark}{}", line.text);
                }
                if file.truncated > 0 {
                    println!("   …还有 {} 行", file.truncated);
                }
            }
        }
        println!();
        match &info.promote_blocked {
            Some(why) => println!("  写回源仓库用不了：{why}"),
            None => println!("  写回源仓库：fangcun drift {asset} promote"),
        }
        if info.original {
            println!("  还原锁定版：fangcun drift {asset} discard");
        } else {
            println!("  还原锁定版用不了：原版无法取回");
        }
        println!("  转为项目独立文件：fangcun drift {asset} fork");
        if !single {
            println!("  看差异：fangcun drift {asset}");
        }
        println!();
    }
}

pub fn print_context_summary(tool_name: &str, context: &EffectiveContext) {
    let budget = &context.budget;
    let mcp_note = if budget.mcp_unestimated > 0 {
        format!("，MCP {} 个未估算", budget.mcp_unestimated)
    } else {
        String::new()
    };
    println!(
        "{tool_name}  常驻 {} / 项目预算 {} · 估算值（指令 {}，Skill {}{mcp_note}）",
        format_k(budget.total()),
        format_k(budget.limit),
        format_k(budget.instructions),
        format_k(budget.skills),
    );
    for kind in [AssetKind::Instruction, AssetKind::Skill, AssetKind::Mcp] {
        let items: Vec<_> = context.items.iter().filter(|i| i.kind == kind).collect();
        if items.is_empty() {
            continue;
        }
        let label = match kind {
            AssetKind::Instruction => "指令",
            AssetKind::Skill => "Skills",
            AssetKind::Mcp => "MCP",
        };
        println!("  {label}");
        for item in items {
            let resident = item
                .resident
                .map_or_else(|| "—".to_owned(), |r: TokenEstimate| format_k(r));
            println!(
                "    {:<36} {:<4} {:<20} {resident}",
                item.name,
                scope_name(item.scope),
                item.label
            );
        }
    }
    if !context.observed.is_empty() {
        println!("  其他加载项（只看不管）");
        for item in &context.observed {
            println!(
                "    {:<36} {:<4} {}",
                item.name,
                scope_name(item.scope),
                item.note.as_deref().unwrap_or("")
            );
        }
    }
    println!();
}

fn print_why(explanations: &[Explanation]) {
    for e in explanations {
        println!("{} · {}  {}", e.tool_name, e.name, e.label);
        println!("  {}", e.reason);
        println!("  在哪一层声明：");
        for d in &e.declared {
            let mark = if d.effective {
                "生效"
            } else if d.location.is_some() {
                "被遮蔽"
            } else {
                "—"
            };
            println!(
                "    {}  {:<6} {}",
                scope_name(d.scope),
                mark,
                d.location.as_deref().unwrap_or("")
            );
        }
        if e.effective_scope == Scope::Global {
            println!("  生效层：全局");
        }
        println!();
    }
}

fn print_log(records: &[Record]) {
    if records.is_empty() {
        println!("没有活动记录。");
    }
    for r in records {
        let status = match r.status {
            RecordStatus::Applied => "已应用",
            RecordStatus::Pending => "待处理",
            RecordStatus::Failed => "失败",
            RecordStatus::RolledBack => "已回滚",
            RecordStatus::Recorded => "已记录",
            RecordStatus::ReadOnly => "只读",
        };
        let snapshot = r
            .snapshot
            .map_or_else(|| "—".to_owned(), |s| format!("#{}", s.0));
        println!("{}  {}  {snapshot}  {status}", r.at.0, r.title);
        println!("    {} · {}", r.project_label, trigger_name(r.trigger));
        for file in &r.files {
            let op = match file.op {
                FileOp::Add => "+",
                FileOp::Modify => "~",
                FileOp::Remove => "−",
                FileOp::Read => "=",
            };
            println!("      {op} {}", file.path);
        }
    }
    println!();
    println!("记录保存在 ~/.fangcun/journal。");
}

fn trigger_name(trigger: Trigger) -> &'static str {
    match trigger {
        Trigger::Desktop => "桌面应用",
        Trigger::Cli => "命令行",
        Trigger::Watcher => "文件监听",
        Trigger::UpstreamCheck => "上游检查",
        Trigger::FirstLaunch => "首次启动",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::Parser;
    use fangcun_core::Access;
    use fangcun_core::paths::FangcunHome;
    use std::fs;
    use std::sync::Arc;

    fn run_cli(kernel: &Kernel, cwd: &Path, args: &[&str]) -> Result<String> {
        let cli = Cli::try_parse_from(args).expect("CLI 参数应合法");
        let mut buf = Vec::new();
        execute(kernel, cwd, cli, &mut buf)?;
        Ok(String::from_utf8(buf).expect("UTF-8"))
    }

    #[test]
    fn json_flag_emits_valid_json_and_disable_enable_roundtrip_works() {
        let base = std::env::temp_dir().join(format!("fangcun-cli-d44-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let user_home = base.join("home");
        let proj = user_home.join("demo");
        fs::create_dir_all(proj.join(".git")).unwrap();
        let global_skill = user_home.join(".claude/skills/lark-doc");
        fs::create_dir_all(&global_skill).unwrap();
        fs::write(
            global_skill.join("SKILL.md"),
            "---\nname: lark-doc\ndescription: doc\n---\nbody\n",
        )
        .unwrap();
        fs::write(
            proj.join("fangcun.toml"),
            "[project]\ntargets = [\"claude-code\"]\nmode = \"link\"\n",
        )
        .unwrap();
        fs::write(proj.join("fangcun.lock"), "version = 1\n").unwrap();

        let home = FangcunHome::at(user_home.join(".fangcun"));
        fs::create_dir_all(home.root()).unwrap();
        fs::write(
            home.projects_file(),
            format!(
                "[[project]]\npath = \"{}\"\nregistered = \"2026-12-13T00:00:00Z\"\n",
                proj.display()
            ),
        )
        .unwrap();

        let secrets: Arc<dyn fangcun_core::secrets::SecretStore> =
            Arc::new(fangcun_core::secrets::MemoryStore::default());
        let kernel = Kernel::with_home(home, Access::ReadWrite)
            .unwrap()
            .with_origin(Trigger::Cli)
            .with_user_home(&user_home)
            .with_project(&proj)
            .with_secret_store(secrets);

        // 1. 只读命令 --json 输出均为合法 JSON。
        let doc_json: serde_json::Value = serde_json::from_str(
            &run_cli(&kernel, &proj, &["fangcun", "--json", "doctor"]).unwrap(),
        )
        .unwrap();
        assert!(doc_json.get("findings").is_some());

        let status_json: serde_json::Value = serde_json::from_str(
            &run_cli(&kernel, &proj, &["fangcun", "status", "--json"]).unwrap(),
        )
        .unwrap();
        assert_eq!(status_json["hasManifest"], true);

        let log_json: serde_json::Value =
            serde_json::from_str(&run_cli(&kernel, &proj, &["fangcun", "log", "--json"]).unwrap())
                .unwrap();
        assert!(log_json.is_array());

        let why_json: serde_json::Value = serde_json::from_str(
            &run_cli(&kernel, &proj, &["fangcun", "why", "lark-doc", "--json"]).unwrap(),
        )
        .unwrap();
        assert!(why_json.is_array());

        let drift_json: serde_json::Value = serde_json::from_str(
            &run_cli(&kernel, &proj, &["fangcun", "drift", "--json"]).unwrap(),
        )
        .unwrap();
        assert_eq!(drift_json, serde_json::json!([]));

        let secret_json: serde_json::Value = serde_json::from_str(
            &run_cli(&kernel, &proj, &["fangcun", "secret", "ls", "--json"]).unwrap(),
        )
        .unwrap();
        assert_eq!(secret_json, serde_json::json!([]));

        // 2. disable 不带 --yes 仅出计划不落盘；带 --yes 落盘并返回 applied + snapshots。
        let dry_disable: serde_json::Value = serde_json::from_str(
            &run_cli(
                &kernel,
                &proj,
                &[
                    "fangcun",
                    "disable",
                    "lark-doc",
                    "--project",
                    proj.to_str().unwrap(),
                    "--json",
                ],
            )
            .unwrap(),
        )
        .unwrap();
        assert!(dry_disable["applied"].is_null());
        assert!(
            !fs::read_to_string(proj.join("fangcun.toml"))
                .unwrap()
                .contains("[disable]")
        );

        let applied_disable: serde_json::Value = serde_json::from_str(
            &run_cli(
                &kernel,
                &proj,
                &[
                    "fangcun",
                    "disable",
                    "lark-doc",
                    "--project",
                    proj.to_str().unwrap(),
                    "--yes",
                    "--json",
                ],
            )
            .unwrap(),
        )
        .unwrap();
        assert!(applied_disable["applied"]["record"].is_string());
        let toml_disabled = fs::read_to_string(proj.join("fangcun.toml")).unwrap();
        assert!(toml_disabled.contains("[disable]") && toml_disabled.contains("lark-doc"));

        // 3. enable --yes --json 恢复并清掉空 [disable]。
        let applied_enable: serde_json::Value = serde_json::from_str(
            &run_cli(
                &kernel,
                &proj,
                &[
                    "fangcun",
                    "enable",
                    "lark-doc",
                    "--project",
                    proj.to_str().unwrap(),
                    "--yes",
                    "--json",
                ],
            )
            .unwrap(),
        )
        .unwrap();
        assert!(applied_enable["applied"]["record"].is_string());
        assert!(
            !fs::read_to_string(proj.join("fangcun.toml"))
                .unwrap()
                .contains("[disable]")
        );

        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn remove_global_move_to_demotes_via_cli_and_emits_json() {
        let base = std::env::temp_dir().join(format!("fangcun-cli-d43-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let user_home = base.join("home");
        let proj = user_home.join("demo");
        fs::create_dir_all(proj.join(".git")).unwrap();
        fs::write(
            proj.join("fangcun.toml"),
            "[project]\ntargets = [\"claude-code\"]\nmode = \"link\"\n",
        )
        .unwrap();
        fs::write(proj.join("fangcun.lock"), "version = 1\n").unwrap();
        fs::write(
            user_home.join(".claude.json"),
            r#"{"mcpServers":{"demo-mcp":{"command":"echo","args":["hi"]}}}"#,
        )
        .unwrap();

        let home = FangcunHome::at(user_home.join(".fangcun"));
        fs::create_dir_all(home.root()).unwrap();
        fs::write(
            home.projects_file(),
            format!(
                "[[project]]\npath = \"{}\"\nregistered = \"2026-12-13T00:00:00Z\"\n",
                proj.display()
            ),
        )
        .unwrap();

        let secrets: Arc<dyn fangcun_core::secrets::SecretStore> =
            Arc::new(fangcun_core::secrets::MemoryStore::default());
        let k1 = Kernel::with_home(home.clone(), Access::ReadWrite)
            .unwrap()
            .with_origin(Trigger::Cli)
            .with_user_home(&user_home)
            .with_project(&proj)
            .with_secret_store(Arc::clone(&secrets));
        let adopt = k1.plan_adopt("demo-mcp").unwrap();
        k1.apply(&adopt).unwrap();

        let k2 = Kernel::with_home(home, Access::ReadWrite)
            .unwrap()
            .with_origin(Trigger::Cli)
            .with_user_home(&user_home)
            .with_project(&proj)
            .with_secret_store(secrets);
        let out = run_cli(
            &k2,
            &proj,
            &[
                "fangcun",
                "remove",
                "demo-mcp",
                "--global",
                "--move-to",
                proj.to_str().unwrap(),
                "--yes",
                "--json",
            ],
        )
        .unwrap();
        let val: serde_json::Value = serde_json::from_str(&out).unwrap();
        assert!(val["applied"]["record"].is_string());
        assert!(
            fs::read_to_string(proj.join("fangcun.toml"))
                .unwrap()
                .contains("[mcp.demo-mcp]")
        );
        let claude_after: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(user_home.join(".claude.json")).unwrap())
                .unwrap();
        assert!(claude_after["mcpServers"].get("demo-mcp").is_none());

        let _ = fs::remove_dir_all(&base);
    }

    fn git(dir: &Path, args: &[&str]) -> String {
        let out = std::process::Command::new("git")
            .arg("-C")
            .arg(dir)
            .args(["-c", "commit.gpgsign=false", "-c", "user.name=t"])
            .args(["-c", "user.email=t@example.com"])
            .args(args)
            .output()
            .unwrap();
        assert!(out.status.success(), "git {args:?}");
        String::from_utf8_lossy(&out.stdout).trim().to_owned()
    }

    /// 两个项目停在不同的旧版本，其中一段更新带脚本：按项目列出来的各是各的，不重复、不串。
    #[test]
    fn update_for_some_projects_lists_only_their_own_old_versions() {
        let base = std::env::temp_dir().join(format!("fangcun-cli-from-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let user_home = base.join("home");
        let mine = base.join("mine");
        let write = |path: &Path, text: &str| {
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        };
        let projects = [user_home.join("proj-a"), user_home.join("proj-b")];
        for root in &projects {
            fs::create_dir_all(root.join(".git")).unwrap();
            write(
                &root.join("fangcun.toml"),
                "[project]\ntargets = [\"claude-code\"]\nmode = \"vendor\"\n\n\
                 [skills]\nharness = { source = \"local:mine\" }\n",
            );
        }
        let skill = "---\nname: harness\n---\none\n";
        write(&mine.join("harness/SKILL.md"), skill);
        git(&mine, &["init", "-q", "-b", "main"]);
        let commit = |message: &str| {
            git(&mine, &["add", "-A"]);
            git(&mine, &["commit", "-q", "-m", message]);
            git(&mine, &["rev-parse", "--short=7", "HEAD"])
        };

        let home = FangcunHome::at(user_home.join(".fangcun"));
        let registered: String = projects
            .iter()
            .map(|p| {
                format!(
                    "[[project]]\npath = \"{}\"\nregistered = \"2026-12-13T00:00:00Z\"\n",
                    p.display()
                )
            })
            .collect();
        write(&home.projects_file(), &registered);
        fangcun_core::library::source::Sources::open(&home)
            .remember_local("mine", &mine)
            .unwrap();
        let kernel = Kernel::with_home(home, Access::ReadWrite)
            .unwrap()
            .with_user_home(&user_home)
            .with_project(&projects[0])
            .with_secret_store(Arc::new(fangcun_core::secrets::MemoryStore::default()));
        let install = |root: &Path| {
            kernel.apply(&kernel.plan_lock(root).unwrap()).unwrap();
            kernel.apply(&kernel.plan_sync(root).unwrap()).unwrap();
        };

        let old_a = commit("one");
        install(&projects[0]);
        write(&mine.join("harness/SKILL.md"), &format!("{skill}two\n"));
        let old_b = commit("two");
        install(&projects[1]);
        write(&mine.join("harness/scripts/run.sh"), "echo\n");
        commit("three");

        let listed = |roots: &[&PathBuf]| -> Vec<(String, Vec<String>, bool)> {
            let list: Vec<String> = roots.iter().map(|r| r.display().to_string()).collect();
            let list = list.join(",");
            let args = [
                "fangcun",
                "update",
                "--dry-run",
                "--json",
                "--projects",
                &list,
            ];
            let out = run_cli(&kernel, &projects[0], &args).unwrap();
            let report: serde_json::Value = serde_json::from_str(&out).unwrap();
            let mut items: Vec<_> = report["items"]
                .as_array()
                .unwrap()
                .iter()
                .map(|i| {
                    (
                        i["from"].as_str().unwrap().to_owned(),
                        serde_json::from_value(i["projects"].clone()).unwrap(),
                        i["scripts"].as_bool().unwrap(),
                    )
                })
                .collect();
            items.sort();
            items
        };
        // 两段差异里都有新脚本（从各自的旧版本算起），项目和起始版本要对得上。
        let a = (old_a.clone(), vec!["proj-a".to_owned()], true);
        let b = (old_b.clone(), vec!["proj-b".to_owned()], true);
        assert_eq!(listed(&[&projects[0]]), std::slice::from_ref(&a));
        assert_eq!(listed(&[&projects[1]]), std::slice::from_ref(&b));
        let mut both = vec![a, b];
        both.sort();
        assert_eq!(listed(&[&projects[0], &projects[1]]), both);
        let _ = fs::remove_dir_all(&base);
    }
}
