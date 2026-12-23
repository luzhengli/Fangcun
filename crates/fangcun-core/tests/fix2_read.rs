//! 第二轮审查修复（读取一侧）。

mod w1c_common;

use std::fs;
use std::os::unix::fs::symlink;
use std::path::PathBuf;

use fangcun_core::Kernel;
use fangcun_core::model::{ContentHash, Scope, SyncMode, ToolId};
use fangcun_core::resolver::mcp_command;
use fangcun_core::scanner::{Finding, FindingStatus, McpEntry};
use w1c_common as c;

const CLAUDE: &str = "\"claude-code\"";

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

// ───────────── 4：项目目录没了以后的发现 ─────────────

fn found(k: &Kernel, id: &str) -> Option<Finding> {
    k.doctor()
        .unwrap()
        .findings
        .into_iter()
        .find(|f| f.id == id)
}

#[test]
fn a_duplicate_left_with_one_copy_is_dropped() {
    let f = c::Fixture::new("f2-single-copy");
    let one = f.project("one", CLAUDE, SyncMode::Link);
    let two = f.project("two", CLAUDE, SyncMode::Link);
    for root in [&one, &two] {
        c::skill(&root.join(".claude/skills/tdd"), "tdd", "body");
    }
    let k = f.kernel(&[&one, &two]);
    assert!(found(&k, "duplicate:tdd").is_some());
    fs::remove_dir_all(&two).unwrap();
    assert!(found(&k, "duplicate:tdd").is_none(), "只剩一份，不算重复");
}

#[test]
fn a_kept_duplicate_is_counted_from_what_is_left() {
    let f = c::Fixture::new("f2-recount");
    let one = f.project("one", CLAUDE, SyncMode::Link);
    let two = f.project("two", CLAUDE, SyncMode::Link);
    let three = f.project("three", CLAUDE, SyncMode::Link);
    c::skill(&f.home.join(".claude/skills/tdd"), "tdd", "new");
    c::skill(&one.join(".claude/skills/tdd"), "tdd", "new");
    // 分化的两份占多数，删掉以后多数换边。
    for root in [&two, &three] {
        c::skill(&root.join(".claude/skills/tdd"), "tdd", "old");
    }
    c::skill(&f.home.join(".agents/skills/tdd"), "tdd", "old");
    let k = f.kernel(&[&one, &two, &three]);
    let before = found(&k, "duplicate:tdd").unwrap();
    assert_eq!(before.title, "tdd 有 5 份副本，2 份内容已分化");
    fs::remove_dir_all(&two).unwrap();
    fs::remove_dir_all(&three).unwrap();
    let after = found(&k, "duplicate:tdd").unwrap();
    assert_eq!(after.locations.len(), 3);
    assert_eq!(after.title, "tdd 有 3 份副本，1 份内容已分化");
    assert_eq!(after.metric.as_deref(), Some("3"));
    assert_eq!(after.impact.as_deref(), Some("3 份 → 1 份"));
    assert_eq!(after.brief, "2 份内容相同");
    assert!(after.intro.contains("2 份相同的副本"), "{}", after.intro);
    let notes: Vec<&str> = after.locations.iter().map(|l| l.note.as_str()).collect();
    assert_eq!(
        notes.iter().filter(|n| **n == "相同").count(),
        2,
        "{notes:?}"
    );
    assert_eq!(
        notes.iter().filter(|n| **n == "内容分化").count(),
        1,
        "{notes:?}"
    );
}

#[test]
fn a_deleted_repo_leaves_the_shared_repo_finding() {
    let f = c::Fixture::new("f2-repos");
    let repos = ["alpha", "beta", "gamma"].map(|name| {
        let root = f.project_dir(name);
        c::skill(&root.join("skills/tdd"), "tdd", "body");
        root
    });
    let [alpha, beta, gamma] = &repos;
    let k = f.kernel(&[alpha, beta, gamma]);
    assert_eq!(found(&k, "duplicate:repos").unwrap().locations.len(), 3);

    fs::remove_dir_all(gamma).unwrap();
    let two = found(&k, "duplicate:repos").unwrap();
    let paths: Vec<&str> = two.locations.iter().map(|l| l.path.as_str()).collect();
    assert_eq!(paths, ["~/code/alpha", "~/code/beta"]);
    assert_eq!(two.title, "2 个仓库存放着相同的 skill");
    assert_eq!(two.intro, "同一批 skill 出现在 2 个仓库里。");
    assert_eq!(two.metric.as_deref(), Some("2"));
    assert_eq!(two.impact.as_deref(), Some("2 个仓库"));

    fs::remove_dir_all(beta).unwrap();
    assert!(found(&k, "duplicate:repos").is_none(), "只剩一个仓库");
}

#[test]
fn secret_counts_follow_the_projects_that_are_left() {
    let f = c::Fixture::new("f2-secret-count");
    let one = f.project("one", CLAUDE, SyncMode::Link);
    let two = f.project("two", CLAUDE, SyncMode::Link);
    for root in [&one, &two] {
        c::write(
            &root.join(".mcp.json"),
            &format!(
                "{{\"mcpServers\":{{\"api\":{{\"command\":\"npx\",\"args\":[\"--token={FAKE}\"],\
                 \"env\":{{\"API_TOKEN\":\"{FAKE}\"}}}}}}}}"
            ),
        );
    }
    let k = f.kernel(&[&one, &two]);
    assert_eq!(
        found(&k, "secret:mcp").unwrap().metric.as_deref(),
        Some("2")
    );
    fs::remove_dir_all(&two).unwrap();

    let secret = found(&k, "secret:mcp").unwrap();
    assert_eq!(secret.title, "1 处项目 MCP 配置里有明文密钥，尚未提交");
    assert_eq!(secret.metric.as_deref(), Some("1"));
    assert_eq!(secret.impact.as_deref(), Some("1 处"));
    let inline = found(&k, "secret-inline:mcp").unwrap();
    assert_eq!(inline.title, "1 处 MCP 启动参数或地址里有明文凭据");
    assert_eq!(inline.metric.as_deref(), Some("1"));
    assert_eq!(inline.impact.as_deref(), Some("1 处"));
}

// ───────────── 5：同一处的几种写法 ─────────────

#[test]
fn eject_uses_the_writable_spelling_of_an_aliased_global_directory() {
    // 别名目录在扫描里排在真实目录前面；经别名写全局层不在范围里。
    for (real, alias) in [
        (".claude/skills", ".agents/skills"),
        (".agents/skills", ".claude/skills"),
    ] {
        let f = c::Fixture::new(&format!(
            "f2-alias-release-{}",
            alias.replace(['.', '/'], "")
        ));
        let link = f.home.join(real).join("tdd");
        c::skill(&link, "tdd", "body");
        let k = f.kernel(&[]);
        k.apply(&k.plan_adopt("tdd").unwrap()).unwrap();
        assert!(c::is_symlink(&link), "{real}");
        symlink(f.home.join(real), f.home.join(alias)).unwrap();
        k.rescan().unwrap();

        let plans = k.plan_release(None).unwrap();
        assert_eq!(plans.len(), 1, "{alias}");
        assert!(
            !plans[0].notes.iter().any(|n| n.text.contains("写入范围")),
            "{:?}",
            plans[0].notes
        );
        k.apply(&plans[0]).unwrap();
        assert!(!c::is_symlink(&link), "{alias}");
        assert!(c::read(&link.join("SKILL.md")).contains("body"));
    }
}

// ───────────── 6：逐个服务迁移密钥时的进度 ─────────────

#[test]
fn migrating_one_server_at_a_time_keeps_a_single_secret_finding() {
    let f = c::Fixture::new("f2-one-server");
    let root = f.project("demo", CLAUDE, SyncMode::Link);
    c::write(
        &root.join(".mcp.json"),
        &format!(
            "{{\"mcpServers\":{{\"github\":{{\"command\":\"npx\",\"env\":{{\"API_TOKEN\":\"{FAKE}\"}}}},\
             \"slack\":{{\"command\":\"npx\",\"env\":{{\"SLACK_TOKEN\":\"{FAKE}-two\"}}}}}}}}"
        ),
    );
    let k = f.kernel(&[&root]);
    let secrets = |k: &Kernel| {
        let report = k.doctor().unwrap();
        let found: Vec<Finding> = report
            .findings
            .into_iter()
            .filter(|x| x.id.starts_with("secret:"))
            .collect();
        (found, report.progress)
    };
    let (before, progress) = secrets(&k);
    assert_eq!(before.len(), 1);
    let total = progress.total;

    let migrate = |server: &str| {
        let id = format!("secret:mcp:{}:{server}", root.display());
        k.apply(&k.plan_secret_migrate(&id, &[]).unwrap())
            .unwrap()
            .record
    };
    migrate("github");
    let (found, progress) = secrets(&k);
    let ids: Vec<&str> = found.iter().map(|x| x.id.as_str()).collect();
    assert_eq!(ids, ["secret:mcp"], "只有待处理那一条");
    assert_eq!(found[0].status, FindingStatus::Pending);
    assert_eq!((progress.total, progress.handled), (total, 0));

    let last = migrate("slack");
    let (found, progress) = secrets(&k);
    let ids: Vec<&str> = found.iter().map(|x| x.id.as_str()).collect();
    assert_eq!(ids, ["secret:mcp"], "迁完以后还是一条");
    assert_eq!(found[0].status, FindingStatus::Resolved);
    assert_eq!(found[0].record.as_deref(), Some(last.as_str()));
    assert_eq!((progress.total, progress.handled), (total, 1));

    // 撤销最后一次，这一条回到待处理。
    k.apply(&k.plan_rollback_record(&last).unwrap()).unwrap();
    let (found, progress) = secrets(&k);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].status, FindingStatus::Pending);
    assert_eq!(progress.handled, 0);
}

// ───────────── 7：保留的实体副本经软链读到 ─────────────

#[test]
fn a_kept_copy_read_through_a_link_still_counts_as_managed() {
    let f = c::Fixture::new("f2-kept-alias");
    let root = f.project("demo", CLAUDE, SyncMode::Vendor);
    for dir in [
        f.home.join(".claude/skills/tdd"),
        root.join(".claude/skills/tdd"),
    ] {
        c::skill(&dir, "tdd", "body");
    }
    let k = f.kernel(&[&root]);
    k.apply(&k.plan_adopt("tdd").unwrap()).unwrap();
    assert!(!c::is_symlink(&root.join(".claude/skills/tdd")));
    // `.agents/skills` 在扫描里排在前面，读到的是这条软链。
    fs::create_dir_all(root.join(".agents/skills")).unwrap();
    symlink("../../.claude/skills/tdd", root.join(".agents/skills/tdd")).unwrap();

    let report = k.rescan().unwrap();
    assert_eq!(report.duplicate_copies, 0);
    let pending: Vec<&str> = report
        .findings
        .iter()
        .filter(|x| x.id == "duplicate:tdd" && x.status == FindingStatus::Pending)
        .map(|x| x.title.as_str())
        .collect();
    assert!(pending.is_empty(), "{pending:?}");
}
