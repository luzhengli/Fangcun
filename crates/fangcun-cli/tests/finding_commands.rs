//! 体检发现给的可复制命令（R6.2-02）：照抄交给 shell，能解析、能跑成。

mod common;

use std::process::{Command, Stdio};

use common::{Env, skill, write};

/// 按界面里复制出去的样子交给 `sh`，从主目录运行（不在任何项目里）。
fn paste(env: &Env, command: &str) -> (i32, String) {
    let bin = std::path::Path::new(env!("CARGO_BIN_EXE_fangcun"))
        .parent()
        .unwrap();
    let template = env.command(&env.home, &[]);
    let mut shell = Command::new("/bin/sh");
    shell
        .args(["-c", command])
        .current_dir(&env.home)
        .env_clear()
        .envs(template.get_envs().filter_map(|(k, v)| Some((k, v?))))
        .env("PATH", format!("{}:/usr/bin:/bin", bin.display()))
        .stdin(Stdio::null());
    let out = shell.output().unwrap();
    (
        out.status.code().unwrap_or(-1),
        format!(
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        ),
    )
}

#[test]
fn every_suggested_command_runs_as_pasted() {
    // 目录名带空格和引号，命令里要能原样用。
    let env = Env::new("cmd 'q' x");
    env.adopted_project("link");
    // 有这个目录才算装了 Claude Code，同名冲突只看装了的工具。
    std::fs::create_dir_all(env.home.join(".claude/projects")).unwrap();
    // 同名冲突 + 重复。
    skill(&env.home.join(".claude/skills/tdd"), "tdd", "global");
    skill(&env.proj.join(".claude/skills/tdd"), "tdd", "project");
    // 本地已改。
    let harness = env.proj.join(".claude/skills/harness/SKILL.md");
    let text = std::fs::read_to_string(&harness).unwrap();
    write(&harness, &format!("{text}local change\n"));
    // 可更新。
    let repo = env.home.join("my-skills");
    skill(&repo.join("harness"), "harness", "v2 body");
    env.commit(&repo, "v2");
    env.run(&["update", "--dry-run"]).ok();

    let report = env.run(&["--json", "doctor"]).ok().json();
    let mut seen = Vec::new();
    for finding in report["findings"].as_array().unwrap() {
        let category = finding["category"].as_str().unwrap().to_owned();
        let Some(command) = finding["command"].as_str() else {
            continue;
        };
        seen.push((category, command.to_owned()));
    }
    let categories: Vec<&str> = seen.iter().map(|(c, _)| c.as_str()).collect();
    for wanted in ["duplicate", "drift", "update", "conflict"] {
        assert!(categories.contains(&wanted), "缺 {wanted}：{seen:#?}");
    }
    // 收录会改现状，放最后跑。
    seen.sort_by_key(|(category, _)| category == "duplicate");
    for (category, command) in &seen {
        let (code, out) = paste(&env, command);
        assert_eq!(code, 0, "{category}：{command}\n{out}");
    }
    // 命令行体检里打印的是同一条。
    let printed = env.run(&["doctor"]).ok();
    let (_, update) = seen.iter().find(|(c, _)| c == "update").unwrap();
    printed.has(update);
}

#[test]
fn categories_without_a_complete_command_give_none() {
    let env = Env::new("cmd-none");
    env.adopted_project("link");
    write(&env.proj.join(".mcp.json"), "{ not json");
    let report = env.run(&["--json", "doctor"]).ok().json();
    let findings = report["findings"].as_array().unwrap();
    assert!(
        findings.iter().any(|f| f["category"] == "unreadable"),
        "{findings:#?}"
    );
    for finding in findings {
        let category = finding["category"].as_str().unwrap();
        if matches!(
            category,
            "unreadable" | "global-tax" | "inconsistent" | "detached" | "secret" | "truncated"
        ) {
            assert!(finding.get("command").is_none(), "{finding:#?}");
        }
    }
}
