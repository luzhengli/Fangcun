//! 资产名写错、路径写法、拿不到的来源、`update` 的退出码（C-17、C-15、K-16、C-14）。

mod common;

use std::fs;
use std::path::PathBuf;

use common::{Env, skill, write};

/// 在 `home/<rel>` 接入一个项目，软链挂 `my-skills` 里的这些 skill。
fn linked_project(env: &Env, rel: &str, names: &[&str]) -> PathBuf {
    let dir = env.home.join(rel);
    fs::create_dir_all(dir.join(".claude/skills")).unwrap();
    for name in names {
        std::os::unix::fs::symlink(
            env.home.join("my-skills").join(name),
            dir.join(".claude/skills").join(name),
        )
        .unwrap();
    }
    env.git(&dir, &["init", "-qb", "main"]);
    env.run_in(&dir, &["--yes", "init", "--from-existing"]).ok();
    env.run_in(&dir, &["--yes", "sync"]).ok();
    dir
}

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
        .has("在桌面应用里打开这个项目，点「移出管理列表」");
    env.run(&["--yes", "remove", "gamma", "--global", "--move-to", "gone"])
        .fail()
        .has("目录不存在");
}

/// `--projects` 只列这些项目的更新；重名的项目按目录分开。
#[test]
fn update_with_projects_lists_only_those() {
    let env = Env::new("update-filter");
    env.adopted_project("link");
    let repo = env.home.join("my-skills");
    skill(&repo.join("side"), "side", "v1 body");
    env.commit(&repo, "side");
    let alpha = linked_project(&env, "alpha", &["harness", "side"]);
    // 和 `home/proj` 同名。
    let twin = linked_project(&env, "nested/proj", &["side"]);
    skill(&repo.join("harness"), "harness", "v2 body");
    skill(&repo.join("side"), "side", "v2 body");
    env.commit(&repo, "v2");

    env.run(&["update", "--dry-run"])
        .ok()
        .has("harness")
        .has("side")
        .has("alpha");
    let listed = |dir: &PathBuf| -> Vec<(String, Vec<String>)> {
        let json = env
            .run(&[
                "--json",
                "update",
                "--dry-run",
                "--projects",
                dir.to_str().unwrap(),
            ])
            .ok()
            .json();
        serde_json::from_value::<Vec<serde_json::Value>>(json["items"].clone())
            .unwrap()
            .iter()
            .map(|item| {
                (
                    item["asset"].as_str().unwrap().to_owned(),
                    serde_json::from_value(item["projects"].clone()).unwrap(),
                )
            })
            .collect()
    };
    let item = |asset: &str, project: &str| (asset.to_owned(), vec![project.to_owned()]);
    assert_eq!(listed(&env.proj), [item("harness", "proj")]);
    assert_eq!(listed(&twin), [item("side", "proj")]);
    assert_eq!(
        listed(&alpha),
        [item("harness", "alpha"), item("side", "alpha")]
    );
    let twin = twin.to_str().unwrap();
    env.run(&["update", "--dry-run", "--projects", twin])
        .ok()
        .has("side")
        .lacks("harness")
        .lacks("alpha");
    // 升级前的摘要也只列本次目标项目的。
    env.run(&["update", "--projects", twin])
        .ok()
        .has("side")
        .has("没有应用")
        .lacks("harness")
        .lacks("alpha");
    env.run(&["update", "--projects", alpha.to_str().unwrap()])
        .ok()
        .has("alpha")
        .has("没有应用");
    env.run(&["update", "harness", "--dry-run", "--projects", twin])
        .fail()
        .has("的锁里的 harness");
}

/// 资产只在 `--projects` 指的那个刚克隆的项目的锁里。
#[test]
fn update_finds_names_in_the_target_lock() {
    let env = Env::new("update-clone");
    env.adopted_project("link");
    let clone = env.cloned_project();
    // 另一个方寸目录：什么项目都没登记过，只认得来源。
    let fresh = env.base.join("fresh-home");
    write(
        &fresh.join("sources.toml"),
        &fs::read_to_string(env.home.join(".fangcun/sources.toml")).unwrap(),
    );
    let repo = env.home.join("my-skills");
    skill(&repo.join("harness"), "harness", "v2 body");
    env.commit(&repo, "v2");
    let dir = clone.to_str().unwrap();
    env.run_with_home(
        &env.home,
        &fresh,
        &["update", "harnes", "--dry-run", "--projects", dir],
    )
    .fail()
    .has("相近的名字：harness");
    env.run_with_home(
        &env.home,
        &fresh,
        &["update", "harness", "--dry-run", "--projects", dir],
    )
    .ok()
    .has("harness  ");
}

/// `update --dry-run` 登记刚克隆的项目时不出同步计划：不读密钥、不解析个人来源。
#[test]
fn update_dry_run_registers_without_resolving_personal_sources() {
    let env = Env::new("update-register");
    env.adopted_project("link");
    let clone = env.cloned_project();
    let cache = env.personal_github_skill(&clone);
    env.run_in(&clone, &["update", "--dry-run"]).ok();
    assert!(!cache.exists(), "登记不该联网取个人来源");
    let registry = fs::read_to_string(env.home.join(".fangcun/projects.toml")).unwrap();
    assert!(registry.contains(clone.to_str().unwrap()), "{registry}");
}

/// `--tool` 只动一个工具的全局层，下沉是从全部工具移除：两个一起写直接拒绝。
#[test]
fn remove_tool_and_move_to_conflict() {
    let env = Env::new("tool-move");
    env.adopted_project("link");
    let out = env
        .run(&[
            "--yes",
            "remove",
            "gamma",
            "--global",
            "--tool",
            "claude-code",
            "--move-to",
            "proj",
        ])
        .has("--tool")
        .has("--move-to");
    assert_eq!(out.code, 2, "{out:#?}");
    assert!(env.home.join(".claude/skills/gamma").exists());
}
