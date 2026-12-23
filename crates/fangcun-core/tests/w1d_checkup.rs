//! W1-D：体检只报查得出的结论。

mod w1c_common;

use std::fs;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::{Path, PathBuf};

use fangcun_core::Kernel;
use fangcun_core::model::{SyncMode, Timestamp, ToolId};
use serde_json::Value;
use w1c_common::*;

const CLAUDE: &str = "\"claude-code\"";

/// 不依赖本机装了什么：默认一个工具命令都找不到。
fn kernel(f: &Fixture, projects: &[&Path]) -> Kernel {
    f.kernel(projects).with_command_dirs(Vec::new())
}

fn report(k: &Kernel) -> Value {
    serde_json::to_value(k.doctor().unwrap()).unwrap()
}

fn pending(report: &Value) -> Vec<&Value> {
    report["findings"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|f| f["status"] == "pending")
        .collect()
}

fn of<'a>(report: &'a Value, category: &str) -> Vec<&'a Value> {
    pending(report)
        .into_iter()
        .filter(|f| f["category"] == category)
        .collect()
}

fn by_id<'a>(report: &'a Value, id: &str) -> Option<&'a Value> {
    report["findings"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["id"] == id)
}

/// 放假命令的目录。`executable` 为假的文件不算装了。
fn bin(f: &Fixture, commands: &[(&str, bool)]) -> Vec<PathBuf> {
    let dir = f.base.join("bin");
    for (name, executable) in commands {
        let file = dir.join(name);
        write(&file, "#!/bin/sh\nexit 1\n");
        let mode = if *executable { 0o755 } else { 0o644 };
        fs::set_permissions(&file, fs::Permissions::from_mode(mode)).unwrap();
    }
    vec![dir]
}

fn claude_session(f: &Fixture, root: &Path) {
    let now = Timestamp::now().0;
    write(
        &f.home.join(".claude/projects/p/s.jsonl"),
        &format!(
            "{{\"timestamp\":\"{now}\",\"cwd\":\"{}\",\"message\":{{\"content\":[]}}}}\n",
            root.display()
        ),
    );
}

fn codex_session(f: &Fixture, root: &Path) {
    let now = Timestamp::now().0;
    write(
        &f.home.join(".codex/sessions/2026/s.jsonl"),
        &format!(
            "{{\"timestamp\":\"{now}\",\"type\":\"session_meta\",\"payload\":{{\"cwd\":\"{}\"}}}}\n{{\"timestamp\":\"{now}\",\"type\":\"response_item\",\"payload\":{{\"type\":\"message\"}}}}\n",
            root.display()
        ),
    );
}

#[test]
fn findings_say_which_asset_project_and_entry() {
    let f = Fixture::new("w1d-fields");
    let root = f.project("demo", CLAUDE, SyncMode::Link);
    skill(&f.home.join(".claude/skills/both"), "both", "body");
    skill(&root.join(".claude/skills/both"), "both", "body");
    skill(&root.join(".claude/skills/inside"), "inside", "body");
    skill(&root.join(".agents/skills/inside"), "inside", "body");
    write(
        &root.join(".mcp.json"),
        r#"{"mcpServers":{"api":{"command":"x","env":{"API_KEY":"sk-test-0123456789abcdefghij"}}}}"#,
    );

    let report = report(&kernel(&f, &[&root]));
    for finding in report["findings"].as_array().unwrap() {
        assert!(finding["target"].is_string(), "{}", finding["id"]);
    }
    let both = by_id(&report, "duplicate:both").unwrap();
    assert_eq!(both["asset"], "both");
    assert_eq!(both["kind"], "skill");
    assert!(both["project"].is_null());
    assert_eq!(both["target"], "adopt");
    let inside = by_id(&report, "duplicate:inside").unwrap();
    assert_eq!(inside["project"], root.to_str().unwrap());
    let secret = by_id(&report, "secret:mcp").unwrap();
    assert_eq!(secret["target"], "secret-migrate");
    assert_eq!(secret["kind"], "mcp");
    assert_eq!(secret["project"], root.to_str().unwrap());
}

#[test]
fn only_detected_tools_count_as_missing_global_skills() {
    let f = Fixture::new("w1d-detect");
    skill(&f.home.join(".claude/skills/only"), "only", "body");

    // 什么命令都没有。
    assert!(of(&report(&kernel(&f, &[])), "inconsistent").is_empty());

    // 命令文件没有执行权限，不算装了。
    let dirs = bin(&f, &[("claude", true), ("codex", false)]);
    let k = f.kernel(&[]).with_command_dirs(dirs);
    assert!(of(&report(&k), "inconsistent").is_empty());
    let detected = |k: &Kernel, id: &str| {
        k.tools()
            .into_iter()
            .find(|t| t.id == ToolId::from(id))
            .unwrap()
            .detected
    };
    assert!(detected(&k, "claude-code"));
    assert!(!detected(&k, "codex"));

    // 工具自己生成的目录也算依据。
    fs::create_dir_all(f.home.join(".codex/sessions")).unwrap();
    assert!(detected(&k, "codex"));
    let report = report(
        &f.kernel(&[])
            .with_command_dirs(bin(&f, &[("claude", true)])),
    );
    let finding = of(&report, "inconsistent");
    assert_eq!(finding.len(), 1, "{:#?}", report["findings"]);
    assert_eq!(finding[0]["locations"].as_array().unwrap().len(), 2);
    assert_eq!(finding[0]["target"], "global");
}

#[test]
fn without_sessions_nothing_is_called_never_used() {
    let f = Fixture::new("w1d-nousage");
    skill(&f.home.join(".claude/skills/idle"), "idle", "body");
    let claude = ToolId::from("claude-code");

    let k = kernel(&f, &[]);
    let report = report(&k);
    assert_eq!(report["sessionsRead"], 0);
    assert!(
        of(&report, "global-tax").is_empty(),
        "{:#?}",
        report["findings"]
    );
    let row = |k: &Kernel| {
        let overview = serde_json::to_value(k.global_overview(&claude).unwrap()).unwrap();
        overview["rows"]
            .as_array()
            .unwrap()
            .iter()
            .find(|r| r["name"] == "idle")
            .unwrap()
            .clone()
    };
    assert_ne!(row(&k)["status"], "never-used");

    // 收录之后走另一处判断，同样不能说从未使用。
    k.apply(&k.plan_adopt("idle").unwrap()).unwrap();
    let adopted = row(&kernel(&f, &[]));
    assert_eq!(adopted["inLibrary"], true);
    assert_eq!(adopted["status"], "no-usage-data", "{adopted:#?}");
}

#[test]
fn global_tax_is_counted_per_tool() {
    let f = Fixture::new("w1d-tax");
    let root = f.project_dir("demo");
    skill(&f.home.join(".claude/skills/both"), "both", "body");
    skill(&f.home.join(".claude/skills/mine"), "mine", "body");
    skill(&f.home.join(".agents/skills/both"), "both", "body");

    // 只有 Claude Code 有会话记录：Codex 那边说不出「没人用」。
    claude_session(&f, &root);
    let first = report(&kernel(&f, &[]));
    let ids: Vec<&str> = of(&first, "global-tax")
        .iter()
        .map(|x| x["id"].as_str().unwrap())
        .collect();
    assert_eq!(ids, ["global-tax:claude-code:never-used"]);

    codex_session(&f, &root);
    let second = report(&kernel(&f, &[]));
    let tax = of(&second, "global-tax");
    assert_eq!(tax.len(), 2, "{tax:#?}");
    let count = |tool: &str| {
        tax.iter().find(|x| x["tool"] == tool).unwrap()["locations"]
            .as_array()
            .unwrap()
            .len()
    };
    assert_eq!(count("claude-code"), 2);
    assert_eq!(count("codex"), 1);
}

#[test]
fn no_button_names_an_action_that_does_not_exist() {
    let f = Fixture::new("w1d-actions");
    let one = f.project_dir("one");
    let two = f.project_dir("two");
    skill(&one.join("skills/shared"), "shared", "body");
    skill(&two.join("skills/shared"), "shared", "body");
    skill(&f.home.join(".agents/skills/only"), "only", "body");
    write(
        &f.home.join(".agents/.skill-lock.json"),
        r#"{"version":3,"skills":{"ghost":{"source":"a/b","sourceType":"github","skillFolderHash":"x"}}}"#,
    );
    let dirs = bin(&f, &[("claude", true), ("codex", true)]);
    let report = report(&f.kernel(&[&one, &two]).with_command_dirs(dirs));

    let repos = by_id(&report, "duplicate:repos").expect("两个仓库存着同一个 skill");
    assert_eq!(repos["target"], "library");
    assert!(!of(&report, "detached").is_empty(), "锁和目录对不上");
    for finding in pending(&report) {
        let action = finding["action"].as_str().unwrap();
        for word in ["标记为已知", "重建锁", "指定"] {
            assert!(!action.contains(word), "{}: {action}", finding["id"]);
        }
    }
}

#[test]
fn running_somewhere_does_not_make_it_a_project() {
    let f = Fixture::new("w1d-cwd");
    let empty = f.home.join("notes");
    fs::create_dir_all(&empty).unwrap();
    skill(&f.home.join(".claude/skills/tdd"), "tdd", "body");

    for dir in [&empty, &f.home] {
        let k = kernel(&f, &[dir]);
        assert_eq!(report(&k)["projectDirsScanned"], 0, "{}", dir.display());
        assert!(k.projects().unwrap().is_empty());
    }
}

#[test]
fn each_asset_is_counted_once() {
    // 放在系统临时目录：`target/` 之上还有本仓库自己的指令文件，会一起数进去。
    let base = std::env::temp_dir()
        .canonicalize()
        .unwrap()
        .join(format!("fangcun-w1d-count-{}", std::process::id()));
    let _ = fs::remove_dir_all(&base);
    let f = Fixture {
        home: base.join("home"),
        base: base.clone(),
        store: Default::default(),
    };
    let root = f.project_dir("demo");
    skill(&f.home.join(".claude/skills/tdd"), "tdd", "body");
    skill(&f.home.join(".codex/skills/tdd"), "tdd", "body");
    write(
        &root.join(".mcp.json"),
        r#"{"mcpServers":{"api":{"command":"x"}}}"#,
    );
    let report = report(&kernel(&f, &[&root]));
    let _ = fs::remove_dir_all(&base);
    assert_eq!(report["assetsFound"], 2, "{report:#?}");
}

#[test]
fn managed_copies_are_not_counted_as_duplicates() {
    let f = Fixture::new("w1d-managed");
    let one = f.project("one", CLAUDE, SyncMode::Vendor);
    skill(&f.home.join(".claude/skills/tdd"), "tdd", "body");
    skill(&one.join(".claude/skills/tdd"), "tdd", "body");
    let k = kernel(&f, &[&one]);
    k.apply(&k.plan_finding("duplicate:tdd").unwrap()).unwrap();

    let two = f.project("two", CLAUDE, SyncMode::Link);
    skill(&two.join(".claude/skills/tdd"), "tdd", "body");
    let report = report(&kernel(&f, &[&one, &two]));
    let finding = by_id(&report, "duplicate:tdd").expect("还有一份没收录");
    // 资产库正本算一份，没收录的算一份。
    assert_eq!(finding["metric"], "2", "{finding:#?}");
}

#[test]
fn an_adopted_vendor_copy_is_explained_as_adopted() {
    let f = Fixture::new("w1d-why");
    let root = f.project("demo", CLAUDE, SyncMode::Vendor);
    skill(&root.join(".claude/skills/tdd"), "tdd", "body");
    let k = kernel(&f, &[&root]);
    k.apply(&k.plan_adopt("tdd").unwrap()).unwrap();
    assert!(!is_symlink(&root.join(".claude/skills/tdd")));

    let why =
        serde_json::to_string(&kernel(&f, &[&root]).why(Some(&root), "tdd").unwrap()).unwrap();
    assert!(why.contains("已收录进资产库"), "{why}");
    assert!(!why.contains("尚未纳入资产库"), "{why}");
}

#[test]
fn credentials_in_http_headers_args_and_urls_are_found_without_values() {
    const HEADER: &str = "sk-head-0123456789abcdefghij";
    const ARG: &str = "sk-args-0123456789abcdefghij";
    const PASS: &str = "hunter2hunter2hunter2";
    let f = Fixture::new("w1d-inline");
    let root = f.project_dir("demo");
    write(
        &root.join(".codex/config.toml"),
        &format!(
            "[mcp_servers.web]\nurl = \"https://example.invalid/mcp\"\n[mcp_servers.web.http_headers]\nAuthorization = \"Bearer {HEADER}\"\n"
        ),
    );
    write(
        &root.join(".mcp.json"),
        &format!(
            r#"{{"mcpServers":{{"cli":{{"command":"x","args":["--api-key","{ARG}"]}},"db":{{"url":"https://me:{PASS}@example.invalid/mcp"}}}}}}"#
        ),
    );
    let report = report(&kernel(&f, &[&root]));
    let header = by_id(&report, "secret:mcp").expect("http_headers");
    assert!(header.to_string().contains("headers.Authorization"));
    let inline = by_id(&report, "secret-inline:mcp").expect("args 和 url");
    assert_eq!(inline["ready"], false);
    let details: Vec<&str> = inline["locations"]
        .as_array()
        .unwrap()
        .iter()
        .map(|l| l["detail"].as_str().unwrap())
        .collect();
    assert!(details.contains(&"mcpServers.cli.args[1]"), "{details:?}");
    assert!(details.contains(&"mcpServers.db.url"), "{details:?}");
    let text = report.to_string();
    for value in [HEADER, ARG, PASS] {
        assert!(!text.contains(value), "报告里带了值");
    }

    // 请求头那一处能走现有的迁移：按钮点下去出得了计划，计划里不带值。
    let plan = kernel(&f, &[&root]).plan_finding("secret:mcp").unwrap();
    let plan = serde_json::to_string(&plan).unwrap();
    assert!(!plan.contains(HEADER), "计划里带了值");
}

#[test]
fn handled_is_decided_by_whether_the_finding_still_exists() {
    // 内容不同的两份收录后仍是两个正本，这条发现留着显示「已处理」。
    let adopted = |name: &str| {
        let f = Fixture::new(name);
        let one = f.project("one", CLAUDE, SyncMode::Link);
        skill(&f.home.join(".claude/skills/tdd"), "tdd", "body");
        skill(&one.join(".claude/skills/tdd"), "tdd", "forked");
        let k = kernel(&f, &[&one]);
        k.apply(&k.plan_finding("duplicate:tdd").unwrap()).unwrap();
        (f, one, k)
    };
    let status = |report: fangcun_core::scanner::CheckupReport| {
        let report = serde_json::to_value(report).unwrap();
        by_id(&report, "duplicate:tdd").unwrap_or_else(|| panic!("{report:#}"))["status"].clone()
    };

    // 过了一秒以上，处理过、且确实没了的仍是「已处理」。
    let (_f, _one, k) = adopted("w1d-handled-done");
    std::thread::sleep(std::time::Duration::from_millis(1100));
    assert_eq!(status(k.doctor().unwrap()), "resolved");

    // 同一秒里又冒出一份：发现还在，就是待处理。
    let (_f, one, k) = adopted("w1d-handled-back");
    skill(&one.join(".agents/skills/tdd"), "tdd", "other");
    assert_eq!(status(k.rescan().unwrap()), "pending");
}

#[test]
fn unreadable_files_are_listed_without_their_content() {
    const MARK: &str = "do-not-echo-this-line";
    let f = Fixture::new("w1d-unreadable");
    let root = f.project_dir("demo");
    write(&root.join(".mcp.json"), &format!("{{ not json {MARK}"));
    fs::create_dir_all(f.home.join(".claude/skills")).unwrap();
    symlink("/nowhere/at/all", f.home.join(".claude/skills/gone")).unwrap();

    let report = report(&kernel(&f, &[&root]));
    let finding = of(&report, "unreadable");
    assert_eq!(finding.len(), 1, "{:#?}", report["findings"]);
    let text = finding[0].to_string();
    assert!(
        text.contains(".mcp.json") && text.contains("gone"),
        "{text}"
    );
    assert!(!report.to_string().contains(MARK), "带了文件内容");
}

#[test]
fn committed_is_only_claimed_when_git_says_so() {
    let f = Fixture::new("w1d-committed");
    let root = f.project_dir("demo");
    git(&root, &["init", "-q"]);
    write(
        &root.join(".mcp.json"),
        r#"{"mcpServers":{"api":{"command":"x","env":{"API_KEY":"sk-test-0123456789abcdefghij"}}}}"#,
    );
    let k = kernel(&f, &[&root]);
    let title = |report: &Value| {
        by_id(report, "secret:mcp").unwrap()["title"]
            .as_str()
            .unwrap()
            .to_owned()
    };
    let before = title(&report(&k));
    assert!(before.contains("尚未提交"), "{before}");

    git(&root, &["add", ".mcp.json"]);
    git(&root, &["commit", "-q", "-m", "add"]);
    let after = title(&serde_json::to_value(k.rescan().unwrap()).unwrap());
    assert!(after.contains("已提交的"), "{after}");
}

#[test]
fn same_name_conflicts_and_truncation_are_reported_when_the_kernel_can_tell() {
    let f = Fixture::new("w1d-conflict");
    let root = f.project("demo", "\"claude-code\", \"codex\"", SyncMode::Link);
    skill(&f.home.join(".claude/skills/tdd"), "tdd", "global");
    skill(&root.join(".claude/skills/tdd"), "tdd", "project");
    write(&root.join("AGENTS.md"), &"规则\n".repeat(8000));

    // 没装的工具不报。
    let none = report(&kernel(&f, &[&root]));
    assert!(of(&none, "conflict").is_empty() && of(&none, "truncated").is_empty());

    let dirs = bin(&f, &[("claude", true), ("codex", true)]);
    let report = report(&f.kernel(&[&root]).with_command_dirs(dirs));
    let conflict = of(&report, "conflict");
    assert_eq!(conflict.len(), 1, "{:#?}", report["findings"]);
    assert_eq!(conflict[0]["asset"], "tdd");
    assert_eq!(conflict[0]["project"], root.to_str().unwrap());
    assert_eq!(conflict[0]["target"], "conflict");
    let truncated = of(&report, "truncated");
    assert_eq!(truncated.len(), 1, "{:#?}", report["findings"]);
    assert_eq!(truncated[0]["asset"], "AGENTS.md");
    assert!(truncated[0]["id"].as_str().unwrap().starts_with("trunc:"));
}
