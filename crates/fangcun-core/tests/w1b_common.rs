//! W1-B 端到端测试共用的夹具：临时目录里的主目录、项目和本地来源 git 仓库，只经 `Kernel` 门面。
#![allow(dead_code)]

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;

use fangcun_core::library::source::Sources;
use fangcun_core::manifest::Lock;
use fangcun_core::materializer::{ChangeOp, ChangePlan};
use fangcun_core::paths::FangcunHome;
use fangcun_core::secrets::MemoryStore;
use fangcun_core::{Access, Kernel};

pub struct Fixture {
    pub base: PathBuf,
    pub user_home: PathBuf,
    pub home: FangcunHome,
    pub proj: PathBuf,
    pub mine: PathBuf,
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.base);
    }
}

pub fn git(dir: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(["-c", "commit.gpgsign=false", "-c", "tag.gpgsign=false"])
        .args(args)
        .env("GIT_AUTHOR_NAME", "t")
        .env("GIT_AUTHOR_EMAIL", "t@example.com")
        .env("GIT_COMMITTER_NAME", "t")
        .env("GIT_COMMITTER_EMAIL", "t@example.com")
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).trim().to_owned()
}

pub fn write(path: &Path, text: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

pub fn read(path: &Path) -> String {
    fs::read_to_string(path).unwrap()
}

pub const SKILL: &str = "---\nname: harness\n---\nline one\nline two\n";

pub fn init_repo(dir: &Path) {
    git(dir, &["init", "-q", "-b", "main"]);
    git(dir, &["config", "user.name", "t"]);
    git(dir, &["config", "user.email", "t@example.com"]);
    git(dir, &["config", "commit.gpgsign", "false"]);
}

pub fn commit_all(dir: &Path, message: &str) -> String {
    git(dir, &["add", "-A"]);
    git(dir, &["commit", "-q", "-m", message]);
    git(dir, &["rev-parse", "HEAD"])
}

/// 本地来源 `mine`：`harness`（正文、脚本、参考文档）和仓库根的 `README.md`。
pub fn fixture(name: &str) -> Fixture {
    let temp = fs::canonicalize(std::env::temp_dir()).unwrap();
    let base = temp.join(format!("fangcun-w1b-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&base);
    let user_home = base.join("home");
    let proj = user_home.join("proj");
    fs::create_dir_all(proj.join(".git")).unwrap();
    write(&proj.join("AGENTS.md"), "# 规则\n");

    let mine = base.join("mine");
    write(&mine.join("harness/SKILL.md"), SKILL);
    write(&mine.join("harness/scripts/run.sh"), "echo one\n");
    fs::set_permissions(
        mine.join("harness/scripts/run.sh"),
        fs::Permissions::from_mode(0o755),
    )
    .unwrap();
    write(&mine.join("harness/docs/ref.md"), "ref\n");
    write(&mine.join("README.md"), "readme\n");
    init_repo(&mine);
    commit_all(&mine, "one");

    let home = FangcunHome::at(user_home.join(".fangcun"));
    let fixture = Fixture {
        base,
        user_home,
        home,
        proj,
        mine,
    };
    register(&fixture, std::slice::from_ref(&fixture.proj));
    Sources::open(&fixture.home)
        .remember_local("mine", &fixture.mine)
        .unwrap();
    fixture
}

pub fn register(f: &Fixture, projects: &[PathBuf]) {
    let text: String = projects
        .iter()
        .map(|p| {
            format!(
                "[[project]]\npath = \"{}\"\nregistered = \"2026-11-19T00:00:00Z\"\n\n",
                p.display()
            )
        })
        .collect();
    write(&f.home.projects_file(), &text);
}

pub fn kernel(f: &Fixture) -> Kernel {
    Kernel::with_home(f.home.clone(), Access::ReadWrite)
        .unwrap()
        .with_user_home(&f.user_home)
        .with_project(&f.proj)
        .with_secret_store(Arc::new(MemoryStore::default()))
        .with_github_base(format!("file://{}", f.base.join("github").display()))
}

pub fn manifest(mode: &str, skills: &str) -> String {
    format!(
        "[project]\ntargets = [\"claude-code\", \"codex\"]\nmode = \"{mode}\"\n\n[skills]\n{skills}\n"
    )
}

pub const HARNESS: &str = "harness = { source = \"local:mine\" }";

pub fn lock_and_sync(k: &Kernel, proj: &Path, manifest: &str) {
    write(&proj.join("fangcun.toml"), manifest);
    k.apply(&k.plan_lock(proj).unwrap()).unwrap();
    k.apply(&k.plan_sync(proj).unwrap()).unwrap();
}

pub fn lock(proj: &Path) -> Lock {
    Lock::load(proj).unwrap().unwrap()
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Node {
    Dir,
    File(Vec<u8>, u32),
    Link(PathBuf),
}

fn walk(path: &Path, out: &mut BTreeMap<PathBuf, Node>) {
    let Ok(meta) = fs::symlink_metadata(path) else {
        return;
    };
    if meta.file_type().is_symlink() {
        out.insert(path.to_owned(), Node::Link(fs::read_link(path).unwrap()));
    } else if meta.is_dir() {
        out.insert(path.to_owned(), Node::Dir);
        for entry in fs::read_dir(path).unwrap().flatten() {
            if entry.file_name() != ".git" {
                walk(&entry.path(), out);
            }
        }
    } else {
        out.insert(
            path.to_owned(),
            Node::File(fs::read(path).unwrap(), meta.permissions().mode() & 0o777),
        );
    }
}

/// 项目、来源仓库、资产库里**已有的**正本、同步台账的现状。
pub fn tree(f: &Fixture, objects: &[PathBuf]) -> BTreeMap<PathBuf, Node> {
    let mut out = BTreeMap::new();
    walk(&f.proj, &mut out);
    walk(&f.mine, &mut out);
    walk(&f.home.state_dir(), &mut out);
    for object in objects {
        walk(object, &mut out);
    }
    out
}

pub fn objects(f: &Fixture) -> Vec<PathBuf> {
    fs::read_dir(f.home.library_dir().join("objects"))
        .map(|d| d.flatten().map(|e| e.path()).collect())
        .unwrap_or_default()
}

fn absolute(f: &Fixture, shown: &Path) -> PathBuf {
    match shown.strip_prefix("~") {
        Ok(rest) => f.user_home.join(rest),
        Err(_) if shown.is_absolute() => shown.to_owned(),
        Err(_) => f.proj.join(shown),
    }
}

/// 应用计划，断言磁盘上变了的路径（和变法）正好是计划列出的那些。
pub fn apply_exactly(f: &Fixture, k: &Kernel, plan: &ChangePlan) {
    let objects = objects(f);
    let before = tree(f, &objects);
    k.apply(plan).unwrap();
    let after = tree(f, &objects);
    let changed: BTreeSet<(PathBuf, &str)> = before
        .keys()
        .chain(after.keys())
        .filter_map(|path| match (before.get(path), after.get(path)) {
            (None, Some(_)) => Some((path.clone(), "add")),
            (Some(_), None) => Some((path.clone(), "remove")),
            (a, b) if a != b => Some((path.clone(), "modify")),
            _ => None,
        })
        .collect();
    let listed: BTreeSet<(PathBuf, &str)> = plan
        .changes
        .iter()
        // 「在源仓库提交」那一行不是某个文件。
        .filter(|c| !c.path.to_string_lossy().ends_with("mine/.git"))
        .map(|c| {
            let op = match c.op {
                ChangeOp::Add => "add",
                ChangeOp::Modify => "modify",
                ChangeOp::Remove => "remove",
            };
            (absolute(f, &c.path), op)
        })
        .collect();
    let missing: Vec<_> = changed.difference(&listed).collect();
    let extra: Vec<_> = listed.difference(&changed).collect();
    assert!(
        missing.is_empty() && extra.is_empty(),
        "动了但没列：{missing:#?}\n列了但没动：{extra:#?}"
    );
}
