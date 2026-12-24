//! 界面测试用的数据（V1-23）：在隔离环境里搭几组磁盘现状，跑真实内核的全部只读查询，
//! 结果写进 `apps/desktop/src/realkernel/data/`，前端的 realkernel 测试拿它们当内核。
//!
//! 仓库里的文件必须和内核现在的产出逐字节相同，过期就失败。重新生成：
//!
//! ```sh
//! pnpm realkernel:update
//! ```
//!
//! 生成在一个清空了环境变量的子进程里做：主目录、`CODEX_HOME`、git 配置都碰不到本机的。
//! 密钥只进内存密钥库，不碰系统钥匙串。文件名不用 `.json`，免得被 biome 改排版。

use std::collections::BTreeSet;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;

use fangcun_core::journal::RecordFilter;
use fangcun_core::library::content::hash_bytes;
use fangcun_core::model::{ProjectId, SyncMode, Timestamp, ToolId};
use fangcun_core::paths::FangcunHome;
use fangcun_core::secrets::{MemoryStore, SecretValue};
use fangcun_core::{Access, Kernel};
use serde::Serialize;
use serde_json::{Value, json};

const SCENARIOS: [&str; 4] = ["empty", "daily", "broken-settings", "missing-project"];
const OUT_VAR: &str = "FANGCUN_UI_OUT";
const UPDATE_VAR: &str = "FANGCUN_UPDATE_SNAPSHOTS";
/// 写进结果里的主目录。
const SHOWN_BASE: &str = "/fx";
const SHOWN_HOME: &str = "/Users/demo";
const SHOWN_TIME: &str = "2026-12-20T09:00:00Z";

/// 假密钥。结果里一个都不能出现。
const FAKE_SECRETS: [&str; 5] = [
    "sk_live_FAKE-not-a-real-key-0000",
    "ghp_a1B2c3D4e5a1B2c3D4e5a1B2c3D4e5a1B2c3",
    "sk-test-0123456789abcdefghij",
    "sk-proj-zzzzZZZZ1111222233334444",
    "xoxb-FAKE-not-a-real-token-0000",
];

fn committed_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../apps/desktop/src/realkernel/data")
}

#[test]
#[cfg_attr(not(target_os = "macos"), ignore = "结果按 macOS 生成（CI 也是）")]
fn ui_snapshots_match_the_kernel() {
    let temp = fs::canonicalize(std::env::temp_dir()).unwrap();
    let work = temp.join(format!("fangcun-ui-{}", std::process::id()));
    let _ = fs::remove_dir_all(&work);
    let out = work.join("out");
    fs::create_dir_all(&out).unwrap();
    fs::create_dir_all(work.join("nohome")).unwrap();

    let mut child = Command::new(std::env::current_exe().unwrap());
    child
        .args([
            "--exact",
            "generate_ui_snapshots_in_a_clean_environment",
            "--ignored",
            "--nocapture",
        ])
        .env_clear()
        .env("PATH", std::env::var_os("PATH").unwrap_or_default())
        .env("HOME", work.join("nohome"))
        .env("TMPDIR", &temp)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_AUTHOR_NAME", "demo")
        .env("GIT_AUTHOR_EMAIL", "demo@example.invalid")
        .env("GIT_AUTHOR_DATE", "2026-12-01T00:00:00Z")
        .env("GIT_COMMITTER_NAME", "demo")
        .env("GIT_COMMITTER_EMAIL", "demo@example.invalid")
        .env("GIT_COMMITTER_DATE", "2026-12-01T00:00:00Z")
        .env(OUT_VAR, &out);
    let status = child.status().unwrap();
    assert!(status.success(), "生成界面数据失败，见上面的输出");

    let update = std::env::var_os(UPDATE_VAR).is_some();
    let target = committed_dir();
    let mut stale = Vec::new();
    for name in SCENARIOS {
        let file = format!("{name}.snapshot");
        let fresh = fs::read_to_string(out.join(&file)).unwrap();
        if update {
            fs::create_dir_all(&target).unwrap();
            fs::write(target.join(&file), &fresh).unwrap();
            continue;
        }
        let committed = fs::read_to_string(target.join(&file)).unwrap_or_default();
        if committed != fresh {
            stale.push(format!("{file}：{}", first_difference(&committed, &fresh)));
        }
    }
    let _ = fs::remove_dir_all(&work);
    assert!(
        stale.is_empty(),
        "界面测试用的内核数据过期了：\n{}\n\n重新生成并提交：pnpm realkernel:update",
        stale.join("\n")
    );
}

fn first_difference(old: &str, new: &str) -> String {
    let mut lines = old.lines().zip(new.lines()).enumerate();
    match lines.find(|(_, (a, b))| a != b) {
        Some((at, (a, b))) => format!("第 {} 行起不同\n  仓库里：{a}\n  内核给：{b}", at + 1),
        None => format!(
            "行数不同：仓库里 {}，内核给 {}",
            old.lines().count(),
            new.lines().count()
        ),
    }
}

/// 由 [`ui_snapshots_match_the_kernel`] 在子进程里调。单独运行时什么都不做。
#[test]
#[ignore = "由 ui_snapshots_match_the_kernel 调起"]
fn generate_ui_snapshots_in_a_clean_environment() {
    let Some(out) = std::env::var_os(OUT_VAR).map(PathBuf::from) else {
        return;
    };
    let work = out.parent().unwrap().to_path_buf();
    for name in SCENARIOS {
        let world = World::new(&work.join(name));
        let kernel = match name {
            "empty" => world.kernel(),
            "daily" => daily(&world),
            "broken-settings" => broken_settings(&world),
            _ => missing_project(&world),
        };
        let calls = capture(&kernel);
        let text = serde_json::to_string_pretty(&json!({ "scenario": name, "calls": calls }))
            .unwrap()
            + "\n";
        let text = normalize(&world, &kernel, text);
        check_clean(name, &world, &text);
        fs::write(out.join(format!("{name}.snapshot")), text).unwrap();
    }
}

// ───────────── 夹具 ─────────────

struct World {
    base: PathBuf,
    home: PathBuf,
    store: Arc<MemoryStore>,
}

impl World {
    fn new(base: &Path) -> Self {
        fs::create_dir_all(base.join("home")).unwrap();
        fs::create_dir_all(base.join("bin")).unwrap();
        let base = base.canonicalize().unwrap();
        let home = base.join("home");
        // 检测工具只看这个目录里的假命令，不看本机装了什么。
        for command in ["claude", "codex", "agy"] {
            let file = base.join("bin").join(command);
            fs::write(&file, "#!/bin/sh\nexit 1\n").unwrap();
            fs::set_permissions(&file, fs::Permissions::from_mode(0o755)).unwrap();
        }
        Self {
            base,
            home,
            store: Arc::new(MemoryStore::default()),
        }
    }

    fn fangcun(&self) -> FangcunHome {
        FangcunHome::at(self.home.join(".fangcun"))
    }

    fn prepare(&self, kernel: Kernel) -> Kernel {
        kernel
            .with_user_home(&self.home)
            .with_secret_store(self.store.clone())
            .with_command_dirs(vec![self.base.join("bin")])
    }

    fn kernel(&self) -> Kernel {
        self.prepare(Kernel::with_home(self.fangcun(), Access::ReadWrite).unwrap())
    }

    fn root(&self, name: &str) -> PathBuf {
        let root = self.home.join("code").join(name);
        fs::create_dir_all(root.join(".git")).unwrap();
        root
    }

    fn write(&self, rel: &str, text: &str) {
        write(&self.home.join(rel), text);
    }

    /// 接入一个项目：写清单后登记。
    fn onboard(&self, root: &Path, manifest: &str, mode: SyncMode) {
        write(&root.join("fangcun.toml"), manifest);
        let k = self.kernel();
        k.apply(&k.plan_init(root, false, Some(mode)).unwrap())
            .unwrap();
        let k = self.kernel();
        k.apply(&k.plan_sync(root).unwrap()).unwrap();
    }

    /// 本机来源仓库 `~/code/my-skills`：`harness`（带脚本）和 `helper`。
    fn source(&self) -> PathBuf {
        let repo = self.home.join("code/my-skills");
        skill(&repo.join("harness"), "harness", "按清单跑一遍检查。");
        write(&repo.join("harness/scripts/run.sh"), "echo one\n");
        fs::set_permissions(
            repo.join("harness/scripts/run.sh"),
            fs::Permissions::from_mode(0o755),
        )
        .unwrap();
        skill(&repo.join("helper"), "helper", "整理提交说明。");
        git(&repo, &["init", "-q", "-b", "main"]);
        git(&repo, &["add", "-A"]);
        git(&repo, &["commit", "-q", "-m", "one"]);
        self.kernel().add_local_source("my-skills", &repo).unwrap();
        repo
    }

    fn claude_session(&self, root: &Path, at: &str, skills: &[&str]) {
        let blocks: Vec<String> = skills
            .iter()
            .map(|s| format!(r#"{{"type":"tool_use","name":"Skill","input":{{"skill":"{s}"}}}}"#))
            .collect();
        let line = format!(
            "{{\"timestamp\":\"{at}\",\"cwd\":\"{}\",\"message\":{{\"content\":[{}]}}}}\n",
            root.display(),
            blocks.join(",")
        );
        let name = root.file_name().unwrap().to_string_lossy();
        self.write(&format!(".claude/projects/{name}/s.jsonl"), &line);
    }

    fn codex_session(&self, root: &Path, at: &str) {
        let line = format!(
            "{{\"timestamp\":\"{at}\",\"type\":\"session_meta\",\"payload\":{{\"cwd\":\"{}\"}}}}\n{{\"timestamp\":\"{at}\",\"type\":\"response_item\",\"payload\":{{\"type\":\"message\"}}}}\n",
            root.display()
        );
        let name = root.file_name().unwrap().to_string_lossy();
        self.write(&format!(".codex/sessions/2026/{name}.jsonl"), &line);
    }
}

fn write(path: &Path, text: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

fn skill(dir: &Path, name: &str, body: &str) {
    write(
        &dir.join("SKILL.md"),
        &format!("---\nname: {name}\ndescription: {body}\n---\n{body}\n"),
    );
}

fn git(dir: &Path, args: &[&str]) {
    let status = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(["-c", "commit.gpgsign=false"])
        .args(args)
        .status()
        .unwrap();
    assert!(status.success(), "git {args:?}");
}

fn mcp_json(servers: &[(&str, &str)]) -> String {
    let body: Vec<String> = servers
        .iter()
        .map(|(name, rest)| format!("\"{name}\":{{{rest}}}"))
        .collect();
    format!("{{\"mcpServers\":{{{}}}}}\n", body.join(","))
}

/// 日常：多项目、多工具、软链与拷入仓库、本地已改、可更新、同名冲突、重复、明文密钥
/// （能迁、只能手动、写在忽略文件里、写在全局层）、超长截断、读不出来、来源未知。
/// Antigravity 没有会话记录。
fn daily(w: &World) -> Kernel {
    let [live, manual, global, ignored, slack] = FAKE_SECRETS;
    let repo = w.source();

    // 全局层。
    for (name, body) in [
        ("deploy", "发版前检查。"),
        ("never", "很少用到的旧流程。"),
        ("tdd", "全局版的测试流程。"),
    ] {
        skill(&w.home.join(".claude/skills").join(name), name, body);
    }
    skill(
        &w.home.join(".agents/skills/wide"),
        "wide",
        "几个工具共用的目录里的一份。",
    );
    w.write(".claude/CLAUDE.md", "# 全局约定\n\n提交前跑检查。\n");
    w.write(".claude/commands/ship.md", "发版。\n");
    w.write(".codex/AGENTS.md", "# Codex 全局约定\n");
    w.write(
        ".claude.json",
        &mcp_json(&[(
            "github",
            &format!(r#""command":"gh-mcp","env":{{"GITHUB_TOKEN":"{global}"}}"#),
        )]),
    );

    // demo：软链同步。
    let demo = w.root("demo");
    write(&demo.join("AGENTS.md"), &"# 长指令\n".repeat(3000));
    write(&demo.join("CLAUDE.md"), "# demo\n\n@AGENTS.md\n");
    write(
        &demo.join(".agents/rules/big.md"),
        &format!(
            "---\ntrigger: always_on\n---\n{}",
            "一条很长的规则。\n".repeat(1200)
        ),
    );
    write(
        &demo.join(".claude/settings.json"),
        r#"{"hooks":{"PreToolUse":[{"matcher":"Bash","hooks":[{"type":"command","command":"echo hi"}]}]}}"#,
    );
    w.onboard(
        &demo,
        "[project]\ntargets = [\"claude-code\", \"codex\", \"antigravity\"]\nmode = \"link\"\n\n\
         [skills]\nharness = { source = \"local:my-skills\", track = \"main\" }\n\
         helper = { source = \"local:my-skills\" }\n\n\
         [mcp]\ncontext7 = { command = \"npx\", args = [\"-y\", \"@upstash/context7-mcp\"] }\n",
        SyncMode::Link,
    );
    skill(
        &demo.join(".claude/skills/loose"),
        "loose",
        "手动拷进来的。",
    );
    skill(
        &demo.join(".claude/skills/tdd"),
        "tdd",
        "项目版的测试流程。",
    );
    skill(
        &demo.join(".claude/skills/review"),
        "review",
        "两个项目里各有一份。",
    );

    // vendor-app：拷入仓库。
    let vendor = w.root("vendor-app");
    write(&vendor.join("AGENTS.md"), "# vendor-app\n");
    w.onboard(
        &vendor,
        "[project]\ntargets = [\"claude-code\", \"codex\"]\nmode = \"vendor\"\n\n\
         [skills]\nharness = { source = \"local:my-skills\", track = \"main\" }\n",
        SyncMode::Vendor,
    );
    skill(
        &vendor.join(".claude/skills/review"),
        "review",
        "两个项目里各有一份。",
    );

    // client：明文密钥。
    let client = w.root("client");
    write(
        &client.join("fangcun.toml"),
        "[project]\ntargets = [\"claude-code\", \"antigravity\"]\nmode = \"link\"\n",
    );
    let k = w.kernel();
    k.apply(&k.plan_init(&client, false, Some(SyncMode::Link)).unwrap())
        .unwrap();
    write(
        &client.join(".mcp.json"),
        &mcp_json(&[
            (
                "stripe",
                &format!(r#""command":"stripe-mcp","env":{{"STRIPE_API_KEY":"{live}"}}"#),
            ),
            (
                "notify",
                &format!(r#""command":"notify-mcp","args":["--token={manual}"]"#),
            ),
        ]),
    );
    write(
        &client.join(".agents/mcp_config.json"),
        &mcp_json(&[(
            "slack",
            &format!(r#""command":"slack-mcp","env":{{"SLACK_BOT_TOKEN":"{slack}"}}"#),
        )]),
    );
    write(
        &client.join(".claude.json"),
        &mcp_json(&[(
            "unused",
            &format!(r#""command":"x","env":{{"API_KEY":"{ignored}"}}"#),
        )]),
    );
    write(&client.join(".gitignore"), ".agents/mcp_config.json\n");

    // scratch：有会话记录、没接入，配置文件读不出来。
    let scratch = w.root("scratch");
    write(&scratch.join(".mcp.json"), "{ not json");
    skill(&scratch.join(".claude/skills/notes"), "notes", "临时笔记。");

    // 会话记录。时间写成现在：只有近 30 天的算数。
    let now = Timestamp::now().0;
    w.claude_session(&demo, &now, &["harness", "deploy", "deploy"]);
    w.claude_session(&vendor, &now, &["harness"]);
    w.claude_session(&client, &now, &[]);
    w.claude_session(&scratch, &now, &[]);
    w.codex_session(&demo, &now);

    // 收录一项来源未知的全局 skill；存一个密钥。
    let k = w.kernel();
    k.apply(&k.plan_adopt_in("never", None, true).unwrap())
        .unwrap();
    w.kernel()
        .secret_set("github-token", &SecretValue::new(global))
        .unwrap();

    // 本地已改（软链一处、拷入仓库一处）。
    let helper = demo.join(".claude/skills/helper/SKILL.md");
    let text = fs::read_to_string(&helper).unwrap();
    write(&helper, &format!("{text}项目里加的一行。\n"));
    let copied = vendor.join(".agents/skills/harness/SKILL.md");
    let text = fs::read_to_string(&copied).unwrap();
    write(&copied, &format!("{text}项目里加的一行。\n"));

    // 来源有新版本。
    write(&repo.join("harness/scripts/run.sh"), "echo two\n");
    git(&repo, &["add", "-A"]);
    git(&repo, &["commit", "-q", "-m", "two"]);
    w.kernel().check_upstream().unwrap();
    w.kernel()
}

/// 设置文件坏了：应用按只读打开。
fn broken_settings(w: &World) -> Kernel {
    skill(&w.home.join(".claude/skills/deploy"), "deploy", "发版。");
    let demo = w.root("demo");
    write(&demo.join("AGENTS.md"), "# demo\n");
    w.onboard(
        &demo,
        "[project]\ntargets = [\"claude-code\", \"codex\"]\nmode = \"link\"\n",
        SyncMode::Link,
    );
    skill(&demo.join(".claude/skills/loose"), "loose", "手装的。");
    w.claude_session(&demo, &Timestamp::now().0, &["deploy"]);
    w.write(".fangcun/settings.toml", "read-only = maybe\n");
    w.prepare(Kernel::open_home_configured(w.fangcun(), false).unwrap())
}

/// 登记过的项目目录没了。
fn missing_project(w: &World) -> Kernel {
    let manifest = "[project]\ntargets = [\"claude-code\"]\nmode = \"link\"\n";
    let kept = w.root("kept");
    write(&kept.join("AGENTS.md"), "# kept\n");
    w.onboard(&kept, manifest, SyncMode::Link);
    let gone = w.root("gone");
    w.onboard(&gone, manifest, SyncMode::Link);
    fs::remove_dir_all(&gone).unwrap();
    w.kernel()
}

// ───────────── 查询 ─────────────

fn entry<T: Serialize>(command: &str, args: Value, result: fangcun_core::Result<T>) -> Value {
    match result {
        Ok(value) => json!({ "command": command, "args": args, "result": value }),
        Err(error) => json!({
            "command": command,
            "args": args,
            "error": fangcun_core::error::ErrorPayload::from(&error),
        }),
    }
}

/// 界面用到的全部只读查询。命令名和参数名照 `apps/desktop/src/ipc/commands.ts`。
fn capture(k: &Kernel) -> Vec<Value> {
    let mut calls = Vec::new();
    let none = Value::Null;
    // 和应用启动一样，先记下本地改动。
    if k.access() == Access::ReadWrite {
        calls.push(entry(
            "recheck_project",
            json!({ "projectRoot": null }),
            k.recheck_project(None),
        ));
    }
    let checkup = k.doctor().unwrap();
    let report = serde_json::to_value(&checkup).unwrap();
    calls.push(entry("checkup", none.clone(), Ok(checkup)));
    let tools = k.tools();
    let full: Vec<ToolId> = tools
        .iter()
        .filter(|t| t.support == fangcun_core::adapter::SupportLevel::Full)
        .map(|t| t.id.clone())
        .collect();
    calls.push(entry("tools", none.clone(), Ok(tools)));
    calls.push(entry("overview", none.clone(), k.overview()));
    let projects = k.projects().unwrap();
    calls.push(entry("projects", none.clone(), Ok(&projects)));
    calls.push(entry("settings", none.clone(), k.settings()));
    calls.push(entry(
        "settings_issue",
        none.clone(),
        Ok(k.settings_issue().map(ToString::to_string)),
    ));
    calls.push(entry(
        "last_upstream_check",
        none.clone(),
        k.last_upstream_check(),
    ));
    calls.push(entry("upstream_errors", none.clone(), k.upstream_errors()));
    calls.push(entry("secrets", none.clone(), k.secrets()));
    calls.push(entry("local_sources", none.clone(), k.local_sources()));
    calls.push(entry(
        "library_overview",
        none.clone(),
        k.library_overview(),
    ));
    calls.push(entry(
        "search_assets",
        json!({ "query": "", "market": false }),
        k.search_assets("", false),
    ));
    for tool in &full {
        calls.push(entry(
            "global_overview",
            json!({ "tool": tool }),
            k.global_overview(tool),
        ));
    }

    let mut secret_findings: BTreeSet<String> = report["findings"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|f| f["category"] == "secret")
        .map(|f| f["id"].as_str().unwrap().to_owned())
        .collect();
    let mut observed: BTreeSet<(String, String)> = BTreeSet::new();
    let ids: Vec<&str> = projects.iter().map(|p| p.id.0.as_str()).collect();
    calls.push(entry(
        "unregistered_targets",
        json!({ "targets": ids }),
        k.unregistered_targets(&ids.iter().map(PathBuf::from).collect::<Vec<_>>()),
    ));
    for project in &projects {
        let id = project.id.0.clone();
        let root = PathBuf::from(&id);
        let args = json!({ "projectRoot": id });
        calls.push(entry(
            "suggest_mode",
            args.clone(),
            Ok(k.suggest_mode(&root)),
        ));
        calls.push(entry("manifest_view", args.clone(), k.manifest_view(&root)));
        calls.push(entry("history", args, k.history(&root)));
        let filter = RecordFilter {
            kind: None,
            project: Some(ProjectId(id.clone())),
        };
        calls.push(entry(
            "activity",
            json!({ "filter": filter }),
            k.log(&filter),
        ));
        for tool in &full {
            let context = k.effective_context(&root, tool);
            if let Ok(context) = &context {
                for item in context.items.iter().filter(|i| i.has_plaintext_secret) {
                    secret_findings.insert(format!("secret:mcp:{id}:{}", item.name));
                }
                for item in &context.observed {
                    observed.insert((item.location.clone(), id.clone()));
                }
                for item in context.items.iter().filter(|i| i.state.is_some()) {
                    calls.push(entry(
                        "why",
                        json!({ "projectRoot": id, "asset": item.name }),
                        k.why(Some(&root), &item.name),
                    ));
                }
            }
            calls.push(entry(
                "effective_context",
                json!({ "projectRoot": id, "tool": tool }),
                context,
            ));
        }
    }
    for finding in &secret_findings {
        calls.push(entry(
            "secret_finding_status",
            json!({ "findingId": finding }),
            k.secret_finding_status(finding),
        ));
    }
    for (path, root) in &observed {
        calls.push(entry(
            "inspect_observed",
            json!({ "path": path, "projectRoot": root }),
            k.inspect_observed(Some(Path::new(root)), Path::new(path)),
        ));
    }
    // 放最后：前面的查询可能记下新的活动。
    let all = RecordFilter::default();
    calls.push(entry("activity", json!({ "filter": all }), k.log(&all)));
    // 同一个查询只留一份（`why` 在几个工具下会重复问）。
    let mut seen = BTreeSet::new();
    calls.retain(|c| seen.insert(format!("{} {}", c["command"], c["args"])));
    calls
}

// ───────────── 归一 ─────────────

/// 把随机器、随时间变的部分换成固定值：活动记录编号、临时目录、由目录算出的编号、时间。
fn normalize(w: &World, k: &Kernel, mut text: String) -> String {
    // 记录编号里有时间和进程号。按写入顺序重新编号。
    let records = k.log(&RecordFilter::default()).unwrap();
    for (n, record) in records.iter().rev().enumerate() {
        text = text.replace(
            &format!("\"{}\"", record.id),
            &format!("\"record-{}\"", n + 1),
        );
    }
    // 发现编号、台账和快照的目录名里有路径的哈希。路径换掉后哈希也要跟着换。
    let base = w.base.display().to_string();
    let home = w.home.display().to_string();
    let shown = |path: &str| path.replace(&home, SHOWN_HOME).replace(&base, SHOWN_BASE);
    let mut paths = vec![w.home.join("code/gone")];
    walk(&w.base, &mut paths);
    let hashes: Vec<(String, String)> = paths
        .iter()
        .map(|path| {
            let real = path.display().to_string();
            (
                hash_bytes(real.as_bytes()).0,
                hash_bytes(shown(&real).as_bytes()).0,
            )
        })
        .collect();
    for len in [16, 7] {
        for (real, fixed) in &hashes {
            text = text.replace(&real[..len], &fixed[..len]);
        }
    }
    normalize_days(&normalize_times(&shown(&text)))
}

/// 目录下的全部路径，软链不往里走。
fn walk(dir: &Path, into: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(dir).into_iter().flatten() {
        let entry = entry.unwrap();
        into.push(entry.path());
        if entry.file_type().unwrap().is_dir() {
            walk(&entry.path(), into);
        }
    }
}

/// `2026-12-01T08:09:10Z` 这种时间都换成固定值。
fn normalize_times(text: &str) -> String {
    const SHAPE: &[u8] = b"0000-00-00T00:00:00Z";
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        let matches = bytes.len() - at >= SHAPE.len()
            && SHAPE.iter().zip(&bytes[at..]).all(|(shape, b)| {
                if *shape == b'0' {
                    b.is_ascii_digit()
                } else {
                    shape == b
                }
            });
        if matches {
            out.extend_from_slice(SHOWN_TIME.as_bytes());
            at += SHAPE.len();
        } else {
            out.push(bytes[at]);
            at += 1;
        }
    }
    String::from_utf8(out).unwrap()
}

/// 整个值就是 `"12-20"` 这种月日的（版本的收录日期）也换成固定值，否则过一天就过期。
fn normalize_days(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('"') {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        let day = rest.as_bytes().get(..7).is_some_and(|b| {
            b[3] == b'-' && b[6] == b'"' && [1, 2, 4, 5].iter().all(|i| b[*i].is_ascii_digit())
        });
        if day {
            out.push_str(&format!("\"{}\"", &SHOWN_TIME[5..10]));
            rest = &rest[7..];
        } else {
            out.push('"');
            rest = &rest[1..];
        }
    }
    out.push_str(rest);
    out
}

#[test]
fn snapshots_do_not_depend_on_the_day_they_are_made() {
    let line = |day: &str| format!("{{\"note\": \"{day}\", \"id\": \"a-12-23\", \"n\": \"1-2\"}}");
    assert_eq!(normalize_days(&line("12-23")), line("12-20"));
    assert_eq!(normalize_days(&line("01-05")), line("12-20"));
}

fn check_clean(name: &str, w: &World, text: &str) {
    for (n, secret) in FAKE_SECRETS.iter().enumerate() {
        // 只报第几个，不打印值。
        assert!(!text.contains(secret), "{name} 里出现了第 {n} 个假密钥");
    }
    for leak in [
        w.base.display().to_string(),
        env!("CARGO_MANIFEST_DIR").to_owned(),
        "/private/var".to_owned(),
        "/var/folders".to_owned(),
    ] {
        assert!(!text.contains(&leak), "{name} 里有本机路径 {leak}");
    }
}
