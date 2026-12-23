//! 第二轮审查修复 FIX2-WRITE。假密钥只用来比对，断言失败时不打印内容。

mod w1b_common;
mod w1c_common;

use std::fs;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::Path;

use fangcun_core::Error;
use fangcun_core::materializer::drift::DriftChoice;
use w1b_common as b;

fn mode_of(path: &Path) -> u32 {
    fs::metadata(path).unwrap().permissions().mode() & 0o777
}

/// 目录里直接子项的实际名字（大小写照盘上记的）。
fn names(dir: &Path) -> Vec<String> {
    let mut out: Vec<String> = fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    out.sort();
    out
}

/// 只改大小写的改名：经一个中间名字，两种盘上都成立。
fn rename_case(dir: &Path, from: &str, to: &str) {
    let tmp = dir.join("renaming.tmp");
    fs::rename(dir.join(from), &tmp).unwrap();
    fs::rename(tmp, dir.join(to)).unwrap();
}

// ───────────── 1：写回源仓库的提交清单预览后变了就作废 ─────────────

fn promote_with_ignore(before: &str, after: &str, name: &str) {
    let f = b::fixture(name);
    b::write(&f.mine.join(".gitignore"), before);
    b::commit_all(&f.mine, "ignore");
    let k = b::kernel(&f);
    b::lock_and_sync(&k, &f.proj, &b::manifest("vendor", b::HARNESS));
    let copy = f.proj.join(".agents/skills/harness");
    b::write(&copy.join("SKILL.md"), &format!("{}agent line\n", b::SKILL));
    b::write(&copy.join("notes.log"), "mine only\n");
    let plan = k
        .plan_drift(&f.proj, "harness", DriftChoice::Promote)
        .unwrap();
    // 忽略规则在 skill 目录外面，这一项的工作区仍是干净的。
    b::write(&f.mine.join(".gitignore"), after);
    let head = b::git(&f.mine, &["rev-parse", "HEAD"]);
    let skill_before = b::read(&f.mine.join("harness/SKILL.md"));
    let snapshots = f.home.snapshots_dir();
    let count = |dir: &Path| fs::read_dir(dir).map(|d| d.count()).unwrap_or(0);
    let taken = (count(&snapshots), count(&snapshots.join("objects")));
    let err = k.apply(&plan).unwrap_err();
    assert!(matches!(err, Error::StalePlan(_)), "{err:?}");
    assert_eq!(b::git(&f.mine, &["rev-parse", "HEAD"]), head);
    assert_eq!(b::read(&f.mine.join("harness/SKILL.md")), skill_before);
    assert!(!f.mine.join("harness/notes.log").exists());
    assert_eq!(
        (count(&snapshots), count(&snapshots.join("objects"))),
        taken,
        "留快照之前就该停下"
    );
}

#[test]
fn promote_is_stale_when_an_ignored_file_stops_being_ignored() {
    promote_with_ignore("*.log\n", "*.tmp\n", "f2-1-unignored");
}

#[test]
fn promote_is_stale_when_a_new_file_becomes_ignored() {
    promote_with_ignore("*.tmp\n", "*.log\n", "f2-1-ignored");
}

// ───────────── 2：只改大小写的改名 ─────────────

fn cased(name: &str) -> (b::Fixture, fangcun_core::Kernel) {
    let f = b::fixture(name);
    b::write(&f.mine.join("harness/Sub/file.txt"), "one\n");
    b::write(&f.mine.join("harness/Sub/Deep/leaf.txt"), "leaf\n");
    b::commit_all(&f.mine, "sub");
    let k = b::kernel(&f);
    b::lock_and_sync(&k, &f.proj, &b::manifest("vendor", b::HARNESS));
    (f, k)
}

fn tracked(f: &b::Fixture) -> Vec<String> {
    b::git(
        &f.mine,
        &["ls-tree", "-r", "--name-only", "HEAD", "harness"],
    )
    .lines()
    .map(str::to_owned)
    .collect()
}

fn assert_written_back(f: &b::Fixture, dir: &str, file: &str) {
    let source = f.mine.join("harness");
    assert!(
        names(&source).contains(&dir.to_owned()),
        "{:?}",
        names(&source)
    );
    assert!(
        names(&source.join(dir)).contains(&file.to_owned()),
        "{:?}",
        names(&source.join(dir))
    );
    assert_eq!(b::read(&source.join(dir).join(file)), "one\n");
    let all = tracked(f);
    assert!(all.contains(&format!("harness/{dir}/{file}")), "{all:?}");
}

#[test]
fn promote_writes_back_a_directory_renamed_only_by_case() {
    let (f, k) = cased("f2-2-dir");
    let copy = f.proj.join(".agents/skills/harness");
    rename_case(&copy, "Sub", "sub");
    let plan = k
        .plan_drift(&f.proj, "harness", DriftChoice::Promote)
        .unwrap();
    k.apply(&plan).unwrap();
    assert_written_back(&f, "sub", "file.txt");
    assert_eq!(b::read(&f.mine.join("harness/sub/Deep/leaf.txt")), "leaf\n");
    assert!(!tracked(&f).iter().any(|p| p.starts_with("harness/Sub/")));
}

#[test]
fn promote_writes_back_a_renamed_directory_with_a_renamed_file() {
    let (f, k) = cased("f2-2-both");
    let copy = f.proj.join(".agents/skills/harness");
    rename_case(&copy, "Sub", "sub");
    fs::rename(copy.join("sub/file.txt"), copy.join("sub/other.txt")).unwrap();
    let plan = k
        .plan_drift(&f.proj, "harness", DriftChoice::Promote)
        .unwrap();
    k.apply(&plan).unwrap();
    assert_written_back(&f, "sub", "other.txt");
}

#[test]
fn a_failed_case_only_promote_puts_the_source_names_back() {
    let (f, k) = cased("f2-2-undo");
    let copy = f.proj.join(".agents/skills/harness");
    rename_case(&copy, "Sub", "sub");
    let plan = k
        .plan_drift(&f.proj, "harness", DriftChoice::Promote)
        .unwrap();
    b::write(&f.mine.join("README.md"), "moved\n");
    b::commit_all(&f.mine, "someone else");
    k.apply(&plan).unwrap_err();
    let source = f.mine.join("harness");
    assert!(
        names(&source).contains(&"Sub".to_owned()),
        "{:?}",
        names(&source)
    );
    assert!(!names(&source).contains(&"sub".to_owned()));
    assert_eq!(names(&source.join("Sub")), ["Deep", "file.txt"]);
    assert_eq!(b::read(&source.join("Sub/file.txt")), "one\n");
    assert_eq!(b::read(&source.join("Sub/Deep/leaf.txt")), "leaf\n");
}

#[test]
fn discarding_case_only_renames_keeps_every_file_and_can_be_rolled_back() {
    let (f, k) = cased("f2-2-discard");
    let copy = f.proj.join(".agents/skills/harness");
    rename_case(&copy, "Sub", "sub");
    rename_case(&copy.join("docs"), "ref.md", "REF.md");
    let plan = k
        .plan_drift(&f.proj, "harness", DriftChoice::Discard)
        .unwrap();
    let applied = k.apply(&plan).unwrap();
    assert!(
        names(&copy).contains(&"Sub".to_owned()),
        "{:?}",
        names(&copy)
    );
    assert_eq!(b::read(&copy.join("Sub/file.txt")), "one\n");
    assert_eq!(b::read(&copy.join("Sub/Deep/leaf.txt")), "leaf\n");
    assert_eq!(names(&copy.join("docs")), ["ref.md"]);

    let back = k.plan_rollback_record(&applied.record).unwrap();
    k.apply(&back).unwrap();
    assert!(
        names(&copy).contains(&"sub".to_owned()),
        "{:?}",
        names(&copy)
    );
    assert_eq!(b::read(&copy.join("sub/file.txt")), "one\n");
    assert_eq!(b::read(&copy.join("sub/Deep/leaf.txt")), "leaf\n");
    assert_eq!(names(&copy.join("docs")), ["REF.md"]);
    assert_eq!(b::read(&copy.join("docs/REF.md")), "ref\n");
}

#[test]
fn syncing_an_upstream_case_only_rename_keeps_the_files() {
    let (f, k) = cased("f2-2-sync");
    b::git(&f.mine, &["mv", "harness/Sub", "harness/tmp"]);
    b::git(&f.mine, &["mv", "harness/tmp", "harness/sub"]);
    b::write(
        &f.mine.join("harness/SKILL.md"),
        &format!("{}two\n", b::SKILL),
    );
    b::commit_all(&f.mine, "rename");
    k.apply(&k.plan_lock(&f.proj).unwrap()).unwrap();
    k.apply(&k.plan_sync(&f.proj).unwrap()).unwrap();
    let copy = f.proj.join(".agents/skills/harness");
    assert!(
        names(&copy).contains(&"sub".to_owned()),
        "{:?}",
        names(&copy)
    );
    assert_eq!(b::read(&copy.join("sub/file.txt")), "one\n");
    assert_eq!(b::read(&copy.join("sub/Deep/leaf.txt")), "leaf\n");
}

// ───────────── 3：拷入仓库时的软链上级与可执行位 ─────────────

fn takeover(name: &str, prepare: impl Fn(&Path)) -> std::path::PathBuf {
    let f = b::fixture(name);
    let k = b::kernel(&f);
    b::write(
        &f.proj.join("fangcun.toml"),
        &b::manifest("vendor", b::HARNESS),
    );
    k.apply(&k.plan_lock(&f.proj).unwrap()).unwrap();
    let dest = f.proj.join(".agents/skills/harness");
    prepare(&dest);
    k.apply(&k.plan_sync(&f.proj).unwrap()).unwrap();
    let kept = f.base.join("kept");
    fs::create_dir_all(&kept).unwrap();
    // 夹具销毁前把结果挪出来。
    let script = dest.join("scripts/run.sh");
    assert!(
        !fs::symlink_metadata(dest.join("scripts"))
            .unwrap()
            .file_type()
            .is_symlink(),
        "scripts 应该是实体目录"
    );
    assert_eq!(b::read(&script), "echo one\n");
    assert_eq!(mode_of(&script), 0o755);
    dest
}

#[test]
fn sync_fills_a_directory_that_replaces_a_link_to_the_same_bytes() {
    takeover("f2-3-same", |dest| {
        b::write(&dest.join("SKILL.md"), "old\n");
        b::write(&dest.join("real/run.sh"), "echo one\n");
        symlink("real", dest.join("scripts")).unwrap();
    });
}

#[test]
fn sync_fills_a_directory_that_replaces_a_link_to_other_bytes() {
    takeover("f2-3-other", |dest| {
        b::write(&dest.join("SKILL.md"), "old\n");
        b::write(&dest.join("real/run.sh"), "echo old\n");
        symlink("real", dest.join("scripts")).unwrap();
    });
}

#[test]
fn sync_restores_the_executable_bit_when_the_bytes_already_match() {
    takeover("f2-3-mode", |dest| {
        b::write(&dest.join("SKILL.md"), "old\n");
        b::write(&dest.join("scripts/run.sh"), "echo one\n");
        fs::set_permissions(
            dest.join("scripts/run.sh"),
            fs::Permissions::from_mode(0o644),
        )
        .unwrap();
    });
}
