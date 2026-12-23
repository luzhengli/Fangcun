//! 第二轮审查修复（读取一侧）。

use std::path::PathBuf;

use fangcun_core::model::{ContentHash, Scope, ToolId};
use fangcun_core::resolver::mcp_command;
use fangcun_core::scanner::McpEntry;

/// 带 `sk-` 前缀、够长的假密钥，不是任何真实 token 的形状。
const FAKE: &str = "sk-test-fake-value-for-unit-test";
/// 没有可识别前缀的假密钥：只能靠它所在的位置认出来。
const PLAIN: &str = "fake-value-7731";

// ───────────── 1、2：命令与地址的脱敏 ─────────────

fn entry(command: Option<&str>, args: &[&str], url: Option<&str>) -> McpEntry {
    McpEntry {
        tool: ToolId::from(ToolId::CLAUDE_CODE),
        scope: Scope::Project,
        name: "demo".to_owned(),
        file: PathBuf::from("/tmp/mcp.json"),
        key: "mcpServers.demo".to_owned(),
        command: command.map(str::to_owned),
        args: args.iter().map(|a| (*a).to_owned()).collect(),
        env: Vec::new(),
        headers: Vec::new(),
        oauth_client_secret: None,
        url: url.map(str::to_owned),
        enabled: true,
        disabled_by: None,
        defines: Vec::new(),
        inactive: None,
        eager_tools: Vec::new(),
        lazy_by_default: false,
        hash: ContentHash(String::new()),
        project: None,
    }
}

fn shown_arg(arg: &str) -> String {
    mcp_command(&entry(Some("npx"), &[arg], None)).unwrap()
}

fn shown_url(url: &str) -> String {
    mcp_command(&entry(None, &[], Some(url))).unwrap()
}

#[test]
fn a_header_is_redacted_whole_even_when_its_value_has_equals_signs() {
    for arg in [
        format!("Authorization: Basic {PLAIN}=="),
        format!("X-Api-Key: {PLAIN}=="),
        format!("X-Api-Key: {PLAIN}="),
        format!("Authorization: {PLAIN}=https://example.com"),
        format!("X-Api-Key: {PLAIN}=https://example.com/a"),
        format!("--header=Authorization: Basic {PLAIN}=="),
        format!("--header=X-Api-Key: {PLAIN}=="),
        format!("-HAuthorization: Basic {PLAIN}=="),
        format!("Cookie: session={PLAIN}; theme=dark"),
        format!("Basic {PLAIN}="),
        format!("Bearer {PLAIN}=="),
    ] {
        let shown = shown_arg(&arg);
        assert!(!shown.contains(PLAIN), "没脱掉：{shown}");
        let shown = mcp_command(&entry(Some("curl"), &["-H", &arg], None)).unwrap();
        assert!(!shown.contains(PLAIN), "-H 后面没脱掉：{shown}");
    }
    assert_eq!(
        shown_arg(&format!("Authorization: Basic {PLAIN}==")),
        "npx Authorization: [REDACTED]"
    );
    assert_eq!(
        shown_arg(&format!("--header=X-Api-Key: {PLAIN}==")),
        "npx --header=X-Api-Key: [REDACTED]"
    );
}

/// 同一个假密钥放进各种位置，展示出来的文本都不含它。
#[test]
fn a_key_is_redacted_wherever_it_sits() {
    // 靠位置认得出的：带不带前缀都要遮。
    let by_place = |v: &str| {
        vec![
            format!("postgres://app:{v}@db/app"),
            format!("redis://:{v}@host:6379/0"),
            format!("postgres://h1/db,postgres://app:{v}@h2/db"),
            format!("redis://h1,redis://h2/0?password={v}"),
            format!("postgres://h1/db?sslmode=require,postgres://h2/db?password={v}"),
            format!("postgres://h1/db?password={v},postgres://h2/db?sslmode=require"),
            format!("https://host/p?next=https://other/q?api_key={v}"),
            format!("https://host/p?next=https://u:{v}@other/"),
            format!("https://host/p?q=1#/cb?next=https://other/?token={v}"),
            format!("https://host/a,https://other/b;token={v}"),
            format!("https://host/p?items=1,token={v}"),
            format!("a=1,password={v}"),
            format!("Server=db;Password={v}"),
            format!("Authorization: Basic {v}=="),
            format!("Authorization: Bearer {v}"),
            format!("--password={v}"),
            format!("--database=postgres://app:{v}@db/app"),
            format!("API_TOKEN={v}"),
            format!("DATABASE_URL=postgres://app:{v}@db/app"),
            format!("postgres://app:pa/{v}@db/app"),
            format!("postgres://app:pa#{v}@db/app"),
        ]
    };
    // 只能靠前缀认出来的：路径段、片段、逗号后面、整个字段就是密钥。
    let by_prefix = vec![
        format!("https://hooks.example.com/v1/{FAKE}"),
        format!("https://hooks.example.com/v1/{FAKE}/send"),
        format!("https://host/p#{FAKE}"),
        format!("https://host/p#/{FAKE}"),
        format!("https://host/p?next=https://other/{FAKE}"),
        format!("https://h1/x,https://h2/{FAKE}"),
        format!("https://host/p?v={FAKE}"),
        format!("first,{FAKE}"),
        format!("--keys=one,{FAKE}"),
        format!("KEY={FAKE}"),
        format!("--flag={FAKE}"),
        format!("X-Custom: {FAKE}"),
        format!("Basic {FAKE}"),
        format!("Bearer {FAKE}"),
        FAKE.to_owned(),
    ];
    for (value, args) in [
        (PLAIN, by_place(PLAIN)),
        (FAKE, by_place(FAKE)),
        (FAKE, by_prefix),
    ] {
        for arg in args {
            let shown = shown_arg(&arg);
            assert!(!shown.contains(value), "参数没脱掉：{shown}");
            let shown = shown_url(&arg);
            assert!(!shown.contains(value), "url 字段没脱掉：{shown}");
            let shown = mcp_command(&entry(Some(&arg), &[], None)).unwrap();
            assert!(!shown.contains(value), "command 字段没脱掉：{shown}");
        }
    }
}

#[test]
fn ordinary_addresses_and_arguments_are_shown_as_written() {
    for arg in [
        "-y",
        "@playwright/mcp@1.0.0",
        "postgres://db.internal/app?sslmode=require",
        "postgres://h1/db?sslmode=require,postgres://h2/db?sslmode=disable",
        "https://api.example.com:8443/mcp/#section",
        "https://host/p?next=https://other/q?page=2",
        "https://host/docs/task-runner/desk-lamp-overview",
        "https://host/app/#/settings?tab=general&lang=zh",
        "https://host/a,b;c=1/d",
        "file:///Users/me/notes?mode=ro",
        "--registry=https://registry.npmjs.org/",
        "/Users/me/sk-learn-examples/data",
        "/tmp/a:/tmp/b",
        "localhost:8080",
        "--port=8080",
        "--filter=status=open",
        "--header=Accept: application/json",
        "Content-Type: application/json",
        "LOG_LEVEL=debug",
        "items=a,b,c",
        "sk-1",
        "${API_TOKEN}",
    ] {
        assert_eq!(shown_arg(arg), format!("npx {arg}"));
        assert_eq!(shown_url(arg), arg);
    }
}
