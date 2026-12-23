//! Redesign B 安全底座与 P0/P1 回归测试套件：
//! 覆盖规则 9 零明文序列化、QA-01..QA-07、QA-16、§6.1 #7/#9/#11/#12/#13/#14/#15、
//! 以及 Antigravity Guard B/C/D。全部测试严格隔离在临时目录并使用 `MemoryStore`，不碰真实环境。

use std::collections::BTreeMap;
use std::fs;
use std::os::unix::fs::symlink;
use std::path::Path;
use std::sync::Arc;

use super::{TDD_DECL, fixture, git, kernel, lock_and_sync, manifest, tree, write};
use crate::Error;
use crate::global::{GlobalItemRef, GlobalStatus};
use crate::journal::{RecordFilter, RecordKind};
use crate::kernel::{Access, CustomMcpInput, GlobalRemoveScope, Kernel, SecretRefOverride};
use crate::manifest::ManifestEdit;
use crate::materializer::drift::DriftChoice;
use crate::model::{AssetKind, AssetState, NoteTone, SyncMode, ToolId};
use crate::secrets::{MemoryStore, SecretStore, SecretValue};
use crate::watcher::KernelEvent;

fn claude() -> ToolId {
    ToolId(ToolId::CLAUDE_CODE.to_owned())
}

fn codex() -> ToolId {
    ToolId(ToolId::CODEX.to_owned())
}

fn agy() -> ToolId {
    ToolId(ToolId::ANTIGRAVITY.to_owned())
}

fn item(name: &str) -> GlobalItemRef {
    GlobalItemRef {
        kind: None,
        name: name.to_owned(),
    }
}

/// QA-01（`verify-abc` 回归测试）：
/// 入库项目里 `harness` 有未处理的本地修改、`tdd` 有上游更新（含脚本变更）。
/// 单独升级 `tdd` 时，绝不静默覆写 `harness`，保留磁盘改动并产出 `PlanNote::warning`，
/// 升级完成后 `overview.pending == 1`、`projects()` 仍显 `Drifted`。
#[test]
fn qa01_single_asset_upgrade_never_overwrites_other_drifted_asset() {
    let f = fixture("qa01-verify-abc");
    let work = f.base.join("work");
    let bare = f.base.join("github/acme/skills.git");
    write(
        &work.join("skills/harness/SKILL.md"),
        "---\nname: harness\n---\nharness-v1\n",
    );
    git(&work, &["add", "-A"]);
    git(&work, &["commit", "-q", "-m", "add-harness"]);
    git(&work, &["push", "-q", bare.to_str().unwrap(), "main"]);

    let k = kernel(&f);
    let decls =
        format!("{TDD_DECL}\nharness = {{ source = \"github:acme/skills\", track = \"main\" }}\n");
    lock_and_sync(&k, &f, &manifest("vendor", &decls, false));

    // 用户本地修改了 harness，尚未处理。
    let harness_md = f.proj.join(".agents/skills/harness/SKILL.md");
    let precious = "---\nname: harness\n---\nPRECIOUS_UNSAVED_USER_EDIT_IN_HARNESS\n";
    write(&harness_md, precious);

    // 上游更新了 tdd（含脚本变更）。
    write(
        &work.join("skills/tdd/SKILL.md"),
        "---\nname: tdd\n---\nv2\n",
    );
    write(&work.join("skills/tdd/scripts/run.sh"), "echo v2-script\n");
    git(&work, &["commit", "-q", "-am", "tdd-v2"]);
    git(&work, &["push", "-q", bare.to_str().unwrap(), "main"]);

    let report = k.check_upstream().unwrap();
    assert!(report.items.iter().any(|i| i.asset == "tdd" && i.scripts));

    // 仅升级 tdd。
    let plan = k
        .plan_sync_with(
            &f.proj,
            &[ManifestEdit::Upgrade {
                asset: "tdd".to_owned(),
                projects: Vec::new(),
            }],
        )
        .unwrap();
    assert!(!plan.blocked, "{:?}", plan.notes);
    assert!(
        plan.notes
            .iter()
            .any(|n| n.tone == NoteTone::Warning && n.text.contains("harness")),
        "应发出保护 harness 的 warning：{:?}",
        plan.notes
    );
    k.apply(&plan).unwrap();

    // tdd 已升级，harness 的未保存本地修改 100% 完好！
    assert_eq!(
        fs::read_to_string(f.proj.join(".agents/skills/tdd/SKILL.md")).unwrap(),
        "---\nname: tdd\n---\nv2\n"
    );
    assert_eq!(
        fs::read_to_string(&harness_md).unwrap(),
        precious,
        "harness 本地修改绝不可被升级 tdd 静默覆写"
    );
    assert_eq!(k.overview().unwrap().pending, 1);
    let proj = k
        .projects()
        .unwrap()
        .into_iter()
        .find(|p| p.name == "proj")
        .unwrap();
    assert_eq!(proj.state, Some(AssetState::Drifted));
    assert_eq!(proj.pending, 1);
}

/// QA-02（干跑零副作用）：
/// `plan_adopt`（skill 与 MCP）、`plan_finding("duplicate:*")`、`plan_drift(Promote)`、`plan_add`
/// 在调用 `apply` 之前，绝不往 `library/objects`、`index.sqlite` 或源仓库 `.git/objects` 落盘；
/// 调用 `apply` 后正常落盘生效。
#[test]
fn qa02_dry_run_plans_have_zero_disk_side_effects() {
    let f = fixture("qa02-dry-run");
    let store = Arc::new(MemoryStore::default());
    let k = kernel(&f).with_secret_store(store);

    // 准备全局重复 skill（harness）与全局本地 MCP（sqlite）。
    let body = "---\nname: harness\n---\nsame\n";
    write(&f.user_home.join(".claude/skills/harness/SKILL.md"), body);
    write(&f.user_home.join(".agents/skills/harness/SKILL.md"), body);
    write(
        &f.user_home.join(".claude.json"),
        r#"{ "mcpServers": { "sqlite": { "command": "npx", "args": ["-y", "mcp-sqlite"] } } }"#,
    );

    // 1. 冷启动体检 + plan_adopt(skill) 与 plan_finding("duplicate:harness")：
    // 绝不创建 state/usage-cache.json、library/objects 或 index.sqlite（仅 journal/records.jsonl 按 D-15 记首次体检）。
    let objects_dir = f.home.library_dir().join("objects");
    let sqlite_file = f.home.library_dir().join("index.sqlite");
    let usage_cache_file = f.home.state_dir().join("usage-cache.json");
    assert!(!objects_dir.exists());

    let _ = k.doctor().unwrap();
    assert!(
        !usage_cache_file.exists(),
        "冷启动零点击体检绝不可在空 state 目录创建 usage-cache.json"
    );
    assert!(
        !objects_dir.exists(),
        "冷启动零点击体检绝不可创建 library/objects"
    );
    assert!(
        !sqlite_file.exists(),
        "冷启动零点击体检绝不可创建 index.sqlite"
    );

    let p_adopt_skill = k.plan_adopt("harness").unwrap();
    assert!(!p_adopt_skill.blocked);
    assert!(
        !objects_dir.exists() || fs::read_dir(&objects_dir).unwrap().next().is_none(),
        "plan_adopt(skill) 干跑不应写入 library/objects"
    );
    let lib = crate::library::Library::open(&f.home).unwrap();
    assert!(
        lib.entries().unwrap().is_empty(),
        "plan_adopt(skill) 干跑不应写入 index.sqlite"
    );

    let p_finding = k.plan_finding("duplicate:harness").unwrap();
    assert!(!p_finding.blocked);
    assert!(
        lib.entries().unwrap().is_empty(),
        "plan_finding(duplicate) 干跑不应写入 index.sqlite"
    );

    // 2. plan_adopt(mcp)：干跑后 index.sqlite 与 objects/ 仍为空。
    let p_adopt_mcp = k.plan_adopt("sqlite").unwrap();
    assert!(!p_adopt_mcp.blocked);
    assert!(
        lib.entries().unwrap().is_empty(),
        "plan_adopt(mcp) 干跑不应写入 index.sqlite"
    );

    // 真正 apply 后入库生效。
    k.apply(&p_adopt_skill).unwrap();
    assert!(!lib.entries().unwrap().is_empty());
    k.apply(&p_adopt_mcp).unwrap();
    assert!(
        lib.entries()
            .unwrap()
            .iter()
            .any(|e| e.name == "sqlite" && e.kind == AssetKind::Mcp)
    );

    // 3. plan_add（从远端 GitHub 裸仓库）：干跑不写 index.sqlite 与 library/objects。
    lock_and_sync(&k, &f, &manifest("link", "", false));
    let objects_before_add = tree(&objects_dir);
    let entries_before_add = lib.entries().unwrap().len();
    let p_add = k.plan_add(&f.proj, "acme/skills@tdd").unwrap();
    assert!(!p_add.blocked, "{:?}", p_add.notes);
    assert_eq!(
        tree(&objects_dir),
        objects_before_add,
        "plan_add 干跑不应写入 library/objects"
    );
    assert_eq!(
        lib.entries().unwrap().len(),
        entries_before_add,
        "plan_add 干跑不应写入 index.sqlite"
    );
    k.apply(&p_add).unwrap();
    assert!(f.proj.join(".agents/skills/tdd").exists());

    // 4. plan_drift(Promote)：干跑不写源仓库 `.git/objects`、不推进 HEAD、不写资产库。
    let mine = f.base.join("mine-src");
    fs::create_dir_all(&mine).unwrap();
    git(&mine, &["init", "-q", "-b", "main"]);
    git(&mine, &["config", "user.name", "Test"]);
    git(&mine, &["config", "user.email", "test@example.com"]);
    write(
        &mine.join("local-sk/SKILL.md"),
        "---\nname: local-sk\n---\nv1\n",
    );
    git(&mine, &["add", "-A"]);
    git(&mine, &["commit", "-q", "-m", "init"]);
    let head_before = git(&mine, &["rev-parse", "HEAD"]);
    k.add_local_source("mine", &mine).unwrap();
    let p_add_local = k.plan_add(&f.proj, "local:mine@local-sk").unwrap();
    k.apply(&p_add_local).unwrap();

    // 改坏链接正本触发漂移。
    write(
        &f.proj.join(".agents/skills/local-sk/SKILL.md"),
        "---\nname: local-sk\n---\nv2-edited\n",
    );
    let git_objects_before = tree(&mine.join(".git/objects"));
    let lib_objects_before = tree(&objects_dir);
    let entries_before_promo = lib.entries().unwrap().len();
    let _sqlite_exists = sqlite_file.is_file();

    let p_promo = k
        .plan_drift(&f.proj, "local-sk", DriftChoice::Promote)
        .unwrap();
    assert!(!p_promo.blocked, "{:?}", p_promo.notes);
    assert!(p_promo.irrevocable, "Promote 计划应标 irrevocable");
    assert_eq!(git(&mine, &["rev-parse", "HEAD"]), head_before);
    assert_eq!(
        tree(&mine.join(".git/objects")),
        git_objects_before,
        "Promote 干跑绝不可污染源仓库 .git/objects"
    );
    assert_eq!(
        tree(&objects_dir),
        lib_objects_before,
        "Promote 干跑绝不可写 library/objects"
    );
    assert_eq!(lib.entries().unwrap().len(), entries_before_promo);

    // apply 后提交生效，且 QA-03 禁止回滚并附 `git revert <sha>`。
    let applied_promo = k.apply(&p_promo).unwrap();
    let head_after = git(&mine, &["rev-parse", "HEAD"]);
    assert_ne!(head_after, head_before);

    let records = k.log(&RecordFilter::default()).unwrap();
    let rec = records
        .iter()
        .find(|r| r.id == applied_promo.record)
        .unwrap();
    assert!(
        rec.irrevocable_reason.is_some(),
        "Promote 记录应标明不可撤销原因"
    );
    let short_head = &head_after[..7];
    assert!(
        rec.revert_hint
            .as_deref()
            .is_some_and(|h| h.contains("revert") && h.contains(short_head)),
        "Promote 记录应附带 git revert {short_head}：{:?}",
        rec.revert_hint
    );
    let rb_err = k.plan_rollback_record(&applied_promo.record).unwrap_err();
    match rb_err {
        Error::Blocked(msg) => assert!(
            msg.contains("revert") && msg.contains(short_head),
            "Promote 回滚应被拦截并指引 git revert {short_head}：{msg}"
        ),
        other => panic!("期望 Blocked，得到 {other:?}"),
    }
}

/// QA-04（回滚预览不漏列修改文件）：
/// 入库模式升级修改已存在目录 `.agents/skills/tdd` 内的 `SKILL.md` 时，
/// 目录本身状态未变（仍是 `Dir`），回滚预览 MUST 显式列出 `SKILL.md`（不能被 `nested` 吞掉）。
#[test]
fn qa04_vendor_upgrade_rollback_preview_lists_modified_skill_md() {
    let f = fixture("qa04-rollback-nested");
    let work = f.base.join("work");
    let bare = f.base.join("github/acme/skills.git");
    let k = kernel(&f);
    lock_and_sync(&k, &f, &manifest("vendor", TDD_DECL, false));

    write(
        &work.join("skills/tdd/SKILL.md"),
        "---\nname: tdd\n---\nv2-changed\n",
    );
    git(&work, &["commit", "-q", "-am", "tdd-v2"]);
    git(&work, &["push", "-q", bare.to_str().unwrap(), "main"]);

    k.check_upstream().unwrap();
    let up = k
        .plan_sync_with(
            &f.proj,
            &[ManifestEdit::Upgrade {
                asset: "tdd".to_owned(),
                projects: Vec::new(),
            }],
        )
        .unwrap();
    let applied = k.apply(&up).unwrap();

    let rb = k.plan_rollback_record(&applied.record).unwrap();
    assert!(!rb.blocked, "{:?}", rb.notes);
    assert!(
        rb.changes
            .iter()
            .any(|c| c.path.to_string_lossy().ends_with("tdd/SKILL.md")),
        "回滚预览应显式列出 tdd/SKILL.md，不能被未变更父目录吞掉：{:?}",
        rb.changes
    );
    k.apply(&rb).unwrap();
    assert_eq!(
        fs::read_to_string(f.proj.join(".agents/skills/tdd/SKILL.md")).unwrap(),
        "---\nname: tdd\n---\nv1\n"
    );
}

/// QA-05（`apply` 后静默刷新 `Scan` 不多记 Checkup）+ QA-05 #5 + QA-06 + QA-07：
/// 覆盖：`apply` 后无需 `rescan()` 即可在 `projects`/`overview`/`effective_context`/`global_overview`
/// 立即看到最新磁盘真相且 `Checkup` 数量不增；`overview.library == library_overview.rows.len()`；
/// `library_overview` 含未收录全局本地 MCP、远程 URL MCP（`adoptable: false`）与全局指令。
#[test]
fn qa05_qa06_qa07_silent_refresh_real_counts_and_global_library_rows() {
    let f = fixture("qa05-06-07");
    let k = kernel(&f); // 默认 Trigger::Desktop

    // 准备全局未收录资产：skill、本地 stdio MCP、远程 URL MCP、全局指令。
    write(
        &f.user_home.join(".claude/skills/orphan-global/SKILL.md"),
        "---\nname: orphan-global\n---\nhello\n",
    );
    write(
        &f.user_home.join(".claude.json"),
        r#"{ "mcpServers": {
            "local-tool": { "command": "npx", "args": ["-y", "local-tool"] },
            "remote-saas": { "url": "https://mcp.example.com/sse" }
        } }"#,
    );
    write(
        &f.user_home.join(".claude/CLAUDE.md"),
        "# global claude rules\n",
    );

    // 首次体检记 1 条 Checkup。
    k.doctor().unwrap();
    let checkup_count = || {
        k.log(&RecordFilter::default())
            .unwrap()
            .into_iter()
            .filter(|r| r.kind == RecordKind::Checkup)
            .count()
    };
    assert_eq!(checkup_count(), 1);

    // QA-07：library_overview 纳入全局本地 MCP、远程 URL MCP（adoptable=false）与全局指令。
    let lib_view = k.library_overview().unwrap();
    let local_mcp = lib_view
        .rows
        .iter()
        .find(|r| r.name == "local-tool" && r.kind == AssetKind::Mcp)
        .expect("应包含未收录全局本地 MCP");
    assert!(local_mcp.adoptable);
    assert!(local_mcp.adopt_blocked.is_none());

    let remote_mcp = lib_view
        .rows
        .iter()
        .find(|r| r.name == "remote-saas" && r.kind == AssetKind::Mcp)
        .expect("应包含全局远程 URL MCP");
    assert!(!remote_mcp.adoptable);
    assert!(
        remote_mcp.adopt_blocked.is_some(),
        "远程 URL MCP 应标明不可收录原因"
    );

    assert!(
        lib_view
            .rows
            .iter()
            .any(|r| r.kind == AssetKind::Instruction),
        "应包含全局指令：{:?}",
        lib_view.rows
    );

    // QA-06：overview.library 严格等于 library_overview.rows.len()。
    let ov = k.overview().unwrap();
    assert_eq!(ov.library as usize, lib_view.rows.len());
    assert!(ov.library >= 4);

    // 收编 orphan-global 后不调 rescan()，全局视图立即可见且状态不再误判为 UnknownSource（QA-05 #5），
    // 且 Checkup 记录仍为 1 条！
    let adopt_plan = k.plan_adopt("orphan-global").unwrap();
    k.apply(&adopt_plan).unwrap();
    assert_eq!(checkup_count(), 1, "apply 后静默刷新绝不可多记 Checkup");

    let gov = k.global_overview(&claude()).unwrap();
    let row = gov.rows.iter().find(|r| r.name == "orphan-global").unwrap();
    assert!(row.in_library);
    assert_ne!(
        row.status,
        GlobalStatus::UnknownSource,
        "已收录的全局资产不应继续标为来源未知"
    );

    // 移出全局后不调 rescan()，全局视图立即消失且 Checkup 仍为 1！
    let rm_plan = k
        .plan_remove_global(Some(&claude()), &[item("orphan-global")])
        .unwrap();
    k.apply(&rm_plan).unwrap();
    assert_eq!(checkup_count(), 1);
    let gov_after = k.global_overview(&claude()).unwrap();
    assert!(
        !gov_after.rows.iter().any(|r| r.name == "orphan-global"),
        "全局移出后无需 rescan 应立即可见"
    );

    // 登记并添加资产、停用，均不增加 Checkup，且 projects() 反映真实 Synced 状态。
    lock_and_sync(&k, &f, &manifest("link", TDD_DECL, false));
    assert_eq!(checkup_count(), 1);
    let proj = k
        .projects()
        .unwrap()
        .into_iter()
        .find(|p| p.name == "proj")
        .unwrap();
    assert_eq!(proj.state, Some(AssetState::Synced));
    assert_eq!(proj.pending, 0);
}

/// QA-16（多资产 1:1 原子下沉）：
/// 一组 3 个已收录全局 skill 一次性下沉到 2 个已登记项目，入项目数量 == 移出全局数量，
/// 回滚整笔还原；未登记目标或未收录资产返回结构化前置错误。
#[test]
fn qa16_batch_demote_global_is_1_to_1_atomic_and_validates_preconditions() {
    let f = fixture("qa16-batch-demote");
    let proj2 = f.user_home.join("proj2");
    fs::create_dir_all(proj2.join(".git")).unwrap();
    let unregistered = f.user_home.join("unreg");
    fs::create_dir_all(unregistered.join(".git")).unwrap();

    // 造一个本地来源含 3 个 lark-* skill，并在全局部署 + 收录。
    let src_repo = f.base.join("lark-src");
    fs::create_dir_all(&src_repo).unwrap();
    git(&src_repo, &["init", "-q", "-b", "main"]);
    for name in ["lark-a", "lark-b", "lark-c"] {
        write(
            &src_repo.join(format!("{name}/SKILL.md")),
            &format!("---\nname: {name}\n---\nbody-{name}\n"),
        );
    }
    git(&src_repo, &["add", "-A"]);
    git(&src_repo, &["commit", "-q", "-m", "init"]);

    let k = kernel(&f);
    k.add_local_source("lark", &src_repo).unwrap();
    // 登记 proj 与 proj2。
    lock_and_sync(&k, &f, &manifest("link", "", false));
    let p_init2 = k.plan_init(&proj2, false, Some(SyncMode::Link)).unwrap();
    k.apply(&p_init2).unwrap();

    // 在全局放 3 个 skill，先重扫发现它们，再收录并绑定本地来源（打通 Item 11 + QA-16 全链路）。
    for name in ["lark-a", "lark-b", "lark-c"] {
        write(
            &f.user_home.join(format!(".claude/skills/{name}/SKILL.md")),
            &format!("---\nname: {name}\n---\nbody-{name}\n"),
        );
    }
    k.rescan().unwrap();
    for name in ["lark-a", "lark-b", "lark-c"] {
        let p = k.plan_adopt(name).unwrap();
        k.apply(&p).unwrap();
        k.bind_asset_source(name, AssetKind::Skill, "local:lark")
            .unwrap();
    }

    // 前置校验：未登记项目应报错。
    let err_unreg = k
        .plan_demote_global(&["lark-a".to_owned()], std::slice::from_ref(&unregistered))
        .unwrap_err();
    assert!(matches!(err_unreg, Error::NotFound(_) | Error::Blocked(_)));

    // 批量 3 项 1:1 原子下沉到 2 个项目。
    let assets = vec![
        "lark-a".to_owned(),
        "lark-b".to_owned(),
        "lark-c".to_owned(),
    ];
    let plan = k
        .plan_demote_global(&assets, &[f.proj.clone(), proj2.clone()])
        .unwrap();
    assert!(!plan.blocked, "{:?}", plan.notes);
    let applied = k.apply(&plan).unwrap();

    for name in &assets {
        assert!(
            !f.user_home.join(format!(".claude/skills/{name}")).exists(),
            "{name} 应已从全局移除"
        );
        for root in [&f.proj, &proj2] {
            assert!(root.join(format!(".agents/skills/{name}")).exists());
            let toml = fs::read_to_string(root.join("fangcun.toml")).unwrap();
            assert!(toml.contains(&format!("{name} =")), "{toml}");
        }
    }

    // 整笔回滚：3 项全部回到全局，2 个项目全部清空。
    let rb = k.plan_rollback_record(&applied.record).unwrap();
    assert!(!rb.blocked, "{:?}", rb.notes);
    k.apply(&rb).unwrap();
    for name in &assets {
        assert!(
            fs::symlink_metadata(f.user_home.join(format!(".claude/skills/{name}"))).is_ok(),
            "回滚后 {name} 应回到全局"
        );
        for root in [&f.proj, &proj2] {
            assert!(!root.join(format!(".agents/skills/{name}")).exists());
        }
    }
}

/// §6.1 #9 + Guard D：
/// - `plan_adopt_and_remove_global` 只备份全局单份（不动其他项目副本）；
/// - 移除 `~/.agents/skills/` 下共享目录资产时发出 Codex + Antigravity 跨工具强告警；
/// - 严禁移除 `builtin:` 内置 skill（Antigravity / Codex）。
#[test]
fn item9_and_guard_d_adopt_remove_global_shared_dir_warning_and_builtin_refusal() {
    let f = fixture("item9-guard-d");
    let k = kernel(&f);

    // 同名 skill 同时在全局 ~/.agents/skills/shared-sk（Codex & Antigravity 共享）与项目里存在。
    let body = "---\nname: shared-sk\n---\nshared\n";
    let global_shared = f.user_home.join(".agents/skills/shared-sk");
    let proj_copy = f.proj.join(".claude/skills/shared-sk");
    write(&global_shared.join("SKILL.md"), body);
    write(&proj_copy.join("SKILL.md"), body);
    // 外部工具（Cursor）软链指向待删全局目录，验证断链告警。
    let cursor_link = f.user_home.join(".cursor/skills/shared-sk");
    fs::create_dir_all(cursor_link.parent().unwrap()).unwrap();
    symlink(&global_shared, &cursor_link).unwrap();

    let plan = k
        .plan_adopt_and_remove_global(
            GlobalRemoveScope::SingleTool { tool: codex() },
            &[item("shared-sk")],
        )
        .unwrap();
    assert!(!plan.blocked, "{:?}", plan.notes);
    let note_texts: Vec<&str> = plan.notes.iter().map(|n| n.text.as_str()).collect();
    assert!(
        note_texts
            .iter()
            .any(|t| t.contains("Antigravity") && t.contains("共享")),
        "移除 ~/.agents/skills 下资产必须警告跨工具影响 Antigravity：{note_texts:?}"
    );
    assert!(
        note_texts
            .iter()
            .any(|t| t.contains("断链") || t.contains("软链")),
        "有外部软链指向待删全局目录时必须给出断链警告：{note_texts:?}"
    );

    k.apply(&plan).unwrap();
    assert!(!global_shared.exists(), "全局共享副本应已移除");
    assert!(
        proj_copy.is_dir()
            && !fs::symlink_metadata(&proj_copy)
                .unwrap()
                .file_type()
                .is_symlink(),
        "仅收编全局单份时，绝不可改写项目里的独立实体目录"
    );

    // Guard D：严禁移除 builtin:antigravity 或 builtin:codex 内置 skill。
    let agy_builtin = f
        .user_home
        .join(".gemini/antigravity/builtin/skills/agy-core/SKILL.md");
    write(&agy_builtin, "---\nname: agy-core\n---\nbuiltin\n");
    k.rescan().unwrap();
    let err = k
        .plan_remove_global(Some(&agy()), &[item("agy-core")])
        .unwrap_err();
    assert!(
        matches!(err, Error::Blocked(_)),
        "builtin:antigravity 必须被拒绝移除：{err:?}"
    );
}

/// §6.1 #11 + #12 + #7：
/// - `add_local_source` 拒绝 `/`、`$HOME`、`~/.ssh`、`/etc`、`~/.fangcun`；
/// - `ManifestEdit::SetMode` / `SetTargets` 保留注释并正常落盘；
/// - `plan_unregister_project` 写入 `[[ignored]]` 防止 `rescan()`/`register_found()` 扫回诈尸；
/// - `watch_specs` 包含 `fangcun.toml`/`fangcun.lock` 且 `refresh_drift_paths` 派发 `ManifestChanged`。
#[test]
fn item7_item11_item12_local_sources_manifest_edits_unregister_ignored_and_watcher() {
    let f = fixture("item7-11-12");
    let k = kernel(&f);

    // Item 11：拒绝危险路径。
    let ssh_dir = f.user_home.join(".ssh");
    fs::create_dir_all(&ssh_dir).unwrap();
    for bad in [
        Path::new("/"),
        f.user_home.as_path(),
        ssh_dir.as_path(),
        f.home.root(),
    ] {
        assert!(
            k.add_local_source("bad", bad).is_err(),
            "应拒绝危险本地来源目录：{}",
            bad.display()
        );
    }
    let valid_src = f.user_home.join("my-skills");
    fs::create_dir_all(&valid_src).unwrap();
    let added = k.add_local_source("my-skills", &valid_src).unwrap();
    assert_eq!(added.name, "my-skills");
    assert!(
        k.local_sources()
            .unwrap()
            .iter()
            .any(|s| s.name == "my-skills")
    );

    // Item 12：SetMode + SetTargets + watch_specs + ManifestChanged。
    lock_and_sync(&k, &f, &manifest("link", TDD_DECL, false));
    let specs = k.watch_specs();
    assert!(
        specs.iter().any(|s| s.path == f.proj && !s.recursive),
        "watch_specs 应以非递归方式监听项目根目录以捕获 fangcun.toml/fangcun.lock 原子保存：{specs:?}"
    );
    let paths = k.watch_paths();
    assert!(paths.iter().any(|p| p == &f.proj.join("fangcun.toml")));
    assert!(paths.iter().any(|p| p == &f.proj.join("fangcun.lock")));

    let edit_plan = k
        .plan_sync_with(
            &f.proj,
            &[
                ManifestEdit::SetMode {
                    mode: SyncMode::Vendor,
                },
                ManifestEdit::SetTargets {
                    targets: vec![claude(), codex(), agy()],
                },
            ],
        )
        .unwrap();
    assert!(!edit_plan.blocked, "{:?}", edit_plan.notes);
    k.apply(&edit_plan).unwrap();
    let text = fs::read_to_string(f.proj.join("fangcun.toml")).unwrap();
    assert!(
        text.contains("mode    = \"vendor\"") || text.contains("mode = \"vendor\""),
        "{text}"
    );
    assert!(text.contains("\"antigravity\""), "{text}");

    // Item 7：外部编辑 fangcun.toml 时 refresh_drift_paths 派发 ManifestChanged。
    let events = k
        .refresh_drift_paths(&[f.proj.join("fangcun.toml")])
        .unwrap();
    assert!(
        events
            .iter()
            .any(|e| matches!(e, KernelEvent::ManifestChanged { .. })),
        "修改 fangcun.toml 应派发 ManifestChanged：{events:?}"
    );

    // Item 12：取消接入写入 [[ignored]]，不删项目文件，rescan() 绝不扫回诈尸！
    let unreg_plan = k.plan_unregister_project(&f.proj).unwrap();
    assert!(!unreg_plan.blocked);
    k.apply(&unreg_plan).unwrap();
    assert!(
        f.proj.join("fangcun.toml").is_file(),
        "取消接入绝不能删除项目里的 fangcun.toml"
    );
    let projects_toml = fs::read_to_string(f.home.projects_file()).unwrap();
    assert!(projects_toml.contains("[[ignored]]"), "{projects_toml}");

    // 即使重新扫描全盘（带 with_project(&f.proj)），项目也绝不能自动重新登记！
    k.rescan().unwrap();
    let proj_row = k
        .projects()
        .unwrap()
        .into_iter()
        .find(|p| p.name == "proj")
        .unwrap();
    assert!(
        !proj_row.registered,
        "写入 [[ignored]] 后 rescan 绝不可自动扫回已取消接入的项目"
    );

    // 用户再次手动接入（plan_init）则清除 [[ignored]] 并重新登记。
    let reinit = k.plan_init(&f.proj, true, None).unwrap();
    k.apply(&reinit).unwrap();
    assert!(
        k.projects()
            .unwrap()
            .into_iter()
            .any(|p| p.name == "proj" && p.registered)
    );
}

/// 规则 9 零明文序列化回归测试 + §6.1 #13（未接入项目原子迁移、碰撞自定义引用名、`headers`/`oauth.clientSecret`）
/// + §6.1 #14（`inspect_observed` 白名单、<=64KB 截断与脱敏）+ §6.1 #15（`plan_add_custom_mcp` 零明文）。
#[test]
fn rule9_zero_plaintext_across_ipc_secret_migrate_observed_and_custom_mcp() {
    let f = fixture("rule9-zero-plaintext");
    let store = Arc::new(MemoryStore::default());
    let k = kernel(&f).with_secret_store(store.clone());

    let sec_env = "ghp_rule9_secret_env_token_987654";
    let sec_hdr = "sk-live-rule9-header-secret-555555";
    let sec_oauth = "oauth_rule9_client_secret_444444";
    let sec_obs = "sk-live-rule9-observed-hook-333333";
    let sec_custom = "sk-live-rule9-custom-mcp-222222";
    let all_secrets = [sec_env, sec_hdr, sec_oauth, sec_obs, sec_custom];

    let assert_zero_plaintext = |label: &str, json: &str| {
        for s in &all_secrets {
            assert!(
                !json.contains(s),
                "违反规则 9！{label} 的 JSON 输出泄露了明文密钥 {s}：{json}"
            );
        }
    };

    // 1. 构造一个【未接入】项目，其 `.mcp.json` 同时含 env / headers / oauth.clientSecret 明文密钥。
    let unreg = f.user_home.join("unreg-sec");
    fs::create_dir_all(unreg.join(".git")).unwrap();
    write(
        &unreg.join(".mcp.json"),
        &format!(
            r#"{{
  "mcpServers": {{
    "gh": {{
      "command": "npx",
      "args": ["-y", "server-github"],
      "env": {{ "GITHUB_TOKEN": "{sec_env}", "LOG": "info" }},
      "headers": {{ "Authorization": "Bearer {sec_hdr}" }},
      "oauth": {{ "clientSecret": "{sec_oauth}" }}
    }}
  }}
}}"#
        ),
    );
    let k_unreg = Kernel::with_home(f.home.clone(), Access::ReadWrite)
        .unwrap()
        .with_user_home(&f.user_home)
        .with_project(&unreg)
        .with_secret_store(store.clone());

    // 1a. secret_finding_status 零明文，且检出全部 3 处敏感字段。
    let status = k_unreg.secret_finding_status("secret:mcp").unwrap();
    assert_eq!(
        status.len(),
        3,
        "应检出 env/headers/oauth 3 处明文：{status:?}"
    );
    assert_zero_plaintext(
        "secret_finding_status",
        &serde_json::to_string(&status).unwrap(),
    );

    // 1b. 制造钥匙串同名碰撞（相同 ref 名存了不同值）：默认计划应拦截。
    let env_item = status
        .iter()
        .find(|i| i.field == "env.GITHUB_TOKEN")
        .unwrap();
    store
        .set(
            &env_item.suggested_ref,
            &SecretValue::new("old_different_val_999"),
        )
        .unwrap();
    let blocked_plan = k_unreg.plan_secret_migrate("secret:mcp", &[]).unwrap();
    assert!(blocked_plan.blocked, "同名值不同应拦截：{blocked_plan:?}");
    assert_zero_plaintext(
        "blocked secret_migrate plan",
        &serde_json::to_string(&blocked_plan).unwrap(),
    );

    // 1c. 非法自定义引用名被 secrets::check_name 拦截。
    assert!(
        k_unreg
            .plan_secret_migrate(
                "secret:mcp",
                &[SecretRefOverride {
                    id: env_item.id.clone(),
                    ref_name: "bad name/../../etc".to_owned(),
                    overwrite: false,
                }],
            )
            .is_err()
    );

    // 1d. 合法自定义引用名解冲突，并在未接入项目上原子完成：接入 + 迁入钥匙串 + 写 .mcp.json + 写 Claude 个人层 ~/.claude.json！
    let migrate_plan = k_unreg
        .plan_secret_migrate(
            "secret:mcp",
            &[SecretRefOverride {
                id: env_item.id.clone(),
                ref_name: "gh-token-unreg".to_owned(),
                overwrite: false,
            }],
        )
        .unwrap();
    assert!(!migrate_plan.blocked, "{:?}", migrate_plan.notes);
    assert!(migrate_plan.writes_keychain);
    assert_zero_plaintext(
        "secret_migrate plan (with Change.diff)",
        &serde_json::to_string(&migrate_plan).unwrap(),
    );
    k_unreg.apply(&migrate_plan).unwrap();

    // 验证钥匙串已存入、原 `.mcp.json` 的 env 与请求头改成了引用（K-22：oauth.clientSecret 没有引用写法，原样留着）、
    // 且 Claude 个人层 `~/.claude.json` 已补齐使 MCP 不断连！
    assert_eq!(
        store.get("gh-token-unreg").unwrap().unwrap().expose(),
        sec_env
    );
    let cleaned_mcp = fs::read_to_string(unreg.join(".mcp.json")).unwrap();
    assert!(!cleaned_mcp.contains(sec_env) && !cleaned_mcp.contains(sec_hdr));
    assert!(
        cleaned_mcp.contains(sec_oauth),
        "oauth.clientSecret 不删不改"
    );
    assert!(cleaned_mcp.contains("${GITHUB_TOKEN}"));
    assert!(cleaned_mcp.contains("\"Authorization\""), "请求头还在");
    let personal_claude = fs::read_to_string(f.user_home.join(".claude.json")).unwrap();
    assert!(
        personal_claude.contains(&unreg.display().to_string()),
        "未接入项目迁移后应同步写入 ~/.claude.json 个人层防止断连：{personal_claude}"
    );
    assert!(
        k_unreg
            .projects()
            .unwrap()
            .into_iter()
            .any(|p| p.name == "unreg-sec" && p.registered),
        "未接入项目应同笔原子完成接入"
    );

    // 2. §6.1 #14：inspect_observed 白名单 + 64KB 截断 + 规则 9 脱敏。
    let hook_file = f.user_home.join(".gemini/config/hooks.json");
    let padding = "a".repeat(70 * 1024);
    write(
        &hook_file,
        &format!(r#"{{ "preTool": {{ "token": "{sec_obs}", "pad": "{padding}" }} }}"#),
    );
    let observed = k.inspect_observed(None, &hook_file).unwrap();
    assert!(observed.truncated, "超过 64KB 必须截断");
    assert!(observed.redacted_count >= 1, "敏感值必须脱敏");
    assert_zero_plaintext(
        "inspect_observed",
        &serde_json::to_string(&observed).unwrap(),
    );

    // 越界文件必须全部拒绝：~/.ssh/id_rsa、.mcp.json、~/.gemini/config/config.json、逃逸软链。
    let ssh_key = f.user_home.join(".ssh/id_rsa");
    write(&ssh_key, "PRIVATE KEY");
    assert!(matches!(
        k.inspect_observed(None, &ssh_key),
        Err(Error::Blocked(_))
    ));
    let agy_cfg = f.user_home.join(".gemini/config/config.json");
    write(&agy_cfg, "{}");
    assert!(matches!(
        k.inspect_observed(None, &agy_cfg),
        Err(Error::Blocked(_))
    ));
    assert!(matches!(
        k.inspect_observed(Some(&f.proj), &f.proj.join(".mcp.json")),
        Err(Error::Blocked(_))
    ));
    let evil_link = f.user_home.join(".gemini/config/rules/evil.md");
    fs::create_dir_all(evil_link.parent().unwrap()).unwrap();
    symlink(&ssh_key, &evil_link).unwrap();
    assert!(
        matches!(k.inspect_observed(None, &evil_link), Err(Error::Blocked(_))),
        "指向白名单外目标的软链逃逸必须被拒绝"
    );

    // 3. §6.1 #15：plan_add_custom_mcp 拒绝明文密钥，接受 secret:<name>。
    lock_and_sync(&k, &f, &manifest("link", "", false));
    let mut bad_env = BTreeMap::new();
    bad_env.insert("API_KEY".to_owned(), sec_custom.to_owned());
    let err_plain = k
        .plan_add_custom_mcp(
            &f.proj,
            &CustomMcpInput {
                name: "my-mcp".to_owned(),
                command: "npx".to_owned(),
                args: vec!["-y".to_owned(), "my-mcp".to_owned()],
                env: bad_env,
            },
        )
        .unwrap_err();
    assert!(
        matches!(err_plain, Error::Secret(_) | Error::Blocked(_)),
        "自定义 MCP 含明文密钥必须被拦截：{err_plain:?}"
    );
    assert_zero_plaintext("custom mcp error", &err_plain.to_string());

    let mut good_env = BTreeMap::new();
    good_env.insert("API_KEY".to_owned(), "secret:my-api-key".to_owned());
    good_env.insert("LOG_LEVEL".to_owned(), "info".to_owned());
    let custom_plan = k
        .plan_add_custom_mcp(
            &f.proj,
            &CustomMcpInput {
                name: "my-mcp".to_owned(),
                command: "npx".to_owned(),
                args: vec!["-y".to_owned(), "my-mcp".to_owned()],
                env: good_env,
            },
        )
        .unwrap();
    assert!(!custom_plan.blocked, "{:?}", custom_plan.notes);
    assert_zero_plaintext(
        "plan_add_custom_mcp",
        &serde_json::to_string(&custom_plan).unwrap(),
    );
    k.apply(&custom_plan).unwrap();
    let toml_after = fs::read_to_string(f.proj.join("fangcun.toml")).unwrap();
    assert!(toml_after.contains("my-mcp") && toml_after.contains("secret:my-api-key"));
}

/// Antigravity Guard B & Guard D（内核侧）：
/// - Guard B：JSONC 配置文件同步时保留用户注释且绝不往 `.agents/mcp_config.json` 写明文密钥（发诚实警告跳过）；
/// - Guard D：Antigravity 项目绝不生成裸 `@AGENTS.md` 镜像，且不往只读兼容目录 `.agent/skills` 建软链。
#[test]
fn antigravity_guards_b_and_d_jsonc_zero_plaintext_no_bare_at_and_no_readonly_skill_links() {
    let f = fixture("agy-guards-b-d");
    let store = Arc::new(MemoryStore::default());
    let secret_val = "sk-live-agy-never-write-plaintext-777777";
    store.set("agy-tok", &SecretValue::new(secret_val)).unwrap();
    let k = kernel(&f).with_secret_store(store);

    // 准备带 JSONC 注释的 Antigravity 项目 MCP 配置。
    let agy_mcp = f.proj.join(".agents/mcp_config.json");
    write(
        &agy_mcp,
        "{\n  // 用户手写注释：保留我！\n  \"mcpServers\": {\n    \"keepme\": { \"command\": \"echo\", },\n  }\n}\n",
    );

    // Antigravity 单目标项目：带 skill、带 secret: 引用 MCP、带 instructions mirror = ["GEMINI.md"]。
    let agy_manifest = format!(
        "[project]\ntargets = [\"antigravity\"]\nmode = \"vendor\"\n\n[skills]\n{TDD_DECL}\n[mcp.myserv]\ncommand = \"npx\"\nargs = [\"-y\", \"myserv\"]\nenv = {{ API_KEY = \"secret:agy-tok\", MODE = \"safe\" }}\n\n[instructions]\ncanonical = \"AGENTS.md\"\nmirror = [\"GEMINI.md\"]\n"
    );
    write(&f.proj.join("fangcun.toml"), &agy_manifest);
    let lock_plan = k.plan_lock(&f.proj).unwrap();
    k.apply(&lock_plan).unwrap();

    let sync_plan = k.plan_sync(&f.proj).unwrap();
    assert!(!sync_plan.blocked, "{:?}", sync_plan.notes);
    assert!(
        sync_plan
            .notes
            .iter()
            .any(|n| n.text.contains("Antigravity") && n.text.contains("API_KEY")),
        "Antigravity 缺环境变量引用语法时应发诚实告警并跳过敏感变量：{:?}",
        sync_plan.notes
    );
    let plan_json = serde_json::to_string(&sync_plan).unwrap();
    assert!(
        !plan_json.contains(secret_val),
        "计划 JSON 绝不可泄露明文密钥：{plan_json}"
    );
    k.apply(&sync_plan).unwrap();

    // Guard B：JSONC 注释保留，绝无明文密钥写入 `.agents/mcp_config.json`，非敏感变量照常写入！
    let mcp_after = fs::read_to_string(&agy_mcp).unwrap();
    assert!(
        mcp_after.contains("// 用户手写注释：保留我！"),
        "JSONC 注释必须原样保留：{mcp_after}"
    );
    assert!(
        !mcp_after.contains(secret_val),
        "绝不可把明文密钥写入 .agents/mcp_config.json：{mcp_after}"
    );
    assert!(mcp_after.contains("\"myserv\""), "{mcp_after}");
    assert!(mcp_after.contains("\"MODE\""), "{mcp_after}");
    assert!(!mcp_after.contains("\"API_KEY\""), "{mcp_after}");

    // Guard D：Antigravity 原生读取 AGENTS.md，绝不生成裸 `@AGENTS.md` 的 GEMINI.md 镜像；
    // 且只读目录 `.agent/skills` 不得写入任何软链！
    assert!(
        !f.proj.join("GEMINI.md").exists(),
        "Antigravity 原生读取 AGENTS.md，不应生成多余的裸 @AGENTS.md 镜像"
    );
    assert!(
        !f.proj.join(".agent/skills/tdd").exists(),
        "read_only=true 的旧兼容目录 .agent/skills 绝不可建软链"
    );
    assert!(f.proj.join(".agents/skills/tdd/SKILL.md").is_file());
}

// ──────────────────── Phase 3 Codex Review Blocker 回归测试（B01–B18、N01/N02/N14） ────────────────────

/// B01 + B05：`inspect_observed` 拒绝不可信 project_root、拒绝项目内/全局软链逃逸、
/// 拒绝畸形 JSON 配置文件，并用已知钥匙串明文表脱敏非启发式键名。
#[test]
fn b01_inspect_observed_blocks_untrusted_root_symlink_escapes_and_malformed_json() {
    let f = fixture("b01-observed");
    let store = Arc::new(MemoryStore::default());
    let opaque_secret = "opaque-nonheuristic-val-918273";
    store
        .set("custom-opaque", &SecretValue::new(opaque_secret))
        .unwrap();
    let k = kernel(&f).with_secret_store(store);

    // 1. 不可信任意目录作为 project_root -> 拒绝。
    let untrusted = f.base.join("evil-proj");
    write(&untrusted.join("AGENTS.md"), "# evil\n");
    assert!(matches!(
        k.inspect_observed(Some(&untrusted), &untrusted.join("AGENTS.md")),
        Err(Error::Blocked(_))
    ));

    // 2. 可信项目内 AGENTS.md 软链逃逸到 ~/.ssh/id_rsa -> 拒绝。
    let ssh_key = f.user_home.join(".ssh/id_rsa");
    write(&ssh_key, "PRIVATE-SSH-KEY-DATA");
    let _ = fs::remove_file(f.proj.join("AGENTS.md"));
    symlink(&ssh_key, f.proj.join("AGENTS.md")).unwrap();
    assert!(matches!(
        k.inspect_observed(Some(&f.proj), &f.proj.join("AGENTS.md")),
        Err(Error::Blocked(_))
    ));

    // 3. 全局白名单目录 ~/.gemini/config/rules 自身被换成指向 ~/.ssh 的软链 -> 拒绝。
    let rules_dir = f.user_home.join(".gemini/config/rules");
    fs::create_dir_all(rules_dir.parent().unwrap()).unwrap();
    symlink(f.user_home.join(".ssh"), &rules_dir).unwrap();
    assert!(matches!(
        k.inspect_observed(None, &rules_dir.join("id_rsa")),
        Err(Error::Blocked(_))
    ));

    // 4. 畸形 JSON 配置文件无法可靠解析脱敏 -> 拒绝，且错误不含明文。
    let broken_hooks = f.user_home.join(".gemini/config/hooks.json");
    write(&broken_hooks, r#"{ "token": "sk-live-malformed-1234567890"#);
    let err = k.inspect_observed(None, &broken_hooks).unwrap_err();
    assert!(matches!(err, Error::Blocked(_)), "{err:?}");
    assert!(!err.to_string().contains("sk-live-malformed-1234567890"));

    // 5. 合法 JSON 中非启发式键名持有钥匙串已知明文 -> 必须脱敏！
    write(
        &broken_hooks,
        &format!(r#"{{ "note": "{opaque_secret}", "safe": "ok" }}"#),
    );
    let obs = k.inspect_observed(None, &broken_hooks).unwrap();
    assert!(obs.redacted_count >= 1);
    assert!(!obs.content.contains(opaque_secret), "{}", obs.content);
}

/// B02：`sync_instructions` 对越界 `canonical`/`mirror`（绝对路径、`..`、逃逸软链）
/// 在读盘与生成 diff 前即阻断，绝不把仓库外内容泄露到 `ChangePlan`。
#[test]
fn b02_sync_instructions_blocks_escape_paths_before_reading_or_diffing() {
    let f = fixture("b02-instructions-escape");
    let k = kernel(&f);
    let outside = f.base.join("outside-secret.md");
    let outside_secret = "OUTSIDE_REPO_TOP_SECRET_999888";
    write(&outside, outside_secret);

    // 场景 A：相对穿越 `../outside-secret.md`
    let bad_manifest = "[project]\ntargets = [\"claude-code\", \"codex\"]\nmode = \"link\"\n\n[instructions]\ncanonical = \"AGENTS.md\"\nmirror = [\"../../outside-secret.md\"]\n";
    write(&f.proj.join("AGENTS.md"), "# rules\n");
    write(&f.proj.join("fangcun.toml"), bad_manifest);
    let lock_plan = k.plan_lock(&f.proj).unwrap();
    k.apply(&lock_plan).unwrap();

    let sync_plan = k.plan_sync(&f.proj).unwrap();
    assert!(sync_plan.blocked, "越界 mirror 必须阻断同步：{sync_plan:?}");
    let json = serde_json::to_string(&sync_plan).unwrap();
    assert!(
        !json.contains(outside_secret),
        "阻断前绝不可读盘并把外部内容写进 ChangePlan：{json}"
    );
    assert!(matches!(k.apply(&sync_plan), Err(Error::Blocked(_))));
    assert_eq!(fs::read_to_string(&outside).unwrap(), outside_secret);

    // 场景 B：项目内 CLAUDE.md 是指向仓库外的软链
    symlink(&outside, f.proj.join("CLAUDE.md")).unwrap();
    let sym_manifest = "[project]\ntargets = [\"claude-code\", \"codex\"]\nmode = \"link\"\n\n[instructions]\ncanonical = \"AGENTS.md\"\nmirror = [\"CLAUDE.md\"]\n";
    write(&f.proj.join("fangcun.toml"), sym_manifest);
    let lock_plan2 = k.plan_lock(&f.proj).unwrap();
    k.apply(&lock_plan2).unwrap();
    let sync_plan2 = k.plan_sync(&f.proj).unwrap();
    assert!(
        sync_plan2.blocked,
        "指向仓库外的镜像软链必须阻断：{sync_plan2:?}"
    );
    let json2 = serde_json::to_string(&sync_plan2).unwrap();
    assert!(!json2.contains(outside_secret), "{json2}");
    assert_eq!(fs::read_to_string(&outside).unwrap(), outside_secret);
}

/// B03：`plan_init` 与 `register_found` 拒绝 `/`、`$HOME` 以及工具配置目录（`~/.gemini`、`~/.codex`、`~/.claude`）。
#[test]
fn b03_plan_init_and_register_found_reject_tool_config_dirs_home_and_root() {
    let f = fixture("b03-tool-dirs");
    let gemini = f.user_home.join(".gemini");
    let codex_dir = f.user_home.join(".codex");
    let claude_dir = f.user_home.join(".claude");
    fs::create_dir_all(&gemini).unwrap();
    fs::create_dir_all(&codex_dir).unwrap();
    fs::create_dir_all(&claude_dir).unwrap();
    // 即使 ~/.gemini 下被放入 fangcun.toml，也绝不可被登记为项目。
    write(
        &gemini.join("fangcun.toml"),
        "[project]\ntargets = [\"antigravity\"]\n",
    );

    let k = Kernel::with_home(f.home.clone(), Access::ReadWrite)
        .unwrap()
        .with_user_home(&f.user_home)
        .with_project(&gemini);

    for bad in [
        Path::new("/"),
        f.user_home.as_path(),
        gemini.as_path(),
        codex_dir.as_path(),
        claude_dir.as_path(),
    ] {
        assert!(
            matches!(k.plan_init(bad, false, None), Err(Error::Blocked(_))),
            "plan_init 必须拒绝 {}",
            bad.display()
        );
    }

    // 触发扫描与 register_found：~/.gemini 绝不能出现在已登记项目列表里。
    let _ = k.doctor().unwrap();
    let reg = crate::registry::load(&f.home).unwrap();
    assert!(
        !reg.iter().any(|p| p.path == gemini),
        "register_found 绝不可登记工具配置目录：{reg:?}"
    );
}

/// B04：当全局技能目录 `~/.agents/skills` 被软链指向已登记项目的 `.agents/skills` 时，
/// `plan_remove_global` 和 `plan_adopt_with_scope(..., true)` 绝不可修改或删除项目内技能。
#[test]
fn b04_global_symlink_into_project_refuses_adopt_remove_and_global_remove() {
    let f = fixture("b04-global-symlink-project");
    let proj_skill = f.proj.join(".agents/skills/proj-only/SKILL.md");
    write(&proj_skill, "---\nname: proj-only\n---\nkeep-me\n");
    let global_agents = f.user_home.join(".agents");
    fs::create_dir_all(&global_agents).unwrap();
    symlink(f.proj.join(".agents/skills"), global_agents.join("skills")).unwrap();

    let k = kernel(&f);
    // 1. 移除全局技能：绝不能删除项目里的 proj-only！
    if let Ok(plan) = k.plan_remove_global(None, &[item("proj-only")]) {
        assert!(
            !plan
                .changes
                .iter()
                .any(|c| c.path.to_string_lossy().contains("proj")),
            "全局移除计划绝不可触碰项目内文件：{:?}",
            plan.changes
        );
        if !plan.blocked && !plan.changes.is_empty() {
            let _ = k.apply(&plan);
        }
    }
    assert!(
        proj_skill.is_file(),
        "全局移除绝不可删除软链指向的项目内技能文件"
    );

    // 2. global_only 收编：绝不能把项目里的文件改写成软链！
    if let Ok(adopt_plan) = k.plan_adopt_with_scope("proj-only", true)
        && !adopt_plan.blocked
        && !adopt_plan.changes.is_empty()
    {
        let _ = k.apply(&adopt_plan);
    }
    assert!(
        proj_skill.is_file()
            && !f
                .proj
                .join(".agents/skills/proj-only")
                .symlink_metadata()
                .unwrap()
                .file_type()
                .is_symlink(),
        "global_only 收编绝不可篡改项目内原目录"
    );
}

/// B05：压缩单行 JSON、同行多密钥、已含 `[REDACTED]` 的行、短敏感字面量、URL 凭据与 TOML 全部彻底脱敏。
#[test]
fn b05_redaction_covers_minified_json_multi_secret_lines_and_existing_redacted_placeholder() {
    let line1 =
        r#"{"headers":{"Authorization":"Bearer abcdefghijklmnop"},"other":"sk-live-123456789012"}"#;
    let (r1, c1) = crate::secrets::redact_text(line1, &[]);
    assert!(c1 >= 2, "r1={r1}, c1={c1}");
    assert!(!r1.contains("abcdefghijklmnop"), "{r1}");
    assert!(!r1.contains("sk-live-123456789012"), "{r1}");

    let line2 = r#"prefix [REDACTED] token=ghp_1234567890abcdef123456 API_KEY="ab" url=https://u:pass123@host"#;
    let (r2, c2) = crate::secrets::redact_text(line2, &[]);
    assert!(c2 >= 3, "r2={r2}, c2={c2}");
    assert!(!r2.contains("ghp_1234567890abcdef123456"), "{r2}");
    assert!(!r2.contains("\"ab\""), "{r2}");
    assert!(!r2.contains("pass123"), "{r2}");

    let jsonc = r#"{
  // 注释
  "mcpServers": {
    "s": {
      "args": ["--token=cli_tok_111", "--api-key", "cli_tok_222"],
      "env": { "CUSTOM": "known-opaque" },
      "headers": { "X-Api-Key": "hdr_333" },
      "oauth": { "clientSecret": "oauth_444" },
    }
  }
}"#;
    let known = vec![("k".to_owned(), SecretValue::new("known-opaque"))];
    let (r3, c3) =
        crate::secrets::redact_structured_text(jsonc, Some(Path::new("mcp.json")), &known).unwrap();
    assert!(c3 >= 5, "r3={r3}, c3={c3}");
    for s in [
        "cli_tok_111",
        "cli_tok_222",
        "known-opaque",
        "hdr_333",
        "oauth_444",
    ] {
        assert!(!r3.contains(s), "泄露 {s}: {r3}");
    }
}

/// B06：非启发式环境变量名 + 5 字符短密钥在 sync 与 rollback 计划中零明文，且 `~/.claude.json` 不输出 diff。
#[test]
fn b06_sync_and_rollback_redact_short_non_heuristic_keychain_secret_and_omit_claude_json_diff() {
    let f = fixture("b06-short-secret");
    let store = Arc::new(MemoryStore::default());
    let short_sec = "q1w2e";
    store
        .set("short-ref", &SecretValue::new(short_sec))
        .unwrap();
    let k = kernel(&f).with_secret_store(store);

    let m = "[project]\ntargets = [\"claude-code\"]\nmode = \"link\"\n\n[mcp.myapi]\ncommand = \"npx\"\nargs = [\"-y\", \"myapi\"]\nenv = { MY_CUSTOM_VAR = \"secret:short-ref\" }\n";
    write(&f.proj.join("fangcun.toml"), m);
    let lp = k.plan_lock(&f.proj).unwrap();
    k.apply(&lp).unwrap();

    let sp = k.plan_sync(&f.proj).unwrap();
    assert!(!sp.blocked, "{:?}", sp.notes);
    let sp_json = serde_json::to_string(&sp).unwrap();
    assert!(
        !sp_json.contains(short_sec),
        "sync ChangePlan 泄露短密钥：{sp_json}"
    );
    for ch in &sp.changes {
        if ch.path.to_string_lossy().ends_with(".claude.json") {
            assert!(
                ch.diff.is_none(),
                "~/.claude.json 变更行绝不可输出 diff：{ch:?}"
            );
        }
    }
    let applied = k.apply(&sp).unwrap();

    let rb = k.plan_rollback_record(&applied.record).unwrap();
    assert!(!rb.blocked, "{:?}", rb.notes);
    let rb_json = serde_json::to_string(&rb).unwrap();
    assert!(
        !rb_json.contains(short_sec),
        "rollback ChangePlan 泄露短密钥：{rb_json}"
    );
}

/// B07：(a) 配置文件中遗留未纳管明文密钥阻断快照落盘；
/// (b) 含双引号与反斜杠的短密钥经编码感知快照占位符无损还原为合法 JSON；
/// (c) 钥匙串值在快照后被改写时，回滚因哈希校验失败而被阻断。
#[test]
fn b07_snapshot_blocks_unmanaged_plaintext_escapes_quotes_and_verifies_hash_on_restore() {
    // (a) 预存在未纳管明文密钥的 `.mcp.json` -> 快照阶段阻断，不把明文写进 snapshots/objects。
    let f1 = fixture("b07-unmanaged");
    let k1 = kernel(&f1);
    let unmanaged = "sk-live-unmanaged-999999999999";
    write(
        &f1.proj.join(".mcp.json"),
        &format!(
            r#"{{ "mcpServers": {{ "rogue": {{ "command": "npx", "env": {{ "API_KEY": "{unmanaged}" }} }} }} }}"#
        ),
    );
    let m1 = "[project]\ntargets = [\"claude-code\"]\nmode = \"link\"\n\n[mcp.other]\ncommand = \"npx\"\nargs = [\"-y\", \"other\"]\n";
    write(&f1.proj.join("fangcun.toml"), m1);
    let lp1 = k1.plan_lock(&f1.proj).unwrap();
    k1.apply(&lp1).unwrap();
    let sp1 = k1.plan_sync(&f1.proj).unwrap();
    assert!(
        matches!(k1.apply(&sp1), Err(Error::Blocked(_))),
        "含未纳管明文密钥的配置文件进入快照必须被阻断"
    );
    let snap_objects = f1.home.snapshots_dir().join("objects");
    if snap_objects.is_dir() {
        for entry in fs::read_dir(&snap_objects).unwrap().flatten() {
            let raw = fs::read_to_string(entry.path()).unwrap_or_default();
            assert!(
                !raw.contains(unmanaged),
                "快照对象目录绝不可落盘未纳管明文密钥"
            );
        }
    }

    // (b) 含引号/反斜杠的短密钥无损快照 + 还原，且快照对象不含明文；
    // (c) 篡改钥匙串值后回滚被哈希校验阻断。
    let f2 = fixture("b07-escape-hash");
    let store = Arc::new(MemoryStore::default());
    let tricky = "a\"b\\c";
    store.set("tricky-ref", &SecretValue::new(tricky)).unwrap();
    let k2 = kernel(&f2).with_secret_store(store.clone());

    let m2_v1 = "[project]\ntargets = [\"claude-code\"]\nmode = \"link\"\n\n[mcp.s1]\ncommand = \"npx\"\nargs = [\"-y\", \"s1\"]\nenv = { TOK = \"secret:tricky-ref\" }\n";
    write(&f2.proj.join("fangcun.toml"), m2_v1);
    let lp2 = k2.plan_lock(&f2.proj).unwrap();
    k2.apply(&lp2).unwrap();
    let sp2 = k2.plan_sync(&f2.proj).unwrap();
    k2.apply(&sp2).unwrap();
    let claude_json_path = f2.user_home.join(".claude.json");
    let v1_bytes = fs::read_to_string(&claude_json_path).unwrap();
    assert!(serde_json::from_str::<serde_json::Value>(&v1_bytes).is_ok());

    // 第二次同步修改 ~/.claude.json，触发对含 tricky 密钥的 v1 内容做快照！
    let m2_v2 = "[project]\ntargets = [\"claude-code\"]\nmode = \"link\"\n\n[mcp.s1]\ncommand = \"npx\"\nargs = [\"-y\", \"s1-v2\"]\nenv = { TOK = \"secret:tricky-ref\" }\n";
    write(&f2.proj.join("fangcun.toml"), m2_v2);
    let lp2_v2 = k2.plan_lock(&f2.proj).unwrap();
    k2.apply(&lp2_v2).unwrap();
    let sp2_v2 = k2.plan_sync(&f2.proj).unwrap();
    let applied_v2 = k2.apply(&sp2_v2).unwrap();

    // 快照对象里绝不可出现明文或 JSON 转义明文！
    let snap_objs = f2.home.snapshots_dir().join("objects");
    for entry in fs::read_dir(&snap_objs).unwrap().flatten() {
        let raw = fs::read_to_string(entry.path()).unwrap_or_default();
        assert!(!raw.contains(tricky), "快照对象泄露原始明文：{raw}");
        assert!(
            !raw.contains(r#"a\"b\\c"#),
            "快照对象泄露 JSON 转义明文：{raw}"
        );
    }

    // (c) 若钥匙串值被改成别的值，回滚必须因哈希不符而阻断！
    store
        .set("tricky-ref", &SecretValue::new("different-val"))
        .unwrap();
    let rb_mismatch = k2.plan_rollback_record(&applied_v2.record).unwrap();
    assert!(
        rb_mismatch.blocked,
        "钥匙串值变化后哈希不符必须阻断回滚：{rb_mismatch:?}"
    );

    // 还原回原密钥值后，回滚无损还原为逐字节一致的合法 JSON！
    store.set("tricky-ref", &SecretValue::new(tricky)).unwrap();
    let rb_ok = k2.plan_rollback_record(&applied_v2.record).unwrap();
    assert!(!rb_ok.blocked, "{:?}", rb_ok.notes);
    k2.apply(&rb_ok).unwrap();
    let restored = fs::read_to_string(&claude_json_path).unwrap();
    assert_eq!(restored, v1_bytes);
    assert!(serde_json::from_str::<serde_json::Value>(&restored).is_ok());
}

/// B08：`secrets::check_name` 永不回显输入且拒绝凭据前缀；`plan_add_custom_mcp` 拒绝 CLI 参数密钥与短敏感环境变量且永不回显。
#[test]
fn b08_check_name_and_custom_mcp_never_echo_secrets_and_reject_cli_arg_secrets() {
    let err1 = crate::secrets::check_name("Bearer supersecret999").unwrap_err();
    assert!(!err1.to_string().contains("supersecret999"), "{err1}");

    let err2 = crate::secrets::check_name("sk-live-123456789012").unwrap_err();
    assert!(!err2.to_string().contains("sk-live-123456789012"), "{err2}");

    let f = fixture("b08-custom-mcp");
    let k = kernel(&f);
    lock_and_sync(&k, &f, &manifest("link", "", false));

    let bad_cases = [
        (
            "bad-arg-eq",
            vec!["--token=argsecret111".to_owned()],
            BTreeMap::new(),
            "argsecret111",
        ),
        (
            "bad-arg-pair",
            vec!["--api-key".to_owned(), "argsecret222".to_owned()],
            BTreeMap::new(),
            "argsecret222",
        ),
        (
            "bad-arg-header",
            vec![
                "-H".to_owned(),
                "Authorization: Bearer argsecret333".to_owned(),
            ],
            BTreeMap::new(),
            "argsecret333",
        ),
        (
            "bad-short-env",
            vec!["-y".to_owned(), "srv".to_owned()],
            BTreeMap::from([("API_KEY".to_owned(), "short".to_owned())]),
            "short",
        ),
        (
            "bad name sk-live-nameleak444",
            vec![],
            BTreeMap::new(),
            "nameleak444",
        ),
    ];

    for (name, args, env, leak_needle) in bad_cases {
        let err = k
            .plan_add_custom_mcp(
                &f.proj,
                &CustomMcpInput {
                    name: name.to_owned(),
                    command: "npx".to_owned(),
                    args,
                    env,
                },
            )
            .unwrap_err();
        assert!(
            !err.to_string().contains(leak_needle),
            "错误消息绝不可回显敏感输入 {leak_needle}：{err}"
        );
    }
}

/// B10 + B11 + B12：实时重读磁盘明文（不读过期扫描缓存）、未接入项目迁移后连续两次 `plan_sync` 幂等且不断连、
/// 钥匙串并发写入/覆盖变更触发 `StalePlan`。
#[test]
fn b10_b11_b12_secret_migrate_live_reread_idempotent_sync_and_keychain_concurrency() {
    let f = fixture("b10-b11-b12");
    let store = Arc::new(MemoryStore::default());

    let unreg = f.user_home.join("proj-live");
    fs::create_dir_all(unreg.join(".git")).unwrap();
    let old_tok = "ghp_old_stale_11111111111111";
    let live_tok = "ghp_new_live_22222222222222";
    let mcp_path = unreg.join(".mcp.json");
    let write_mcp = |tok: &str| {
        write(
            &mcp_path,
            &format!(
                r#"{{ "mcpServers": {{ "gh": {{ "command": "npx", "args": ["-y", "server-github"], "env": {{ "GITHUB_TOKEN": "{tok}" }} }} }} }}"#
            ),
        );
    };
    write_mcp(old_tok);

    let k = Kernel::with_home(f.home.clone(), Access::ReadWrite)
        .unwrap()
        .with_user_home(&f.user_home)
        .with_project(&unreg)
        .with_secret_store(store.clone());

    // 先触发扫描缓存旧值，随后在磁盘上把密钥改成新值（B10）！
    let _ = k.doctor().unwrap();
    write_mcp(live_tok);

    let status = k.secret_finding_status("secret:mcp").unwrap();
    assert_eq!(status.len(), 1);
    let target_ref = status[0].suggested_ref.clone();

    // B12（场景 1）：plan 与 apply 之间外部并发写入同名不同值 -> StalePlan，绝不静默覆盖！
    let stale_plan = k.plan_secret_migrate("secret:mcp", &[]).unwrap();
    assert!(!stale_plan.blocked, "{:?}", stale_plan.notes);
    store
        .set(&target_ref, &SecretValue::new("concurrent-external-val"))
        .unwrap();
    assert!(
        matches!(k.apply(&stale_plan), Err(Error::StalePlan(_))),
        "并发写入钥匙串必须触发 StalePlan"
    );
    assert_eq!(
        store.get(&target_ref).unwrap().unwrap().expose(),
        "concurrent-external-val"
    );

    // B12（场景 2）：显式 overwrite=true 但 plan 与 apply 之间钥匙串值又被改写 -> StalePlan！
    let ov_plan = k
        .plan_secret_migrate(
            "secret:mcp",
            &[SecretRefOverride {
                id: status[0].id.clone(),
                ref_name: target_ref.clone(),
                overwrite: true,
            }],
        )
        .unwrap();
    assert!(!ov_plan.blocked, "{:?}", ov_plan.notes);
    store
        .set(&target_ref, &SecretValue::new("changed-again-val"))
        .unwrap();
    assert!(
        matches!(k.apply(&ov_plan), Err(Error::StalePlan(_))),
        "显式覆盖前若旧值指纹已变必须触发 StalePlan"
    );

    // 正常覆盖应用：存入的必须是磁盘实时重读的 live_tok（B10）！
    let good_plan = k
        .plan_secret_migrate(
            "secret:mcp",
            &[SecretRefOverride {
                id: status[0].id.clone(),
                ref_name: target_ref.clone(),
                overwrite: true,
            }],
        )
        .unwrap();
    assert!(!good_plan.blocked, "{:?}", good_plan.notes);
    k.apply(&good_plan).unwrap();
    assert_eq!(
        store.get(&target_ref).unwrap().unwrap().expose(),
        live_tok,
        "B10：必须存入磁盘实时明文而非过期扫描缓存"
    );

    // B11：fangcun.toml / fangcun.lock 已声明该 MCP，连续两次 plan_sync 幂等且 ~/.claude.json 不断连！
    let toml_text = fs::read_to_string(unreg.join("fangcun.toml")).unwrap();
    assert!(
        toml_text.contains("[mcp.gh]") && toml_text.contains(&format!("secret:{target_ref}")),
        "B11：未接入项目迁移后 fangcun.toml 必须声明迁出的 MCP：{toml_text}"
    );
    let sync1 = k.plan_sync(&unreg).unwrap();
    assert!(!sync1.blocked, "{:?}", sync1.notes);
    if !sync1.changes.is_empty() {
        k.apply(&sync1).unwrap();
    }
    let sync2 = k.plan_sync(&unreg).unwrap();
    assert!(
        sync2.changes.is_empty(),
        "B11：第二次同步必须完全幂等无变更：{:?}",
        sync2.changes
    );
    let claude_personal = fs::read_to_string(f.user_home.join(".claude.json")).unwrap();
    assert!(
        claude_personal.contains(&unreg.display().to_string())
            && claude_personal.contains("\"gh\""),
        "B11：同步后 ~/.claude.json 必须保持个人层 MCP 不断连：{claude_personal}"
    );
}

/// B14：无法安全保注释编辑的 JSONC（如含重复键）在 `plan_sync` 中直接阻断整笔事务且不写账本。
#[test]
fn b14_unpreservable_jsonc_blocks_sync_without_mutating_ledger() {
    let f = fixture("b14-jsonc-dup");
    let k = kernel(&f);
    let agy_mcp = f.proj.join(".agents/mcp_config.json");
    write(
        &agy_mcp,
        "{\n  // duplicate key triggers B14 refusal\n  \"mcpServers\": {\n    \"dup\": { \"command\": \"a\" },\n    \"dup\": { \"command\": \"b\" }\n  }\n}\n",
    );
    let m = "[project]\ntargets = [\"antigravity\"]\nmode = \"vendor\"\n\n[mcp.added]\ncommand = \"npx\"\nargs = [\"-y\", \"added\"]\n";
    write(&f.proj.join("fangcun.toml"), m);
    let lp = k.plan_lock(&f.proj).unwrap();
    k.apply(&lp).unwrap();

    let sp = k.plan_sync(&f.proj).unwrap();
    assert!(sp.blocked, "无法无损编辑的 JSONC 必须阻断整笔计划：{sp:?}");
    assert!(
        sp.notes.iter().any(|n| n.tone == NoteTone::Danger),
        "应发出 Danger 级告警：{:?}",
        sp.notes
    );
    assert!(
        !sp.changes
            .iter()
            .any(|c| c.path.to_string_lossy().contains("ledgers")),
        "阻断的计划绝不可包含账本写入：{:?}",
        sp.changes
    );
    assert!(matches!(k.apply(&sp), Err(Error::Blocked(_))));
}

/// B15：回滚新建目录时若用户事后在其中新建了独立文件，绝不 `remove_tree` 误删用户文件。
#[test]
fn b15_rollback_preserves_post_snapshot_user_files_without_remove_tree() {
    let f = fixture("b15-rollback-keep-user-files");
    let k = kernel(&f);
    lock_and_sync(&k, &f, &manifest("vendor", TDD_DECL, false));
    let sync_rec = k
        .log(&RecordFilter::default())
        .unwrap()
        .into_iter()
        .find(|r| r.title.starts_with("同步"))
        .unwrap();

    let user_file = f.proj.join(".agents/skills/my-manual-skill/SKILL.md");
    write(&user_file, "# user handmade skill\n");

    let rb = k.plan_rollback_record(&sync_rec.id).unwrap();
    assert!(!rb.blocked, "{:?}", rb.notes);
    assert!(
        rb.notes
            .iter()
            .any(|n| n.tone == NoteTone::Warning && n.text.contains("保留")),
        "应提醒保留含新增文件的目录：{:?}",
        rb.notes
    );
    k.apply(&rb).unwrap();

    assert!(
        !f.proj.join(".agents/skills/tdd").exists(),
        "原同步产物 tdd 应被移除"
    );
    assert_eq!(
        fs::read_to_string(&user_file).unwrap(),
        "# user handmade skill\n",
        "B15：用户事后新建的文件必须完整保留！"
    );
}

/// B16：两个连续创建的 `Kernel` 实例签发的计划编号带不同代次前缀，绝不碰撞跨代误应用。
#[test]
fn b16_plan_ids_do_not_collide_across_kernel_generations() {
    let f = fixture("b16-plan-gen");
    let k1 = kernel(&f);
    lock_and_sync(&k1, &f, &manifest("link", TDD_DECL, false));
    let p1 = k1.plan_sync(&f.proj).unwrap();

    let k2 = kernel(&f);
    let p2 = k2.plan_sync(&f.proj).unwrap();
    assert_ne!(p1.id, p2.id, "不同代次 Kernel 签发的 plan.id 绝不可撞号");
    assert!(matches!(k2.apply(&p1), Err(Error::PlanNotFound(_))));
}

/// B17：只读内核拒绝 `search_assets(..., market=true)`，且检查漂移时不创建 `library/staging`。
#[test]
fn b17_readonly_kernel_blocks_market_search_and_drift_original_staging() {
    let f = fixture("b17-readonly");
    let kw = kernel(&f);
    lock_and_sync(&kw, &f, &manifest("link", TDD_DECL, false));
    // 改坏链接正本触发漂移（object = Some(...)，正常模式下 original() 会去建 staging 目录）。
    write(
        &f.proj.join(".agents/skills/tdd/SKILL.md"),
        "---\nname: tdd\n---\ndrifted-by-user\n",
    );
    let staging = f.home.library_dir().join("staging");
    let _ = fs::remove_dir_all(&staging);

    let kr = Kernel::with_home(f.home.clone(), Access::ReadOnly)
        .unwrap()
        .with_user_home(&f.user_home)
        .with_github_base(format!("file://{}", f.base.join("github").display()));

    assert!(matches!(
        kr.search_assets("tdd", true),
        Err(Error::ReadOnly(_))
    ));
    let _ = kr.effective_context(&f.proj, &claude()).unwrap();
    assert!(
        !staging.exists(),
        "B17：只读模式查询漂移绝不可创建 library/staging 目录"
    );
}

/// B18：包含 Antigravity 的项目 `plan_init` 默认 `vendor`，显式选 `link` 在 init 与 sync 均发出兼容告警。
#[test]
fn b18_antigravity_init_defaults_vendor_and_explicit_link_warns_in_init_and_sync() {
    let f = fixture("b18-agy-mode");
    let p = f.user_home.join("agy-proj");
    write(
        &p.join(".agents/mcp_config.json"),
        r#"{ "mcpServers": { "demo": { "command": "npx" } } }"#,
    );
    let k = Kernel::with_home(f.home.clone(), Access::ReadWrite)
        .unwrap()
        .with_user_home(&f.user_home)
        .with_project(&p);

    assert_eq!(k.suggest_mode(&p).mode, SyncMode::Vendor);
    let init_default = k.plan_init(&p, false, None).unwrap();
    k.apply(&init_default).unwrap();
    assert!(
        fs::read_to_string(p.join("fangcun.toml"))
            .unwrap()
            .contains("mode    = \"vendor\"")
    );

    // 显式选择 link 模式时 init 计划应告警。
    let p2 = f.user_home.join("agy-proj-link");
    fs::create_dir_all(p2.join(".agents/skills")).unwrap();
    let k2 = Kernel::with_home(f.home.clone(), Access::ReadWrite)
        .unwrap()
        .with_user_home(&f.user_home)
        .with_project(&p2)
        .with_github_base(format!("file://{}", f.base.join("github").display()));
    let init_link = k2.plan_init(&p2, false, Some(SyncMode::Link)).unwrap();
    assert!(
        init_link
            .notes
            .iter()
            .any(|n| n.tone == NoteTone::Warning && n.text.contains("Antigravity")),
        "显式选 link 时 init 应发告警：{:?}",
        init_link.notes
    );
    k2.apply(&init_link).unwrap();

    // sync 时继续发出兼容告警。
    write(
        &p2.join("fangcun.toml"),
        &format!("[project]\ntargets = [\"antigravity\"]\nmode = \"link\"\n\n[skills]\n{TDD_DECL}"),
    );
    let lp = k2.plan_lock(&p2).unwrap();
    k2.apply(&lp).unwrap();
    let sp = k2.plan_sync(&p2).unwrap();
    assert!(
        sp.notes
            .iter()
            .any(|n| n.tone == NoteTone::Warning && n.text.contains("Antigravity")),
        "link 模式同步 Antigravity 应发兼容告警：{:?}",
        sp.notes
    );
}

/// N01 + N02 + N14：本地源使用前重验敏感路径（防事后换软链）、`recheck_project` 基于内容哈希检出同秒编辑与删除、
/// `library::diff::diff_dirs` 对差异行执行规则 9 脱敏。
#[test]
fn n01_n02_n14_local_source_revalidation_manifest_hash_recheck_and_diff_redaction() {
    let f = fixture("n01-n02-n14");
    let k = kernel(&f);

    // N01：合法注册本地源后，目录被替换成指向 ~/.ssh 的软链 -> 使用时拒绝！
    let ssh_dir = f.user_home.join(".ssh");
    fs::create_dir_all(&ssh_dir).unwrap();
    let local_src = f.base.join("safe-local");
    write(
        &local_src.join("demo/SKILL.md"),
        "---\nname: demo\n---\nhi\n",
    );
    k.add_local_source("safe", &local_src).unwrap();
    fs::remove_dir_all(&local_src).unwrap();
    symlink(&ssh_dir, &local_src).unwrap();
    lock_and_sync(&k, &f, &manifest("link", "", false));
    assert!(
        k.plan_add(&f.proj, "local:safe@demo").is_err(),
        "N01：本地源事后被换链到 ~/.ssh 必须在使用时拒绝"
    );

    // N02：同一秒内改写 fangcun.toml 内容及删除 fangcun.lock，recheck_project 必须精确检出！
    let _ = k.recheck_project(Some(&f.proj)).unwrap();
    let ev_idle = k.recheck_project(Some(&f.proj)).unwrap();
    assert!(
        !ev_idle
            .iter()
            .any(|e| matches!(e, KernelEvent::ManifestChanged { .. })),
        "未改文件不应误报：{ev_idle:?}"
    );
    // 同秒修改 fangcun.toml（等长替换也会改变内容哈希）
    write(
        &f.proj.join("fangcun.toml"),
        &format!("{}\n# same-sec edit\n", manifest("link", "", false)),
    );
    let ev_edit = k.recheck_project(Some(&f.proj)).unwrap();
    assert!(
        ev_edit
            .iter()
            .any(|e| matches!(e, KernelEvent::ManifestChanged { .. })),
        "N02：同秒修改 fangcun.toml 必须触发 ManifestChanged：{ev_edit:?}"
    );
    // 删除 fangcun.lock 也必须检出！
    fs::remove_file(f.proj.join("fangcun.lock")).unwrap();
    let ev_del = k.recheck_project(Some(&f.proj)).unwrap();
    assert!(
        ev_del
            .iter()
            .any(|e| matches!(e, KernelEvent::ManifestChanged { .. })),
        "N02：删除 fangcun.lock 必须触发 ManifestChanged：{ev_del:?}"
    );

    // N14：library::diff::diff_dirs 对差异里的敏感凭据脱敏。
    let old_dir = f.base.join("diff-old");
    let new_dir = f.base.join("diff-new");
    write(
        &old_dir.join("SKILL.md"),
        "header\nTOKEN=ghp_old_secret_1111111111\n",
    );
    write(
        &new_dir.join("SKILL.md"),
        "header\nTOKEN=ghp_new_secret_2222222222\nAPI_KEY=sk-live-added-3333333333\n",
    );
    let diffs = crate::library::diff::diff_dirs(Some(&old_dir), &new_dir);
    let diffs_json = serde_json::to_string(&diffs).unwrap();
    assert!(
        !diffs_json.contains("ghp_old_secret_1111111111"),
        "{diffs_json}"
    );
    assert!(
        !diffs_json.contains("ghp_new_secret_2222222222"),
        "{diffs_json}"
    );
    assert!(
        !diffs_json.contains("sk-live-added-3333333333"),
        "{diffs_json}"
    );
    assert!(diffs_json.contains("[REDACTED]"), "{diffs_json}");
}

/// Wave 2 Item 1：来自同一来源、带相同前缀（如 `lark-*`）的多个全局 skill 在 `global_overview` 中
/// 必须各自独立展示为 `count == 1` 的一行，绝不折叠合并成 `lark-*`。
#[test]
fn wave2_item1_global_overview_emits_every_lark_skill_independently() {
    let f = fixture("wave2-item1-lark-global");
    let names = ["lark-doc", "lark-im", "lark-base", "lark-calendar"];
    for name in names {
        write(
            &f.user_home.join(format!(".agents/skills/{name}/SKILL.md")),
            &format!("---\nname: {name}\ndescription: {name} desc\n---\nbody\n"),
        );
        write(
            &f.user_home.join(format!(".claude/skills/{name}/SKILL.md")),
            &format!("---\nname: {name}\ndescription: {name} desc\n---\nbody\n"),
        );
    }
    // 写入同来源全局锁，确保原先会触发 `group_global_skills` 合并的条件全部满足。
    write(
        &f.user_home.join(".agents/.skill-lock.json"),
        r#"{
  "version": 1,
  "skills": {
    "lark-doc": { "source": "acme/lark-skills" },
    "lark-im": { "source": "acme/lark-skills" },
    "lark-base": { "source": "acme/lark-skills" },
    "lark-calendar": { "source": "acme/lark-skills" }
  }
}"#,
    );

    let k = kernel(&f);
    for tool in [claude(), codex(), agy()] {
        let ov = k.global_overview(&tool).unwrap();
        let skill_rows: Vec<_> = ov
            .rows
            .iter()
            .filter(|r| r.kind == AssetKind::Skill)
            .collect();
        assert_eq!(
            skill_rows.len(),
            names.len(),
            "{} 全局视图不应折叠同前缀 skill：{skill_rows:?}",
            tool.0
        );
        for name in names {
            let row = skill_rows
                .iter()
                .find(|r| r.name == name)
                .unwrap_or_else(|| panic!("{} 缺少独立行 {name}: {skill_rows:?}", tool.0));
            assert_eq!(row.id, format!("skill:{name}"));
            assert_eq!(row.count, 1);
            assert_eq!(row.members, vec![name.to_owned()]);
        }
        assert!(
            !skill_rows
                .iter()
                .any(|r| r.name.contains('*') || r.count > 1),
            "{} 仍出现折叠行：{skill_rows:?}",
            tool.0
        );
    }
}
