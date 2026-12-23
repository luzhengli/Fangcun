//! 从全局移除（M1-34、6.6、4.3「同名冲突」）：把全局层的 skill 链接或目录、MCP 配置项拿掉。
//!
//! 规则（7.5、9.3「全局层写不写」）：
//! - 只对已收编进资产库的项开放：skill 看资产库里有没有它这份内容，MCP 看它换成 `secret:`
//!   引用后的那一版在不在库里。没收编的报 [`Error::NotAdopted`]，先 `fangcun adopt`。
//! - 只动选中的那个工具的全局位置（6.6 的目标工具切换），资产库里的正本不动。
//! - skill 是软链就删链接，是实体目录就逐个删里面的文件；原内容都进快照，回滚逐字节还原。
//! - MCP 在共享的配置文件里按键删，别的键不动；同一个文件只写一次。配置里用户自己写的明文
//!   密钥在快照里换成占位，回滚时从钥匙串取回（规则 9）。
//! - 计划里列出受影响的项目：近 30 天用到它的，和项目层有同名项、移除后那一份单独生效的。

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use super::ledger::Adopted;
use super::sync::ConfigDoc;
use super::{PlanBuilder, State, WriteScope};
use crate::adapter::{Adapter, AdapterRegistry};
use crate::global::{GlobalItemRef, UseMark};
use crate::library::Library;
use crate::library::mcp::McpSpec;
use crate::model::{AssetKind, ContentHash, PlanNote, Scope, TokenEstimate};
use crate::paths::FangcunHome;
use crate::scanner::fsutil::display_path;
use crate::scanner::{McpEntry, Scan, SkillCopy, format_k};
use crate::secrets::SecretStore;
use crate::{Error, Result};

pub struct RemoveInput<'a> {
    /// 要动哪几个工具的全局层。界面传当前选中的工具；命令行不写时是全部完整支持的工具。
    pub tools: Vec<&'a Adapter>,
    pub adapters: &'a AdapterRegistry,
    pub items: &'a [GlobalItemRef],
    pub scan: &'a Scan,
    pub home: &'a FangcunHome,
    pub user_home: &'a Path,
    pub scope: &'a WriteScope,
    pub library: &'a Library,
    pub secrets: &'a dyn SecretStore,
    /// 全局下沉（D-43）时同步迁入的目标项目：这些项目不会丢掉该资产，不列入「移除后读不到」警告。
    pub moved_to: &'a [PathBuf],
    /// 同笔计划内即将延后入库的哈希集合（如 `plan_adopt_and_remove_global`），视为已备份不报 `NotAdopted`。
    pub pending_adopted: &'a BTreeSet<ContentHash>,
}

/// 选中的一项落到某个工具全局层里的哪一处。
enum Hit<'a> {
    Skill(&'a SkillCopy),
    Mcp(&'a McpEntry, &'a Adapter),
}

pub fn plan(input: &RemoveInput<'_>, builder: &mut PlanBuilder) -> Result<()> {
    if input.items.is_empty() {
        return Err(Error::NotFound("要从全局移除的项".to_owned()));
    }
    // 1. 每一项在各工具全局层里的位置。名字可以带 `*` 通配（例如 `lark-*`）。
    let mut hits: Vec<(String, Hit<'_>)> = Vec::new();
    let mut missing = Vec::new();
    let mut builtin = BTreeSet::new();
    for item in input.items {
        let mut found = false;
        for adapter in &input.tools {
            let Some(global) = input.scan.global.get(&adapter.tool.id) else {
                continue;
            };
            if item.kind.is_none_or(|k| k == AssetKind::Skill) {
                for copy in global
                    .skills
                    .iter()
                    .filter(|s| s.scope == Scope::Global)
                    .filter(|s| crate::manifest::glob(&item.name, &s.name))
                {
                    found = true;
                    if copy
                        .source
                        .as_deref()
                        .is_some_and(|s| s.starts_with("builtin:"))
                    {
                        builtin.insert(copy.name.clone());
                        continue;
                    }
                    hits.push((copy.name.clone(), Hit::Skill(copy)));
                }
            }
            if item.kind.is_none_or(|k| k == AssetKind::Mcp) {
                for entry in global
                    .mcp
                    .iter()
                    .filter(|m| m.scope == Scope::Global)
                    .filter(|m| crate::manifest::glob(&item.name, &m.name))
                {
                    found = true;
                    hits.push((entry.name.clone(), Hit::Mcp(entry, adapter)));
                }
            }
        }
        if !found {
            missing.push(item.name.clone());
        }
    }
    if !missing.is_empty() {
        let tools: Vec<&str> = input.tools.iter().map(|a| a.tool.name.as_str()).collect();
        return Err(Error::NotFound(format!(
            "{} 的全局层里没有 {}",
            tools.join("、"),
            missing.join("、")
        )));
    }
    if hits.is_empty() {
        return Err(Error::Blocked(format!(
            "{} 是工具内置的技能，不允许从全局移除",
            builtin.into_iter().collect::<Vec<_>>().join("、")
        )));
    }

    // 2. 只对已收编的开放（7.5）；原子组合命令里同笔延迟入库的哈希也放行。
    let mut not_adopted = BTreeSet::new();
    for (name, hit) in &hits {
        let adopted = match hit {
            Hit::Skill(copy) => {
                input.pending_adopted.contains(&copy.hash)
                    || input.library.locate(&copy.hash)?.is_some()
            }
            Hit::Mcp(entry, _) => match &entry.command {
                Some(command) => {
                    let (spec, _) = McpSpec::from_config(name, command, &entry.args, &entry.env);
                    let hash = spec.hash()?;
                    input.pending_adopted.contains(&hash) || input.library.locate(&hash)?.is_some()
                }
                None => false,
            },
        };
        if !adopted {
            not_adopted.insert(name.clone());
        }
    }
    if !not_adopted.is_empty() {
        let list: Vec<String> = not_adopted.into_iter().collect();
        return Err(Error::NotAdopted(list.join("、")));
    }

    // 3. 动作。
    let mut removed_dirs = BTreeSet::new();
    let mut removed_real = BTreeSet::new();
    let mut out_of_scope = BTreeSet::new();
    let mut docs: BTreeMap<PathBuf, (ConfigDoc, Option<String>, Vec<String>)> = BTreeMap::new();
    // 引用名第一次出现在哪个配置文件里：两处的值不同时告诉人去改哪两处。
    let mut secret_files: BTreeMap<String, PathBuf> = BTreeMap::new();
    let mut resident: BTreeMap<&str, (BTreeSet<&Path>, u32)> = BTreeMap::new();
    let mut names = BTreeSet::new();
    for (name, hit) in &hits {
        match hit {
            Hit::Skill(copy) => {
                // B04：全局移除必须严格落入 `Target::Global`，拒绝父目录软链劫持指向项目目录。
                if input.scope.check_global(&copy.dir).is_err() {
                    out_of_scope.insert(display_path(&copy.dir, input.user_home));
                    continue;
                }
                names.insert(name.clone());
                let (dirs, total) = resident.entry(copy.tool.as_str()).or_default();
                if dirs.insert(copy.real_dir.as_path()) {
                    *total = total.saturating_add(copy.resident.0);
                }
                if !removed_dirs.insert(copy.dir.clone()) {
                    continue;
                }
                let short = &copy.hash.0[..copy.hash.0.len().min(7)];
                // 按磁盘现在的样子判断，不信扫描结果：收编过还没重新体检时，扫描里还是实体目录，
                // 逐个删的会是链接那头资产库里的文件。
                match State::read(&copy.dir)? {
                    State::Absent => continue,
                    State::Dir => {}
                    _ => {
                        builder.set_require_global(true);
                        let res = builder.remove(
                            &copy.dir,
                            format!("移出全局层（软链指向 {name}@{short}），资产库保留正本"),
                        );
                        builder.set_require_global(false);
                        res?;
                        continue;
                    }
                }
                {
                    removed_real.insert(copy.real_dir.clone());
                    builder.set_require_global(true);
                    builder.set_quiet(true);
                    let files = super::adopt::remove_tree(builder, &copy.dir);
                    builder.set_quiet(false);
                    let files = match files {
                        Ok(n) => n,
                        Err(e) => {
                            builder.set_require_global(false);
                            return Err(e);
                        }
                    };
                    let rm_res = builder.remove(
                        &copy.dir,
                        format!(
                            "移出全局层（{name}@{short}，{files} 个文件已备份），资产库保留正本"
                        ),
                    );
                    builder.set_require_global(false);
                    rm_res?;
                }
            }
            Hit::Mcp(entry, adapter) => {
                // B04：全局 MCP 配置写回同样强制 `check_global`。
                if input.scope.check_global(&entry.file).is_err() {
                    out_of_scope.insert(display_path(&entry.file, input.user_home));
                    continue;
                }
                let Some(location) = adapter.mcp.iter().find(|l| l.scope == Scope::Global) else {
                    continue;
                };
                names.insert(name.clone());
                if !docs.contains_key(&entry.file) {
                    let text = match builder
                        .planned_bytes(&entry.file)
                        .and_then(|bytes| std::str::from_utf8(bytes).ok().map(str::to_owned))
                    {
                        Some(text) => Some(text),
                        None => match std::fs::read_to_string(&entry.file) {
                            Ok(text) => Some(text),
                            Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
                            Err(source) => {
                                return Err(Error::Io {
                                    path: entry.file.clone(),
                                    source,
                                });
                            }
                        },
                    };
                    let doc =
                        ConfigDoc::parse(location.format, text.as_deref()).map_err(|message| {
                            Error::Parse {
                                origin: entry.file.display().to_string(),
                                message,
                            }
                        })?;
                    docs.insert(entry.file.clone(), (doc, text, Vec::new()));
                }
                let Some((doc, _orig, removed)) = docs.get_mut(&entry.file) else {
                    continue;
                };
                // 护栏 C：移除前先把配置里 `headers` / `oauth.clientSecret` 的明文提取出来做快照脱敏。
                let extra_secrets = extract_extra_doc_secrets(doc, &location.key, name);
                if doc.remove(&location.key, name) {
                    removed.push(entry.key.clone());
                }
                // 用户自己写在配置里的明文：快照里换成占位，回滚从钥匙串取回。
                let (_, mut plain) = McpSpec::from_config(
                    name,
                    entry.command.as_deref().unwrap_or_default(),
                    &entry.args,
                    &entry.env,
                );
                plain.extend(extra_secrets);
                for (secret, value) in plain {
                    match input.secrets.get(&secret)? {
                        Some(existing) if existing == value => builder.redact(&secret, value),
                        Some(_) => {
                            builder.note(PlanNote::danger(format!(
                                "钥匙串里的 {secret} 和 {} 里 {name} 的值不同，快照里没法不留明文。先在终端同步该密钥条目",
                                display_path(&entry.file, input.user_home)
                            )));
                            builder.block();
                        }
                        None => {
                            // 钥匙串里还没有：同一份计划里前面排进去的值也要一样，
                            // 否则第二个值没处存，配置一删就没了。
                            match builder.planned_secret(&secret).map(|v| *v == value) {
                                Some(false) => {
                                    let here = display_path(&entry.file, input.user_home);
                                    let first = secret_files.get(&secret).map_or_else(
                                        || here.clone(),
                                        |f| display_path(f, input.user_home),
                                    );
                                    let places = if first == here {
                                        format!("{here} 里 {name} 的两处")
                                    } else {
                                        format!("{first} 和 {here} 两处")
                                    };
                                    builder.note(PlanNote::danger(format!(
                                        "{places} {secret} 的值不同，钥匙串里只能存一个。先把两处的值改成一致，再从全局移除"
                                    )));
                                    builder.block();
                                }
                                Some(true) => builder.redact(&secret, value),
                                None => {
                                    builder.store_secret(&secret, value.clone());
                                    builder.redact(&secret, value);
                                    secret_files.insert(secret, entry.file.clone());
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    for (file, (doc, orig, removed)) in docs {
        if removed.is_empty() {
            continue;
        }
        // 护栏 B：JSONC 文件保注释原位编辑，无法保注释时拒写并告警。
        let rendered = match doc.render_preserving(orig.as_deref()) {
            Ok(text) => text,
            Err(reason) => {
                builder.note(PlanNote::warning(format!(
                    "{} 含有注释，无法保留注释编辑（{reason}），已阻止修改以保护原文件",
                    display_path(&file, input.user_home)
                )));
                builder.block();
                continue;
            }
        };
        builder.set_require_global(true);
        let write_res = builder.write_file(
            &file,
            rendered.into_bytes(),
            format!("移出全局层（{}），资产库保留正本", removed.join("、")),
        );
        builder.set_require_global(false);
        write_res?;
    }

    // 收编台账里这些位置不再是受管链接。
    let _ = builder.planned_bytes(&Adopted::file(input.home));
    let mut ledger = Adopted::load(input.home)?;
    let before = ledger.links.len();
    ledger.links.retain(|l| !removed_dirs.contains(&l.path));
    if ledger.links.len() != before {
        builder.write_file(
            &Adopted::file(input.home),
            ledger.to_toml()?.into_bytes(),
            format!("收录记录：去掉 {} 个全局位置", before - ledger.links.len()),
        )?;
    }

    if builder.is_empty() && !out_of_scope.is_empty() {
        let list: Vec<&str> = out_of_scope.iter().map(String::as_str).collect();
        return Err(Error::OutOfScope(PathBuf::from(list.join("、"))));
    }

    // 4. 提示：共享目录跨工具影响（护栏 D）、受影响项目（含共享工具合并）、外部断链、常驻变化。
    let count = names.len();
    builder.set_title(if count == 1 {
        format!(
            "从全局层移除 {}",
            names.iter().next().cloned().unwrap_or_default()
        )
    } else {
        format!("从全局层移除 {count} 项")
    });
    let extra_tools = shared_dir_tools(input, &removed_dirs, &removed_real, builder);
    affected(input, &names, &extra_tools, builder);
    linked_from_elsewhere(input, &removed_dirs, &removed_real, builder);
    let total = input.scan.projects.len();
    for (tool, (_, tokens)) in &resident {
        if *tokens == 0 {
            continue;
        }
        let id = crate::model::ToolId((*tool).to_owned());
        let tool_name = input.scan.tool_name(&id).to_owned();
        builder.note(PlanNote::info(format!(
            "{tool_name}：{total} 个项目每个常驻 −{}（估算）。资产库里的正本不受影响",
            format_k(TokenEstimate(*tokens))
        )));
    }
    if !builtin.is_empty() {
        let list: Vec<String> = builtin.into_iter().collect();
        builder.note(PlanNote::info(format!(
            "{} 是工具内置的技能，方寸不会移除",
            list.join("、")
        )));
    }
    if !out_of_scope.is_empty() {
        let list: Vec<&str> = out_of_scope.iter().map(String::as_str).collect();
        builder.note(PlanNote::info(format!(
            "{} 处不在写入范围里（企业托管或系统目录），没有动：{}",
            list.len(),
            list.join("、")
        )));
    }
    Ok(())
}

/// 护栏 C：从配置文档的 MCP 节点提取 `headers` 与 `oauth` 中的明文密钥用于快照脱敏。
fn extract_extra_doc_secrets(
    doc: &ConfigDoc,
    key_path: &[String],
    server: &str,
) -> Vec<(String, crate::secrets::SecretValue)> {
    let mut out = Vec::new();
    let ConfigDoc::Json(root) = doc else {
        return out;
    };
    let mut node = root;
    for seg in key_path {
        let Some(next) = node.get(seg) else {
            return out;
        };
        node = next;
    }
    let Some(entry) = node.get(server) else {
        return out;
    };
    if let Some(headers) = entry.get("headers").and_then(serde_json::Value::as_object) {
        for (h_key, h_val) in headers {
            if let Some(val) = h_val.as_str()
                && crate::secrets::looks_like_secret_in_container("headers", h_key, val)
            {
                let name = crate::secrets::reference_name(server, h_key);
                out.push((name, crate::secrets::SecretValue::new(val)));
            }
        }
    }
    if let Some(oauth) = entry.get("oauth").and_then(serde_json::Value::as_object) {
        for (key, value) in oauth {
            if let Some(val) = value.as_str()
                && crate::secrets::looks_like_secret_in_container("oauth", key, val)
            {
                let slug = if key == "clientSecret" {
                    "oauth-client-secret".to_owned()
                } else {
                    format!("oauth-{key}")
                };
                let name = crate::secrets::reference_name(server, &slug);
                out.push((name, crate::secrets::SecretValue::new(val)));
            }
        }
    }
    out
}

/// 护栏 D（G4 P0）：检测被删除的目录（如 `~/.agents/skills/<name>`）是否同时被其他工具直接读取。
/// 若 Codex 与 Antigravity（或 Cursor/Copilot）共读同一目录，发出强警告并返回需一并统计的额外完整支持工具。
fn shared_dir_tools<'a>(
    input: &'a RemoveInput<'a>,
    removed_dirs: &BTreeSet<PathBuf>,
    removed_real: &BTreeSet<PathBuf>,
    builder: &mut PlanBuilder,
) -> Vec<&'a Adapter> {
    if removed_dirs.is_empty() && removed_real.is_empty() {
        return Vec::new();
    }
    let selected_ids: BTreeSet<&str> = input.tools.iter().map(|a| a.tool.id.as_str()).collect();
    // 共享父目录（例如 `~/.agents/skills`）→（选中的工具里读它的，没选中、会跟着失去的）
    let mut shared_by_parent: BTreeMap<String, (BTreeSet<String>, BTreeSet<String>)> =
        BTreeMap::new();
    let mut extra_full_tools: BTreeSet<crate::model::ToolId> = BTreeSet::new();

    for (tool_id, collected) in &input.scan.global {
        let selected = selected_ids.contains(tool_id.as_str());
        for copy in collected.skills.iter().filter(|s| s.scope == Scope::Global) {
            // 选中的工具只看它直接读的这一处；没选中的，读同一份实体的也算。
            let hits_dir = removed_dirs.contains(&copy.dir)
                || (!selected && !removed_real.is_empty() && removed_real.contains(&copy.real_dir));
            if !hits_dir {
                continue;
            }
            let parent = copy
                .dir
                .parent()
                .map(|p| display_path(p, input.user_home))
                .unwrap_or_else(|| display_path(&copy.dir, input.user_home));
            let (readers, others) = shared_by_parent.entry(parent).or_default();
            let name = input.scan.tool_name(tool_id).to_owned();
            if selected {
                readers.insert(name);
            } else {
                others.insert(name);
                if input.scan.tools.contains(tool_id) {
                    extra_full_tools.insert(tool_id.clone());
                }
            }
        }
    }

    for (dir_label, (mut readers, others)) in shared_by_parent {
        // 只有一个工具读、它又在选中里：不是共享目录。
        if others.is_empty() && readers.len() < 2 {
            continue;
        }
        let several_selected = readers.len() > 1;
        // 选中的工具没有一个直接读这个目录（软链指向这里）：按选中的全部工具说明是从哪儿移出。
        if readers.is_empty() {
            readers.extend(input.tools.iter().map(|a| a.tool.name.clone()));
        }
        let mut all_names = readers;
        all_names.extend(others.iter().cloned());
        let other_list: Vec<&str> = others.iter().map(String::as_str).collect();
        let all_list: Vec<&str> = all_names.iter().map(String::as_str).collect();
        let lose = if several_selected {
            "这些工具都将失去这些全局技能".to_owned()
        } else {
            format!("{} 将一并失去这些全局技能", other_list.join("、"))
        };
        builder.note(PlanNote::warning(format!(
            "共享目录警告：{dir_label} 同时被 {} 直接读取。移出后，{lose}",
            all_list.join("、"),
        )));
    }

    extra_full_tools
        .into_iter()
        .filter_map(|id| input.adapters.get(&id))
        .collect()
}

/// 用到它的项目移除后就读不到了；项目层有同名项的，移除后那一份单独生效。
/// 同时合并共享目录影响的其他工具的项目使用统计（护栏 D）。
fn affected(
    input: &RemoveInput<'_>,
    names: &BTreeSet<String>,
    extra_tools: &[&Adapter],
    builder: &mut PlanBuilder,
) {
    let moved: BTreeSet<String> = input
        .moved_to
        .iter()
        .map(|p| display_path(p, input.user_home))
        .collect();
    let mut using: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let mut same: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let mut seen_tools = BTreeSet::new();
    for adapter in input.tools.iter().chain(extra_tools.iter()).copied() {
        if !seen_tools.insert(adapter.tool.id.clone()) {
            continue;
        }
        let overview = crate::global::overview(input.scan, input.adapters, adapter);
        for row in &overview.rows {
            let picked: Vec<&String> = row.members.iter().filter(|m| names.contains(*m)).collect();
            if picked.is_empty() {
                continue;
            }
            let label = if row.members.len() == picked.len() {
                row.name.clone()
            } else {
                picked
                    .iter()
                    .map(|s| s.as_str())
                    .collect::<Vec<_>>()
                    .join("、")
            };
            for usage in &row.usage {
                if !moved.is_empty() && moved.contains(&usage.path) {
                    continue;
                }
                let bucket = match usage.mark {
                    UseMark::Used => &mut using,
                    UseMark::Overridden | UseMark::Conflict => &mut same,
                    UseMark::Unused => continue,
                };
                bucket
                    .entry(usage.name.clone())
                    .or_default()
                    .insert(label.clone());
            }
        }
    }
    let render = |map: &BTreeMap<String, BTreeSet<String>>| -> String {
        map.iter()
            .map(|(project, items)| {
                format!(
                    "{project}（{}）",
                    items.iter().cloned().collect::<Vec<_>>().join("、")
                )
            })
            .collect::<Vec<_>>()
            .join("、")
    };
    if using.is_empty() {
        if moved.is_empty() {
            builder.note(PlanNote::info("近 30 天没有项目用到这些项"));
        }
    } else {
        builder.note(PlanNote::warning(format!(
            "受影响的项目：{} 个近 30 天用到过，移除后读不到，要用的话加进项目清单：{}",
            using.len(),
            render(&using)
        )));
    }
    if !same.is_empty() {
        builder.note(PlanNote::info(format!(
            "{} 个项目在项目层有同名项，移除后项目那一份单独生效：{}",
            same.len(),
            render(&same)
        )));
    }
}

/// 别的工具、别的位置是链到这些目录的：移除后它们也读不到（外部断链警示）。
fn linked_from_elsewhere(
    input: &RemoveInput<'_>,
    removed: &BTreeSet<PathBuf>,
    removed_real: &BTreeSet<PathBuf>,
    builder: &mut PlanBuilder,
) {
    let mut others = BTreeSet::new();
    let all = input.scan.global.values().chain(
        input
            .scan
            .project_items
            .values()
            .flat_map(|per_tool| per_tool.values()),
    );
    for collected in all {
        for copy in &collected.skills {
            if copy.link_target.is_some()
                && !removed.contains(&copy.dir)
                && removed_real.contains(&copy.real_dir)
            {
                others.insert(format!(
                    "{}（{}）",
                    display_path(&copy.dir, input.user_home),
                    input.scan.tool_name(&copy.tool)
                ));
            }
        }
    }
    if !others.is_empty() {
        let list: Vec<String> = others.into_iter().collect();
        builder.note(PlanNote::warning(format!(
            "外部软链断链警示：{} 处软链指向即将移除的目录，移除后这些位置将失效：{}",
            list.len(),
            list.join("、")
        )));
    }
}
