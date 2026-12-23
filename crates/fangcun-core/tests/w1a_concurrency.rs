//! 跨进程写锁（C-07、K-23）：起多个子进程同时写同一批文件。
//! 凡是返回成功的写入都在最终文件里，其余返回错误。

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Child, Command};
use std::sync::Arc;
use std::time::{Duration, Instant};

use fangcun_core::Error;
use fangcun_core::kernel::{Access, Kernel};
use fangcun_core::manifest::ManifestEdit;
use fangcun_core::model::AssetKind;
use fangcun_core::paths::FangcunHome;
use fangcun_core::secrets::MemoryStore;

const ROLE: &str = "W1A_ROLE";
const BASE: &str = "W1A_BASE";
const INDEX: &str = "W1A_INDEX";

struct Temp(PathBuf);

impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn temp(name: &str) -> Temp {
    let base = std::env::temp_dir().join(format!("fangcun-w1a-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&base);
    fs::create_dir_all(&base).unwrap();
    Temp(base.canonicalize().unwrap())
}

fn kernel(base: &Path) -> Kernel {
    let user_home = base.join("home");
    Kernel::with_home(
        FangcunHome::at(user_home.join(".fangcun")),
        Access::ReadWrite,
    )
    .unwrap()
    .with_user_home(&user_home)
    .with_secret_store(Arc::new(MemoryStore::default()))
}

fn project(base: &Path, index: usize) -> PathBuf {
    base.join(format!("home/p{index}"))
}

fn write(path: &Path, text: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

fn wait_for(path: &Path) {
    let start = Instant::now();
    while !path.exists() {
        assert!(start.elapsed() < Duration::from_secs(60), "{path:?}");
        std::thread::sleep(Duration::from_millis(2));
    }
}

fn spawn(base: &Path, role: &str, index: usize) -> Child {
    Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "child", "--nocapture", "--test-threads=1"])
        .env(ROLE, role)
        .env(BASE, base)
        .env(INDEX, index.to_string())
        .stdout(std::process::Stdio::null())
        .spawn()
        .unwrap()
}

/// 子进程入口：没有环境变量时什么都不做。
#[test]
fn child() {
    let Ok(role) = std::env::var(ROLE) else {
        return;
    };
    let base = PathBuf::from(std::env::var(BASE).unwrap());
    let index: usize = std::env::var(INDEX).unwrap().parse().unwrap();
    if role == "hold-lock" {
        let file = fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(base.join("home/.fangcun/lock"))
            .unwrap();
        file.lock().unwrap();
        fs::write(base.join("ready-0"), "").unwrap();
        std::thread::sleep(Duration::from_secs(120));
        return;
    }
    let kernel = kernel(&base);
    let root = project(&base, index);
    let plan = |kernel: &Kernel| match role.as_str() {
        "disable" | "disable-retry" => kernel.plan_sync_with(
            &root,
            &[ManifestEdit::Disable {
                kind: AssetKind::Mcp,
                names: vec!["ctx7".to_owned()],
            }],
        ),
        "init" => kernel.plan_init(&root, false, None),
        other => panic!("{other}"),
    };
    let first = plan(&kernel).unwrap();
    assert!(!first.changes.is_empty());
    fs::write(base.join(format!("ready-{index}")), "").unwrap();
    wait_for(&base.join("go"));
    let mut outcome = kernel.apply(&first);
    if role == "disable-retry" {
        for _ in 0..200 {
            match &outcome {
                Err(Error::StalePlan(_)) => {}
                _ => break,
            }
            outcome = kernel.apply(&plan(&kernel).unwrap());
        }
    }
    let text = match outcome {
        Ok(_) => "ok".to_owned(),
        Err(e) => e.code().to_owned(),
    };
    fs::write(base.join(format!("result-{index}")), text).unwrap();
}

/// 所有子进程都出好计划后一起应用，返回各自的结果。
fn race(base: &Path, role: &str, count: usize) -> Vec<String> {
    for i in 0..count {
        let _ = fs::remove_file(base.join(format!("ready-{i}")));
        let _ = fs::remove_file(base.join(format!("result-{i}")));
    }
    let _ = fs::remove_file(base.join("go"));
    let children: Vec<Child> = (0..count).map(|i| spawn(base, role, i)).collect();
    for i in 0..count {
        wait_for(&base.join(format!("ready-{i}")));
    }
    fs::write(base.join("go"), "").unwrap();
    for mut child in children {
        assert!(child.wait().unwrap().success());
    }
    (0..count)
        .map(|i| fs::read_to_string(base.join(format!("result-{i}"))).unwrap())
        .collect()
}

const COUNT: usize = 6;

/// 每个项目已登记；`~/.claude.json` 是所有项目共用的一个文件。
fn disable_fixture(name: &str) -> Temp {
    let t = temp(name);
    let base = &t.0;
    write(
        &base.join("home/.claude.json"),
        "{\n  \"mcpServers\": { \"ctx7\": { \"command\": \"c\" } }\n}\n",
    );
    let mut registry = String::new();
    for i in 0..COUNT {
        let root = project(base, i);
        write(
            &root.join("fangcun.toml"),
            "[project]\ntargets = [\"claude-code\"]\nmode = \"link\"\n",
        );
        registry.push_str(&format!(
            "[[project]]\npath = \"{}\"\nregistered = \"2026-12-01T00:00:00Z\"\n",
            root.display()
        ));
    }
    write(&base.join("home/.fangcun/projects.toml"), &registry);
    // 锁和台账先写好，子进程之间只争共用的那一个文件。
    let kernel = kernel(base);
    for i in 0..COUNT {
        let root = project(base, i);
        let plan = kernel.plan_lock(&root).unwrap();
        kernel.apply(&plan).unwrap();
    }
    t
}

fn disabled_in(base: &Path, index: usize) -> bool {
    let text = fs::read_to_string(base.join("home/.claude.json")).unwrap();
    let json: serde_json::Value = serde_json::from_str(&text).unwrap();
    let key = project(base, index).to_string_lossy().into_owned();
    json["projects"][key]["disabledMcpServers"]
        .as_array()
        .is_some_and(|list| list.iter().any(|v| v == "ctx7"))
}

#[test]
fn concurrent_processes_never_lose_a_successful_write() {
    for round in 0..3 {
        let t = disable_fixture(&format!("disable{round}"));
        let results = race(&t.0, "disable", COUNT);
        assert!(results.iter().any(|r| r == "ok"), "{results:?}");
        for (i, result) in results.iter().enumerate() {
            match result.as_str() {
                "ok" => assert!(disabled_in(&t.0, i), "第 {i} 个返回成功却丢了：{results:?}"),
                "stale-plan" | "busy" => assert!(!disabled_in(&t.0, i)),
                other => panic!("{other}"),
            }
        }
    }
}

#[test]
fn retrying_after_a_stale_plan_gets_every_write_in() {
    let t = disable_fixture("retry");
    let results = race(&t.0, "disable-retry", COUNT);
    assert_eq!(results, vec!["ok"; COUNT]);
    for i in 0..COUNT {
        assert!(disabled_in(&t.0, i), "第 {i} 个丢了");
    }
}

#[test]
fn concurrent_registrations_never_drop_an_entry() {
    let t = temp("init");
    for i in 0..COUNT {
        fs::create_dir_all(project(&t.0, i).join(".git")).unwrap();
    }
    fs::create_dir_all(t.0.join("home/.fangcun")).unwrap();
    let results = race(&t.0, "init", COUNT);
    let registry = fs::read_to_string(t.0.join("home/.fangcun/projects.toml")).unwrap();
    assert!(results.iter().any(|r| r == "ok"), "{results:?}");
    for (i, result) in results.iter().enumerate() {
        let listed = registry.contains(&format!("{}\"", project(&t.0, i).display()));
        assert_eq!(result == "ok", listed, "{results:?}\n{registry}");
    }
}

#[test]
fn a_busy_lock_times_out_without_writing_and_is_freed_when_the_holder_dies() {
    let t = temp("busy");
    let base = &t.0;
    let root = project(base, 1);
    fs::create_dir_all(root.join(".git")).unwrap();
    fs::create_dir_all(base.join("home/.fangcun")).unwrap();
    let mut holder = spawn(base, "hold-lock", 0);
    wait_for(&base.join("ready-0"));

    let kernel = kernel(base).with_lock_timeout(Duration::from_millis(300));
    let plan = kernel.plan_init(&root, false, None).unwrap();
    let error = kernel.apply(&plan).unwrap_err();
    assert_eq!(error.code(), "busy", "{error}");
    assert!(
        error.to_string().contains("另一个方寸进程正在写入"),
        "{error}"
    );
    assert!(!root.join("fangcun.toml").exists());

    holder.kill().unwrap();
    holder.wait().unwrap();
    // 计划还在，锁随进程退出释放。
    kernel.apply(&plan).unwrap();
    assert!(root.join("fangcun.toml").is_file());
}
