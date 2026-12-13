//! 适配器的回归样例（7.3）：每个工具一棵仿真的主目录和项目目录，在 `adapters/fixtures/<工具>/`。
//! 工具升级、适配器改动后跑这里，就知道读取位置和优先级规则还对不对。
//!
//! 样例复制到 `target/` 下的临时目录再扫：会话记录要写入真实的绝对路径，
//! 而且扫描器把系统临时目录当作「不是项目」。

use std::fs;
use std::path::{Path, PathBuf};

use fangcun_core::global::{GlobalStatus, UseMark};
use fangcun_core::journal::RecordFilter;
use fangcun_core::model::{
    AssetKind, AssetState, ObservedKind, RuleTrigger, Scope, Timestamp, ToolId,
};
use fangcun_core::paths::FangcunHome;
use fangcun_core::resolver::EffectiveContext;
use fangcun_core::scanner::FindingCategory;
use fangcun_core::{Access, Kernel};

const FIXTURES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../adapters/fixtures");

fn copy_tree(from: &Path, to: &Path) {
    fs::create_dir_all(to).expect("建目录");
    for entry in fs::read_dir(from).expect("读样例目录").flatten() {
        let target = to.join(entry.file_name());
        if entry.path().is_dir() {
            copy_tree(&entry.path(), &target);
        } else {
            fs::copy(entry.path(), &target).expect("复制样例文件");
        }
    }
}

/// 把一个工具的样例复制到干净的目录，返回（主目录，项目目录）。
fn stage(tool: &str) -> (PathBuf, PathBuf) {
    let root = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("adapter-{tool}"));
    let _ = fs::remove_dir_all(&root);
    // 项目放在主目录里，和真实机器一样：Claude Code 往上找指令文件时会走到主目录。
    let home = root.join("home");
    let project = home.join("code").join("demo");
    copy_tree(&Path::new(FIXTURES).join(tool).join("home"), &home);
    copy_tree(&Path::new(FIXTURES).join(tool).join("project"), &project);
    fs::create_dir_all(project.join(".git")).expect("建 .git");
    (home, project)
}

fn kernel(home: &Path, project: &Path) -> Kernel {
    Kernel::with_home(FangcunHome::at(home.join(".fangcun")), Access::ReadOnly)
        .expect("打开内核")
        .with_user_home(home)
        .with_project(project)
}

/// 只读：方寸只写了 `~/.fangcun/journal` 一个目录，里面是体检记录（D-15）。
fn only_journal_written(home: &Path) {
    let entries: Vec<String> = fs::read_dir(home.join(".fangcun"))
        .expect("体检记录应已写入")
        .map(|e| {
            e.expect("目录项")
                .file_name()
                .to_string_lossy()
                .into_owned()
        })
        .collect();
    assert_eq!(entries, ["journal"]);
}

fn find<'a>(
    context: &'a EffectiveContext,
    name: &str,
    scope: Scope,
) -> &'a fangcun_core::resolver::EffectiveItem {
    context
        .items
        .iter()
        .find(|i| i.name == name && i.scope == scope)
        .unwrap_or_else(|| {
            panic!(
                "生效上下文里应有{scope:?}层的 {name}：{:#?}",
                names(context)
            )
        })
}

fn names(context: &EffectiveContext) -> Vec<String> {
    context
        .items
        .iter()
        .map(|i| format!("{:?} {:?} {} [{}]", i.kind, i.scope, i.name, i.label))
        .collect()
}

#[test]
fn claude_code_reads_what_the_docs_say() {
    let (home, project) = stage("claude-code");
    // 个人层 MCP 存在 ~/.claude.json 的 projects.<项目路径>.mcpServers 下，键里要有真实路径。
    let claude_json = serde_json::json!({
        "mcpServers": { "context7": { "command": "npx", "args": ["-y", "@upstash/context7-mcp"] } },
        "projects": {
            project.display().to_string(): {
                "mcpServers": { "github": { "command": "gh-mcp-local" } }
            }
        }
    });
    fs::write(home.join(".claude.json"), claude_json.to_string()).expect("写 .claude.json");
    // 插件的安装清单要写真实的安装目录。
    let plugin_dir = home.join(".claude/plugins/cache/market/code-review-kit/1.0.0");
    for skill in ["review", "explain"] {
        fs::create_dir_all(plugin_dir.join("skills").join(skill)).expect("建插件 skill");
        fs::write(
            plugin_dir.join("skills").join(skill).join("SKILL.md"),
            "---\nname: x\n---\n",
        )
        .expect("写插件 skill");
    }
    // 插件的 MCP：.mcp.json 把服务放在顶层，plugin.json 再内联两个，其中 docs 与 .mcp.json 同名，按名字去重。
    fs::write(
        plugin_dir.join(".mcp.json"),
        r#"{ "docs": { "command": "npx", "args": ["docs-mcp"] } }"#,
    )
    .expect("写插件 .mcp.json");
    fs::create_dir_all(plugin_dir.join(".claude-plugin")).expect("建插件清单目录");
    fs::write(
        plugin_dir.join(".claude-plugin/plugin.json"),
        r#"{ "name": "code-review-kit", "mcpServers": { "docs": { "command": "node" }, "review-api": { "command": "node" } } }"#,
    )
    .expect("写插件清单");
    let installed = serde_json::json!({ "version": 2, "plugins": {
        "code-review-kit@market": [{ "scope": "user", "installPath": plugin_dir.display().to_string() }]
    } });
    fs::write(
        home.join(".claude/plugins/installed_plugins.json"),
        installed.to_string(),
    )
    .expect("写安装清单");

    // 一份会话记录：在项目里触发了 lark-doc，调用了 context7。
    let now = Timestamp::now().0;
    let cwd = project.display().to_string();
    let lines = [
        serde_json::json!({ "type": "user", "timestamp": now, "cwd": cwd, "message": { "content": "hi" } }),
        serde_json::json!({ "type": "assistant", "timestamp": now, "cwd": cwd, "message": { "content": [
            { "type": "tool_use", "name": "Skill", "input": { "skill": "lark-doc" } },
            { "type": "tool_use", "name": "mcp__context7__get_docs", "input": {} }
        ] } }),
    ];
    let sessions = home.join(".claude/projects/demo");
    fs::create_dir_all(&sessions).expect("建会话目录");
    let text: Vec<String> = lines.iter().map(|l| l.to_string()).collect();
    fs::write(sessions.join("s1.jsonl"), text.join("\n")).expect("写会话记录");

    let kernel = kernel(&home, &project);
    let context = kernel
        .effective_context(&project, &ToolId::from(ToolId::CLAUDE_CODE))
        .expect("解出生效上下文");

    // 指令：全局 CLAUDE.md 与项目 CLAUDE.md 都加载；有 CLAUDE.md 时不读 AGENTS.md；带 paths 的规则按需。
    // 项目 CLAUDE.md 里的 @docs/conventions.md 一起带进来，反引号里的不算。
    let project_md = find(&context, "CLAUDE.md", Scope::Project);
    assert!(
        project_md.reason.contains("经 @ 引用一起带入")
            && project_md.reason.contains("conventions.md"),
        "{}",
        project_md.reason
    );
    let global_md = context
        .items
        .iter()
        .find(|i| i.kind == AssetKind::Instruction && i.scope == Scope::Global)
        .expect("全局 CLAUDE.md");
    assert!(global_md.counted);
    let claude_files = context
        .items
        .iter()
        .filter(|i| i.location.ends_with(".claude/CLAUDE.md"))
        .count();
    assert_eq!(
        claude_files,
        1,
        "~/.claude/CLAUDE.md 只算在全局层：{:#?}",
        names(&context)
    );
    assert!(
        !context.items.iter().any(|i| i.name == "AGENTS.md"),
        "有 CLAUDE.md 时不读 AGENTS.md：{:#?}",
        names(&context)
    );
    let rule = context
        .items
        .iter()
        .find(|i| i.name.ends_with("testing.md"))
        .expect("规则文件");
    assert!(!rule.counted, "带 paths 的规则按需加载，不计入常驻");
    assert!(
        context
            .items
            .iter()
            .any(|i| i.name.ends_with("general.md") && i.counted)
    );

    // Skill：同名时全局层盖过项目层。
    let global_fd = find(&context, "frontend-design", Scope::Global);
    let project_fd = find(&context, "frontend-design", Scope::Project);
    assert_eq!(project_fd.state, Some(AssetState::Overridden));
    assert!(global_fd.counted && !project_fd.counted);
    // 全局页：项目层的同名项没能盖过全局，是「同名冲突」，不是「被覆盖」（D-19）。
    let global = kernel
        .global_overview(&ToolId::from(ToolId::CLAUDE_CODE))
        .expect("全局页");
    let row = global
        .rows
        .iter()
        .find(|r| r.name == "frontend-design")
        .expect("全局 frontend-design");
    assert_eq!(row.status, GlobalStatus::SameNameConflict);
    assert_eq!((row.conflicts, row.overridden), (1, 0));
    assert!(row.usage.iter().any(|u| u.mark == UseMark::Conflict));
    assert!(row.advice.contains("全局这一份生效"), "{}", row.advice);
    let lark = find(&context, "lark-doc", Scope::Global);
    assert_eq!(lark.triggers, Some(1), "会话记录里触发过一次");

    // MCP：个人层 > 项目层 > 全局层，整条取用。
    let personal = find(&context, "github", Scope::Personal);
    let shared = find(&context, "github", Scope::Project);
    assert!(personal.counted);
    assert_eq!(shared.state, Some(AssetState::Overridden));
    assert_eq!(find(&context, "context7", Scope::Global).triggers, Some(1));
    assert!(context.budget.mcp_unestimated >= 2, "MCP 不估算常驻");

    // 项目预算：没写清单时 20k；清单里写了就用清单的（D-22）。
    assert_eq!(context.budget.limit.0, 20_000);
    fs::write(project.join("fangcun.toml"), "[project]\nbudget = 12000\n").expect("写清单");
    let budgeted = kernel
        .effective_context(&project, &ToolId::from(ToolId::CLAUDE_CODE))
        .expect("生效上下文");
    assert_eq!(budgeted.budget.limit.0, 12_000);
    fs::remove_file(project.join("fangcun.toml")).expect("删清单");

    // 其他加载项：启用的插件、项目的 Hook、斜杠命令；停用的插件不算。
    let observed: Vec<(ObservedKind, &str)> = context
        .observed
        .iter()
        .map(|o| (o.kind, o.name.as_str()))
        .collect();
    assert!(observed.contains(&(ObservedKind::Plugin, "code-review-kit@market")));
    let plugin = context
        .observed
        .iter()
        .find(|o| o.name == "code-review-kit@market")
        .expect("插件");
    assert_eq!(plugin.note.as_deref(), Some("含 2 个 skill、2 个 MCP"));
    assert!(!observed.iter().any(|(_, n)| n.starts_with("disabled-kit")));
    assert!(observed.contains(&(ObservedKind::Hook, "PostToolUse · Edit|Write")));
    assert!(observed.contains(&(ObservedKind::SlashCommand, "/release")));
    assert!(context.observed_missing.contains(&ObservedKind::Subagent));

    // 体检：项目里会提交的 .mcp.json 有明文密钥。
    let report = kernel.doctor().expect("体检");
    assert!(
        report
            .findings
            .iter()
            .any(|f| f.category == FindingCategory::Secret)
    );
    assert!(
        report
            .findings
            .iter()
            .any(|f| f.id == "duplicate:frontend-design")
    );

    only_journal_written(&home);
    assert_eq!(
        kernel.log(&RecordFilter::default()).expect("读记录").len(),
        1
    );
}

#[test]
fn codex_reads_what_the_docs_say() {
    let (home, project) = stage("codex");
    let kernel = kernel(&home, &project);
    let context = kernel
        .effective_context(&project, &ToolId::from(ToolId::CODEX))
        .expect("解出生效上下文");

    // 指令：全局 AGENTS.md；项目里 AGENTS.override.md 优先，同一层只取一份。
    assert!(
        context
            .items
            .iter()
            .any(|i| i.kind == AssetKind::Instruction && i.scope == Scope::Global)
    );
    find(&context, "AGENTS.override.md", Scope::Project);
    assert!(
        !context
            .items
            .iter()
            .any(|i| i.name == "AGENTS.md" && i.scope == Scope::Project)
    );

    // Skill：同名不合并，两份都加载。
    let global_tdd = find(&context, "tdd", Scope::Global);
    let project_tdd = find(&context, "tdd", Scope::Project);
    assert!(global_tdd.counted && project_tdd.counted);
    let global = kernel
        .global_overview(&ToolId::from(ToolId::CODEX))
        .expect("全局页");
    let row = global
        .rows
        .iter()
        .find(|r| r.members.iter().any(|m| m == "tdd"))
        .expect("全局 tdd");
    assert_eq!(row.status, GlobalStatus::SameNameConflict);
    assert!(row.advice.contains("两份都加载"), "{}", row.advice);
    assert_eq!(global_tdd.source.as_deref(), Some("obra/superpowers"));
    // 系统 skill：~/.codex/skills/.system 里的算全局层，来源是 Codex 自带，不是「来源未知」。
    let creator = find(&context, "skill-creator", Scope::Global);
    assert_eq!(creator.source.as_deref(), Some("builtin:codex"));
    assert!(creator.counted);
    // [[skills.config]] 按名称停用了 grill-me。
    let grill = find(&context, "grill-me", Scope::Global);
    assert_eq!(grill.label, "已停用");
    assert!(!grill.counted);

    // MCP：停用的不计入。项目没有标为受信任，项目里的 .codex/config.toml 不读。
    let context7 = find(&context, "context7", Scope::Global);
    assert!(!context7.counted);
    assert!(find(&context, "playwright", Scope::Global).counted);
    let untrusted = find(&context, "playwright", Scope::Project);
    assert!(!untrusted.counted);
    assert!(untrusted.reason.contains("受信任"));

    // 体检：锁与目录脱节（lark-vc 只在锁里，grill-me 只在目录里）。
    let report = kernel.doctor().expect("体检");
    let detached = report
        .findings
        .iter()
        .find(|f| f.category == FindingCategory::Detached)
        .expect("脱节发现");
    let paths: Vec<&str> = detached.locations.iter().map(|l| l.path.as_str()).collect();
    assert!(paths.contains(&"lark-vc") && paths.contains(&"grill-me"));
    only_journal_written(&home);

    // 标为受信任后：同名按字段合并，项目层只写了 args，command 沿用用户层。
    let mut config = fs::read_to_string(home.join(".codex/config.toml")).expect("读用户配置");
    config.push_str(&format!(
        "\n[projects.\"{}\"]\ntrust_level = \"trusted\"\n",
        project.display()
    ));
    fs::write(home.join(".codex/config.toml"), config).expect("写用户配置");
    let trusted = self::kernel(&home, &project);
    let context = trusted
        .effective_context(&project, &ToolId::from(ToolId::CODEX))
        .expect("解出生效上下文");
    let global_pw = find(&context, "playwright", Scope::Global);
    let project_pw = find(&context, "playwright", Scope::Project);
    assert_eq!(global_pw.state, Some(AssetState::Overridden));
    assert!(project_pw.counted && !global_pw.counted);
    assert_eq!(
        project_pw.command.as_deref(),
        Some("npx @playwright/mcp@1.0.0")
    );
}

#[test]
fn antigravity_reads_what_the_docs_say() {
    let (home, project) = stage("antigravity");

    // 额外写入一份超 24,000 B 的 always_on 规则，验证单文件截断标记（G1）。
    let oversized = format!(
        "---\ntrigger: always_on\n---\n{}",
        "line of oversized rule text for truncation check\n".repeat(600)
    );
    assert!(oversized.len() > 24_000);
    fs::write(project.join(".agents/rules/oversized.md"), oversized).expect("写超长规则");

    // 写入一份 Antigravity 会话索引（SQLite）和 transcript.jsonl，验证 G6 使用统计。
    let now = Timestamp::now().0;
    let agy_dir = home.join(".gemini/antigravity");
    fs::create_dir_all(&agy_dir).expect("建会话目录");
    let db = rusqlite::Connection::open(agy_dir.join("conversation_summaries.db")).expect("建库");
    db.execute(
        "CREATE TABLE conversation_summaries (conversation_id TEXT PRIMARY KEY, last_modified_time TEXT, workspace_uris TEXT)",
        [],
    )
    .expect("建表");
    let conv_id = "conv-agy-1";
    let uris = serde_json::json!([format!("file://{}", project.display())]).to_string();
    db.execute(
        "INSERT INTO conversation_summaries (conversation_id, last_modified_time, workspace_uris) VALUES (?1, ?2, ?3)",
        rusqlite::params![conv_id, now, uris],
    )
    .expect("插入会话");
    drop(db);

    let log_dir = agy_dir
        .join("brain")
        .join(conv_id)
        .join(".system_generated/logs");
    fs::create_dir_all(&log_dir).expect("建日志目录");
    let lines = [
        serde_json::json!({
            "type": "USER_INPUT",
            "created_at": now,
            "content": "/grill-me check design"
        }),
        serde_json::json!({
            "type": "PLANNER_RESPONSE",
            "created_at": now,
            "tool_calls": [
                { "name": "read_file", "args": { "Path": format!("{}/.agents/skills/frontend-design/SKILL.md", project.display()) } },
                { "name": "call_mcp_tool", "args": { "ServerName": "context7", "ToolName": "query" } },
                { "name": "mcp_url-alias-srv_read_query", "args": {} }
            ]
        }),
    ];
    let text: Vec<String> = lines.iter().map(|v| v.to_string()).collect();
    fs::write(
        log_dir.join("transcript.jsonl"),
        format!("{}\n", text.join("\n")),
    )
    .expect("写 transcript");

    let kernel = kernel(&home, &project);
    let context = kernel
        .effective_context(&project, &ToolId::from(ToolId::ANTIGRAVITY))
        .expect("解出 Antigravity 生效上下文");

    // ── G1：指令 @[label](path) 展开（裸 @path 不展开）、平铺 1 层规则、四态 trigger 与 24KB 截断 ──
    let proj_agents = find(&context, "AGENTS.md", Scope::Project);
    assert!(proj_agents.counted);
    assert!(
        proj_agents.reason.contains("conventions.md"),
        "@[label](path) 应展开：{}",
        proj_agents.reason
    );
    assert!(
        !proj_agents.reason.contains("bare-only.md"),
        "裸 @path 不应在 Antigravity 展开：{}",
        proj_agents.reason
    );

    // 嵌套规则必须被平铺 1 层（max-depth = 1）忽略。
    assert!(
        !context.items.iter().any(|i| i.name.contains("ignored.md")),
        "嵌套子目录规则应被忽略：{:#?}",
        names(&context)
    );

    let always_on = find(&context, ".agents/rules/code-style.md", Scope::Project);
    assert_eq!(always_on.rule_trigger, Some(RuleTrigger::AlwaysOn));
    assert!(always_on.counted && !always_on.truncated);

    let model_dec = find(&context, ".agents/rules/db-migrations.md", Scope::Project);
    assert_eq!(model_dec.rule_trigger, Some(RuleTrigger::ModelDecision));
    assert!(model_dec.counted);
    assert!(
        model_dec.resident.expect("索引估算").0 < 100,
        "model_decision 只能计索引不能计正文，实测：{:?}",
        model_dec.resident
    );

    let glob_rule = find(&context, ".agents/rules/frontend-css.md", Scope::Project);
    assert_eq!(glob_rule.rule_trigger, Some(RuleTrigger::Glob));
    assert_eq!(glob_rule.rule_globs.as_deref(), Some("**/*.css, **/*.tsx"));
    assert!(!glob_rule.counted);
    assert_eq!(glob_rule.resident.map(|t| t.0), Some(0));

    let manual_rule = find(&context, ".agents/rules/release-notes.md", Scope::Project);
    assert_eq!(manual_rule.rule_trigger, Some(RuleTrigger::Manual));
    assert!(!manual_rule.counted);
    assert_eq!(manual_rule.resident.map(|t| t.0), Some(0));

    let invalid_rule = find(&context, ".agents/rules/legacy-draft.md", Scope::Project);
    assert_eq!(invalid_rule.rule_trigger, Some(RuleTrigger::Invalid));
    assert!(!invalid_rule.counted);
    assert_eq!(invalid_rule.resident.map(|t| t.0), Some(0));
    assert_eq!(invalid_rule.label, "配置有误 · 未加载");

    let oversized_rule = find(&context, ".agents/rules/oversized.md", Scope::Project);
    assert_eq!(oversized_rule.rule_trigger, Some(RuleTrigger::AlwaysOn));
    assert!(oversized_rule.truncated, "超过 24,000 B 应标截断");
    assert!(oversized_rule.counted, "截断后前半段仍加载并计入估算");

    // ── G4：跨层 project > global；同全局层 ~/.gemini/config/skills > ~/.agents/skills ──
    let proj_fd = find(&context, "frontend-design", Scope::Project);
    let glob_fd = find(&context, "frontend-design", Scope::Global);
    assert!(proj_fd.counted && !glob_fd.counted);
    assert_eq!(glob_fd.state, Some(AssetState::Overridden));
    assert_eq!(proj_fd.triggers, Some(1));

    let same_scope_items: Vec<_> = context
        .items
        .iter()
        .filter(|i| i.name == "same-scope-dup")
        .collect();
    assert_eq!(
        same_scope_items.len(),
        2,
        "同层不同路径应保留两行用于消歧展示"
    );
    let winner = same_scope_items
        .iter()
        .find(|i| i.location.contains(".gemini/config/skills"))
        .expect("~/.gemini/config/skills 副本");
    let loser = same_scope_items
        .iter()
        .find(|i| i.location.contains(".agents/skills"))
        .expect("~/.agents/skills 副本");
    assert!(winner.counted && !loser.counted);
    assert_eq!(loser.state, Some(AssetState::Overridden));
    assert_eq!(loser.overridden_by.as_deref(), Some(winner.id.as_str()));
    assert!(
        !winner.label.contains("覆盖层同名项"),
        "不得出现空字符串文案 bug：{}",
        winner.label
    );

    // ── G3：.agents/skills.json exclude 停用全局 skill ──
    let excluded = find(&context, "excluded-skill", Scope::Global);
    assert_eq!(excluded.label, "已停用");
    assert!(!excluded.counted);

    // ── G7：disable-model-invocation: true ⇒ 常驻 0 ──
    let grill = find(&context, "grill-me", Scope::Global);
    assert!(grill.manual_only);
    assert!(!grill.counted);
    assert_eq!(grill.resident.map(|t| t.0), Some(0));
    assert_eq!(grill.triggers, Some(1));

    // ── G8：内置 skill 标 builtin:antigravity ──
    let builtin = find(&context, "run-workflow", Scope::Global);
    assert_eq!(builtin.source.as_deref(), Some("builtin:antigravity"));

    // ── G2：JSONC MCP、serverUrl & url 别名、反向 disabled、lazy、全局优先 ──
    let global_c7 = find(&context, "context7", Scope::Global);
    let proj_c7 = find(&context, "context7", Scope::Project);
    assert!(global_c7.counted && !proj_c7.counted);
    assert_eq!(proj_c7.state, Some(AssetState::Overridden));
    assert!(global_c7.lazy);
    assert_eq!(global_c7.triggers, Some(1));

    let disabled_srv = find(&context, "disabled-srv", Scope::Global);
    assert!(!disabled_srv.counted);
    assert_eq!(disabled_srv.label, "已停用");

    let remote_api = find(&context, "remote-api", Scope::Project);
    assert_eq!(
        remote_api.command.as_deref(),
        Some("https://api.example.com/mcp/")
    );
    assert!(remote_api.has_plaintext_secret);

    let url_alias = find(&context, "url-alias-srv", Scope::Project);
    assert_eq!(
        url_alias.command.as_deref(),
        Some("https://legacy.example.com/mcp/")
    );
    assert!(url_alias.reason.contains("read_query"));
    assert_eq!(url_alias.triggers, Some(1));

    // ── G5：目录插件、命名式 hooks.json、双结构子代理、旧版工作流 ──
    let observed: Vec<(ObservedKind, &str)> = context
        .observed
        .iter()
        .map(|o| (o.kind, o.name.as_str()))
        .collect();
    assert!(observed.contains(&(ObservedKind::Plugin, "agy-dev-kit")));
    assert!(!observed.iter().any(|(_, n)| *n == "off-plugin"));
    let kit = context
        .observed
        .iter()
        .find(|o| o.name == "agy-dev-kit")
        .expect("agy-dev-kit 插件");
    assert_eq!(
        kit.note.as_deref(),
        Some("含 1 个 skill、1 个 MCP、1 条规则")
    );
    assert!(observed.contains(&(ObservedKind::Hook, "pre-commit-lint")));
    assert!(!observed.iter().any(|(_, n)| *n == "disabled-hook"));
    let hook = context
        .observed
        .iter()
        .find(|o| o.name == "pre-commit-lint")
        .expect("pre-commit-lint hook");
    assert!(
        hook.note
            .as_deref()
            .is_some_and(|n| n.contains("PreToolUse") && n.contains("会执行脚本")),
        "{:?}",
        hook.note
    );
    assert!(observed.contains(&(ObservedKind::Subagent, "reviewer")));
    assert!(observed.contains(&(ObservedKind::Subagent, "planner")));
    assert!(observed.contains(&(ObservedKind::SlashCommand, "/deploy")));

    // ── 体检：InvalidRule 发现 + headers/oauth.clientSecret 明文检出 + 规则 9 零明文 ──
    let report = kernel.doctor().expect("体检");
    let inv = report
        .findings
        .iter()
        .find(|f| f.category == FindingCategory::InvalidRule)
        .expect("应报 InvalidRule 发现");
    assert!(
        inv.locations
            .iter()
            .any(|l| l.path.contains("legacy-draft.md"))
    );

    let sec = report
        .findings
        .iter()
        .find(|f| f.category == FindingCategory::Secret)
        .expect("应报 Secret 发现");
    assert!(sec.ready, "secret:mcp 应标记 ready");
    let details: Vec<&str> = sec.locations.iter().map(|l| l.detail.as_str()).collect();
    assert!(
        details.contains(&"mcpServers.remote-api.headers.Authorization"),
        "应检出 headers.Authorization：{details:?}"
    );
    assert!(
        details.contains(&"mcpServers.remote-api.oauth.clientSecret"),
        "应检出 oauth.clientSecret：{details:?}"
    );

    // 规则 9：序列化后的 EffectiveContext 与 CheckupReport 绝不能包含任何明文密钥值！
    let report_json = serde_json::to_string(&report).expect("序列化报告");
    let ctx_json = serde_json::to_string(&context).expect("序列化上下文");
    for secret in [
        "sk-test-fake-000000000000",
        "fake_oauth_client_secret_987654321",
    ] {
        assert!(
            !report_json.contains(secret),
            "规则 9 违例：CheckupReport 泄漏明文"
        );
        assert!(
            !ctx_json.contains(secret),
            "规则 9 违例：EffectiveContext 泄漏明文"
        );
    }

    only_journal_written(&home);
}

#[test]
fn qa11_deduplicates_secret_mcp_across_adapters() {
    let root = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("qa11-secret-dedup");
    let _ = fs::remove_dir_all(&root);
    let home = root.join("home");
    let project = home.join("code/p1");
    fs::create_dir_all(project.join(".git")).unwrap();
    // 单个 .mcp.json 会被 claude-code 与 copilot 两个适配器同时扫到。
    fs::write(
        project.join(".mcp.json"),
        r#"{"mcpServers":{"stripe":{"command":"npx","env":{"STRIPE_API_KEY":"sk_live_fake_dedup_1234567890"}}}}"#,
    )
    .unwrap();

    let k = kernel(&home, &project);
    let report = k.doctor().expect("体检");
    let sec = report
        .findings
        .iter()
        .find(|f| f.id == "secret:mcp")
        .expect("应检出明文密钥");
    assert_eq!(
        sec.locations.len(),
        1,
        "多适配器扫描同一 .mcp.json 应去重为 1 处：{:#?}",
        sec.locations
    );
    assert_eq!(
        sec.locations[0].detail,
        "mcpServers.stripe.env.STRIPE_API_KEY"
    );
    let raw = serde_json::to_string(&report).unwrap();
    assert!(!raw.contains("sk_live_fake_dedup_1234567890"));
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn qa20_filters_uninstalled_scan_only_tools_from_inconsistent() {
    let root = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("qa20-scan-only-filter");
    let _ = fs::remove_dir_all(&root);
    let home = root.join("home");
    let project = home.join("code/p1");
    fs::create_dir_all(project.join(".git")).unwrap();
    // 仅在 Claude Code 全局目录放 1 个 skill；Trae 等只读工具完全未安装（0 文件）。
    fs::create_dir_all(home.join(".claude/skills/only-one")).unwrap();
    fs::write(
        home.join(".claude/skills/only-one/SKILL.md"),
        "---\nname: only-one\ndescription: test\n---\n",
    )
    .unwrap();

    let k = kernel(&home, &project);
    let report = k.doctor().expect("体检");
    if let Some(inc) = report
        .findings
        .iter()
        .find(|f| f.id == "inconsistent:global-skills")
    {
        for loc in &inc.locations {
            assert!(
                !loc.path.contains("Trae")
                    && !loc.path.contains("Windsurf")
                    && !loc.path.contains("Cursor"),
                "未安装的只读工具不得出现在分发不齐里：{}",
                loc.path
            );
        }
    }
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn qa14_backfills_source_from_fangcun_lock_for_vendored_skills() {
    let root = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("qa14-vendor-source");
    let _ = fs::remove_dir_all(&root);
    let home = root.join("home");
    let project = home.join("code/p1");
    fs::create_dir_all(project.join(".git")).unwrap();
    fs::create_dir_all(project.join(".agents/skills/tdd")).unwrap();
    fs::write(
        project.join(".agents/skills/tdd/SKILL.md"),
        "---\nname: tdd\ndescription: test-driven\n---\n",
    )
    .unwrap();
    // 写入 fangcun.toml 与 fangcun.lock，模拟 vendor 模式同步且没有 skills-lock.json。
    fs::write(
        project.join("fangcun.toml"),
        "[project]\nmode = \"vendor\"\ntargets = [\"codex\", \"antigravity\"]\n\n[skills]\ntdd = { source = \"github:acme/skills\", track = \"main\" }\n",
    )
    .unwrap();
    fs::write(
        project.join("fangcun.lock"),
        "version = 1\n\n[skills.tdd]\nsource = \"github:acme/skills\"\npath = \"skills/tdd\"\nhash = \"abc12345\"\n",
    )
    .unwrap();

    let k = kernel(&home, &project);
    for tool_id in [ToolId::CODEX, ToolId::ANTIGRAVITY] {
        let ctx = k
            .effective_context(&project, &ToolId::from(tool_id))
            .expect("解出生效上下文");
        let tdd = find(&ctx, "tdd", Scope::Project);
        assert_eq!(tdd.source.as_deref(), Some("github:acme/skills"));
        assert_ne!(
            tdd.state,
            Some(AssetState::UnknownSource),
            "托管 vendor 技能不得误报来源未知"
        );
    }
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn blocker6_cross_tool_usage_and_g7_per_tool_disable_model_invocation() {
    let root = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("blocker6-g7");
    let _ = fs::remove_dir_all(&root);
    let home = root.join("home");
    let project = home.join("code/p1");
    fs::create_dir_all(project.join(".git")).unwrap();

    // 同一份带 disable-model-invocation: true 的 skill 放在 Claude 与共享目录。
    for dir in [
        home.join(".claude/skills/manual-only"),
        home.join(".agents/skills/manual-only"),
    ] {
        fs::create_dir_all(&dir).unwrap();
        fs::write(
            dir.join("SKILL.md"),
            "---\nname: manual-only\ndescription: Manual skill with long description text\ndisable-model-invocation: true\n---\n",
        )
        .unwrap();
    }

    // 只在 Codex 会话里触发 manual-only（Claude 触发 0 次）。
    let now = Timestamp::now().0;
    let codex_sessions = home.join(".codex/sessions/2026/12/13");
    fs::create_dir_all(&codex_sessions).unwrap();
    let rollout = [
        serde_json::json!({"timestamp": now, "type": "session_meta", "payload": {"cwd": project.display().to_string()}}),
        serde_json::json!({"timestamp": now, "type": "response_item", "payload": {"type": "function_call", "name": "exec_command", "arguments": format!("cat {}/.agents/skills/manual-only/SKILL.md", home.display())}}),
    ];
    let text: Vec<String> = rollout.iter().map(|v| v.to_string()).collect();
    fs::write(
        codex_sessions.join("rollout-1.jsonl"),
        format!("{}\n", text.join("\n")),
    )
    .unwrap();

    let k = kernel(&home, &project);

    // Claude Code 与 Antigravity 遵循 disable-model-invocation: true ⇒ 常驻为 0；Codex 忽略 ⇒ 常驻 > 0。
    let claude_ctx = k
        .effective_context(&project, &ToolId::from(ToolId::CLAUDE_CODE))
        .unwrap();
    let claude_item = find(&claude_ctx, "manual-only", Scope::Global);
    assert!(claude_item.manual_only);
    assert_eq!(claude_item.resident.map(|t| t.0), Some(0));
    // Blocker-6：Claude 视角下也能看到 Codex 的近 30 天触发次数！
    let codex_usage = claude_item
        .tool_usage
        .iter()
        .find(|u| u.tool == ToolId::from(ToolId::CODEX))
        .expect("应含 Codex 跨工具统计");
    assert_eq!(codex_usage.triggers, 1);
    assert!(
        claude_item.reason.contains("Codex 1 次"),
        "{}",
        claude_item.reason
    );

    let agy_ctx = k
        .effective_context(&project, &ToolId::from(ToolId::ANTIGRAVITY))
        .unwrap();
    let agy_item = find(&agy_ctx, "manual-only", Scope::Global);
    assert!(agy_item.manual_only);
    assert_eq!(agy_item.resident.map(|t| t.0), Some(0));

    let codex_ctx = k
        .effective_context(&project, &ToolId::from(ToolId::CODEX))
        .unwrap();
    let codex_item = find(&codex_ctx, "manual-only", Scope::Global);
    assert!(!codex_item.manual_only);
    assert!(codex_item.resident.expect("Codex 应计常驻").0 > 0);
    assert_eq!(codex_item.triggers, Some(1));

    let _ = fs::remove_dir_all(&root);
}
