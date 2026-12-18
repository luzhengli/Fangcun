//! 收编（F1、M1-12）：把一项 skill 散在各处的副本归并进资产库，原位置换成指向正本的软链。
//!
//! 规则是人在 2026-11-19 定的（9.3）：
//! - 内容相同的副本归为一个版本，分叉的另存为独立版本；每个位置链到自己那一版，Agent 读到的
//!   内容不变，去留以后再定。
//! - 只换链接，不改清单；记在本机的收编台账（`state/adopted.toml`）。
//! - 只换工具目录里的实体目录。软链到别处（例如本地 skill 仓库）的副本保持不动；未登记项目、
//!   只读扫描的工具不在写入范围里，跳过并提示。
//!
//! 存进资产库发生在出计划时（资产库是方寸自己的缓存，和写锁一样）；替换原位置走变更计划，
//! 原内容进快照，回滚能还原。

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use super::ledger::{Adopted, AdoptedLink};
use super::{PlanBuilder, State, WriteScope};
use crate::library::mcp::McpSpec;
use crate::library::{Library, Origin, PendingIngest};
use crate::model::{ContentHash, PlanNote, Scope, SourceRef};
use crate::paths::FangcunHome;
use crate::scanner::fsutil::display_path;
use crate::scanner::{McpEntry, SkillCopy};
use crate::{Error, Result};

pub struct AdoptInput<'a> {
    pub name: &'a str,
    /// 扫描到的、叫这个名字的全部副本（全局层和各项目，各工具）。
    pub copies: Vec<&'a SkillCopy>,
    pub home: &'a FangcunHome,
    pub user_home: &'a Path,
    pub scope: &'a WriteScope,
    pub library: &'a Library,
    /// 为真时只备份/收编全局层副本，绝不动其他项目的实体目录（§6.1 #9、R2-1）。
    pub global_only: bool,
}

pub fn plan(input: &AdoptInput<'_>, builder: &mut PlanBuilder) -> Result<()> {
    let name = input.name;
    if input.copies.is_empty() {
        return Err(Error::NotFound(format!("叫 {name} 的 skill")));
    }
    let triage = triage(
        &input.copies,
        &input.library.objects_dir(),
        input.scope,
        input.user_home,
        input.global_only,
    )?;
    if triage.places.is_empty() {
        return Err(Error::Blocked(triage.why_nothing(name)));
    }
    let Triage {
        places,
        linked_elsewhere,
        out_of_scope,
    } = triage;
    // 统计同一个磁盘目录被哪些工具共读（如 ~/.agents/skills/ 被 Codex 与 Antigravity 共读）。
    let mut tools_at_dir: BTreeMap<PathBuf, BTreeSet<String>> = BTreeMap::new();
    for copy in &input.copies {
        tools_at_dir
            .entry(copy.dir.clone())
            .or_default()
            .insert(copy.tool.as_str().to_owned());
    }

    // QA-02：干跑阶段只计算正本路径与哈希，把实际入库推迟到 `apply`（绝不提前写 objects/ 或 index.sqlite）。
    let mut versions: BTreeMap<ContentHash, (PathBuf, usize)> = BTreeMap::new();
    for copy in places.values() {
        let hash = if copy.hash.0.is_empty() {
            crate::library::content::hash_dir(&copy.dir)
        } else {
            copy.hash.clone()
        };
        let entry = versions.entry(hash.clone()).or_insert((PathBuf::new(), 0));
        entry.1 += 1;
        if entry.0.as_os_str().is_empty() {
            let source = copy
                .source
                .as_deref()
                .filter(|s| s.split('/').count() == 2)
                .map(|s| SourceRef(format!("github:{s}")));
            let object = input.library.object_path(&hash);
            builder.defer_ingest(PendingIngest::SkillDir {
                name: name.to_owned(),
                dir: copy.dir.clone(),
                origin: Origin {
                    source,
                    commit: None,
                    tag: None,
                },
                expected_hash: hash,
                from_promotion: false,
            });
            entry.0 = object;
        }
    }

    let mut ledger = Adopted::load(input.home)?;
    let mut shared_warnings = BTreeSet::new();
    for (dir, copy) in &places {
        let hash = if copy.hash.0.is_empty() {
            crate::library::content::hash_dir(&copy.dir)
        } else {
            copy.hash.clone()
        };
        let (object, _) = &versions[&hash];
        let short = &hash.0[..hash.0.len().min(7)];
        let is_global = copy.scope == Scope::Global;
        if is_global {
            builder.set_require_global(true);
        }
        builder.set_quiet(true);
        let removed = remove_tree(builder, dir);
        builder.set_quiet(false);
        let removed = match removed {
            Ok(n) => n,
            Err(e) => {
                builder.set_require_global(false);
                return Err(e);
            }
        };
        let link_res = builder.symlink(
            dir,
            object,
            format!("改为资产库软链，指向 {name}@{short}；原有 {removed} 个文件已备份"),
        );
        builder.set_require_global(false);
        link_res?;
        ledger.links.retain(|l| l.path != *dir);
        ledger.links.push(AdoptedLink {
            path: dir.clone(),
            asset: name.to_owned(),
            hash: hash.0.clone(),
        });
        if let Some(tools) = tools_at_dir.get(dir)
            && tools.len() > 1
        {
            let list: Vec<&str> = tools.iter().map(String::as_str).collect();
            shared_warnings.insert(format!(
                "{} 为多工具共享目录（{}），备份并替换为软链后这些工具仍照常读取同一份内容",
                display_path(dir, input.user_home),
                list.join("、")
            ));
        }
    }
    ledger.links.sort_by(|a, b| a.path.cmp(&b.path));
    builder.write_file(
        &Adopted::file(input.home),
        ledger.to_toml()?.into_bytes(),
        format!("收录台账：{name} 的 {} 个位置", places.len()),
    )?;

    builder.set_title(format!(
        "收录 {name}：{} 份副本归并为 {} 份正本",
        places.len(),
        versions.len()
    ));
    for warning in shared_warnings {
        builder.note(PlanNote::info(warning));
    }
    if versions.len() > 1 {
        let mut counts: Vec<(usize, String)> = versions
            .iter()
            .map(|(hash, (_, n))| (*n, hash.0[..hash.0.len().min(7)].to_owned()))
            .collect();
        counts.sort_by_key(|c| std::cmp::Reverse(c.0));
        let forks: Vec<String> = counts[1..]
            .iter()
            .map(|(n, h)| format!("{h}（{n} 份）"))
            .collect();
        builder.note(PlanNote::warning(format!(
            "有 {} 份内容已分化，各自另存为独立版本，原有内容不变：{}。后续可在升级或本地改动处理时决定去留",
            versions.len() - 1,
            forks.join("、")
        )));
    }
    if !out_of_scope.is_empty() {
        let list: Vec<&str> = out_of_scope.iter().map(String::as_str).collect();
        builder.note(PlanNote::info(format!(
            "{} 份不在写入范围里（未登记的项目或只读扫描的工具），未收录：{}",
            list.len(),
            list.join("、")
        )));
    }
    if !linked_elsewhere.is_empty() {
        let list: Vec<&str> = linked_elsewhere.iter().map(String::as_str).collect();
        builder.note(PlanNote::info(format!(
            "{} 份是指向本地目录的软链，保持不动：{}",
            list.len(),
            list.join("、")
        )));
    }
    Ok(())
}

/// 收录前的分拣：哪些位置会换成软链，哪些跳过、为什么。体检判断「重复」能不能一键收录也用它，
/// 免得报出来的按钮一点就失败。
pub struct Triage<'a> {
    /// 会被替换的实体目录。
    pub places: BTreeMap<PathBuf, &'a SkillCopy>,
    /// 软链到本地目录（例如本地 skill 仓库）的位置，保持不动。显示用路径。
    pub linked_elsewhere: BTreeSet<String>,
    /// 不在写入范围里的位置：未登记的项目、只读扫描的工具。显示用路径。
    pub out_of_scope: BTreeSet<String>,
}

impl Triage<'_> {
    /// 一份都收录不了时给人看的原因。
    pub fn why_nothing(&self, name: &str) -> String {
        let mut why = Vec::new();
        if !self.linked_elsewhere.is_empty() {
            why.push(format!(
                "{} 份是指向本地目录的软链，保持不动：{}",
                self.linked_elsewhere.len(),
                join(&self.linked_elsewhere)
            ));
        }
        if !self.out_of_scope.is_empty() {
            why.push(format!(
                "{} 份不在写入范围里（未登记的项目或只读扫描的工具）：{}",
                self.out_of_scope.len(),
                join(&self.out_of_scope)
            ));
        }
        if why.is_empty() {
            format!("{name} 没有可以收录的副本")
        } else {
            format!("{name} 没有可以收录的副本。{}", why.join("；"))
        }
    }

    /// 体检卡片上的一句：只给数量，位置已经列在下面。
    pub fn why_nothing_brief(&self) -> String {
        let mut why = Vec::new();
        if !self.linked_elsewhere.is_empty() {
            why.push(format!(
                "{} 份是指向本地目录的软链，保持不动",
                self.linked_elsewhere.len()
            ));
        }
        if !self.out_of_scope.is_empty() {
            why.push(format!(
                "{} 份在未登记的项目或只读扫描的工具里，不在写入范围",
                self.out_of_scope.len()
            ));
        }
        let mut text = format!("暂时不能一键收录：{}", why.join("；"));
        if !self.out_of_scope.is_empty() {
            text.push_str("。登记这些项目后可以收录");
        }
        text
    }
}

fn join(set: &BTreeSet<String>) -> String {
    set.iter()
        .map(String::as_str)
        .collect::<Vec<_>>()
        .join("、")
}

pub fn triage<'a>(
    copies: &[&'a SkillCopy],
    objects: &Path,
    scope: &WriteScope,
    user_home: &Path,
    global_only: bool,
) -> Result<Triage<'a>> {
    let mut out = Triage {
        places: BTreeMap::new(),
        linked_elsewhere: BTreeSet::new(),
        out_of_scope: BTreeSet::new(),
    };
    for copy in copies {
        if global_only && copy.scope != Scope::Global {
            continue;
        }
        if copy
            .source
            .as_deref()
            .is_some_and(|s| s.starts_with("builtin:"))
        {
            continue;
        }
        if copy.link_target.is_some() {
            // 软链：指向资产库的已经收编过；指向另一份副本的，那一份换掉它就跟着变；
            // 指向别处（本地 skill 仓库）的保持不动。
            let managed = copy.real_dir.starts_with(objects);
            let to_copy = copies
                .iter()
                .any(|c| c.link_target.is_none() && c.real_dir == copy.real_dir);
            if !managed && !to_copy {
                out.linked_elsewhere
                    .insert(display_path(&copy.dir, user_home));
            }
            continue;
        }
        let scope_ok = if copy.scope == Scope::Global {
            // B04：全局副本强制校验 `check_global`，拒绝父目录软链劫持到已登记项目。
            scope.check_global(&copy.dir).is_ok()
        } else {
            scope.check(&copy.dir).is_ok()
        };
        if !scope_ok {
            out.out_of_scope.insert(display_path(&copy.dir, user_home));
            continue;
        }
        // 扫描结果可能是旧的（收编过一次、还没重新体检）：磁盘上已经是软链的不再动，
        // 否则逐个删的会是链接那头资产库里的文件。
        if State::read(&copy.dir)? != State::Dir {
            continue;
        }
        out.places.entry(copy.dir.clone()).or_insert(copy);
    }
    Ok(out)
}

/// 仅备份进资产库但不改磁盘位置（用于 `plan_adopt_and_remove_global`：把全局单份备份后紧接着移出全局）。
pub fn defer_global_skill_backup(
    name: &str,
    copies: &[&SkillCopy],
    library: &Library,
    builder: &mut PlanBuilder,
) -> Result<Vec<ContentHash>> {
    let mut hashes = Vec::new();
    let mut seen = std::collections::BTreeSet::new();
    for copy in copies {
        if copy.scope != Scope::Global {
            continue;
        }
        if copy
            .source
            .as_deref()
            .is_some_and(|s| s.starts_with("builtin:"))
        {
            continue;
        }
        let hash = if copy.hash.0.is_empty() {
            crate::library::content::hash_dir(&copy.dir)
        } else {
            copy.hash.clone()
        };
        if !seen.insert(hash.clone()) {
            continue;
        }
        if library.locate(&hash)?.is_none() {
            let source = copy
                .source
                .as_deref()
                .filter(|s| s.split('/').count() == 2)
                .map(|s| SourceRef(format!("github:{s}")));
            let object = library.object_path(&hash);
            let short = &hash.0[..hash.0.len().min(7)];
            builder.defer_ingest_visible(
                PendingIngest::SkillDir {
                    name: name.to_owned(),
                    dir: copy.dir.clone(),
                    origin: Origin {
                        source,
                        commit: None,
                        tag: None,
                    },
                    expected_hash: hash.clone(),
                    from_promotion: false,
                },
                &object,
                format!("备份 {name}@{short} 进本机技能库"),
            );
        }
        hashes.push(hash);
    }
    Ok(hashes)
}

/// 收编 MCP 的输入（M1-20）。
pub struct McpAdoptInput<'a> {
    pub name: &'a str,
    /// 扫描到的、叫这个名字的全部 MCP 配置（全局层、项目层、个人层，各工具）。
    pub entries: Vec<&'a McpEntry>,
    pub user_home: &'a Path,
    pub library: &'a Library,
    pub secrets: &'a dyn crate::secrets::SecretStore,
    /// 为真时只备份全局层的 MCP 配置。
    pub global_only: bool,
}

/// 收编一个 MCP 服务：每种写法存一版进资产库，`env` 里的明文先换成 `secret:` 引用，
/// 明文在应用时存进钥匙串（9.3「MCP 的明文密钥」）。
///
/// QA-02：干跑阶段只在内存算哈希并把入库排入 `PlanBody.ingests`，绝不提前写资产库或索引。
pub fn plan_mcp(input: &McpAdoptInput<'_>, builder: &mut PlanBuilder) -> Result<()> {
    let name = input.name;
    let filtered: Vec<&McpEntry> = input
        .entries
        .iter()
        .copied()
        .filter(|e| !input.global_only || e.scope == Scope::Global)
        .collect();
    if filtered.is_empty() {
        return Err(Error::NotFound(format!("叫 {name} 的 skill 或 MCP")));
    }
    let mut versions: BTreeMap<ContentHash, Vec<String>> = BTreeMap::new();
    let mut remote = std::collections::BTreeSet::new();
    let mut plain: BTreeMap<String, crate::secrets::SecretValue> = BTreeMap::new();
    let mut clashes = std::collections::BTreeSet::new();
    let mut deferred_specs: BTreeMap<ContentHash, McpSpec> = BTreeMap::new();
    for entry in &filtered {
        let place = format!(
            "{} · {}",
            display_path(&entry.file, input.user_home),
            entry.key
        );
        let Some(command) = &entry.command else {
            remote.insert(place);
            continue;
        };
        let (spec, found) = McpSpec::from_config(name, command, &entry.args, &entry.env);
        for (secret, value) in found {
            match plain.get(&secret) {
                Some(existing) if *existing != value => {
                    clashes.insert(secret);
                }
                Some(_) => {}
                None => {
                    plain.insert(secret, value);
                }
            }
        }
        let hash = spec.hash()?;
        deferred_specs.entry(hash.clone()).or_insert(spec);
        let places = versions.entry(hash).or_default();
        if !places.contains(&place) {
            places.push(place);
        }
    }
    if versions.is_empty() {
        return Err(Error::NotFound(format!(
            "{name} 没有可以收录的配置：只有远程服务（url），资产库还不支持"
        )));
    }

    for (hash, spec) in deferred_specs {
        let short = hash.0[..hash.0.len().min(7)].to_owned();
        let object = input.library.object_path(&hash);
        builder.defer_ingest_visible(
            PendingIngest::McpSpec {
                name: name.to_owned(),
                spec,
                origin: Origin::default(),
                expected_hash: hash,
            },
            &object,
            format!("备份 MCP {name}@{short} 进本机技能库（密钥以引用保存）"),
        );
    }

    let mut stored = Vec::new();
    for (secret, value) in plain {
        if clashes.contains(&secret) {
            continue;
        }
        match input.secrets.get(&secret) {
            Ok(Some(existing)) if existing == value => stored.push(secret),
            Ok(Some(_)) => builder.note(PlanNote::warning(format!(
                "钥匙串里已经有 {secret}，值和配置里的不同，没有替换。要换用 fangcun secret set {secret}"
            ))),
            Ok(None) => {
                builder.store_secret(&secret, value);
                stored.push(secret);
            }
            Err(e) => builder.note(PlanNote::warning(format!(
                "{e}。{secret} 没有存进钥匙串，之后用 fangcun secret set {secret}"
            ))),
        }
    }
    for secret in &clashes {
        builder.note(PlanNote::warning(format!(
            "{name} 的几处配置里 {secret} 的值不一样，没有存进钥匙串。用 fangcun secret set {secret} 定一个"
        )));
    }

    let places: usize = versions.values().map(Vec::len).sum();
    builder.set_title(format!(
        "收录 MCP {name}：{places} 处配置归并为 {} 份正本",
        versions.len()
    ));
    let list: Vec<String> = versions
        .iter()
        .map(|(hash, at)| {
            format!(
                "{name}@{}（{}）",
                &hash.0[..hash.0.len().min(7)],
                at.join("、")
            )
        })
        .collect();
    builder.note(PlanNote::info(format!(
        "应用后将存入本机技能库：{}。工具的配置原样不动",
        list.join("；")
    )));
    if !stored.is_empty() {
        builder.note(PlanNote::danger(format!(
            "{} 个明文密钥在资产库里换成了 secret: 引用：{}",
            stored.len(),
            stored.join("、")
        )));
    }
    if !remote.is_empty() {
        let list: Vec<&str> = remote.iter().map(String::as_str).collect();
        builder.note(PlanNote::info(format!(
            "{} 处是远程服务（url），资产库还不支持，未收录：{}",
            list.len(),
            list.join("、")
        )));
    }
    Ok(())
}

/// 删掉目录里的全部东西（不跟随软链），子目录先删里面的。返回删了几个文件。
pub(crate) fn remove_tree(builder: &mut PlanBuilder, dir: &Path) -> Result<usize> {
    let mut count = 0;
    let mut entries: Vec<PathBuf> = std::fs::read_dir(dir)
        .map(|e| e.flatten().map(|e| e.path()).collect())
        .unwrap_or_default();
    entries.sort();
    for entry in entries {
        if State::read(&entry)? == State::Dir {
            count += remove_tree(builder, &entry)?;
        } else {
            count += 1;
        }
        builder.remove(&entry, String::new())?;
    }
    Ok(count)
}
