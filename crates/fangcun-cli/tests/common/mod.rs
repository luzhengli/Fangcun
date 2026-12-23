//! 端到端测试的公共环境：真实的 `fangcun` 二进制，HOME 与方寸目录都在临时目录里。
//!
//! 环境变量清空后只给这几个，不会读到本机的任何工具配置。代理指向一个没人听的端口，
//! 万一某条路径要联网会立刻失败。用例里没有任何密钥引用，不碰系统钥匙串。

#![allow(dead_code)]

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

pub struct Env {
    pub base: PathBuf,
    pub home: PathBuf,
    pub proj: PathBuf,
}

#[derive(Debug)]
pub struct Out {
    pub code: i32,
    pub stdout: String,
    pub stderr: String,
}

impl Out {
    pub fn ok(self) -> Self {
        assert_eq!(self.code, 0, "应当成功：{self:#?}");
        self
    }

    pub fn fail(self) -> Self {
        assert_ne!(self.code, 0, "应当失败：{self:#?}");
        self
    }

    pub fn all(&self) -> String {
        format!("{}{}", self.stdout, self.stderr)
    }

    pub fn has(self, needle: &str) -> Self {
        assert!(self.all().contains(needle), "缺「{needle}」：{self:#?}");
        self
    }

    pub fn lacks(self, needle: &str) -> Self {
        assert!(
            !self.all().contains(needle),
            "不该有「{needle}」：{self:#?}"
        );
        self
    }

    pub fn json(&self) -> serde_json::Value {
        serde_json::from_str(&self.stdout)
            .unwrap_or_else(|e| panic!("stdout 不是一份 JSON（{e}）：{self:#?}"))
    }

    /// 输出里打印的撤销命令，例如 `fangcun rollback 2 --global`。
    pub fn rollback_commands(&self) -> Vec<String> {
        self.stdout
            .lines()
            .filter_map(|line| {
                line.split_once("撤销命令：")
                    .map(|(_, c)| c.trim().to_owned())
            })
            .collect()
    }
}

impl Drop for Env {
    fn drop(&mut self) {
        let _ = Command::new("chmod")
            .args(["-R", "u+w"])
            .arg(&self.base)
            .status();
        let _ = fs::remove_dir_all(&self.base);
    }
}

pub fn write(path: &Path, text: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

pub fn skill(dir: &Path, name: &str, body: &str) {
    write(
        &dir.join("SKILL.md"),
        &format!("---\nname: {name}\ndescription: {name} skill\n---\n\n{body}\n"),
    );
}

pub fn is_link(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_symlink())
}

impl Env {
    /// `home/my-skills` 是一个带 `harness` 的 git 仓库，`home/proj` 用软链挂它；
    /// 全局层有一个 `gamma`。
    pub fn new(tag: &str) -> Self {
        let base = std::env::temp_dir().join(format!("fangcun-e2e-{}-{tag}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        fs::create_dir_all(base.join("home")).unwrap();
        let base = fs::canonicalize(base).unwrap();
        let home = base.join("home");
        let proj = home.join("proj");
        let env = Self { base, home, proj };
        let repo = env.home.join("my-skills");
        skill(&repo.join("harness"), "harness", "v1 body");
        env.git(&repo, &["init", "-qb", "main"]);
        env.commit(&repo, "v1");
        fs::create_dir_all(env.proj.join(".claude/skills")).unwrap();
        std::os::unix::fs::symlink(
            repo.join("harness"),
            env.proj.join(".claude/skills/harness"),
        )
        .unwrap();
        env.git(&env.proj, &["init", "-qb", "main"]);
        skill(
            &env.home.join(".claude/skills/gamma"),
            "gamma",
            "gamma body",
        );
        env
    }

    pub fn git(&self, dir: &Path, args: &[&str]) {
        let status = Command::new("git")
            .current_dir(dir)
            .env_clear()
            .env("PATH", "/usr/bin:/bin")
            .env("HOME", &self.home)
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .args(["-c", "user.name=t", "-c", "user.email=t@example.invalid"])
            .args(args)
            .status()
            .unwrap();
        assert!(status.success(), "git {args:?} 失败");
    }

    pub fn commit(&self, dir: &Path, message: &str) {
        self.git(dir, &["add", "-A"]);
        self.git(dir, &["commit", "-qm", message]);
    }

    pub fn command(&self, cwd: &Path, args: &[&str]) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_fangcun"));
        command
            .current_dir(cwd)
            .env_clear()
            .env("PATH", "/usr/bin:/bin")
            .env("HOME", &self.home)
            .env("FANGCUN_HOME", self.home.join(".fangcun"))
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("https_proxy", "http://127.0.0.1:9")
            .env("http_proxy", "http://127.0.0.1:9")
            .stdin(Stdio::null())
            .args(args);
        command
    }

    pub fn run_in(&self, cwd: &Path, args: &[&str]) -> Out {
        let out = self.command(cwd, args).output().unwrap();
        Out {
            code: out.status.code().unwrap_or(-1),
            stdout: String::from_utf8(out.stdout).unwrap(),
            stderr: String::from_utf8(out.stderr).unwrap(),
        }
    }

    /// 在项目目录里运行。
    pub fn run(&self, args: &[&str]) -> Out {
        self.run_in(&self.proj, args)
    }

    /// 照打印出来的命令再跑一遍（只认 `fangcun …` 和 `cd … && fangcun …`），加上 `--yes`。
    pub fn replay(&self, command: &str) -> Out {
        let (cwd, rest) = match command.strip_prefix("cd ") {
            Some(rest) => {
                let (dir, rest) = rest.split_once(" && ").unwrap();
                (PathBuf::from(dir.trim_matches('\'')), rest)
            }
            None => (self.proj.clone(), command),
        };
        let mut args = vec!["--yes"];
        args.extend(rest.strip_prefix("fangcun ").unwrap().split_whitespace());
        self.run_in(&cwd, &args)
    }

    /// 登记并同步项目。
    pub fn adopted_project(&self, mode: &str) {
        self.run(&["--yes", "init", "--from-existing"]).ok();
        if mode == "vendor" {
            let manifest = self.read("fangcun.toml").replace("\"link\"", "\"vendor\"");
            write(&self.proj.join("fangcun.toml"), &manifest);
        }
        self.run(&["--yes", "sync"]).ok();
    }

    pub fn read(&self, rel: &str) -> String {
        fs::read_to_string(self.proj.join(rel)).unwrap()
    }
}
