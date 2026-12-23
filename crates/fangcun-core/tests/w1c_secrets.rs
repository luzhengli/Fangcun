//! W1-C：明文密钥迁移（K-22、K-03）。假密钥只用来比对，断言失败时不打印内容。

mod w1c_common;

use fangcun_core::Error;
use fangcun_core::model::SyncMode;
use fangcun_core::secrets::SecretStore as _;
use w1c_common::*;

const ENV: &str = "ghp_w1c_env_0123456789abcdef";
const HEADER: &str = "Bearer w1c-header-0123456789abcdef";
const OAUTH: &str = "w1c-oauth-secret-0123456789";
const OTHER: &str = "ghp_w1c_other_0123456789abcdef";

fn assert_no_secrets(label: &str, text: &str) {
    for (i, secret) in [ENV, HEADER, OAUTH, OTHER].iter().enumerate() {
        assert!(!text.contains(secret), "{label} 里出现了第 {i} 个假密钥");
    }
}

fn claude_config() -> String {
    format!(
        r#"{{
  "mcpServers": {{
    "gh": {{
      "command": "npx",
      "args": ["-y", "server-github"],
      "env": {{ "GITHUB_TOKEN": "{ENV}", "LOG": "info" }},
      "oauth": {{ "clientSecret": "{OAUTH}" }}
    }},
    "remote": {{
      "type": "http",
      "url": "https://example.invalid/mcp",
      "headers": {{ "Authorization": "{HEADER}" }}
    }},
    "other": {{ "command": "npx", "env": {{ "OTHER_TOKEN": "{OTHER}" }} }}
  }}
}}"#
    )
}

/// K-22、K-03：Claude Code 的 env 改成引用，oauth.clientSecret 保持原样并列为手动处理；
/// 从一个服务进入时只处理这个服务。
#[test]
fn claude_migrates_one_server_and_keeps_unsupported_fields() {
    let f = Fixture::new("k22-claude");
    let root = f.project("demo", "\"claude-code\"", SyncMode::Link);
    let file = root.join(".mcp.json");
    write(&file, &claude_config());

    let kernel = f.kernel(&[&root]);
    let id = format!("secret:mcp:{}:gh", root.display());
    let status = kernel.secret_finding_status(&id).unwrap();
    assert!(status.iter().all(|s| s.server == "gh"), "只含这一个服务");
    assert_eq!(status.len(), 2);
    let oauth = status
        .iter()
        .find(|s| s.field == "oauth.clientSecret")
        .unwrap();
    assert!(
        oauth.tool_note.contains("需要手动处理"),
        "{}",
        oauth.tool_note
    );

    let plan = kernel.plan_secret_migrate(&id, &[]).unwrap();
    assert!(!plan.blocked, "{:?}", plan.notes);
    assert_no_secrets("计划", &serde_json::to_string(&plan).unwrap());
    assert!(
        plan.notes.iter().any(|n| n.text.contains("需要手动处理")
            && n.text.contains("Claude Code")
            && n.text.contains("oauth.clientSecret")),
        "{:?}",
        plan.notes
    );
    kernel.apply(&plan).unwrap();

    let after: serde_json::Value = serde_json::from_str(&read(&file)).unwrap();
    let gh = &after["mcpServers"]["gh"];
    assert!(gh["env"]["GITHUB_TOKEN"] == "${GITHUB_TOKEN}");
    assert!(
        gh["oauth"]["clientSecret"] == OAUTH,
        "oauth.clientSecret 不应被改"
    );
    assert!(after["mcpServers"]["remote"]["headers"]["Authorization"] == HEADER);
    assert!(
        after["mcpServers"]["other"]["env"]["OTHER_TOKEN"] == OTHER,
        "别的服务不应被改"
    );
    // 个人层是整条原样，连接不受影响。
    let personal: serde_json::Value =
        serde_json::from_str(&read(&f.home.join(".claude.json"))).unwrap();
    let mine = &personal["projects"][root.to_str().unwrap()]["mcpServers"]["gh"];
    assert!(mine["env"]["GITHUB_TOKEN"] == ENV);
    assert_no_secrets("活动记录与快照", &f.state_text());

    // 撤销逐字节还原。
    let kernel = f.kernel(&[&root]);
    let record = kernel.log(&Default::default()).unwrap()[0].id.clone();
    let undo = kernel.plan_rollback_record(&record).unwrap();
    assert_no_secrets("回滚计划", &serde_json::to_string(&undo).unwrap());
    kernel.apply(&undo).unwrap();
    assert!(read(&file) == claude_config(), "回滚应逐字节一致");
}

/// K-22：远程服务的请求头改成引用、整条写进个人层；之后同步不删它，个人层仍能再改写。
#[test]
fn claude_header_becomes_reference_and_survives_sync() {
    let f = Fixture::new("k22-header");
    let root = f.project("demo", "\"claude-code\"", SyncMode::Link);
    let file = root.join(".mcp.json");
    write(&file, &claude_config());
    let personal_entry = |name: &str| -> serde_json::Value {
        let personal: serde_json::Value =
            serde_json::from_str(&read(&f.home.join(".claude.json"))).unwrap();
        personal["projects"][root.to_str().unwrap()]["mcpServers"][name].clone()
    };

    let kernel = f.kernel(&[&root]);
    let id = format!("secret:mcp:{}:remote", root.display());
    let plan = kernel.plan_secret_migrate(&id, &[]).unwrap();
    assert!(!plan.blocked, "{:?}", plan.notes);
    assert_no_secrets("计划", &serde_json::to_string(&plan).unwrap());
    kernel.apply(&plan).unwrap();
    let after: serde_json::Value = serde_json::from_str(&read(&file)).unwrap();
    let header = after["mcpServers"]["remote"]["headers"]["Authorization"]
        .as_str()
        .unwrap();
    assert!(
        header.starts_with("${") && header.ends_with('}'),
        "请求头应是引用"
    );
    assert!(personal_entry("remote")["headers"]["Authorization"] == HEADER);
    assert!(personal_entry("remote")["url"] == "https://example.invalid/mcp");

    for _ in 0..2 {
        let kernel = f.kernel(&[&root]);
        let sync = kernel.plan_sync(&root).unwrap();
        assert!(!sync.blocked, "{:?}", sync.notes);
        assert_no_secrets("同步计划", &serde_json::to_string(&sync).unwrap());
        kernel.apply(&sync).unwrap();
        assert!(personal_entry("remote")["headers"]["Authorization"] == HEADER);
    }

    // 再迁另一个服务要改同一个个人层文件：先前的请求头明文照样换占位。
    let kernel = f.kernel(&[&root]);
    let id = format!("secret:mcp:{}:gh", root.display());
    let plan = kernel.plan_secret_migrate(&id, &[]).unwrap();
    assert!(!plan.blocked, "{:?}", plan.notes);
    kernel.apply(&plan).unwrap();
    assert!(personal_entry("gh")["env"]["GITHUB_TOKEN"] == ENV);
    assert_no_secrets("活动记录与快照", &f.state_text());
}

/// K-22：Codex 的 env 改为 env_vars 转发，http_headers 没有声明能力，原样保留。
#[test]
fn codex_keeps_http_headers() {
    let f = Fixture::new("k22-codex");
    let root = f.project("demo", "\"codex\"", SyncMode::Link);
    let file = root.join(".codex/config.toml");
    write(
        &file,
        &format!(
            "[mcp_servers.gh]\ncommand = \"npx\"\nenv = {{ GITHUB_TOKEN = \"{ENV}\" }}\nhttp_headers = {{ Authorization = \"{HEADER}\" }}\n"
        ),
    );
    let kernel = f.kernel(&[&root]);
    let plan = kernel.plan_secret_migrate("secret:mcp", &[]).unwrap();
    assert!(!plan.blocked, "{:?}", plan.notes);
    assert_no_secrets("计划", &serde_json::to_string(&plan).unwrap());
    assert!(
        plan.notes.iter().any(|n| n.text.contains("需要手动处理")
            && n.text.contains("Codex")
            && n.text.contains("http_headers.Authorization")),
        "{:?}",
        plan.notes
    );
    assert!(plan.notes.iter().all(|n| !n.text.contains("Antigravity")));
    kernel.apply(&plan).unwrap();
    let after = read(&file);
    assert!(after.contains(HEADER), "请求头应仍在");
    assert!(!after.contains(ENV));
    assert!(after.contains("env_vars"));
    assert_no_secrets("活动记录与快照", &f.state_text());
}

/// K-22：Antigravity 不展开环境变量引用，文件一个字节不动，列为手动处理。
#[test]
fn antigravity_config_is_left_untouched() {
    let f = Fixture::new("k22-agy");
    let root = f.project("demo", "\"antigravity\"", SyncMode::Vendor);
    let file = root.join(".agents/mcp_config.json");
    let text = format!(
        "{{ \"mcpServers\": {{ \"gh\": {{ \"command\": \"npx\", \"env\": {{ \"GITHUB_TOKEN\": \"{ENV}\" }}, \"headers\": {{ \"Authorization\": \"{HEADER}\" }} }} }} }}\n"
    );
    write(&file, &text);
    let kernel = f.kernel(&[&root]);
    let plan = kernel.plan_secret_migrate("secret:mcp", &[]).unwrap();
    assert!(plan.changes.is_empty(), "{:?}", plan.changes);
    assert!(plan.blocked, "没有可应用的变更");
    assert!(!plan.writes_keychain);
    assert_no_secrets("计划", &serde_json::to_string(&plan).unwrap());
    for field in ["env.GITHUB_TOKEN", "headers.Authorization"] {
        assert!(
            plan.notes.iter().any(|n| n.text.contains("需要手动处理")
                && n.text.contains("Antigravity")
                && n.text.contains(field)),
            "{:?}",
            plan.notes
        );
    }
    let error = kernel.apply(&plan).unwrap_err();
    assert_no_secrets("错误", &error.to_string());
    assert!(read(&file) == text);
    assert!(f.store.get("gh-github-token").unwrap().is_none());
}

/// K-03：这个服务的明文只在全局层时，说明原因，不给空计划。
#[test]
fn global_only_plaintext_explains_why() {
    let f = Fixture::new("k03-global");
    let root = f.project("demo", "\"claude-code\"", SyncMode::Link);
    write(
        &f.home.join(".claude.json"),
        &format!(
            r#"{{ "mcpServers": {{ "gh": {{ "command": "npx", "env": {{ "GITHUB_TOKEN": "{ENV}" }} }} }} }}"#
        ),
    );
    let kernel = f.kernel(&[&root]);
    let id = format!("secret:mcp:{}:gh", root.display());
    let error = kernel.plan_secret_migrate(&id, &[]).unwrap_err();
    assert!(matches!(error, Error::Blocked(_)), "{error}");
    assert!(error.to_string().contains("全局"), "{error}");
    assert_no_secrets("错误", &error.to_string());
}
