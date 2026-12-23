//! 每个命令对应内核的一个用例。这里只做参数转换和打印。
//!
//! 输出是给人看的中文纯文本，路径、哈希原样打印。估算值一律标「估算」。

use std::io::Write;
use std::path::{Path, PathBuf};

use fangcun_core::global::GlobalItemRef;
use fangcun_core::journal::{FileOp, Record, RecordFilter, RecordStatus, Trigger};
use fangcun_core::kernel::UpstreamReport;
use fangcun_core::library::diff::DiffKind;
use fangcun_core::manifest::ManifestEdit;
use fangcun_core::materializer::drift::DriftChoice;
use fangcun_core::materializer::{Applied, ChangeOp, ChangePlan};
use fangcun_core::model::{
    AssetKind, NoteTone, ProjectId, Scope, SnapshotId, SyncMode, TokenEstimate, ToolId,
};
use fangcun_core::resolver::{DriftInfo, EffectiveContext, Explanation, scope_name};
use fangcun_core::scanner::{CheckupReport, FindingCategory, FindingStatus, format_k};
use fangcun_core::{Error, Kernel, Result};
use serde::Serialize;

use crate::cli::{Cli, Command, DriftAction, ExportFormat, SecretAction};

/// 写入命令在 `--json` 模式下的统一输出结构：计划 + 是否已应用及快照结果。
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct PlanOutcome<'a> {
    plan: &'a ChangePlan,
    applied: Option<Applied>,
}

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

fn write_json<T: Serialize>(out: &mut dyn Write, value: &T) -> Result<()> {
    let text = serde_json::to_string_pretty(value).map_err(|e| Error::Parse {
        origin: "json".to_owned(),
        message: e.to_string(),
    })?;
    writeln!(out, "{text}").map_err(|source| Error::Io {
        path: PathBuf::from("<stdout>"),
        source,
    })
}

pub fn run(cli: Cli) -> Result<()> {
    let cwd = current_project()?;
    // 默认可写；`--read-only` 或设置里的只读模式打开时只读（7.5）。
    let kernel = Kernel::open_configured(cli.read_only)?
        .with_origin(Trigger::Cli)
        .with_project(&cwd);
    let mut stdout = std::io::stdout().lock();
    execute(&kernel, &cwd, cli, &mut stdout)
}

fn execute(kernel: &Kernel, cwd: &Path, cli: Cli, out: &mut dyn Write) -> Result<()> {
    let json = cli.json;
    let yes = cli.yes;

    match cli.command {
        Command::Doctor => {
            let report = kernel.doctor()?;
            if json {
                write_json(out, &report)?;
            } else {
                print_doctor(&report);
            }
        }
        Command::Init { from_existing } => {
            let root = project_root_of(cwd);
            let mode = ask_mode(kernel, &root, yes || json);
            let plan = kernel.plan_init(&root, from_existing, mode)?;
            confirm_and_apply(kernel, &plan, yes, json, out)?;
        }
        Command::Status => {
            let root = project_root_of(cwd);
            if json {
                write_json(out, &kernel.status(&root)?)?;
            } else {
                print_status(kernel, cwd)?;
            }
        }
        Command::Drift { asset, action } => {
            let root = project_root_of(cwd);
            match (asset, action) {
                (Some(asset), Some(action)) => {
                    let choice = match action {
                        DriftAction::Promote => DriftChoice::Promote,
                        DriftAction::Discard => DriftChoice::Discard,
                        DriftAction::Fork => DriftChoice::Fork,
                    };
                    let plan = kernel.plan_drift(&root, &asset, choice)?;
                    confirm_and_apply(kernel, &plan, yes, json, out)?;
                }
                (asset, _) => {
                    let report = kernel.drift_report(&root, asset.as_deref())?;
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
            let plan = kernel.plan_add(&project_root_of(cwd), &asset)?;
            confirm_and_apply(kernel, &plan, yes, json, out)?;
        }
        Command::Remove {
            assets,
            global: _,
            tool,
            move_to,
        } => {
            let plan = if !move_to.is_empty() {
                let targets = resolve_target_projects(kernel, &move_to)?;
                kernel.plan_demote_global(&assets, &targets)?
            } else {
                let items: Vec<GlobalItemRef> = assets
                    .into_iter()
                    .map(|name| GlobalItemRef { kind: None, name })
                    .collect();
                let tool = tool.map(ToolId);
                kernel.plan_remove_global(tool.as_ref(), &items)?
            };
            confirm_and_apply(kernel, &plan, yes, json, out)?;
        }
        Command::Disable { asset, project } => {
            let root = resolve_project_arg(project.as_deref(), cwd);
            let kind = kernel.infer_disable_kind(&root, &asset, false)?;
            let plan = kernel.plan_sync_with(
                &root,
                &[ManifestEdit::Disable {
                    kind,
                    names: vec![asset],
                }],
            )?;
            confirm_and_apply(kernel, &plan, yes, json, out)?;
        }
        Command::Enable { asset, project } => {
            let root = resolve_project_arg(project.as_deref(), cwd);
            let kind = kernel.infer_disable_kind(&root, &asset, true)?;
            let plan = kernel.plan_sync_with(
                &root,
                &[ManifestEdit::Enable {
                    kind,
                    names: vec![asset],
                }],
            )?;
            confirm_and_apply(kernel, &plan, yes, json, out)?;
        }
        Command::Adopt { asset } => {
            let plan = kernel.plan_adopt(&asset)?;
            confirm_and_apply(kernel, &plan, yes, json, out)?;
        }
        Command::Lock => {
            let plan = kernel.plan_lock(&project_root_of(cwd))?;
            confirm_and_apply(kernel, &plan, yes, json, out)?;
        }
        Command::Export {
            format: ExportFormat::SkillsLock,
        } => {
            let plan = kernel.plan_export_skills_lock(&project_root_of(cwd))?;
            confirm_and_apply(kernel, &plan, yes, json, out)?;
        }
        Command::Sync { frozen } => {
            let root = project_root_of(cwd);
            // CI 用：先校验锁与清单一致，不一致就失败，不写任何文件。
            if frozen {
                kernel.verify_frozen(&root)?;
                if !json {
                    println!("锁与清单一致。");
                }
            }
            let plan = kernel.plan_sync(&root)?;
            confirm_and_apply(kernel, &plan, yes, json, out)?;
        }
        Command::Update {
            asset,
            dry_run,
            projects,
        } => update(
            kernel,
            cwd,
            asset.as_deref(),
            dry_run,
            &projects,
            yes,
            json,
            out,
        )?,
        Command::Rollback { snapshot } => {
            let plan = kernel.plan_rollback(&project_root_of(cwd), SnapshotId(snapshot))?;
            confirm_and_apply(kernel, &plan, yes, json, out)?;
        }
        Command::Log => {
            let records = kernel.log(&RecordFilter::default())?;
            if json {
                write_json(out, &records)?;
            } else {
                print_log(&records);
            }
        }
        Command::Why { asset, global } => {
            let root = project_root_of(cwd);
            let project = if global { None } else { Some(root.as_path()) };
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

fn resolve_project_arg(project: Option<&Path>, cwd: &Path) -> PathBuf {
    match project {
        Some(dir) if dir.join(fangcun_core::paths::MANIFEST_FILE).is_file() => dir.to_path_buf(),
        Some(dir) => project_root_of(dir),
        None => project_root_of(cwd),
    }
}

fn resolve_target_projects(kernel: &Kernel, specs: &[String]) -> Result<Vec<PathBuf>> {
    let mut all: Option<Vec<fangcun_core::kernel::ProjectSummary>> = None;
    let mut out = Vec::with_capacity(specs.len());
    for spec in specs {
        let candidate = Path::new(spec);
        if candidate.is_dir() {
            out.push(candidate.to_path_buf());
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
            .map(|p| PathBuf::from(&p.id.0))
            .ok_or_else(|| Error::NotFound(format!("已登记的项目 {spec}")))?;
        out.push(found);
    }
    Ok(out)
}

/// `fangcun update`（F6、第 5 节）：先做上游检查（联网），`--dry-run` 只列差异，否则出升级计划。
/// `--projects` 写项目名，按已登记的项目找；不写时是当前项目。
#[allow(clippy::too_many_arguments)]
fn update(
    kernel: &Kernel,
    cwd: &Path,
    asset: Option<&str>,
    dry_run: bool,
    projects: &[String],
    yes: bool,
    json: bool,
    out: &mut dyn Write,
) -> Result<()> {
    let report = kernel.check_upstream()?;
    if dry_run && json {
        let filtered = UpstreamReport {
            items: report
                .items
                .into_iter()
                .filter(|i| asset.is_none_or(|a| a == i.asset))
                .collect(),
            errors: report.errors,
        };
        return write_json(out, &filtered);
    }
    if !json {
        for error in &report.errors {
            println!("! 没查到：{error}");
        }
    }
    let items: Vec<_> = report
        .items
        .iter()
        .filter(|i| asset.is_none_or(|a| a == i.asset))
        .collect();
    if items.is_empty() {
        if json {
            let empty_plan = kernel.plan_update(asset, &[])?;
            return write_json(
                out,
                &PlanOutcome {
                    plan: &empty_plan,
                    applied: None,
                },
            );
        }
        println!("没有可更新的项。");
        return Ok(());
    }
    if !json {
        for item in &items {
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
                if dry_run {
                    for line in &file.lines {
                        use fangcun_core::library::diff::DiffKind;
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
    if dry_run {
        return Ok(());
    }
    let ids: Vec<ProjectId> = if projects.is_empty() {
        vec![ProjectId(
            project_root_of(cwd).to_string_lossy().into_owned(),
        )]
    } else {
        resolve_target_projects(kernel, projects)?
            .into_iter()
            .map(|p| ProjectId(p.to_string_lossy().into_owned()))
            .collect()
    };
    let plan = kernel.plan_update(asset, &ids)?;
    confirm_and_apply(kernel, &plan, yes, json, out)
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
                    "没有密钥：已登记项目的清单里没有 secret: 引用，钥匙串里也没有方寸的条目。"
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

/// 先打印变更计划，再问「应用？[y/N]」（第 5 节）。`--yes` 不问；不在终端里又没加
/// `--yes` 时只打印不写，免得被脚本或 Agent 调用时卡在提问上。
/// `--json` 模式下输出纯净 JSON（`{ plan, applied }`），非 `--yes` 时仅输出计划不落盘。
fn confirm_and_apply(
    kernel: &Kernel,
    plan: &ChangePlan,
    yes: bool,
    json: bool,
    out: &mut dyn Write,
) -> Result<()> {
    use std::io::{BufRead, IsTerminal};

    if json {
        if plan.blocked {
            write_json(
                out,
                &PlanOutcome {
                    plan,
                    applied: None,
                },
            )?;
            return Err(Error::Blocked(
                "这份计划不能应用，原因见上面的提示".to_owned(),
            ));
        }
        if plan.changes.is_empty() || !yes {
            return write_json(
                out,
                &PlanOutcome {
                    plan,
                    applied: None,
                },
            );
        }
        let applied = kernel.apply(plan)?;
        return write_json(
            out,
            &PlanOutcome {
                plan,
                applied: Some(applied),
            },
        );
    }

    println!("{}", plan.title);
    for note in &plan.notes {
        let mark = match note.tone {
            NoteTone::Info => "·",
            NoteTone::Warning => "!",
            NoteTone::Danger => "‼",
        };
        println!("  {mark} {}", note.text);
    }
    if plan.changes.is_empty() && !plan.blocked {
        println!("没有要写的变更。");
        return Ok(());
    }
    for change in &plan.changes {
        let mark = match change.op {
            ChangeOp::Add => "+",
            ChangeOp::Modify => "~",
            ChangeOp::Remove => "−",
        };
        println!("  {mark} {}  {}", change.path.display(), change.detail);
    }
    if plan.blocked {
        return Err(Error::Blocked(
            "这份计划不能应用，原因见上面的提示".to_owned(),
        ));
    }
    if !yes {
        if !std::io::stdin().is_terminal() {
            println!("没有应用：不在终端里运行。确认后加 --yes 再运行一次。");
            return Ok(());
        }
        print!("应用？[y/N] ");
        let _ = std::io::stdout().flush();
        let mut answer = String::new();
        let _ = std::io::stdin().lock().read_line(&mut answer);
        if !matches!(answer.trim(), "y" | "Y" | "yes") {
            println!("没有应用。");
            return Ok(());
        }
    }
    let applied = kernel.apply(plan)?;
    let snapshots: Vec<String> = applied
        .snapshots
        .iter()
        .map(|s| format!("#{}", s.0))
        .collect();
    println!("已应用，已留快照 {}。", snapshots.join("、"));
    Ok(())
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

fn category_name(category: FindingCategory) -> &'static str {
    match category {
        FindingCategory::Duplicate => "重复",
        FindingCategory::GlobalTax => "全局税",
        FindingCategory::Inconsistent => "不一致",
        FindingCategory::Detached => "脱节",
        FindingCategory::Secret => "密钥",
        FindingCategory::InvalidRule => "规则配置有误",
        FindingCategory::Drift => "本地已改",
        FindingCategory::Update => "可更新",
        FindingCategory::Conflict => "同名冲突",
        FindingCategory::Truncated => "超长截断",
        FindingCategory::Unreadable => "读不出来",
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
        let state = match finding.status {
            FindingStatus::Pending => "待处理",
            FindingStatus::Resolved => "已处理",
            FindingStatus::NotScanned => "尚未扫描",
        };
        println!(
            "● {}  {}  [{state}]",
            category_name(finding.category),
            finding.title
        );
        println!("  {}", finding.intro);
        for location in &finding.locations {
            println!(
                "    {}  {}  {}",
                location.path, location.detail, location.note
            );
        }
        match (finding.status, finding.ready) {
            (FindingStatus::Resolved, _) => println!("  已处理 · 已留快照"),
            (_, true) => {
                if let Some(asset) = finding.id.strip_prefix("duplicate:") {
                    println!("  → {}（可运行 fangcun adopt {asset}）", finding.action);
                } else {
                    println!("  → {}", finding.action);
                }
            }
            (_, false) => match finding.category {
                FindingCategory::GlobalTax => {
                    println!(
                        "  → {}（可用 fangcun remove <资产> --global 或在桌面端「全局」页清理）",
                        finding.action
                    )
                }
                FindingCategory::Secret => {
                    println!(
                        "  → {}（请运行 fangcun secret set <名称> 存入钥匙串）",
                        finding.action
                    )
                }
                FindingCategory::Duplicate if finding.id != "duplicate:repos" => {
                    println!("  → 暂不能用 fangcun adopt 收录，原因见上")
                }
                _ => println!("  → {}（请在桌面端对应页面查看或处理）", finding.action),
            },
        }
        println!();
    }
}

fn print_status(kernel: &Kernel, cwd: &Path) -> Result<()> {
    let root = project_root_of(cwd);
    let status = kernel.status(&root)?;
    println!(
        "{}  {}",
        fangcun_core::scanner::project_name(&root),
        root.display()
    );
    if status.has_manifest {
        if status.drifted.is_empty() && status.updatable.is_empty() {
            println!("没有本地改动，也没有可更新的项（上次上游检查的结果）。");
        }
        for asset in &status.drifted {
            println!("● 本地已改  {asset}：项目内文件已被本地修改。看差异：fangcun drift {asset}");
        }
        for line in &status.updatable {
            println!("● 可更新  {line}。看差异：fangcun update --dry-run");
        }
    } else {
        println!("未登记：没有 fangcun.toml。登记：fangcun init --from-existing");
    }
    println!();
    for tool in kernel.tools() {
        let Ok(context) = kernel.effective_context(&root, &tool.id) else {
            continue;
        };
        print_context_summary(&tool.name, &context);
    }
    Ok(())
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

fn print_context_summary(tool_name: &str, context: &EffectiveContext) {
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
}
