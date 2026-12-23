//! 快照（F6、M1-pre-07）：只存这次要动的每个路径的原样。
//!
//! - 文件内容整份存进 `~/.fangcun/snapshots/objects/<sha256>`，按内容去重。
//! - 每个快照一份 TOML：`snapshots/global/<编号>.toml` 或 `snapshots/projects/<键>/<编号>.toml`，
//!   记路径、状态（不存在、文件、软链、目录）、哈希、权限、软链目标。编号按范围各自递增（6.7）。
//! - 应用之后再补上每个路径写入后的样子（`after`），回滚时据此判断后来有没有别的变更动过它。
//! - 保留期是 6.7 的「默认 30 天，每个范围至少 20 个」，见 [`prune`]。

use std::fs;
use std::io::Write as _;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::model::{SnapshotId, Timestamp};
use crate::paths::FangcunHome;
use crate::{Error, Result};

use super::State;

/// 快照的范围：一个项目，或全局层。
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum SnapshotScope {
    Project(PathBuf),
    Global,
}

impl SnapshotScope {
    /// 项目根目录落到真实路径，同一个项目经不同的软链写法也是同一个范围。
    pub fn normalized(&self) -> Self {
        match self {
            Self::Global => Self::Global,
            Self::Project(root) => Self::Project(super::scope::resolve(root)),
        }
    }

    fn dir(&self, home: &FangcunHome) -> PathBuf {
        match self {
            Self::Global => home.snapshots_dir().join("global"),
            // 路径做键会很长，也可能有不能做文件名的字符，用哈希的前 16 位。
            Self::Project(root) => home
                .snapshots_dir()
                .join("projects")
                .join(&sha256_hex(root.to_string_lossy().as_bytes())[..16]),
        }
    }

    fn label(&self) -> String {
        match self {
            Self::Global => "global".to_owned(),
            Self::Project(root) => root.to_string_lossy().into_owned(),
        }
    }
}

/// 一个快照文件。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Snapshot {
    pub id: u32,
    /// 项目根目录的绝对路径，或 `global`。
    pub scope: String,
    pub at: Timestamp,
    pub title: String,
    #[serde(rename = "entry", default)]
    pub entries: Vec<Entry>,
}

/// 一个路径在写入前的样子。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub struct Entry {
    pub path: PathBuf,
    #[serde(flatten)]
    pub state: Saved,
    /// 写入后的样子。文件只记哈希和权限，内容不另存。旧快照没有这一项。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub after: Option<Saved>,
    /// 文件里有方寸写的明文密钥时，存的是换成占位的那一份（规则 9），还原时从钥匙串取回。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub redacted: Option<Redacted>,
}

/// 存进快照前换掉了明文的文件：存在哪个对象里、换掉了哪些密钥。`hash` 仍是原文的哈希。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub struct Redacted {
    pub object: String,
    pub secrets: Vec<String>,
}

/// 一个密钥的明文和名称：存快照时把明文换成 [`crate::secrets::marker`]。
pub type Redaction = (String, crate::secrets::SecretValue);

/// 快照里带编码信息的占位：还原时按原文件格式转义，避免密钥含引号/反斜杠时破坏 JSON 或 TOML（B07）。
fn marker_json(name: &str) -> String {
    format!("«fangcun-secret-json:{name}»")
}

fn marker_toml(name: &str) -> String {
    format!("«fangcun-secret-toml:{name}»")
}

fn json_escape_inner(plain: &str) -> String {
    serde_json::to_string(plain)
        .map(|s| s.trim_matches('"').to_owned())
        .unwrap_or_else(|_| plain.to_owned())
}

fn toml_escape_inner(plain: &str) -> String {
    let v = toml_edit::Value::from(plain).to_string();
    v.trim().trim_matches('"').to_owned()
}

/// 把明文换成编码感知占位（支持任意长度密钥），并核验配置文件中不残留未托管明文（B07）。
fn redact(path: &Path, bytes: &[u8], redactions: &[Redaction]) -> Result<(Vec<u8>, Vec<String>)> {
    let Ok(raw_text) = std::str::from_utf8(bytes) else {
        return Ok((bytes.to_vec(), Vec::new()));
    };
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase());
    let is_json = matches!(ext.as_deref(), Some("json" | "jsonc"));
    let is_toml = matches!(ext.as_deref(), Some("toml"));

    let mut sorted: Vec<&Redaction> = redactions.iter().collect();
    sorted.sort_by_key(|(_, v)| std::cmp::Reverse(v.expose().len()));

    let mut text = raw_text.to_owned();
    let mut names = Vec::new();
    for (name, value) in sorted {
        let plain = value.expose();
        if plain.is_empty() {
            continue;
        }
        let mut hit = false;
        if is_json {
            let escaped = json_escape_inner(plain);
            let m = marker_json(name);
            let quoted = format!("\"{escaped}\"");
            let quoted_m = format!("\"{m}\"");
            if text.contains(&quoted) {
                text = text.replace(&quoted, &quoted_m);
                hit = true;
            }
            if plain.len() >= 4 {
                for form in [escaped.as_str(), plain] {
                    if !form.is_empty() && text.contains(form) {
                        text = text.replace(form, &m);
                        hit = true;
                    }
                }
            }
        } else if is_toml {
            let escaped = toml_escape_inner(plain);
            let m = marker_toml(name);
            let quoted_double = format!("\"{escaped}\"");
            let quoted_single = format!("'{plain}'");
            if text.contains(&quoted_double) {
                text = text.replace(&quoted_double, &format!("\"{m}\""));
                hit = true;
            }
            if text.contains(&quoted_single) {
                text = text.replace(&quoted_single, &format!("'{m}'"));
                hit = true;
            }
            if plain.len() >= 4 {
                for form in [escaped.as_str(), plain] {
                    if !form.is_empty() && text.contains(form) {
                        text = text.replace(form, &m);
                        hit = true;
                    }
                }
            }
        } else {
            let m = crate::secrets::marker(name);
            if plain.len() >= 4 && text.contains(plain) {
                text = text.replace(plain, &m);
                hit = true;
            } else if plain.len() < 4 {
                for q in ['"', '\''] {
                    let quoted = format!("{q}{plain}{q}");
                    if text.contains(&quoted) {
                        text = text.replace(&quoted, &format!("{q}{m}{q}"));
                        hit = true;
                    }
                }
            }
        }
        if hit && !names.contains(name) {
            names.push(name.clone());
        }
    }

    // B07：结构化核验快照内容，禁止任何未托管的明文密钥落盘进入快照对象。
    let uncovered = crate::secrets::find_unredacted_config_secrets(&text, path, &[])?;
    if !uncovered.is_empty() {
        return Err(Error::Blocked(format!(
            "配置文件 {} 里还有明文密钥（{}）。写入前要留快照，明文不能进快照，所以没有写入。能迁移的先在收件箱迁入钥匙串；标着「需要手动处理」的，手动改掉明文值后再试",
            path.display(),
            uncovered.join("、")
        )));
    }

    Ok((text.into_bytes(), names))
}

/// 快照里一个文件写入前的内容。换过明文的从钥匙串取回并校验还原后的 SHA-256 哈希（B07）。
pub fn content(
    home: &FangcunHome,
    entry: &Entry,
    secrets: &dyn crate::secrets::SecretStore,
) -> Result<Vec<u8>> {
    content_with_secrets(home, entry, secrets).map(|(bytes, _)| bytes)
}

/// 读取快照内容的同时返回从钥匙串取出的所有明文，供回滚计划登记强制脱敏（B06/B07）。
pub fn content_with_secrets(
    home: &FangcunHome,
    entry: &Entry,
    secrets: &dyn crate::secrets::SecretStore,
) -> Result<(Vec<u8>, Vec<Redaction>)> {
    let Saved::File { hash, .. } = &entry.state else {
        return Ok((Vec::new(), Vec::new()));
    };
    let Some(redacted) = &entry.redacted else {
        return Ok((object(home, hash)?, Vec::new()));
    };
    let bytes = object(home, &redacted.object)?;
    let mut text = String::from_utf8(bytes).map_err(|_| Error::Parse {
        origin: entry.path.display().to_string(),
        message: "快照不是文本".to_owned(),
    })?;
    let mut used = Vec::new();
    for name in &redacted.secrets {
        let value = secrets.get(name)?.ok_or_else(|| {
            Error::Blocked(format!(
                "钥匙串里没有 {name}，{} 还原不了。先运行 fangcun secret set {name}",
                entry.path.display()
            ))
        })?;
        let plain = value.expose();
        let json_m = marker_json(name);
        if text.contains(&json_m) {
            text = text.replace(&json_m, &json_escape_inner(plain));
        }
        let toml_m = marker_toml(name);
        if text.contains(&toml_m) {
            text = text.replace(&toml_m, &toml_escape_inner(plain));
        }
        let legacy_m = crate::secrets::marker(name);
        if text.contains(&legacy_m) {
            let ext = entry
                .path
                .extension()
                .and_then(|e| e.to_str())
                .map(|s| s.to_ascii_lowercase());
            let replacement = if matches!(ext.as_deref(), Some("json" | "jsonc")) {
                json_escape_inner(plain)
            } else if matches!(ext.as_deref(), Some("toml")) {
                toml_escape_inner(plain)
            } else {
                plain.to_owned()
            };
            text = text.replace(&legacy_m, &replacement);
        }
        used.push((name.clone(), value));
    }
    let restored = text.into_bytes();
    if sha256_hex(&restored) != *hash {
        return Err(Error::Blocked(format!(
            "钥匙串中的密钥值已变更，{} 还原内容与原快照校验和不符，已阻止回滚",
            entry.path.display()
        )));
    }
    Ok((restored, used))
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "kebab-case")]
pub enum Saved {
    Absent,
    File { hash: String, mode: u32 },
    Symlink { target: PathBuf },
    Dir,
}

/// 留一个快照：把 `paths` 现在的样子存下来，返回编号。
pub fn capture(
    home: &FangcunHome,
    scope: &SnapshotScope,
    title: &str,
    paths: &[&Path],
    redactions: &[Redaction],
) -> Result<SnapshotId> {
    let entries: Vec<(&Path, bool)> = paths.iter().map(|p| (*p, false)).collect();
    capture_entries(home, scope, title, &entries, redactions)
}

/// 留一个快照，支持 `implied = true` 路径（父级曾为软链/文件，写入前必然为 `Absent`，B15）。
pub fn capture_entries(
    home: &FangcunHome,
    scope: &SnapshotScope,
    title: &str,
    paths: &[(&Path, bool)],
    redactions: &[Redaction],
) -> Result<SnapshotId> {
    let scope = &scope.normalized();
    let objects = home.snapshots_dir().join("objects");
    let mut entries = Vec::new();
    for (path, implied) in paths {
        let mut redacted = None;
        let state = if *implied {
            Saved::Absent
        } else {
            match State::read(path)? {
                State::Absent => Saved::Absent,
                State::Dir => Saved::Dir,
                State::Symlink(target) => Saved::Symlink { target },
                State::File(_) => {
                    let bytes = fs::read(path).map_err(io(path))?;
                    let hash = sha256_hex(&bytes);
                    let (stored, names) = redact(path, &bytes, redactions)?;
                    let name = if names.is_empty() {
                        hash.clone()
                    } else {
                        let name = sha256_hex(&stored);
                        redacted = Some(Redacted {
                            object: name.clone(),
                            secrets: names,
                        });
                        name
                    };
                    let object = objects.join(&name);
                    if !object.exists() {
                        write_new(&objects, &object, &stored)?;
                    }
                    Saved::File {
                        hash,
                        mode: file_mode(path),
                    }
                }
            }
        };
        entries.push(Entry {
            path: path.to_path_buf(),
            state,
            after: None,
            redacted,
        });
    }

    let dir = scope.dir(home);
    fs::create_dir_all(&dir).map_err(io(&dir))?;
    let mut id = next_id(&dir);
    loop {
        let snapshot = Snapshot {
            id,
            scope: scope.label(),
            at: Timestamp::now(),
            title: title.to_owned(),
            entries: entries.clone(),
        };
        let text = toml::to_string(&snapshot).map_err(|e| Error::Parse {
            origin: "快照".to_owned(),
            message: e.to_string(),
        })?;
        let file = dir.join(format!("{id}.toml"));
        // 同时有两次写入时编号可能撞上，`create_new` 保证不覆盖别人的快照。
        match fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&file)
        {
            Ok(mut handle) => {
                handle.write_all(text.as_bytes()).map_err(io(&file))?;
                return Ok(SnapshotId(id));
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => id += 1,
            Err(source) => return Err(Error::Io { path: file, source }),
        }
    }
}

/// 一个路径现在的样子，写法和快照一样。文件只算哈希，不存内容。
pub fn current(path: &Path) -> Result<Saved> {
    Ok(match State::read(path)? {
        State::Absent => Saved::Absent,
        State::Dir => Saved::Dir,
        State::Symlink(target) => Saved::Symlink { target },
        State::File(hash) => Saved::File {
            hash: hash.0,
            mode: file_mode(path),
        },
    })
}

/// 应用之后，把每个路径写入后的样子补进快照。
pub fn record_after(home: &FangcunHome, scope: &SnapshotScope, id: SnapshotId) -> Result<()> {
    let scope = &scope.normalized();
    let mut snapshot = load(home, scope, id)?;
    for entry in &mut snapshot.entries {
        entry.after = Some(current(&entry.path)?);
    }
    let text = toml::to_string(&snapshot).map_err(|e| Error::Parse {
        origin: "快照".to_owned(),
        message: e.to_string(),
    })?;
    let file = scope.dir(home).join(format!("{}.toml", id.0));
    super::write_atomic(&file, text.as_bytes(), None)
}

/// 一个范围里还在的快照编号，从小到大。
pub fn list(home: &FangcunHome, scope: &SnapshotScope) -> Vec<SnapshotId> {
    let dir = scope.normalized().dir(home);
    let mut ids: Vec<SnapshotId> = fs::read_dir(&dir)
        .map(|entries| {
            entries
                .flatten()
                .filter_map(|e| {
                    let name = e.file_name();
                    name.to_str()?.strip_suffix(".toml")?.parse().ok()
                })
                .map(SnapshotId)
                .collect()
        })
        .unwrap_or_default();
    ids.sort();
    ids
}

/// 快照的保留期（6.7）：超过 `days` 天的清掉，但每个范围至少留最近 `keep` 个。
/// 清掉的快照文件不再能回滚，记录本身还在。之后删掉没有快照再引用的文件对象。
pub fn prune(home: &FangcunHome, days: u32, keep: usize) -> Result<usize> {
    let cutoff = Timestamp::days_ago(days);
    let mut removed = 0;
    let mut referenced = std::collections::BTreeSet::new();
    let mut files = Vec::new();
    for top in ["global", "projects"] {
        let base = home.snapshots_dir().join(top);
        if top == "global" {
            files.push(base);
        } else if let Ok(entries) = fs::read_dir(&base) {
            files.extend(entries.flatten().map(|e| e.path()));
        }
    }
    for dir in files {
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        let mut snapshots: Vec<(u32, PathBuf)> = entries
            .flatten()
            .filter_map(|e| {
                let path = e.path();
                let id = path.file_stem()?.to_str()?.parse().ok()?;
                (path.extension()? == "toml").then_some((id, path))
            })
            .collect();
        snapshots.sort();
        let total = snapshots.len();
        for (index, (_, path)) in snapshots.into_iter().enumerate() {
            let Ok(text) = fs::read_to_string(&path) else {
                continue;
            };
            let Ok(snapshot) = toml::from_str::<Snapshot>(&text) else {
                continue;
            };
            let among_newest = total - index <= keep;
            if !among_newest && snapshot.at <= cutoff {
                fs::remove_file(&path).map_err(io(&path))?;
                removed += 1;
                continue;
            }
            for entry in &snapshot.entries {
                if let Some(redacted) = &entry.redacted {
                    referenced.insert(redacted.object.clone());
                } else if let Saved::File { hash, .. } = &entry.state {
                    referenced.insert(hash.clone());
                }
            }
        }
    }
    let objects = home.snapshots_dir().join("objects");
    if let Ok(entries) = fs::read_dir(&objects) {
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if !name.starts_with('.') && !referenced.contains(&name) {
                let _ = fs::remove_file(entry.path());
            }
        }
    }
    Ok(removed)
}

/// 快照里存的一个文件的内容。
pub fn object(home: &FangcunHome, hash: &str) -> Result<Vec<u8>> {
    let path = home.snapshots_dir().join("objects").join(hash);
    fs::read(&path).map_err(io(&path))
}

/// 把一个路径还原成快照里的样子（仅在应用到一半失败时调用；按反序先删子文件再删空目录，不盲删目录树）。
pub fn restore(
    home: &FangcunHome,
    entry: &Entry,
    secrets: &dyn crate::secrets::SecretStore,
) -> Result<()> {
    let path = &entry.path;
    match &entry.state {
        Saved::Absent => remove(path),
        Saved::Dir => {
            if matches!(State::read(path)?, State::File(_) | State::Symlink(_)) {
                remove(path)?;
            }
            fs::create_dir_all(path).map_err(io(path))
        }
        Saved::Symlink { target } => {
            remove(path)?;
            symlink(target, path)
        }
        Saved::File { mode, .. } => {
            let bytes = content(home, entry, secrets)?;
            if matches!(State::read(path)?, State::Dir | State::Symlink(_)) {
                remove(path)?;
            }
            super::write_atomic(path, &bytes, Some(*mode))
        }
    }
}

/// 读一个快照。回滚（M1-11）用。
pub fn load(home: &FangcunHome, scope: &SnapshotScope, id: SnapshotId) -> Result<Snapshot> {
    let scope = &scope.normalized();
    let file = scope.dir(home).join(format!("{}.toml", id.0));
    let text = fs::read_to_string(&file).map_err(io(&file))?;
    toml::from_str(&text).map_err(|e| Error::Parse {
        origin: file.display().to_string(),
        message: e.to_string(),
    })
}

/// 删掉一个文件、软链或空目录。不存在就算了。
pub(super) fn remove(path: &Path) -> Result<()> {
    match State::read(path)? {
        State::Absent => Ok(()),
        State::Dir => fs::remove_dir(path).map_err(io(path)),
        State::File(_) | State::Symlink(_) => fs::remove_file(path).map_err(io(path)),
    }
}

pub(super) fn symlink(target: &Path, path: &Path) -> Result<()> {
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(target, path).map_err(io(path))
    }
    #[cfg(not(unix))]
    {
        let _ = target;
        Err(Error::NotImplemented("materializer::symlink（非 Unix）"))
    }
}

fn next_id(dir: &Path) -> u32 {
    fs::read_dir(dir)
        .map(|entries| {
            entries
                .flatten()
                .filter_map(|e| {
                    e.file_name()
                        .to_str()?
                        .strip_suffix(".toml")?
                        .parse::<u32>()
                        .ok()
                })
                .max()
                .map_or(1, |max| max + 1)
        })
        .unwrap_or(1)
}

/// 先写临时文件再改名，存一半的对象不会被当成完整的。
fn write_new(dir: &Path, object: &Path, bytes: &[u8]) -> Result<()> {
    fs::create_dir_all(dir).map_err(io(dir))?;
    super::write_atomic(object, bytes, None)
}

pub(super) fn file_mode(path: &Path) -> u32 {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::metadata(path).map_or(0o644, |m| m.permissions().mode() & 0o7777)
    }
    #[cfg(not(unix))]
    {
        let _ = path;
        0o644
    }
}

pub(super) fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

pub(super) fn io(path: &Path) -> impl FnOnce(std::io::Error) -> Error {
    let path = path.to_path_buf();
    move |source| Error::Io { path, source }
}
