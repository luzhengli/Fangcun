//! 变更计划的打印、确认、应用，应用后的撤销命令（第 5 节、6.8、C-05）。

use std::io::Write;
use std::path::{Path, PathBuf};

use fangcun_core::error::ErrorPayload;
use fangcun_core::journal::RecordFilter;
use fangcun_core::materializer::rollback::scopes_of;
use fangcun_core::materializer::{Applied, ChangeOp, ChangePlan, SnapshotScope};
use fangcun_core::model::{NoteTone, PlanNote};
use fangcun_core::{Error, Kernel, Result};
use serde::Serialize;

use crate::commands::{hint, write_json};

/// `--yes` 下计划过期后最多重新预览几次。
const MAX_REPREVIEWS: u32 = 3;

/// 一次命令里不变的东西。
pub struct Ctx<'a> {
    pub kernel: &'a Kernel,
    /// 当前项目的根目录。撤销命令要说清在哪个目录里跑。
    pub root: PathBuf,
    pub yes: bool,
    pub json: bool,
}

/// 写入命令在 `--json` 模式下的统一输出结构：计划 + 是否已应用及快照结果；出错时带上错误。
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct PlanOutcome<'a> {
    plan: &'a ChangePlan,
    applied: Option<Applied>,
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<ErrorPayload>,
}

/// `fangcun eject --json`：每个范围一份计划。
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ReleaseOutcome<'a> {
    plans: Vec<PlanOutcome<'a>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<ErrorPayload>,
}

fn blocked() -> Error {
    Error::Blocked("这份计划不能应用，原因见上面的提示".to_owned())
}

pub fn change_mark(op: ChangeOp) -> &'static str {
    match op {
        ChangeOp::Add => "+",
        ChangeOp::Modify => "~",
        ChangeOp::Remove => "−",
    }
}

pub fn note_mark(tone: NoteTone) -> &'static str {
    match tone {
        NoteTone::Info => "·",
        NoteTone::Warning => "!",
        NoteTone::Danger => "‼",
    }
}

/// 计划提示里提到了只能在桌面应用里做的事时，补一句去哪做。
pub fn note_hint(notes: &[PlanNote]) -> Option<&'static str> {
    notes.iter().find_map(|n| hint(&n.text))
}

fn show(plan: &ChangePlan) {
    println!("{}", plan.title);
    for note in &plan.notes {
        println!("  {} {}", note_mark(note.tone), note.text);
    }
    if let Some(hint) = note_hint(&plan.notes) {
        println!("  · {hint}");
    }
    for change in &plan.changes {
        println!(
            "  {} {}  {}",
            change_mark(change.op),
            change.path.display(),
            change.detail
        );
    }
}

/// 在终端里问一次。不在终端里时只说没有应用。返回要不要应用。
fn ask(question: &str) -> bool {
    use std::io::{BufRead, IsTerminal};

    if !std::io::stdin().is_terminal() {
        println!("没有应用：不在终端里运行。确认后加 --yes 再运行一次。");
        return false;
    }
    print!("{question} [y/N] ");
    let _ = std::io::stdout().flush();
    let mut answer = String::new();
    let _ = std::io::stdin().lock().read_line(&mut answer);
    let yes = matches!(answer.trim(), "y" | "Y" | "yes");
    if !yes {
        println!("没有应用。");
    }
    yes
}

fn stale_notice(path: &Path, attempt: u32) {
    println!(
        "预览之后 {} 变了，重新预览后应用（第 {attempt} 次重新预览，最多 {MAX_REPREVIEWS} 次）。",
        path.display()
    );
}

/// 先打印变更计划，再问「应用？[y/N]」（第 5 节）。`--yes` 不问；不在终端里又没加
/// `--yes` 时只打印不写，免得被脚本或 Agent 调用时卡在提问上。
/// `--json` 模式下输出纯净 JSON（`{ plan, applied }`），非 `--yes` 时仅输出计划不落盘。
///
/// `replan` 重新出一份计划：`--yes` 下计划过期时用它再预览一次。
pub fn confirm_and_apply(
    ctx: &Ctx,
    replan: &dyn Fn() -> Result<ChangePlan>,
    out: &mut dyn Write,
) -> Result<()> {
    let mut plan = replan()?;
    let mut attempts = 0;
    loop {
        if ctx.json {
            let outcome = |applied, error: Option<&Error>| PlanOutcome {
                plan: &plan,
                applied,
                error: error.map(ErrorPayload::from),
            };
            if plan.blocked {
                let error = blocked();
                write_json(out, &outcome(None, Some(&error)))?;
                return Err(error);
            }
            if plan.changes.is_empty() || !ctx.yes {
                return write_json(out, &outcome(None, None));
            }
        } else {
            show(&plan);
            if plan.blocked {
                return Err(blocked());
            }
            if plan.changes.is_empty() {
                println!("没有要写的变更。");
                return Ok(());
            }
            if !ctx.yes && !ask("应用？") {
                return Ok(());
            }
        }
        match ctx.kernel.apply(&plan) {
            Ok(applied) => {
                if ctx.json {
                    return write_json(
                        out,
                        &PlanOutcome {
                            plan: &plan,
                            applied: Some(applied),
                            error: None,
                        },
                    );
                }
                println!("{}", applied_line("已应用", &applied));
                print_undo(ctx, &applied);
                return Ok(());
            }
            Err(Error::StalePlan(path)) if ctx.yes && attempts < MAX_REPREVIEWS => {
                attempts += 1;
                if !ctx.json {
                    stale_notice(&path, attempts);
                }
                plan = replan()?;
            }
            Err(error) => return Err(error),
        }
    }
}

fn applied_line(what: &str, applied: &Applied) -> String {
    let snapshots: Vec<String> = applied
        .snapshots
        .iter()
        .map(|s| format!("#{}", s.0))
        .collect();
    format!("{what}，已留快照 {}。", snapshots.join("、"))
}

/// 应用后打印一条能直接复制的撤销命令。撤销不了的说原因。
fn print_undo(ctx: &Ctx, applied: &Applied) {
    let Ok(records) = ctx.kernel.log(&RecordFilter::default()) else {
        return;
    };
    let Some(record) = records.iter().find(|r| r.id == applied.record) else {
        return;
    };
    if let Some(reason) = &record.irrevocable_reason {
        println!("这次操作不能用 fangcun rollback 撤销：{reason}");
        if let Some(command) = &record.revert_hint {
            println!("撤销源仓库里的提交：{command}");
        }
        return;
    }
    // 一条记录跨几个范围时，任一范围的编号都撤销整条；全局的那个在哪个目录都能跑。
    let scopes = scopes_of(record);
    let command = scopes
        .iter()
        .find(|(scope, _)| matches!(scope, SnapshotScope::Global))
        .map(|(_, id)| format!("fangcun rollback {} --global", id.0))
        .or_else(|| {
            scopes.iter().find_map(|(scope, id)| match scope {
                SnapshotScope::Project(root) => Some(in_project(&ctx.root, root, id.0)),
                SnapshotScope::Global => None,
            })
        });
    if let Some(command) = command {
        println!("撤销命令：{command}");
    }
}

fn in_project(here: &Path, root: &Path, id: u32) -> String {
    let canonical = |p: &Path| std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
    if canonical(here) == canonical(root) {
        format!("fangcun rollback {id}")
    } else {
        format!("cd {} && fangcun rollback {id}", quoted(root))
    }
}

/// shell 里要加引号的路径加上单引号。
fn quoted(path: &Path) -> String {
    let text = path.display().to_string();
    if text
        .chars()
        .all(|c| c.is_alphanumeric() || "/._-+@".contains(c))
    {
        text
    } else {
        format!("'{}'", text.replace('\'', "'\\''"))
    }
}

/// `fangcun eject`：几个范围几份计划，先全部展示，再一次确认、逐份应用。
pub fn release(ctx: &Ctx, asset: Option<&str>, out: &mut dyn Write) -> Result<()> {
    let mut plans = ctx.kernel.plan_release(asset)?;
    if plans.is_empty() {
        if ctx.json {
            return write_json(
                out,
                &ReleaseOutcome {
                    plans: Vec::new(),
                    error: None,
                },
            );
        }
        match asset {
            Some(asset) => println!("{asset} 没有指向资产库的软链，没有要换回的。"),
            None => println!("没有指向资产库的软链，没有要换回的。"),
        }
        return Ok(());
    }
    let preview = |plans: &[ChangePlan]| {
        if !ctx.json {
            println!(
                "把指向资产库的软链换回实体文件，共 {} 份计划。换回后内容不变，卸载方寸后这些位置照常可用。\
                 每份计划各留一个快照，应用后打印撤销命令，可以回滚。",
                plans.len()
            );
            plans.iter().for_each(show);
        }
    };
    preview(&plans);

    // 已经应用的：计划和结果，出错时要交代。
    let mut done: Vec<(ChangePlan, Applied)> = Vec::new();
    let failure = if plans.iter().any(|p| p.blocked) {
        Some(blocked())
    } else {
        let go = ctx.yes || (!ctx.json && ask(&format!("应用这 {} 份计划？", plans.len())));
        if !go {
            if ctx.json {
                return write_release(out, &done, &plans, None);
            }
            return Ok(());
        }
        let mut next = 0;
        let mut attempts = 0;
        loop {
            let Some(plan) = plans.get(next) else {
                break None;
            };
            match ctx.kernel.apply(plan) {
                Ok(applied) => {
                    if !ctx.json {
                        println!(
                            "{}",
                            applied_line(&format!("已应用：{}", plan.title), &applied)
                        );
                        print_undo(ctx, &applied);
                    }
                    done.push((plan.clone(), applied));
                    next += 1;
                }
                Err(Error::StalePlan(path)) if ctx.yes && attempts < MAX_REPREVIEWS => {
                    attempts += 1;
                    if !ctx.json {
                        stale_notice(&path, attempts);
                    }
                    // 换回过的位置已经不是软链，重出的计划里只剩没做的。
                    match ctx.kernel.plan_release(asset) {
                        Ok(fresh) => plans = fresh,
                        Err(error) => break Some(error),
                    }
                    next = 0;
                    preview(&plans);
                }
                Err(error) => break Some(error),
            }
        }
    };

    let remaining: Vec<ChangePlan> = plans
        .into_iter()
        .filter(|p| !done.iter().any(|(d, _)| d.id == p.id))
        .collect();
    if ctx.json {
        write_release(out, &done, &remaining, failure.as_ref())?;
    } else if failure.is_some() {
        let titles = |plans: Vec<&str>| {
            if plans.is_empty() {
                "无".to_owned()
            } else {
                plans.join("、")
            }
        };
        println!(
            "已经应用：{}",
            titles(done.iter().map(|(p, _)| p.title.as_str()).collect())
        );
        println!(
            "没有应用：{}",
            titles(remaining.iter().map(|p| p.title.as_str()).collect())
        );
        if !done.is_empty() {
            println!("要退回已经应用的部分，运行上面的撤销命令。");
        }
    }
    failure.map_or(Ok(()), Err)
}

fn write_release(
    out: &mut dyn Write,
    done: &[(ChangePlan, Applied)],
    remaining: &[ChangePlan],
    error: Option<&Error>,
) -> Result<()> {
    let plans = done
        .iter()
        .map(|(plan, applied)| PlanOutcome {
            plan,
            applied: Some(applied.clone()),
            error: None,
        })
        .chain(remaining.iter().map(|plan| PlanOutcome {
            plan,
            applied: None,
            error: None,
        }))
        .collect();
    write_json(
        out,
        &ReleaseOutcome {
            plans,
            error: error.map(ErrorPayload::from),
        },
    )
}
