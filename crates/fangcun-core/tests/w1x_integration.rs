//! Wave 1 整合时补的：预览不写来源表、读不了的 `.gitignore` 不覆盖。

mod w1c_common;

use std::fs;
use std::os::unix::fs::symlink;

use fangcun_core::model::SyncMode;
use w1c_common::*;

/// 按现状反推时认出的本机来源只写在计划里：预览不动 `sources.toml`，应用才写，回滚带走。
#[test]
fn previewing_init_does_not_bind_a_local_source() {
    let f = Fixture::new("x-bind");
    let repo = f.home.join("code/my-skills");
    skill(&repo.join("skills/tdd"), "tdd", "body");
    git(&repo, &["init", "-q", "-b", "main"]);
    git(&repo, &["add", "-A"]);
    git(&repo, &["commit", "-q", "-m", "init"]);
    let root = f.project_dir("demo");
    fs::create_dir_all(root.join(".claude/skills")).unwrap();
    symlink(repo.join("skills/tdd"), root.join(".claude/skills/tdd")).unwrap();
    let table = f.fangcun().root().join("sources.toml");

    let kernel = f.kernel(&[&root]);
    let plan = kernel.plan_init(&root, true, Some(SyncMode::Link)).unwrap();
    assert!(!table.exists(), "预览写了 sources.toml");
    kernel.apply(&plan).unwrap();
    assert!(read(&root.join("fangcun.toml")).contains("local:my-skills"));
    assert!(read(&table).contains("my-skills"));

    let kernel = f.kernel(&[&root]);
    let record = kernel.log(&Default::default()).unwrap()[0].id.clone();
    let undo = kernel.plan_rollback_record(&record).unwrap();
    kernel.apply(&undo).unwrap();
    assert!(!table.exists());
}

/// `.gitignore` 不是 UTF-8 时停下说明，不能当成空文件整份覆盖。
#[test]
fn an_unreadable_gitignore_is_never_overwritten() {
    let f = Fixture::new("x-ignore");
    let root = f.project("demo", "\"claude-code\"", SyncMode::Link);
    let repo = f.base.join("src");
    skill(&repo.join("tdd"), "tdd", "body");
    git(&repo, &["init", "-q", "-b", "main"]);
    git(&repo, &["add", "-A"]);
    git(&repo, &["commit", "-q", "-m", "init"]);
    let bytes = b"node_modules\n# \xff\xfe caf\xe9\n".to_vec();
    fs::write(root.join(".gitignore"), &bytes).unwrap();
    let kernel = f.kernel(&[&root]);
    kernel.add_local_source("mine", &repo).unwrap();
    let result = kernel
        .plan_add(&root, "local:mine@tdd")
        .and_then(|plan| kernel.apply(&plan).map(|_| ()));
    assert_eq!(fs::read(root.join(".gitignore")).unwrap(), bytes);
    let error = result.unwrap_err().to_string();
    assert!(error.contains(".gitignore"), "{error}");
}

/// 启动参数、网址里的凭据不出现在任何一个查询的返回里（规则 9）：界面不显示也不行，值不该过 IPC。
#[test]
fn credentials_in_mcp_args_and_urls_never_leave_the_kernel() {
    let f = Fixture::new("x-redact");
    let root = f.project("demo", "\"claude-code\"", SyncMode::Link);
    let token = ["ghp_", "0123456789abcdefghijABCDEFGHIJ012345"].concat();
    let servers = serde_json::json!({ "mcpServers": {
        "flagged": { "command": "npx", "args": ["-y", "server", "--token", token] },
        "joined": { "command": "npx", "args": [format!("--api-key={token}")] },
        "remote": { "type": "http", "url": format!("https://example.com/mcp?token={token}") },
    }});
    fs::write(f.home.join(".claude.json"), servers.to_string()).unwrap();
    fs::write(root.join(".mcp.json"), servers.to_string()).unwrap();
    // 清单和个人覆盖里的启动参数：表格和源文件两种视图都要遮。
    let declared = format!(
        "\n# 注释留着\n[mcp.declared]\ncommand = \"npx\"\nargs = [\n  \"-y\", # 不问\n  \"--token\", \"{token}\",\n  \"postgres://me:{token}@db.invalid/x\",\n]\n"
    );
    let manifest = read(&root.join("fangcun.toml"));
    fs::write(root.join("fangcun.toml"), format!("{manifest}{declared}")).unwrap();
    fs::write(root.join("fangcun.local.toml"), &declared).unwrap();

    let kernel = f.kernel(&[&root]);
    let view = kernel.manifest_view(&root).unwrap().unwrap();
    for name in ["fangcun.toml", "fangcun.local.toml"] {
        let file = view.files.iter().find(|f| f.name == name).unwrap();
        let text = file.lines.join("\n");
        assert!(
            text.contains("# 注释留着") && text.contains("# 不问"),
            "{text}"
        );
        assert!(text.contains("db.invalid"), "{text}");
    }
    let tool = fangcun_core::model::ToolId("claude-code".to_owned());
    let library = serde_json::to_string(&kernel.library_overview().unwrap()).unwrap();
    assert!(
        library.contains("flagged") && library.contains("remote"),
        "没扫到，测试不成立"
    );
    let replies = [
        ("library_overview", library),
        ("manifest_view", serde_json::to_string(&view).unwrap()),
        (
            "history",
            serde_json::to_string(&kernel.history(&root).unwrap()).unwrap(),
        ),
        (
            "status",
            serde_json::to_string(&kernel.status(&root).unwrap()).unwrap(),
        ),
        (
            "global_overview",
            serde_json::to_string(&kernel.global_overview(&tool).unwrap()).unwrap(),
        ),
        (
            "effective_context",
            serde_json::to_string(&kernel.effective_context(&root, &tool).unwrap()).unwrap(),
        ),
        (
            "search_assets",
            serde_json::to_string(&kernel.search_assets("", false).unwrap()).unwrap(),
        ),
        (
            "doctor",
            serde_json::to_string(&kernel.doctor().unwrap()).unwrap(),
        ),
        (
            "why",
            serde_json::to_string(&kernel.why(Some(&root), "flagged").unwrap()).unwrap(),
        ),
        (
            "log",
            serde_json::to_string(&kernel.log(&Default::default()).unwrap()).unwrap(),
        ),
    ];
    let leaked: Vec<&str> = replies
        .iter()
        .filter(|(_, json)| json.contains(&token))
        .map(|(name, _)| *name)
        .collect();
    assert!(leaked.is_empty(), "这些查询带出了凭据：{leaked:?}");
}
