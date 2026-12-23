//! 写锁（F3、7.4）：把全队共享的声明（套装与项目清单，不含个人覆盖）解析成 [`Lock`]。
//!
//! - 约束没变的 skill（来源、`pin`/`track`、`path` 都和锁里一样）沿用锁里的版本，不联网。
//!   新增的、换了约束的重新解析；清单里删掉的从锁里去掉。升级跟随的项在 M1-16（`update`）。
//! - 例外：`local:` 来源没写 `pin`/`track` 时跟着来源目录走。只有调用方打开
//!   [`Sources::refreshing_local`]（用户明确要求重新写锁）时，目录内容变了才锁到新内容；
//!   改策略、移除、添加等顺带的重算沿用锁里的版本。开发模式的项不动；本机读不到来源时沿用锁里的版本。
//! - MCP 记启动配置的哈希：命令、参数、环境变量（值只是 `secret:` 引用）。
//! - 指令记正本的内容哈希。

use std::collections::BTreeMap;

use crate::library::Library;
use crate::library::content::hash_bytes;
use crate::library::source::{Source, Sources};
use crate::manifest::{
    Declared, Layer, Lock, LockedInstruction, LockedMcp, LockedSkill, McpDecl, Project, SkillDecl,
};
use crate::model::{SourceRef, VersionPolicy};
use crate::{Error, Result};

pub fn resolve_lock(
    project: &Project,
    previous: Option<&Lock>,
    sources: &Sources,
    library: &Library,
) -> Result<Lock> {
    let declared = project.team_declarations();
    let dev = project.local_declarations().dev;
    let mut lock = Lock::default();

    for (name, item) in &declared.skills {
        let bundle = bundle_of(&item.layer);
        let kept = previous.and_then(|p| p.skills.get(name)).and_then(|old| {
            if unchanged(&item.decl, old) {
                return Some(LockedSkill {
                    bundle: bundle.clone(),
                    ..old.clone()
                });
            }
            // 离线切换为固定当前已锁提交/标签：正本已在资产库时无需联网即可换约束（D-44）。
            if let Some(pin) = item.decl.pin.as_deref()
                && item.decl.track.is_none()
                && item.decl.source == old.source
                && item.decl.path.as_deref().is_none_or(|p| p == old.path)
                && matches_locked_pin(old, pin)
                && library.locate(&old.hash).ok().flatten().is_some()
            {
                return Some(LockedSkill {
                    pin: Some(pin.to_owned()),
                    track: None,
                    bundle: bundle.clone(),
                    ..old.clone()
                });
            }
            None
        });
        let locked = match kept {
            Some(old) if dev.contains(name) || !sources.refreshes_local() => old,
            Some(old) => refresh_local(name, item, old, sources, library)?,
            None => resolve_skill(name, item, sources, library)?,
        };
        lock.skills.insert(name.clone(), locked);
    }

    for (name, item) in &declared.mcp {
        lock.mcp.insert(
            name.clone(),
            LockedMcp {
                hash: mcp_hash(&item.decl),
                bundle: bundle_of(&item.layer),
            },
        );
    }

    if let Some(item) = &declared.instructions {
        let path = item.decl.canonical.clone();
        let file = project.root.join(&path);
        let bytes = std::fs::read(&file)
            .map_err(|_| Error::NotFound(format!("清单里写的正本 {path} 不在项目里")))?;
        lock.instructions.insert(
            path.clone(),
            LockedInstruction {
                path,
                hash: hash_bytes(&bytes),
                bundle: bundle_of(&item.layer),
            },
        );
    }
    Ok(lock)
}

/// 没写版本的本地来源：来源目录里的内容和锁里不一样了就重新锁；内容一样但挪了目录、
/// 或现在能对上提交了，记上。
fn refresh_local(
    name: &str,
    item: &Declared<SkillDecl>,
    old: LockedSkill,
    sources: &Sources,
    library: &Library,
) -> Result<LockedSkill> {
    let decl = &item.decl;
    let source = SourceRef(decl.source.clone());
    if decl.pin.is_some()
        || decl.track.is_some()
        || !matches!(Source::parse(&source), Ok(Source::Local { .. }))
    {
        return Ok(old);
    }
    let tree = match sources.working_tree(&source, name, decl.path.as_deref(), Some(&old.path)) {
        Ok(tree) => tree,
        Err(e) => {
            sources.note(format!("{name}：读不到本地来源（{e}），锁里这一项保持不变"));
            return Ok(old);
        }
    };
    if tree.hash != old.hash {
        let mut at = item.clone();
        at.decl.path = Some(tree.path);
        return resolve_skill(name, &at, sources, library);
    }
    // 内容没变但挪了目录：路径和提交一起换，旧提交里没有新路径。
    if tree.path != old.path || old.commit.is_none() && tree.commit.is_some() {
        return Ok(LockedSkill {
            path: tree.path,
            commit: tree.commit,
            tag: tree.tag,
            ..old
        });
    }
    Ok(old)
}

/// 锁和全队共享的声明哪里对不上（`fangcun sync --frozen`、同步前的检查）。不联网，空表示一致。
pub fn lock_mismatches(project: &Project, lock: &Lock) -> Vec<String> {
    let declared = project.team_declarations();
    let mut out = Vec::new();
    for (name, item) in &declared.skills {
        match lock.skills.get(name) {
            None => out.push(format!("{name} 在清单里，锁里没有")),
            Some(old) if !unchanged(&item.decl, old) => {
                out.push(format!("{name} 的来源或版本约束改了，锁还是旧的"));
            }
            Some(_) => {}
        }
    }
    out.extend(
        lock.skills
            .keys()
            .filter(|name| !declared.skills.contains_key(*name))
            .map(|name| format!("{name} 在锁里，清单里已经没有")),
    );
    for (name, item) in &declared.mcp {
        match lock.mcp.get(name) {
            None => out.push(format!("MCP {name} 在清单里，锁里没有")),
            Some(old) if old.hash != mcp_hash(&item.decl) => {
                out.push(format!("MCP {name} 的启动配置改了，锁还是旧的"));
            }
            Some(_) => {}
        }
    }
    out.extend(
        lock.mcp
            .keys()
            .filter(|name| !declared.mcp.contains_key(*name))
            .map(|name| format!("MCP {name} 在锁里，清单里已经没有")),
    );
    let canonical = declared.instructions.as_ref().map(|i| &i.decl.canonical);
    let locked: Vec<&String> = lock.instructions.keys().collect();
    match canonical {
        Some(path) if locked != [path] => out.push(format!("指令正本 {path} 和锁里记的不一样")),
        None if !locked.is_empty() => out.push("清单里没有指令正本，锁里还有".to_owned()),
        _ => {}
    }
    out
}

fn resolve_skill(
    name: &str,
    item: &Declared<SkillDecl>,
    sources: &Sources,
    library: &Library,
) -> Result<LockedSkill> {
    let decl = &item.decl;
    let policy = match (&decl.pin, &decl.track) {
        (Some(_), Some(_)) => {
            return Err(Error::Source(format!("{name}：pin 与 track 只能写一个")));
        }
        (Some(pin), None) => Some(VersionPolicy::Pin(pin.clone())),
        (None, Some(track)) => Some(VersionPolicy::Track(track.clone())),
        (None, None) => None,
    };
    let resolved = sources
        .resolve_skill(
            library,
            name,
            &SourceRef(decl.source.clone()),
            policy.as_ref(),
            decl.path.as_deref(),
        )
        .map_err(|e| Error::Source(format!("{name}：{e}")))?;
    Ok(LockedSkill {
        source: decl.source.clone(),
        track: decl.track.clone(),
        pin: decl.pin.clone(),
        tag: resolved.tag,
        commit: resolved.commit,
        path: resolved.path,
        hash: resolved.version.hash,
        bundle: bundle_of(&item.layer),
    })
}

/// 离线切换 `pin` 时，判断新 `pin` 是否就是锁里已经记录的那一版提交或标签。
fn matches_locked_pin(old: &LockedSkill, pin: &str) -> bool {
    if old.tag.as_deref() == Some(pin) {
        return true;
    }
    if let Some(commit) = old.commit.as_deref() {
        return commit == pin || (pin.len() >= 7 && commit.starts_with(pin));
    }
    false
}

/// 约束没变：来源、`pin`、`track` 一样，清单写了 `path` 时也一样。
fn unchanged(decl: &SkillDecl, old: &LockedSkill) -> bool {
    decl.source == old.source
        && decl.pin == old.pin
        && decl.track == old.track
        && decl
            .path
            .as_deref()
            .is_none_or(|p| p.trim_matches('/') == old.path)
}

fn bundle_of(layer: &Layer) -> Option<String> {
    match layer {
        Layer::Bundle(name) => Some(name.clone()),
        Layer::Project | Layer::Personal => None,
    }
}

/// 启动配置的哈希：按固定顺序拼成 JSON（环境变量按名字排序），再 SHA-256。
fn mcp_hash(decl: &McpDecl) -> crate::model::ContentHash {
    let env: BTreeMap<&String, &String> = decl.env.iter().collect();
    let canonical = serde_json::json!({
        "command": decl.command,
        "args": decl.args,
        "env": env,
    });
    hash_bytes(canonical.to_string().as_bytes())
}

#[cfg(all(test, unix))]
mod tests;
