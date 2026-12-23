//! W2-B 内核小包：生效上下文的结构化字段、共享目录提醒、冲突弹窗写入的回滚、不能迁的密钥原因。

mod w1c_common;

use std::fs;
use std::path::Path;

use fangcun_core::Kernel;
use fangcun_core::global::GlobalItemRef;
use fangcun_core::journal::RecordFilter;
use fangcun_core::kernel::GlobalRemoveScope;
use fangcun_core::manifest::ManifestEdit;
use fangcun_core::materializer::ChangePlan;
use fangcun_core::model::{AssetKind, SyncMode, ToolId};
use serde_json::Value;
use w1c_common::*;

const BOTH: &str = "\"claude-code\", \"codex\"";

fn items(k: &Kernel, root: &Path, tool: &str) -> Vec<Value> {
    let context = k.effective_context(root, &ToolId::from(tool)).unwrap();
    serde_json::to_value(context).unwrap()["items"]
        .as_array()
        .unwrap()
        .clone()
}

fn named<'a>(items: &'a [Value], name: &str, scope: &str) -> &'a Value {
    items
        .iter()
        .find(|i| i["name"] == name && i["scope"] == scope)
        .unwrap_or_else(|| panic!("没有 {name}（{scope}）：{items:#?}"))
}

/// 本地来源 `mine`，里面一个 skill `harness`，已提交。返回提交号。
fn local_source(f: &Fixture, k: &Kernel) -> String {
    let mine = f.base.join("mine");
    skill(&mine.join("harness"), "harness", "line one");
    git(&mine, &["init", "-q", "-b", "main"]);
    git(&mine, &["add", "-A"]);
    git(&mine, &["commit", "-q", "-m", "one"]);
    k.add_local_source("mine", &mine).unwrap();
    let out = std::process::Command::new("git")
        .arg("-C")
        .arg(&mine)
        .args(["rev-parse", "HEAD"])
        .output()
        .unwrap();
    String::from_utf8_lossy(&out.stdout).trim().to_owned()
}

#[test]
fn items_say_whether_they_are_in_the_library_and_what_is_locked() {
    let f = Fixture::new("w2b-fields");
    let root = f.project("demo", BOTH, SyncMode::Link);
    let k = f.kernel(&[&root]);
    let commit = local_source(&f, &k);
    write(
        &root.join("fangcun.toml"),
        "[project]\ntargets = [\"claude-code\", \"codex\"]\nmode = \"link\"\n\n\
         [skills]\nharness = { source = \"local:mine\", track = \"main\" }\n",
    );
    k.apply(&k.plan_lock(&root).unwrap()).unwrap();
    k.apply(&k.plan_sync(&root).unwrap()).unwrap();
    skill(&root.join(".claude/skills/loose"), "loose", "手装的");
    skill(&f.home.join(".claude/skills/glob"), "glob", "全局手装");
    let k = f.kernel(&[&root]);

    let found = items(&k, &root, "claude-code");
    let managed = named(&found, "harness", "project");
    assert_eq!(managed["inLibrary"], true, "{managed:#}");
    assert_eq!(managed["lockedCommit"], commit.as_str(), "{managed:#}");
    assert_eq!(managed["track"], "main", "{managed:#}");
    assert!(managed.get("pin").is_none(), "{managed:#}");

    let loose = named(&found, "loose", "project");
    assert_eq!(loose["inLibrary"], false, "{loose:#}");
    assert!(
        loose.get("lockedCommit").is_none_or(Value::is_null),
        "{loose:#}"
    );
    assert!(loose.get("track").is_none_or(Value::is_null), "{loose:#}");
    let glob = named(&found, "glob", "global");
    assert_eq!(glob["inLibrary"], false, "{glob:#}");
}

#[test]
fn items_carry_the_pinned_version_as_written() {
    let f = Fixture::new("w2b-pin");
    let root = f.project("demo", BOTH, SyncMode::Link);
    let k = f.kernel(&[&root]);
    let commit = local_source(&f, &k);
    write(
        &root.join("fangcun.toml"),
        &format!(
            "[project]\ntargets = [\"claude-code\", \"codex\"]\nmode = \"link\"\n\n\
             [skills]\nharness = {{ source = \"local:mine\", pin = \"{commit}\" }}\n"
        ),
    );
    k.apply(&k.plan_lock(&root).unwrap()).unwrap();
    k.apply(&k.plan_sync(&root).unwrap()).unwrap();

    let found = items(&f.kernel(&[&root]), &root, "claude-code");
    let managed = named(&found, "harness", "project");
    assert_eq!(managed["pin"], commit.as_str(), "{managed:#}");
    assert!(managed.get("track").is_none(), "{managed:#}");
}

#[test]
fn adopted_copies_report_in_library_whether_linked_or_kept() {
    for (name, mode) in [("link", SyncMode::Link), ("vendor", SyncMode::Vendor)] {
        let f = Fixture::new(&format!("w2b-adopted-{name}"));
        let root = f.project("demo", "\"claude-code\"", mode);
        skill(&root.join(".claude/skills/kept"), "kept", "body");
        let k = f.kernel(&[&root]);
        k.apply(&k.plan_adopt_in("kept", Some(&root), false).unwrap())
            .unwrap();
        let k = f.kernel(&[&root]);
        let found = items(&k, &root, "claude-code");
        let item = named(&found, "kept", "project");
        assert_eq!(item["inLibrary"], true, "{name} {item:#}");
        // 和原来界面解析的那句话是同一个结论。
        assert!(
            item["reason"].as_str().unwrap().contains("已收录进资产库"),
            "{name} {item:#}"
        );
    }
}

fn warnings(plan: &ChangePlan) -> Vec<&str> {
    plan.notes
        .iter()
        .map(|n| n.text.as_str())
        .filter(|t| t.starts_with("共享目录警告"))
        .collect()
}

fn skill_ref(name: &str) -> GlobalItemRef {
    GlobalItemRef {
        kind: Some(AssetKind::Skill),
        name: name.to_owned(),
    }
}

#[test]
fn removing_from_every_tool_still_warns_about_the_shared_directory() {
    let f = Fixture::new("w2b-shared");
    let root = f.project("demo", BOTH, SyncMode::Link);
    skill(&f.home.join(".agents/skills/wide"), "wide", "body");
    let k = f.kernel(&[&root]);

    let all = k
        .plan_adopt_and_remove_global(GlobalRemoveScope::AllFullTools, &[skill_ref("wide")])
        .unwrap();
    assert!(!all.blocked, "{:?}", all.notes);
    let shared = warnings(&all);
    assert_eq!(shared.len(), 1, "{:?}", all.notes);
    assert!(
        shared[0].contains("Codex") && shared[0].contains("Antigravity"),
        "{shared:?}"
    );
    // Claude Code 不读这个目录；全选时不能只说没选中的工具会失去。
    assert!(!shared[0].contains("Claude Code"), "{shared:?}");
    assert!(shared[0].contains("移出后，这些工具都将失去"), "{shared:?}");

    // 下沉要资产库里有来源。
    let mine = f.base.join("mine");
    skill(&mine.join("wide"), "wide", "body");
    k.add_local_source("mine", &mine).unwrap();
    k.apply(&k.plan_adopt_in("wide", None, true).unwrap())
        .unwrap();
    k.bind_asset_source("wide", AssetKind::Skill, "local:mine")
        .unwrap();
    let k = f.kernel(&[&root]);
    let demote = k
        .plan_demote_global(&["wide".to_owned()], std::slice::from_ref(&root))
        .unwrap();
    assert_eq!(warnings(&demote).len(), 1, "{:?}", demote.notes);

    let single = k
        .plan_adopt_and_remove_global(
            GlobalRemoveScope::SingleTool {
                tool: ToolId::from("codex"),
            },
            &[skill_ref("wide")],
        )
        .unwrap();
    assert_eq!(warnings(&single).len(), 1, "{:?}", single.notes);
}

#[test]
fn a_directory_only_one_tool_reads_gets_no_shared_warning() {
    let f = Fixture::new("w2b-unshared");
    f.project("demo", BOTH, SyncMode::Link);
    skill(&f.home.join(".gemini/config/skills/other"), "other", "body");
    let k = f.kernel(&[]);
    let plan = k
        .plan_adopt_and_remove_global(GlobalRemoveScope::AllFullTools, &[skill_ref("other")])
        .unwrap();
    assert!(warnings(&plan).is_empty(), "{:?}", plan.notes);
}

/// 全部工具一起移出时，只被读它的工具列出来：`~/.claude/skills` 只有 Claude Code（和
/// opencode）读，不能把 Codex、Antigravity 也算进去。
#[test]
fn the_shared_warning_only_names_tools_that_read_the_directory() {
    let f = Fixture::new("w2b-readers");
    f.project("demo", BOTH, SyncMode::Link);
    skill(&f.home.join(".claude/skills/solo"), "solo", "body");
    let k = f.kernel(&[]);
    let plan = k
        .plan_adopt_and_remove_global(GlobalRemoveScope::AllFullTools, &[skill_ref("solo")])
        .unwrap();
    let shared = warnings(&plan);
    assert_eq!(shared.len(), 1, "{:?}", plan.notes);
    assert!(
        !shared[0].contains("Codex") && !shared[0].contains("Antigravity"),
        "{shared:?}"
    );
}

/// 冲突弹窗的三条写入路径：应用后拿到的记录编号都能出回滚计划。
#[test]
fn every_conflict_dialog_write_can_be_rolled_back_by_its_record_id() {
    let f = Fixture::new("w2b-conflict");
    let root = f.project("demo", "\"claude-code\"", SyncMode::Link);
    let other = f.project("other", "\"claude-code\"", SyncMode::Link);
    let k = f.kernel(&[&root, &other]);
    local_source(&f, &k);
    write(
        &root.join("fangcun.toml"),
        "[project]\ntargets = [\"claude-code\"]\nmode = \"link\"\n\n\
         [skills]\nharness = { source = \"local:mine\" }\n",
    );
    k.apply(&k.plan_lock(&root).unwrap()).unwrap();
    k.apply(&k.plan_sync(&root).unwrap()).unwrap();
    skill(&f.home.join(".claude/skills/harness"), "harness", "全局版");
    let roots: [&Path; 2] = [&root, &other];

    let undo = |k: &Kernel, plan: ChangePlan| {
        let applied = k.apply(&plan).unwrap();
        let back = k.plan_rollback_record(&applied.record).unwrap();
        assert!(!back.blocked, "{:?}", back.notes);
        k.apply(&back).unwrap();
    };

    let k = f.kernel(&roots);
    undo(
        &k,
        k.plan_sync_with(
            &root,
            &[ManifestEdit::Remove {
                kind: AssetKind::Skill,
                name: "harness".to_owned(),
            }],
        )
        .unwrap(),
    );
    let k = f.kernel(&roots);
    undo(
        &k,
        k.plan_demote_global(&["harness".to_owned()], std::slice::from_ref(&other))
            .unwrap(),
    );
    let k = f.kernel(&roots);
    undo(
        &k,
        k.plan_adopt_and_remove_global(GlobalRemoveScope::AllFullTools, &[skill_ref("harness")])
            .unwrap(),
    );
    assert!(f.home.join(".claude/skills/harness/SKILL.md").is_file());
}

#[test]
fn plaintext_that_cannot_be_migrated_says_why() {
    let f = Fixture::new("w2b-secretwhy");
    let root = f.project("demo", "\"claude-code\"", SyncMode::Link);
    let server = |name: &str| {
        format!(
            r#"{{"mcpServers":{{"{name}":{{"command":"x","env":{{"API_KEY":"sk-test-0123456789abcdefghij"}}}}}}}}"#
        )
    };
    write(&root.join(".mcp.json"), &server("local"));
    write(&root.join(".gitignore"), ".mcp.json\n");
    write(&f.home.join(".claude.json"), &server("everywhere"));
    let k = f.kernel(&[&root]);

    let found = items(&k, &root, "claude-code");
    let ignored = named(&found, "local", "project");
    assert_eq!(ignored["hasPlaintextSecret"], true);
    assert_eq!(ignored["secretBlocked"], "git-ignored", "{ignored:#}");
    let global = named(&found, "everywhere", "global");
    assert_eq!(global["secretBlocked"], "global-layer", "{global:#}");
    // 原因和内核拒绝迁移时的结论一致。
    let error = k
        .plan_secret_migrate(&format!("secret:mcp:{}:local", root.display()), &[])
        .unwrap_err();
    assert!(error.to_string().contains("不提交的文件"), "{error}");

    fs::remove_file(root.join(".gitignore")).unwrap();
    let k = f.kernel(&[&root]);
    let tracked = items(&k, &root, "claude-code");
    let item = named(&tracked, "local", "project");
    assert!(
        item.get("secretBlocked").is_none_or(Value::is_null),
        "{item:#}"
    );
}

/// 资产库里同名的 Skill 和 MCP：指定种类就装那一项；不指定时仍然取 Skill。
#[test]
fn plan_add_takes_the_kind_to_tell_same_named_assets_apart() {
    let f = Fixture::new("w2b-kind");
    let root = f.project("demo", "\"claude-code\"", SyncMode::Link);
    write(
        &f.home.join(".claude.json"),
        r#"{"mcpServers":{"dup":{"command":"dup-server"}}}"#,
    );
    let k = f.kernel(&[&root]);
    // 先只有 MCP 时收录一次，再放同名 skill。
    k.apply(&k.plan_adopt("dup").unwrap()).unwrap();
    let mine = f.base.join("mine");
    skill(&mine.join("dup"), "dup", "skill body");
    k.add_local_source("mine", &mine).unwrap();
    skill(&f.home.join(".claude/skills/dup"), "dup", "skill body");
    let k = f.kernel(&[&root]);
    k.apply(&k.plan_adopt("dup").unwrap()).unwrap();
    k.bind_asset_source("dup", AssetKind::Skill, "local:mine")
        .unwrap();
    let k = f.kernel(&[&root]);

    let manifest = |plan: ChangePlan| {
        k.apply(&plan).unwrap();
        let text = read(&root.join("fangcun.toml"));
        let back = k.history(&root).unwrap();
        assert!(!back.is_empty());
        text
    };
    let by_default = k.plan_add(&root, "dup").unwrap();
    assert!(
        by_default
            .changes
            .iter()
            .any(|c| c.path.to_string_lossy().contains(".claude/skills/dup")),
        "{:?}",
        by_default.changes
    );
    let text = manifest(k.plan_add_kind(&root, "dup", Some(AssetKind::Mcp)).unwrap());
    assert!(text.contains("[mcp]") || text.contains("[mcp."), "{text}");
    assert!(
        !text.contains("[skills]") || !text.contains("dup = { source"),
        "{text}"
    );
    // 命令行的 `fangcun add` 只收名称、同名时取 Skill：加 MCP 的这一条给不出同样的命令。
    let last = || k.log(&RecordFilter::default()).unwrap()[0].command.clone();
    assert_eq!(last(), None);
    k.apply(
        &k.plan_add_kind(&root, "dup", Some(AssetKind::Skill))
            .unwrap(),
    )
    .unwrap();
    assert_eq!(last().as_deref(), Some("fangcun add dup"));

    // 指定了种类但没有那一种时报错，不拿另一种顶替。
    let error = k
        .plan_add_kind(&root, "local:mine@dup", Some(AssetKind::Mcp))
        .unwrap_err();
    assert!(error.to_string().contains("MCP"), "{error}");
    let error = k
        .plan_add_kind(&root, "dup", Some(AssetKind::Instruction))
        .unwrap_err();
    assert!(error.to_string().contains("指令文件"), "{error}");
}
