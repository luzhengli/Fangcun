//! W1-C：下沉（K-04）、状态文字（C-12）、`add` 的输入分流（C-15）。

mod w1c_common;

use fangcun_core::Error;
use fangcun_core::model::SyncMode;
use w1c_common::*;

const CLAUDE: &str = "\"claude-code\"";

/// K-04：没收录的全局资产，下沉时在同一份计划里先收录。
#[test]
fn demote_adopts_unadopted_asset_in_the_same_plan() {
    let f = Fixture::new("k04-demote");
    let root = f.project("demo", CLAUDE, SyncMode::Link);
    let config = f.home.join(".claude.json");
    write(
        &config,
        r#"{ "mcpServers": { "echo": { "command": "echo", "args": ["hi"] } } }"#,
    );
    let kernel = f.kernel(&[&root]);
    let plan = kernel
        .plan_demote_global(&["echo".to_owned()], std::slice::from_ref(&root))
        .unwrap();
    assert!(!plan.blocked, "{:?}", plan.notes);
    assert!(
        plan.notes.iter().all(|n| !n.text.contains("配置原样不动")),
        "{:?}",
        plan.notes
    );
    kernel.apply(&plan).unwrap();
    assert!(!read(&config).contains("\"echo\""));
    assert!(read(&root.join("fangcun.toml")).contains("[mcp.echo]"));
    assert!(
        f.kernel(&[&root])
            .library_overview()
            .unwrap()
            .rows
            .iter()
            .any(|r| r.name == "echo")
    );
}

/// K-04：没收录又查不到来源的 skill 不能下沉，一个字节不写。
#[test]
fn demote_unadopted_skill_without_source_says_why() {
    let f = Fixture::new("k04-source");
    let root = f.project("demo", CLAUDE, SyncMode::Link);
    skill(&f.home.join(".claude/skills/tdd"), "tdd", "body");
    let error = f
        .kernel(&[&root])
        .plan_demote_global(&["tdd".to_owned()], std::slice::from_ref(&root))
        .unwrap_err();
    assert!(matches!(error, Error::Source(_)), "{error}");
    assert!(error.to_string().contains("来源"), "{error}");
}

/// K-04：没接入的目标项目能单独查出来，界面给「先接入」。
#[test]
fn unregistered_targets_are_listed() {
    let f = Fixture::new("k04-unregistered");
    let registered = f.project("demo", CLAUDE, SyncMode::Link);
    let loose = f.project_dir("loose");
    let kernel = f.kernel(&[&registered]);
    assert_eq!(
        kernel
            .unregistered_targets(&[registered.clone(), loose.clone()])
            .unwrap(),
        [loose]
    );
}

/// C-12：收录过但来源未知的，不说「未收录」。
#[test]
fn why_says_adopted_when_source_is_unknown() {
    let f = Fixture::new("c12");
    skill(&f.home.join(".claude/skills/tdd"), "tdd", "body");
    let kernel = f.kernel(&[]);
    let plan = kernel.plan_adopt("tdd").unwrap();
    kernel.apply(&plan).unwrap();
    let kernel = f.kernel(&[]);
    for explanation in kernel.why(None, "tdd").unwrap() {
        assert!(!explanation.label.contains("未收录"), "{explanation:?}");
        assert!(!explanation.reason.contains("尚未纳入"), "{explanation:?}");
        assert!(explanation.label.contains("来源未知"), "{explanation:?}");
        assert!(explanation.reason.contains("已收录"), "{explanation:?}");
    }
}

/// C-15：像路径的输入、不是名字写法的输入，不发给 skills.sh。
///
/// 跑这个测试时把代理指到本机不通的端口，即使分流失效，请求也出不了本机。
#[test]
fn add_never_searches_for_paths() {
    let f = Fixture::new("c15");
    let root = f.project("demo", CLAUDE, SyncMode::Link);
    let kernel = f.kernel(&[&root]);
    let local = root.join(".git");
    for input in [
        "/Users/someone/skills/tdd",
        "~/skills/tdd",
        "./skills/tdd",
        "../tdd",
        "file:///tmp/tdd",
        "owner/repo",
        "..",
        local.to_str().unwrap(),
        "~/skills@tdd",
    ] {
        let error = kernel.plan_add(&root, input).unwrap_err();
        let text = error.to_string();
        assert!(matches!(error, Error::Source(_)), "{input}: {text}");
        assert!(text.contains("<owner>/<repo>@"), "{input}: {text}");
        assert!(!text.contains("skills.sh 失败"), "{input}: {text}");
    }
}
