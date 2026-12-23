//! Wave 1 W1-C 端到端测试的公共夹具：临时主目录、临时项目、内存钥匙串。
#![allow(dead_code)]

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;

use fangcun_core::model::SyncMode;
use fangcun_core::paths::FangcunHome;
use fangcun_core::secrets::{MemoryStore, SecretStore};
use fangcun_core::{Access, Kernel};

pub struct Fixture {
    pub base: PathBuf,
    pub home: PathBuf,
    pub store: Arc<MemoryStore>,
}

impl Fixture {
    /// 放在 `target/` 下：扫描器把系统临时目录当作「不是项目」。
    pub fn new(name: &str) -> Self {
        let base = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("w1c-{name}"));
        let _ = fs::remove_dir_all(&base);
        let home = base.join("home");
        for dir in [".claude", ".codex", ".gemini/config", ".agents"] {
            fs::create_dir_all(home.join(dir)).unwrap();
        }
        let base = base.canonicalize().unwrap();
        let home = base.join("home");
        Self {
            base,
            home,
            store: Arc::new(MemoryStore::default()),
        }
    }

    pub fn fangcun(&self) -> FangcunHome {
        FangcunHome::at(self.home.join(".fangcun"))
    }

    /// 一个新项目目录（带 `.git` 目录，未接入）。
    pub fn project_dir(&self, name: &str) -> PathBuf {
        let root = self.home.join("code").join(name);
        fs::create_dir_all(root.join(".git")).unwrap();
        root
    }

    /// 一个接入好的项目：清单写明目标工具和同步方式。
    pub fn project(&self, name: &str, targets: &str, mode: SyncMode) -> PathBuf {
        let root = self.project_dir(name);
        let mode_text = match mode {
            SyncMode::Link => "link",
            SyncMode::Vendor => "vendor",
        };
        write(
            &root.join("fangcun.toml"),
            &format!("[project]\ntargets = [{targets}]\nmode = \"{mode_text}\"\n"),
        );
        let kernel = self.kernel(&[&root]);
        let plan = kernel.plan_init(&root, false, Some(mode)).unwrap();
        kernel.apply(&plan).unwrap();
        root
    }

    pub fn kernel(&self, projects: &[&Path]) -> Kernel {
        let store: Arc<dyn SecretStore> = self.store.clone();
        let mut kernel = Kernel::with_home(self.fangcun(), Access::ReadWrite)
            .unwrap()
            .with_user_home(&self.home)
            .with_secret_store(store);
        for root in projects {
            kernel = kernel.with_project(root.to_path_buf());
        }
        kernel
    }

    /// 全部活动记录与快照目录里的文本拼在一起，查明文用。
    pub fn state_text(&self) -> String {
        let mut out = String::new();
        collect_text(&self.home.join(".fangcun"), &mut out);
        out
    }
}

fn collect_text(dir: &Path, out: &mut String) {
    for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
        let path = entry.path();
        match fs::symlink_metadata(&path) {
            Ok(meta) if meta.is_dir() => collect_text(&path, out),
            Ok(meta) if meta.is_file() => {
                out.push_str(&String::from_utf8_lossy(&fs::read(&path).unwrap()));
            }
            _ => {}
        }
    }
}

pub fn write(path: &Path, text: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

pub fn read(path: &Path) -> String {
    fs::read_to_string(path).unwrap()
}

pub fn skill(dir: &Path, name: &str, body: &str) {
    write(
        &dir.join("SKILL.md"),
        &format!("---\nname: {name}\ndescription: {name}\n---\n{body}\n"),
    );
}

pub fn is_symlink(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_symlink())
}

pub fn git(dir: &Path, args: &[&str]) {
    let status = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args([
            "-c",
            "user.name=t",
            "-c",
            "user.email=t@example.invalid",
            "-c",
            "commit.gpgsign=false",
        ])
        .args(args)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .status()
        .unwrap();
    assert!(status.success(), "git {args:?}");
}

/// 目录里每个文件的相对路径和内容。
pub fn tree(dir: &Path) -> Vec<(String, Vec<u8>)> {
    fn walk(root: &Path, dir: &Path, out: &mut Vec<(String, Vec<u8>)>) {
        for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
            let path = entry.path();
            let rel = path.strip_prefix(root).unwrap().display().to_string();
            let meta = fs::symlink_metadata(&path).unwrap();
            if meta.is_dir() {
                walk(root, &path, out);
            } else if meta.file_type().is_symlink() {
                let target = fs::read_link(&path).unwrap();
                out.push((rel, target.display().to_string().into_bytes()));
            } else {
                out.push((rel, fs::read(&path).unwrap()));
            }
        }
    }
    let mut out = Vec::new();
    walk(dir, dir, &mut out);
    out.sort();
    out
}
