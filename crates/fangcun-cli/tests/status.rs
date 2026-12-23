//! `fangcun status`：清单或锁写坏、有待同步、没查过更新、设置文件坏了（C-10、K-14）。

mod common;

use std::fs;

use common::{Env, write};

#[test]
fn broken_manifest_or_lock_fails_with_the_path() {
    let env = Env::new("broken");
    env.adopted_project("link");
    let manifest = env.read("fangcun.toml");
    let lock = env.read("fangcun.lock");

    write(
        &env.proj.join("fangcun.toml"),
        &format!("{manifest}x = = y\n"),
    );
    let path = env.proj.join("fangcun.toml").display().to_string();
    env.run(&["status"]).fail().has(&path).lacks("没有本地改动");
    let out = env.run(&["--json", "status"]).fail();
    assert_eq!(out.json()["error"]["code"], "parse");
    write(&env.proj.join("fangcun.toml"), &manifest);

    write(
        &env.proj.join("fangcun.lock"),
        &format!("{lock}<<<<<<< HEAD\n"),
    );
    let path = env.proj.join("fangcun.lock").display().to_string();
    env.run(&["status"]).fail().has(&path).lacks("没有本地改动");
}

#[test]
fn synced_project_says_nothing_pending_and_never_checked() {
    let env = Env::new("synced");
    env.adopted_project("link");
    env.run(&["status"])
        .ok()
        .has("没有本地改动，没有待同步的变更。")
        .has("还没有检查过更新")
        .lacks("上次上游检查的结果");
    let json = env.run(&["--json", "status"]).ok().json();
    assert_eq!(json["pendingSync"], serde_json::json!([]));
    assert!(json["lastUpstreamCheck"].is_null());
    assert_eq!(json["hasManifest"], true);

    env.run(&["update", "--dry-run"]).ok();
    env.run(&["status"])
        .ok()
        .has("上次检查更新")
        .has("没有可更新的项")
        .lacks("还没有检查过更新");
}

#[test]
fn pending_changes_are_listed() {
    let env = Env::new("pending");
    env.run(&["--yes", "init", "--from-existing"]).ok();
    env.run(&["status"])
        .ok()
        .has("待同步")
        .has(".agents/skills/harness")
        .has("fangcun sync")
        .lacks("没有待同步的变更");
    env.run(&["--yes", "sync"]).ok();
    fs::remove_file(env.proj.join(".claude/skills/harness")).unwrap();
    env.run(&["status"])
        .ok()
        .has("待同步")
        .has(".claude/skills/harness");
    let json = env.run(&["--json", "status"]).ok().json();
    assert!(!json["pendingSync"].as_array().unwrap().is_empty());

    let manifest = env.read("fangcun.toml");
    write(
        &env.proj.join("fangcun.toml"),
        &format!("{manifest}\n[mcp.extra]\ncommand = \"echo\"\n"),
    );
    env.run(&["status"])
        .ok()
        .has("清单和锁不一致")
        .has("extra")
        .has("fangcun lock")
        .lacks("没有待同步的变更");
}

#[test]
fn missing_local_source_is_not_reported_as_clean() {
    let env = Env::new("nosource");
    env.adopted_project("link");
    env.commit(&env.proj, "tracked");
    let other = env.base.join("other");
    fs::create_dir_all(&other).unwrap();
    env.git(&other, &["clone", "-q", env.proj.to_str().unwrap(), "proj"]);
    let second = Env {
        base: env.base.join("second"),
        home: env.base.join("second/home"),
        proj: other.join("proj"),
    };
    fs::create_dir_all(&second.home).unwrap();
    second
        .run(&["status"])
        .ok()
        .has("my-skills")
        .lacks("没有待同步的变更")
        .has("桌面应用");

    // 同一台新机器上 `sync --frozen`：有项还原不了，退出码非 0（C-16）。
    second
        .run(&["--yes", "sync", "--frozen"])
        .fail()
        .has("harness")
        .has("桌面应用");
    let out = second.run(&["--yes", "--json", "sync", "--frozen"]).fail();
    assert_eq!(out.json()["error"]["code"], "frozen");
}

#[test]
fn upstream_errors_are_shown() {
    let env = Env::new("upstream-err");
    env.adopted_project("link");
    fs::rename(env.home.join("my-skills"), env.home.join("gone")).unwrap();
    env.run(&["update", "--dry-run"]).has("没查到");
    env.run(&["status"]).ok().has("没查到").has("harness");
}

#[test]
fn broken_settings_fail_with_the_path() {
    let env = Env::new("settings");
    env.adopted_project("link");
    let settings = env.home.join(".fangcun/settings.toml");
    write(&settings, "read-only = false\nnot toml =\n");
    let path = settings.display().to_string();
    for args in [vec!["status"], vec!["log"], vec!["--yes", "sync"]] {
        env.run(&args)
            .fail()
            .has(&path)
            .has("第 2 行")
            .lacks("只读模式");
    }
    let out = env.run(&["--json", "log"]).fail();
    assert_eq!(out.json()["error"]["code"], "parse");
    assert!(
        out.json()["error"]["message"]
            .as_str()
            .unwrap()
            .contains(&path)
    );
}

/// 用了密钥的项目：`status` 不读钥匙串，照实说没有检查，不说「没有待同步的变更」。
#[test]
fn projects_with_secrets_are_not_checked_and_say_so() {
    let env = Env::new("secret-ref");
    env.adopted_project("link");
    let manifest = env.read("fangcun.toml");
    write(
        &env.proj.join("fangcun.toml"),
        &format!(
            "{manifest}\n[mcp.gh]\ncommand = \"npx\"\nenv = {{ GITHUB_TOKEN = \"secret:w1e-not-stored\" }}\n"
        ),
    );
    env.run(&["--yes", "lock"]).ok();
    env.run(&["status"])
        .ok()
        .has("没有检查待同步变更：项目用了钥匙串里的密钥")
        .lacks("没有待同步的变更")
        .lacks("钥匙串里没有");
}

/// 换了 `FANGCUN_HOME`，计划里的路径仍显示成 `~/.fangcun/…`：台账不算待同步变更。
#[test]
fn custom_fangcun_home_ledger_is_not_pending() {
    let env = Env::new("custom-home");
    let other = env.base.join("other-home");
    env.run_with_home(&env.proj, &other, &["--yes", "init", "--from-existing"])
        .ok();
    let json = env
        .run_with_home(&env.proj, &other, &["--json", "status"])
        .ok()
        .json();
    let paths: Vec<&str> = json["pendingSync"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["path"].as_str().unwrap())
        .collect();
    assert!(!paths.is_empty());
    assert!(
        !paths.iter().any(|p| p.starts_with("~/.fangcun")),
        "{paths:?}"
    );
    env.run_with_home(&env.proj, &other, &["--yes", "sync"])
        .ok();
    env.run_with_home(&env.proj, &other, &["status"])
        .ok()
        .has("没有本地改动，没有待同步的变更。");
}

/// 个人覆盖里的 GitHub skill 不在锁里，解析要联网：`status` 不查，照实说。
#[test]
fn personal_github_skills_are_not_fetched_by_status() {
    let env = Env::new("personal-status");
    env.adopted_project("link");
    let clone = env.cloned_project();
    let cache = env.personal_github_skill(&clone);
    env.run_in(&clone, &["status"])
        .ok()
        .has("没有检查待同步变更：fangcun.local.toml 里的 extra 来自 GitHub")
        .lacks("没有待同步的变更");
    assert!(!cache.exists(), "status 不该联网取来源");
    let json = env.run_in(&clone, &["--json", "status"]).ok().json();
    assert!(json["syncUnchecked"].as_str().unwrap().contains("extra"));
    // 刚克隆下来的项目照样自动登记。
    let registry = fs::read_to_string(env.home.join(".fangcun/projects.toml")).unwrap();
    assert!(registry.contains(clone.to_str().unwrap()), "{registry}");
}
