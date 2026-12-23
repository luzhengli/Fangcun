//! 资产名写错、路径写法、拿不到的来源、`update` 的退出码（C-17、C-15、K-16、C-14）。

mod common;

use std::fs;

use common::{Env, skill, write};

#[test]
fn disable_unknown_name_fails_with_near_names() {
    let env = Env::new("disable-typo");
    env.adopted_project("link");
    let manifest = env.read("fangcun.toml");
    env.run(&["--yes", "disable", "gama"])
        .fail()
        .has("gama")
        .has("gamma");
    assert_eq!(env.read("fangcun.toml"), manifest);
    assert!(!env.proj.join(".claude/settings.local.json").exists());
    env.run(&["--yes", "disable", "zz-*"]).fail().has("zz-*");
    env.run(&["--yes", "disable", "gam*"]).ok();
    assert!(env.read("fangcun.toml").contains("gam*"));
}

#[test]
fn enable_unknown_name_fails_with_near_names() {
    let env = Env::new("enable-typo");
    env.adopted_project("link");
    env.run(&["--yes", "disable", "gamma"]).ok();
    let manifest = env.read("fangcun.toml");
    env.run(&["--yes", "enable", "gama"])
        .fail()
        .has("gama")
        .has("gamma");
    assert_eq!(env.read("fangcun.toml"), manifest);
    env.run(&["--yes", "enable", "gamma"]).ok();
    assert!(!env.read("fangcun.toml").contains("gamma\""));
    // 已经恢复过的再恢复一次不算错。
    env.run(&["--yes", "enable", "gamma"]).ok();
}

#[test]
fn update_unknown_name_fails_with_near_names() {
    let env = Env::new("update-typo");
    env.adopted_project("link");
    env.run(&["update", "harnes", "--dry-run"])
        .fail()
        .has("harnes")
        .has("harness");
    env.run(&["--yes", "update", "harnes"])
        .fail()
        .has("harness");
    let out = env.run(&["--json", "update", "harnes"]).fail();
    assert_eq!(out.json()["error"]["code"], "not-found");
}

#[test]
fn update_with_nothing_new_exits_zero() {
    let env = Env::new("up-to-date");
    env.adopted_project("link");
    env.run(&["--yes", "update"]).ok().has("都是最新");
    env.run(&["--yes", "update", "harness"])
        .ok()
        .has("都是最新");
    env.run(&["update", "harness", "--dry-run"])
        .ok()
        .has("都是最新");
    let json = env
        .run(&["--json", "--yes", "update", "harness"])
        .ok()
        .json();
    assert_eq!(json["upToDate"], true);
}

#[test]
fn update_available_but_all_skipped_exits_nonzero() {
    let env = Env::new("skipped");
    env.adopted_project("vendor");
    let copy = env.proj.join(".agents/skills/harness/SKILL.md");
    write(
        &copy,
        &format!("{}local edit\n", fs::read_to_string(&copy).unwrap()),
    );
    let repo = env.home.join("my-skills");
    skill(&repo.join("harness"), "harness", "v2 body");
    env.commit(&repo, "v2");
    env.run(&["--yes", "update"])
        .fail()
        .has("没有升级任何项")
        .has("本地");
}

#[test]
fn update_only_in_another_project_is_up_to_date_here() {
    let env = Env::new("elsewhere");
    env.adopted_project("link");
    let empty = env.home.join("empty");
    fs::create_dir_all(&empty).unwrap();
    env.git(&empty, &["init", "-qb", "main"]);
    env.run_in(&empty, &["--yes", "init"]).ok();
    let repo = env.home.join("my-skills");
    skill(&repo.join("harness"), "harness", "v2 body");
    env.commit(&repo, "v2");
    env.run_in(&empty, &["--yes", "update"])
        .ok()
        .has("都是最新")
        .has("proj");
    env.run_in(&empty, &["--yes", "update", "harness"])
        .fail()
        .has("harness")
        .has("proj");
    env.run(&["--yes", "update"]).ok().has("已应用");
}

#[test]
fn paths_are_rejected_with_the_right_form() {
    let env = Env::new("paths");
    env.adopted_project("link");
    for args in [
        vec!["adopt", "./gamma"],
        vec!["why", "~/gamma"],
        vec!["drift", ".claude/skills/harness"],
        vec!["disable", "/tmp/gamma"],
        vec!["update", "my-skills/harness"],
        vec!["remove", "./gamma", "--global"],
        vec!["eject", "./gamma"],
    ] {
        env.run(&args).fail().has("资产名");
    }
    env.run(&["add", "./somewhere"])
        .fail()
        .has("local:<来源名>@<名称>")
        .has("桌面应用");
}

#[test]
fn things_only_the_desktop_can_do_say_where() {
    let env = Env::new("desktop-only");
    env.adopted_project("link");
    env.run(&["--yes", "adopt", "gamma"]).ok();
    env.run(&["--yes", "add", "gamma"])
        .fail()
        .has("全局与技能库")
        .has("绑定来源");
    env.run(&["--yes", "remove", "gamma", "--global", "--move-to", "proj"])
        .fail()
        .has("绑定来源");
    env.run(&["--yes", "add", "local:nosuch@gamma"])
        .fail()
        .has("点「添加本地来源」");
}

#[test]
fn doctor_points_secrets_to_the_desktop_and_lists_missing_projects() {
    let env = Env::new("doctor");
    env.adopted_project("link");
    let value = format!("ghp_{}", "a1B2c3D4e5".repeat(4));
    write(
        &env.proj.join(".mcp.json"),
        &format!(
            r#"{{"mcpServers":{{"gh":{{"command":"echo","env":{{"GITHUB_TOKEN":"{value}"}}}}}}}}"#
        ),
    );
    // 整句核对：别的发现也可能提到「收件箱」，本机装了哪些工具会影响有没有那些发现。
    let out = env
        .run(&["doctor"])
        .ok()
        .has("迁入钥匙串：在桌面应用「收件箱」里点「迁入钥匙串」");
    assert!(!out.all().contains(&value), "不能打印密钥的值");
    let gone = env.home.join("gone");
    fs::create_dir_all(&gone).unwrap();
    env.git(&gone, &["init", "-qb", "main"]);
    env.run_in(&gone, &["--yes", "init"]).ok();
    fs::remove_dir_all(&gone).unwrap();
    env.run(&["doctor"])
        .ok()
        .has("目录不存在")
        .has("~/gone")
        .has("移出管理列表");
    env.run(&["--yes", "remove", "gamma", "--global", "--move-to", "gone"])
        .fail()
        .has("目录不存在");
}
