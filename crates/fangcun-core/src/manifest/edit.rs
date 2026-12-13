//! 改项目清单：用 `toml_edit` 改，保住人写的注释、顺序和其余的键（F3「文件即真相」）。
//!
//! 界面上「加入同步计划」的改动（6.8）在这里落成清单文本，再和同步一起出计划。

use serde::{Deserialize, Serialize};
use toml_edit::{Array, DocumentMut, Item, Table};
use ts_rs::TS;

use crate::model::{AssetKind, VersionPolicy};
use crate::{Error, Result};

/// 对清单的一处改动。界面先暂存，点「同步 · N」时和同步一起出计划（6.8、D-44）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", tag = "op")]
#[ts(export)]
pub enum ManifestEdit {
    /// 在本项目停用（`[disable]` 加上这些名字，7.4）。
    Disable { kind: AssetKind, names: Vec<String> },
    /// 撤掉本项目的停用（`[disable]` 去掉这些名字）。
    Enable { kind: AssetKind, names: Vec<String> },
    /// 升级到上游检查查到的那一版（M1-16，6.3「可更新」）。`projects` 是一起升级的其他项目，
    /// 每个项目各留一个快照。清单只在 `pin` 的项上改，跟随分支的只改锁。
    Upgrade {
        asset: String,
        projects: Vec<crate::model::ProjectId>,
    },
    /// 改清单里一项资产的版本策略（`pin` / `track`，D-44）。
    SetVersion {
        kind: AssetKind,
        name: String,
        policy: VersionPolicy,
    },
    /// 改或清除项目常驻预算（`[project].budget`，估算 tokens，D-44）。`None` 表示恢复默认预算。
    SetBudget { budget: Option<u32> },
    /// 改项目协作方式（`[project].mode`：链接本机库 vs 拷入项目仓库）。
    SetMode { mode: crate::model::SyncMode },
    /// 改项目目标工具列表（`[project].targets`）。
    SetTargets { targets: Vec<crate::model::ToolId> },
    /// 从清单里移除一项资产声明，重算锁并同步清理方寸写入的文件（D-44）。
    Remove { kind: AssetKind, name: String },
}

impl ManifestEdit {
    /// 计划里这一行的说明。
    pub fn describe(&self) -> String {
        let (verb, kind, names) = match self {
            Self::Disable { kind, names } => ("停用", kind, names),
            Self::Enable { kind, names } => ("恢复", kind, names),
            Self::Upgrade { asset, .. } => return format!("升级 {asset}"),
            Self::SetVersion {
                name,
                policy: VersionPolicy::Pin(pin),
                ..
            } => return format!("[skills] {name} 改为固定 {pin}"),
            Self::SetVersion {
                name,
                policy: VersionPolicy::Track(track),
                ..
            } => return format!("[skills] {name} 改为跟随 {track}"),
            Self::SetBudget { budget: Some(b) } => return format!("[project] 常驻预算改为 {b}"),
            Self::SetBudget { budget: None } => return "[project] 恢复默认常驻预算".to_owned(),
            Self::SetMode { mode } => {
                let label = match mode {
                    crate::model::SyncMode::Link => "链接本机库",
                    crate::model::SyncMode::Vendor => "拷入项目仓库",
                };
                return format!("[project] 协作方式改为 {label}");
            }
            Self::SetTargets { targets } => {
                let list: Vec<&str> = targets.iter().map(crate::model::ToolId::as_str).collect();
                return format!("[project] 目标工具改为 {}", list.join("、"));
            }
            Self::Remove { kind, name } => {
                let what = match kind {
                    AssetKind::Skill => "skill",
                    AssetKind::Mcp => "MCP",
                    AssetKind::Instruction => "指令文件",
                };
                return format!("从清单移除 {what} {name}");
            }
        };
        let what = match kind {
            AssetKind::Skill => "skill",
            AssetKind::Mcp => "MCP",
            AssetKind::Instruction => "指令文件",
        };
        let list = if names.len() <= 3 {
            names.join("、")
        } else {
            format!("{} 等 {} 项", names[..2].join("、"), names.len())
        };
        format!("[disable] {verb} {what} {list}")
    }
}

/// 把改动用到清单文本上。返回新文本。
pub fn apply_edits(origin: &str, text: &str, edits: &[ManifestEdit]) -> Result<String> {
    let mut doc: DocumentMut = text
        .parse()
        .map_err(|e: toml_edit::TomlError| Error::Parse {
            origin: origin.to_owned(),
            message: e.to_string(),
        })?;
    for edit in edits {
        match edit {
            ManifestEdit::Disable { kind, names } | ManifestEdit::Enable { kind, names } => {
                let add = matches!(edit, ManifestEdit::Disable { .. });
                let key = match kind {
                    AssetKind::Skill => "skills",
                    AssetKind::Mcp => "mcp",
                    AssetKind::Instruction => {
                        return Err(Error::Parse {
                            origin: origin.to_owned(),
                            message: "指令文件不能按项目停用".to_owned(),
                        });
                    }
                };
                let list = disable_list(&mut doc, key, add);
                let Some(list) = list else {
                    continue;
                };
                for name in names {
                    let has = list.iter().any(|v| v.as_str() == Some(name.as_str()));
                    if add && !has {
                        list.push(name.as_str());
                    } else if !add && has {
                        list.retain(|v| v.as_str() != Some(name.as_str()));
                    }
                }
            }
            // 升级改的是锁（和 pin），由内核按上游检查的结果改，不在这里。
            ManifestEdit::Upgrade { .. } => {}
            ManifestEdit::SetVersion { kind, name, policy } => {
                if *kind != AssetKind::Skill {
                    return Err(Error::Parse {
                        origin: origin.to_owned(),
                        message: "只有 skill 支持设置版本策略（pin / track）".to_owned(),
                    });
                }
                let Some(entry) = doc
                    .get_mut("skills")
                    .and_then(Item::as_table_like_mut)
                    .and_then(|t| t.get_mut(name))
                    .and_then(Item::as_table_like_mut)
                else {
                    return Err(Error::NotFound(format!("清单 [skills] 里的 {name}")));
                };
                match policy {
                    VersionPolicy::Pin(pin) => {
                        let pin = pin.trim();
                        if pin.is_empty() {
                            return Err(Error::Parse {
                                origin: origin.to_owned(),
                                message: format!("{name} 的固定版本（pin）不能为空"),
                            });
                        }
                        entry.remove("track");
                        entry.insert("pin", toml_edit::value(pin));
                    }
                    VersionPolicy::Track(track) => {
                        let track = track.trim();
                        if track.is_empty() {
                            return Err(Error::Parse {
                                origin: origin.to_owned(),
                                message: format!("{name} 的跟随分支（track）不能为空"),
                            });
                        }
                        entry.remove("pin");
                        entry.insert("track", toml_edit::value(track));
                    }
                }
            }
            ManifestEdit::SetBudget { budget } => {
                if *budget == Some(0) {
                    return Err(Error::Parse {
                        origin: origin.to_owned(),
                        message: "常驻预算至少为 1".to_owned(),
                    });
                }
                if budget.is_some() && doc.get("project").is_none() {
                    doc.insert("project", Item::Table(Table::new()));
                }
                if let Some(project) = doc.get_mut("project").and_then(Item::as_table_like_mut) {
                    match budget {
                        Some(b) => {
                            project.insert("budget", toml_edit::value(i64::from(*b)));
                        }
                        None => {
                            project.remove("budget");
                        }
                    }
                }
            }
            ManifestEdit::SetMode { mode } => {
                if doc.get("project").is_none() {
                    doc.insert("project", Item::Table(Table::new()));
                }
                if let Some(project) = doc.get_mut("project").and_then(Item::as_table_like_mut) {
                    let text = match mode {
                        crate::model::SyncMode::Link => "link",
                        crate::model::SyncMode::Vendor => "vendor",
                    };
                    project.insert("mode", toml_edit::value(text));
                }
            }
            ManifestEdit::SetTargets { targets } => {
                if targets.is_empty() {
                    return Err(Error::Parse {
                        origin: origin.to_owned(),
                        message: "至少需要保留一个目标工具".to_owned(),
                    });
                }
                if doc.get("project").is_none() {
                    doc.insert("project", Item::Table(Table::new()));
                }
                if let Some(project) = doc.get_mut("project").and_then(Item::as_table_like_mut) {
                    let mut deduped = Vec::new();
                    for t in targets {
                        if !deduped.iter().any(|existing: &String| existing == &t.0) {
                            deduped.push(t.0.clone());
                        }
                    }
                    let arr: Array = deduped.iter().map(String::as_str).collect();
                    project.insert("targets", toml_edit::value(arr));
                }
            }
            ManifestEdit::Remove { kind, name } => match kind {
                AssetKind::Skill => {
                    let removed = doc
                        .get_mut("skills")
                        .and_then(Item::as_table_like_mut)
                        .and_then(|t| t.remove(name));
                    if removed.is_none() {
                        return Err(Error::NotFound(format!("清单 [skills] 里的 {name}")));
                    }
                }
                AssetKind::Mcp => {
                    let removed = doc
                        .get_mut("mcp")
                        .and_then(Item::as_table_like_mut)
                        .and_then(|t| t.remove(name));
                    if removed.is_none() {
                        return Err(Error::NotFound(format!("清单 [mcp] 里的 {name}")));
                    }
                    let empty_mcp = doc
                        .get("mcp")
                        .and_then(Item::as_table_like)
                        .is_some_and(|t| t.is_empty());
                    if empty_mcp {
                        doc.remove("mcp");
                    }
                }
                AssetKind::Instruction => {
                    let matches = doc
                        .get("instructions")
                        .and_then(Item::as_table_like)
                        .and_then(|t| t.get("canonical"))
                        .and_then(Item::as_str)
                        .is_some_and(|c| name.is_empty() || c == name);
                    if !matches {
                        return Err(Error::NotFound(format!("清单 [instructions] 里的 {name}")));
                    }
                    doc.remove("instructions");
                }
            },
        }
    }
    // 去掉改空了的 [disable]，免得清单里留一节空表。
    let empty = doc
        .get("disable")
        .and_then(|d| d.as_table_like())
        .is_some_and(|t| {
            t.iter()
                .all(|(_, v)| v.as_array().is_some_and(|a| a.is_empty()))
        });
    if empty {
        doc.remove("disable");
    }
    Ok(doc.to_string())
}

fn parse_doc(origin: &str, text: &str) -> Result<DocumentMut> {
    text.parse()
        .map_err(|e: toml_edit::TomlError| Error::Parse {
            origin: origin.to_owned(),
            message: e.to_string(),
        })
}

/// 分叉为项目专属（M1-15）：从 `[skills]` 去掉这一项。没有这一项时原样返回。
pub fn remove_skill(origin: &str, text: &str, name: &str) -> Result<String> {
    let mut doc = parse_doc(origin, text)?;
    if let Some(skills) = doc.get_mut("skills").and_then(Item::as_table_like_mut) {
        skills.remove(name);
    }
    Ok(doc.to_string())
}

/// `fangcun add`（M1-22）：在 `[skills]` 里加一行行内表，写法和 `fangcun init` 生成的一样（7.4）。
/// 已有同名的一项时原样返回。
pub fn add_skill(origin: &str, text: &str, name: &str, decl: &super::SkillDecl) -> Result<String> {
    let mut doc = parse_doc(origin, text)?;
    if doc.get("skills").is_none() {
        doc.insert("skills", Item::Table(Table::new()));
    }
    let Some(skills) = doc.get_mut("skills").and_then(Item::as_table_like_mut) else {
        return Err(Error::Parse {
            origin: origin.to_owned(),
            message: "skills 不是表".to_owned(),
        });
    };
    if skills.get(name).is_some() {
        return Ok(text.to_owned());
    }
    let mut entry = toml_edit::InlineTable::new();
    entry.insert("source", decl.source.as_str().into());
    for (label, value) in [
        ("pin", &decl.pin),
        ("track", &decl.track),
        ("path", &decl.path),
    ] {
        if let Some(value) = value {
            entry.insert(label, value.as_str().into());
        }
    }
    skills.insert(name, toml_edit::value(entry));
    Ok(doc.to_string())
}

/// `fangcun add`（M1-22）：加一节 `[mcp.<名称>]`。`env` 里的密钥是 `secret:` 引用。
/// 已有同名的一项时原样返回。
pub fn add_mcp(origin: &str, text: &str, name: &str, decl: &super::McpDecl) -> Result<String> {
    let mut doc = parse_doc(origin, text)?;
    if doc.get("mcp").is_none() {
        let mut table = Table::new();
        table.set_implicit(true);
        doc.insert("mcp", Item::Table(table));
    }
    let Some(servers) = doc.get_mut("mcp").and_then(Item::as_table_like_mut) else {
        return Err(Error::Parse {
            origin: origin.to_owned(),
            message: "mcp 不是表".to_owned(),
        });
    };
    if servers.get(name).is_some() {
        return Ok(text.to_owned());
    }
    let mut table = Table::new();
    table.insert("command", toml_edit::value(decl.command.as_str()));
    if !decl.args.is_empty() {
        let args: Array = decl.args.iter().map(String::as_str).collect();
        table.insert("args", toml_edit::value(args));
    }
    if !decl.env.is_empty() {
        let mut env = toml_edit::InlineTable::new();
        for (k, v) in &decl.env {
            env.insert(k, v.as_str().into());
        }
        table.insert("env", toml_edit::value(env));
    }
    servers.insert(name, Item::Table(table));
    Ok(doc.to_string())
}

/// 回流、升级：把一项 skill 的 `pin` 改成新的提交。没写 `pin` 的（跟随分支）不动，返回原文。
pub fn set_skill_pin(origin: &str, text: &str, name: &str, pin: &str) -> Result<String> {
    let mut doc = parse_doc(origin, text)?;
    let Some(entry) = doc
        .get_mut("skills")
        .and_then(Item::as_table_like_mut)
        .and_then(|t| t.get_mut(name))
        .and_then(Item::as_table_like_mut)
    else {
        return Ok(text.to_owned());
    };
    if entry.get("pin").is_none() {
        return Ok(text.to_owned());
    }
    entry.insert("pin", toml_edit::value(pin));
    Ok(doc.to_string())
}

/// `[disable]` 里 `skills` 或 `mcp` 那个数组。`create` 时缺的建出来。
fn disable_list<'d>(doc: &'d mut DocumentMut, key: &str, create: bool) -> Option<&'d mut Array> {
    if create && doc.get("disable").is_none() {
        doc.insert("disable", Item::Table(Table::new()));
    }
    let table = doc.get_mut("disable")?.as_table_like_mut()?;
    if create && table.get(key).is_none() {
        table.insert(key, toml_edit::value(Array::new()));
    }
    table.get_mut(key)?.as_array_mut()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn disable_keeps_comments_and_enable_removes_the_empty_section() {
        let text = "# 团队清单\n[project]\ntargets = [\"claude-code\"]\n\n[skills]\ntdd = { source = \"github:a/b\" } # 测试\n";
        let added = apply_edits(
            "t",
            text,
            &[ManifestEdit::Disable {
                kind: AssetKind::Skill,
                names: vec!["lark-doc".into(), "lark-im".into()],
            }],
        )
        .unwrap();
        assert!(added.starts_with(text), "原文不动，只在后面加：{added}");
        assert!(added.contains("[disable]\nskills = [\"lark-doc\", \"lark-im\"]"));
        let parsed = crate::manifest::parse_manifest("t", &added).unwrap();
        assert_eq!(parsed.disable.skills, ["lark-doc", "lark-im"]);

        let removed = apply_edits(
            "t",
            &added,
            &[ManifestEdit::Enable {
                kind: AssetKind::Skill,
                names: vec!["lark-doc".into(), "lark-im".into()],
            }],
        )
        .unwrap();
        assert_eq!(removed, text);
    }

    #[test]
    fn remove_and_repin_keep_the_rest() {
        let text = "[skills]\nh = { source = \"local:x\", pin = \"4d9b1eb\" } # 注释\nt = { source = \"github:a/b\", track = \"main\" }\n";
        let pinned = set_skill_pin("t", text, "h", "9c1f2a0").unwrap();
        assert!(pinned.contains("pin = \"9c1f2a0\""), "{pinned}");
        assert!(pinned.contains("# 注释"));
        assert_eq!(set_skill_pin("t", text, "t", "abc1234").unwrap(), text);
        let removed = remove_skill("t", text, "h").unwrap();
        assert!(!removed.contains("local:x") && removed.contains("github:a/b"));
    }

    #[test]
    fn add_keeps_the_rest_and_reads_back() {
        let text = "# 团队清单\n[project]\ntargets = [\"claude-code\"]\n\n[skills]\ntdd = { source = \"github:a/b\" } # 测试\n";
        let decl = crate::manifest::SkillDecl {
            source: "github:obra/superpowers".to_owned(),
            pin: None,
            track: None,
            path: Some("skills/brainstorming".to_owned()),
        };
        let added = add_skill("t", text, "brainstorming", &decl).unwrap();
        assert!(added.starts_with(text), "{added}");
        assert_eq!(
            add_skill("t", &added, "brainstorming", &decl).unwrap(),
            added
        );
        let mcp = crate::manifest::McpDecl {
            command: "npx".to_owned(),
            args: vec![
                "-y".to_owned(),
                "@modelcontextprotocol/server-github".to_owned(),
            ],
            env: [("GITHUB_TOKEN".to_owned(), "secret:github-token".to_owned())].into(),
        };
        let both = add_mcp("t", &added, "github", &mcp).unwrap();
        assert!(both.contains("[mcp.github]"), "{both}");
        let parsed = crate::manifest::parse_manifest("t", &both).unwrap();
        assert_eq!(parsed.skills["brainstorming"], decl);
        assert_eq!(parsed.mcp["github"], mcp);
        assert!(both.contains("# 测试"));
    }

    #[test]
    fn disable_twice_does_not_duplicate() {
        let text = "[project]\ntargets = []\n\n[disable]\nmcp = [\"playwright\"]\n";
        let out = apply_edits(
            "t",
            text,
            &[ManifestEdit::Disable {
                kind: AssetKind::Mcp,
                names: vec!["playwright".into()],
            }],
        )
        .unwrap();
        assert_eq!(out, text);
    }

    #[test]
    fn set_version_budget_and_remove_preserve_comments_and_order() {
        let text = "# 团队清单\n[project]\ntargets = [\"claude-code\"]\nbudget = 6000\n\n[skills]\ntdd = { source = \"github:a/b\", track = \"main\" } # 测试\nlint = { source = \"local:tools\", pin = \"abcdef1\" }\n\n[mcp.github]\ncommand = \"npx\"\nargs = [\"-y\", \"@modelcontextprotocol/server-github\"]\n\n[instructions]\ncanonical = \"AGENTS.md\"\nmirror = [\"CLAUDE.md\"]\n";

        let edited = apply_edits(
            "fangcun.toml",
            text,
            &[
                ManifestEdit::SetVersion {
                    kind: AssetKind::Skill,
                    name: "tdd".into(),
                    policy: VersionPolicy::Pin("1234567".into()),
                },
                ManifestEdit::SetVersion {
                    kind: AssetKind::Skill,
                    name: "lint".into(),
                    policy: VersionPolicy::Track("main".into()),
                },
                ManifestEdit::SetBudget { budget: Some(9000) },
                ManifestEdit::Remove {
                    kind: AssetKind::Mcp,
                    name: "github".into(),
                },
            ],
        )
        .unwrap();
        assert!(edited.contains("# 团队清单"));
        assert!(edited.contains("# 测试"));
        let parsed = crate::manifest::parse_manifest("fangcun.toml", &edited).unwrap();
        assert_eq!(parsed.project.budget, Some(9000));
        assert_eq!(parsed.skills["tdd"].pin.as_deref(), Some("1234567"));
        assert_eq!(parsed.skills["tdd"].track, None);
        assert_eq!(parsed.skills["lint"].track.as_deref(), Some("main"));
        assert_eq!(parsed.skills["lint"].pin, None);
        assert!(parsed.mcp.is_empty());

        let cleared = apply_edits(
            "fangcun.toml",
            &edited,
            &[
                ManifestEdit::SetBudget { budget: None },
                ManifestEdit::Remove {
                    kind: AssetKind::Skill,
                    name: "lint".into(),
                },
                ManifestEdit::Remove {
                    kind: AssetKind::Instruction,
                    name: "AGENTS.md".into(),
                },
            ],
        )
        .unwrap();
        let parsed = crate::manifest::parse_manifest("fangcun.toml", &cleared).unwrap();
        assert_eq!(parsed.project.budget, None);
        assert!(!parsed.skills.contains_key("lint"));
        assert!(parsed.instructions.is_none());

        assert!(
            apply_edits(
                "fangcun.toml",
                text,
                &[ManifestEdit::SetBudget { budget: Some(0) }]
            )
            .is_err()
        );
        assert!(
            apply_edits(
                "fangcun.toml",
                text,
                &[ManifestEdit::Remove {
                    kind: AssetKind::Skill,
                    name: "missing".into(),
                }]
            )
            .is_err()
        );
    }
}
