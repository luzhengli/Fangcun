//! 写入类命令：回滚命令、`eject`、`init --mode`、`adopt --project`、过期计划、`--json` 错误。

mod common;

use std::fs;
use std::io::{BufRead, BufReader, Read};
use std::process::Stdio;

use common::{Env, is_link, skill, write};

#[test]
fn printed_rollback_commands_work_for_project_and_global() {
    let env = Env::new("rollback");
    env.run(&["--yes", "init", "--from-existing"]).ok();
    let synced = env.run(&["--yes", "sync"]).ok();
    let commands = synced.rollback_commands();
    assert_eq!(commands.len(), 1, "{synced:#?}");
    assert!(commands[0].starts_with("fangcun rollback "));
    assert!(!commands[0].contains("--global"));
    let undone = env.replay(&commands[0]).ok();
    assert!(!env.proj.join(".agents/skills/harness").exists());
    // 回滚本身也打印撤销命令。
    env.replay(&undone.rollback_commands()[0]).ok();
    assert!(env.proj.join(".agents/skills/harness").exists());

    let gamma = env.home.join(".claude/skills/gamma");
    let adopted = env.run(&["--yes", "adopt", "gamma"]).ok();
    let adopt = adopted.rollback_commands().remove(0);
    assert!(adopt.ends_with("--global"), "{adopt}");
    let removed = env.run(&["--yes", "remove", "gamma", "--global"]).ok();
    assert!(!gamma.exists());
    env.replay(&removed.rollback_commands()[0]).ok();
    assert!(is_link(&gamma));
    env.replay(&adopt).ok();
    assert!(gamma.is_dir() && !is_link(&gamma));

    env.run(&["rollback", "99", "--global"]).fail().has("#99");
}

#[test]
fn rollback_command_for_another_project_says_where_to_run_it() {
    let env = Env::new("rollback-cd");
    env.adopted_project("link");
    let other = env.home.join("other");
    fs::create_dir_all(&other).unwrap();
    env.git(&other, &["init", "-qb", "main"]);
    env.run_in(&other, &["--yes", "init"]).ok();
    let manifest = env.read("fangcun.toml");
    let out = env
        .run_in(
            &other,
            &[
                "--yes",
                "disable",
                "gamma",
                "--project",
                env.proj.to_str().unwrap(),
            ],
        )
        .ok();
    let command = out.rollback_commands().remove(0);
    assert!(
        command.starts_with(&format!("cd {} && fangcun rollback ", env.proj.display())),
        "{command}"
    );
    env.replay(&command).ok();
    assert_eq!(env.read("fangcun.toml"), manifest);
}

#[test]
fn eject_turns_managed_links_back_into_files() {
    let env = Env::new("eject");
    env.adopted_project("link");
    env.run(&["--yes", "adopt", "gamma"]).ok();
    let gamma = env.home.join(".claude/skills/gamma");
    let harness = env.proj.join(".agents/skills/harness");
    assert!(is_link(&gamma) && is_link(&harness));

    // 不加 --yes、不在终端里：只预览。
    env.run(&["eject"])
        .ok()
        .has("卸载方寸后")
        .has("内容不变")
        .has("回滚")
        .has("没有应用");
    assert!(is_link(&gamma) && is_link(&harness));

    // 只指定一项。
    env.run(&["--yes", "eject", "gamma"]).ok();
    assert!(!is_link(&gamma) && is_link(&harness));
    env.run(&["--yes", "eject", "gamma"])
        .ok()
        .has("gamma 没有指向资产库的软链");

    let out = env.run(&["--yes", "eject"]).ok();
    assert!(!is_link(&harness));
    assert!(
        fs::read_to_string(harness.join("SKILL.md"))
            .unwrap()
            .contains("v1 body")
    );
    assert!(fs::read_to_string(env.proj.join(".claude/skills/harness/SKILL.md")).is_ok());
    env.run(&["--yes", "eject"])
        .ok()
        .has("没有指向资产库的软链");
    for command in out.rollback_commands().iter().rev() {
        env.replay(command).ok();
    }
    assert!(is_link(&harness));
}

#[test]
fn eject_reports_what_was_applied_when_a_later_plan_fails() {
    let env = Env::new("eject-partial");
    env.adopted_project("link");
    env.run(&["--yes", "adopt", "gamma"]).ok();
    let locked = env.proj.join(".agents/skills");
    let chmod = |mode: &str| {
        assert!(
            std::process::Command::new("chmod")
                .arg(mode)
                .arg(&locked)
                .status()
                .unwrap()
                .success()
        );
    };
    chmod("555");
    let out = env.run(&["--yes", "eject"]).fail();
    chmod("755");
    assert!(!is_link(&env.home.join(".claude/skills/gamma")));
    assert!(is_link(&locked.join("harness")));
    let command = out.rollback_commands().remove(0);
    let out = out
        .has("已经应用")
        .has("全局层")
        .has("没有应用")
        .has("proj");
    assert!(command.ends_with("--global"), "{out:#?}");
    env.replay(&command).ok();
    assert!(is_link(&env.home.join(".claude/skills/gamma")));

    chmod("555");
    let out = env.run(&["--yes", "--json", "eject"]).fail();
    chmod("755");
    let json = out.json();
    assert!(json["plans"][0]["applied"]["record"].is_string());
    assert!(json["plans"][1]["applied"].is_null());
    assert!(json["error"]["code"].is_string());
}

#[test]
fn init_takes_the_sync_mode() {
    let env = Env::new("mode");
    env.run(&["--yes", "init", "--from-existing", "--mode", "vendor"])
        .ok();
    assert!(env.read("fangcun.toml").contains("\"vendor\""));
    env.run(&["--yes", "init", "--mode", "link"])
        .ok()
        .has("已有 fangcun.toml")
        .has("--mode");
}

#[test]
fn adopt_can_take_one_copy_only() {
    let env = Env::new("adopt-project");
    env.adopted_project("vendor");
    skill(
        &env.proj.join(".claude/skills/team"),
        "team",
        "project copy",
    );
    let global = env.home.join(".claude/skills/team");
    skill(&global, "team", "global copy");
    env.run(&[
        "--yes",
        "adopt",
        "team",
        "--project",
        env.proj.to_str().unwrap(),
    ])
    .ok();
    assert!(!is_link(&global), "--project 不该动全局层");
    env.run(&["adopt", "team", "--project", ".", "--global"])
        .fail()
        .has("cannot be used with");
    env.run(&["--yes", "adopt", "team", "--global"]).ok();
    assert!(is_link(&global));
}

#[test]
fn json_errors_go_to_stdout() {
    let env = Env::new("json-errors");
    let out = env.run(&["--json", "rollback", "99"]).fail();
    assert_eq!(out.json()["error"]["code"], "not-found");
    assert!(
        out.json()["error"]["message"]
            .as_str()
            .unwrap()
            .contains("#99")
    );
    let out = env.run(&["--json", "no-such-command"]).fail();
    assert_eq!(out.json()["error"]["code"], "usage");
    assert_eq!(out.code, 2);

    // 不能应用的计划：stdout 仍是一份 JSON，计划和错误在一起。
    env.adopted_project("link");
    env.run(&["--yes", "adopt", "gamma"]).ok();
    env.run(&["--yes", "remove", "gamma", "--global"]).ok();
    let adopt_id = "1";
    let out = env
        .run(&["--json", "rollback", adopt_id, "--global"])
        .fail();
    let json = out.json();
    assert!(json["error"]["code"].is_string(), "{out:#?}");
}

#[test]
fn skipped_journal_lines_are_reported() {
    let env = Env::new("journal");
    env.adopted_project("link");
    let journal = env.home.join(".fangcun/journal");
    let file = fs::read_dir(&journal)
        .unwrap()
        .map(|e| e.unwrap().path())
        .find(|p| p.extension().is_some_and(|x| x == "jsonl"))
        .unwrap();
    let mut text = fs::read_to_string(&file).unwrap();
    text.push_str("not json\n");
    write(&file, &text);
    env.run(&["log"]).ok().has("1 行记录读不出来");
    env.run(&["--json", "log"])
        .ok()
        .has("1 行记录读不出来")
        .json();
}

#[test]
fn another_writer_means_try_again_later() {
    let env = Env::new("busy");
    env.adopted_project("link");
    let manifest = env.read("fangcun.toml");
    let lock = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(env.home.join(".fangcun/lock"))
        .unwrap();
    lock.lock().unwrap();
    env.run(&["--yes", "disable", "gamma"])
        .fail()
        .has("稍后重试");
    drop(lock);
    assert_eq!(env.read("fangcun.toml"), manifest);
}

/// 让计划在「打印出来」和「应用」之间过期：计划比管道缓冲大得多，进程会卡在打印上，
/// 这时改收录台账，再把输出读走。`times` 次之后不再改。
fn eject_while_the_ledger_changes(tag: &str, times: usize) -> (Env, common::Out) {
    let env = Env::new(tag);
    let gamma = env.home.join(".claude/skills/gamma");
    for i in 0..3000 {
        write(
            &gamma.join(format!("files/{i:05}-{}.md", "x".repeat(60))),
            "x\n",
        );
    }
    env.run(&["--yes", "adopt", "gamma"]).ok();
    let ledger = env.home.join(".fangcun/state/adopted.toml");
    let change = || {
        let mut text = fs::read_to_string(&ledger).unwrap();
        text.push_str("# changed elsewhere\n");
        write(&ledger, &text);
    };
    let mut child = env
        .command(&env.proj, &["--yes", "eject"])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut reader = BufReader::new(child.stdout.take().unwrap());
    let mut stdout = String::new();
    let mut changed = 0;
    let mut line = String::new();
    // 计划正文开始打印，说明它已经出好了。
    let arm = |line: &str| line.starts_with("换回实体文件：");
    loop {
        line.clear();
        if reader.read_line(&mut line).unwrap() == 0 {
            break;
        }
        stdout.push_str(&line);
        if changed < times && arm(&line) {
            change();
            changed += 1;
        }
    }
    let mut stderr = String::new();
    child
        .stderr
        .take()
        .unwrap()
        .read_to_string(&mut stderr)
        .unwrap();
    let code = child.wait().unwrap().code().unwrap_or(-1);
    let out = common::Out {
        code,
        stdout,
        stderr,
    };
    (env, out)
}

#[test]
fn stale_plan_is_previewed_again_under_yes() {
    let (env, out) = eject_while_the_ledger_changes("stale-once", 1);
    let out = out.ok().has("重新预览").has("已应用");
    assert_eq!(out.stdout.matches("次重新预览").count(), 1);
    assert!(!is_link(&env.home.join(".claude/skills/gamma")));
}

#[test]
fn stale_plan_gives_up_after_three_retries() {
    let (env, out) = eject_while_the_ledger_changes("stale-always", 10);
    let out = out.fail().has("预览期间文件已变动");
    assert_eq!(out.stdout.matches("次重新预览").count(), 3);
    assert!(is_link(&env.home.join(".claude/skills/gamma")));
}

#[test]
fn preview_writes_nothing() {
    let env = Env::new("preview");
    env.run(&["init", "--from-existing"]).ok().has("没有应用");
    assert!(!env.home.join(".fangcun/sources.toml").exists());
    assert!(!env.home.join(".fangcun/projects.toml").exists());
    assert!(!env.proj.join("fangcun.toml").exists());
}
