//! 内容寻址（F2、7.4）：资产的内容哈希。资产库按它存正本，扫描按它归并副本，锁按它校验。

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::RwLock;
use std::time::{SystemTime, UNIX_EPOCH};

use sha2::{Digest, Sha256};

use crate::model::ContentHash;

/// racy-git 保护窗口（秒）：mtime 距当前不足 2 秒的文件始终重读重算，防同秒内修改漏检。
const RACY_SECS: i64 = 2;

/// 看作脚本的扩展名。Skill 里有这些文件时标「含脚本」。
pub const SCRIPT_EXTENSIONS: &[&str] = &["sh", "bash", "zsh", "py", "js", "mjs", "cjs", "ts", "rb"];

/// 参与哈希的一个文件。
#[derive(Debug, Clone)]
pub struct HashedFile {
    /// 相对路径，用 `/` 连接。
    pub rel: String,
    /// 读的是哪个文件（软链已跟随）。
    pub source: PathBuf,
    pub bytes: Vec<u8>,
}

/// 内容哈希跳过的文件名，任何层级都算。
const HASH_EXCLUDED_FILES: &[&str] = &["metadata.json"];
/// 内容哈希跳过的目录名，任何层级都算。
const HASH_EXCLUDED_DIRS: &[&str] = &[".git", "__pycache__", "__pypackages__"];

/// 一个目录的内容哈希，与 `skills-lock.json` v2 同算法（7.4），照 `skills` 1.9.0 的
/// `computeSkillFolderHash` 实现：
///
/// - 取目录下全部文件，跳过 `metadata.json` 文件和 `.git`、`__pycache__`、`__pypackages__`
///   目录。别的都算，包括 `.DS_Store`、`node_modules`。
/// - 软链只跟随到目录以内，指向目录外或断掉的跳过。目录本身是软链时按它的目标算，
///   所以同样内容的目录不论放在哪里，哈希都相同。
/// - 相对路径用 `/` 连接，按 UTF-8 字节排序。依次喂入「路径、`\0`、内容长度（十进制）、
///   `\0`、内容」，SHA-256，小写十六进制。
/// - 不含 NUL 字节的文件把 CRLF 换成 LF，长度按换过的算。含 NUL 的看作二进制，原样喂入。
///
/// 读不了的文件跳过（CLI 遇到会整个失败）。
pub fn hash_dir(dir: &Path) -> ContentHash {
    hash_and_inspect_dir(dir).0
}

/// 相对路径是否视作脚本（`scripts/` 子目录或常见脚本扩展名）。与 `library::is_script` 同口径。
pub fn is_script_rel(rel: &str) -> bool {
    rel.split('/').next() == Some("scripts")
        || Path::new(rel)
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| SCRIPT_EXTENSIONS.contains(&e))
}

/// 单遍遍历计算目录的内容哈希与是否含脚本，避免 `hash_dir` + `has_scripts` 双重遍历，
/// 且流式更新 SHA-256 不把整个目录字节同时常驻内存。与 `skills-lock.json` v2 哈希逐字节一致。
pub fn hash_and_inspect_dir(dir: &Path) -> (ContentHash, bool) {
    let root = canonical(dir);
    let mut entries = Vec::new();
    collect_stat_entries(dir, "", &root, &mut Vec::new(), &mut entries);
    entries.sort_by(|a, b| a.rel.cmp(&b.rel));
    hash_stat_entries(&entries)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct FileStamp {
    dev: u64,
    ino: u64,
    mtime_secs: i64,
    mtime_nanos: u32,
    len: u64,
}

impl FileStamp {
    fn from_meta(meta: &fs::Metadata) -> Option<Self> {
        let modified = meta.modified().ok()?;
        let (mtime_secs, mtime_nanos) = match modified.duration_since(UNIX_EPOCH) {
            Ok(d) => (
                i64::try_from(d.as_secs()).unwrap_or(i64::MAX),
                d.subsec_nanos(),
            ),
            Err(e) => {
                let d = e.duration();
                (
                    -i64::try_from(d.as_secs()).unwrap_or(i64::MAX),
                    d.subsec_nanos(),
                )
            }
        };
        #[cfg(unix)]
        let (dev, ino) = {
            use std::os::unix::fs::MetadataExt;
            (meta.dev(), meta.ino())
        };
        #[cfg(not(unix))]
        let (dev, ino) = (0, 0);
        Some(Self {
            dev,
            ino,
            mtime_secs,
            mtime_nanos,
            len: meta.len(),
        })
    }

    fn is_racy(self, now_secs: i64) -> bool {
        now_secs.saturating_sub(self.mtime_secs) < RACY_SECS
    }
}

struct StatEntry {
    rel: String,
    source: PathBuf,
    stamp: Option<FileStamp>,
}

#[derive(Debug, Clone)]
struct CachedDirHash {
    stamps: Vec<(String, FileStamp)>,
    hash: ContentHash,
    has_scripts: bool,
}

/// 线程安全的目录哈希缓存：按整棵目录树的逐文件 `(rel, dev, ino, mtime_ns, len)` 校验。
///
/// - 命中时只做 `readdir + stat`（零文件读取与 SHA-256）。
/// - 嵌套子目录内任意增删改重命名都会改变 `stamps` 列表，立即失效重算，绝不漏检漂移。
/// - 含 racy-git 2 秒保护窗口：距当前不足 2 秒的修改始终重读重算。
#[derive(Debug, Default)]
pub struct DirHashCache {
    entries: RwLock<HashMap<PathBuf, CachedDirHash>>,
}

impl DirHashCache {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn hash_dir(&self, dir: &Path) -> ContentHash {
        self.hash_and_inspect(dir).0
    }

    pub fn hash_and_inspect(&self, dir: &Path) -> (ContentHash, bool) {
        let root = canonical(dir);
        self.hash_and_inspect_canonical(dir, &root)
    }

    /// 调用方已经算好规范路径 `root` 时使用，省去重复 `canonicalize`。
    pub fn hash_and_inspect_canonical(&self, dir: &Path, root: &Path) -> (ContentHash, bool) {
        let mut entries = Vec::new();
        collect_stat_entries(dir, "", root, &mut Vec::new(), &mut entries);
        entries.sort_by(|a, b| a.rel.cmp(&b.rel));

        let now_secs = unix_now_secs();
        let all_stamped = entries.iter().all(|e| e.stamp.is_some());
        let any_racy = entries
            .iter()
            .any(|e| e.stamp.is_none_or(|st| st.is_racy(now_secs)));

        if all_stamped && !any_racy {
            let guard = self
                .entries
                .read()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            if let Some(cached) = guard.get(root)
                && cached.stamps.len() == entries.len()
                && cached
                    .stamps
                    .iter()
                    .zip(&entries)
                    .all(|((rel, st), entry)| rel == &entry.rel && Some(*st) == entry.stamp)
            {
                return (cached.hash.clone(), cached.has_scripts);
            }
        }

        let (hash, has_scripts) = hash_stat_entries(&entries);
        if all_stamped && !any_racy {
            let stamps: Vec<(String, FileStamp)> = entries
                .into_iter()
                .filter_map(|e| e.stamp.map(|st| (e.rel, st)))
                .collect();
            let mut guard = self
                .entries
                .write()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            guard.insert(
                root.to_path_buf(),
                CachedDirHash {
                    stamps,
                    hash: hash.clone(),
                    has_scripts,
                },
            );
        }
        (hash, has_scripts)
    }

    /// 并发计算一批唯一规范目录的 `(ContentHash, has_scripts)`。
    pub fn hash_and_inspect_many(&self, dirs: &[PathBuf]) -> HashMap<PathBuf, (ContentHash, bool)> {
        if dirs.is_empty() {
            return HashMap::new();
        }
        if dirs.len() == 1 {
            let dir = &dirs[0];
            let mut out = HashMap::with_capacity(1);
            out.insert(dir.clone(), self.hash_and_inspect_canonical(dir, dir));
            return out;
        }
        let n_threads = std::thread::available_parallelism()
            .map(std::num::NonZeroUsize::get)
            .unwrap_or(4)
            .min(dirs.len());
        let chunk_size = dirs.len().div_ceil(n_threads);
        let parts: Vec<Vec<(PathBuf, (ContentHash, bool))>> = std::thread::scope(|scope| {
            let handles: Vec<_> = dirs
                .chunks(chunk_size)
                .map(|chunk| {
                    scope.spawn(move || {
                        chunk
                            .iter()
                            .map(|dir| (dir.clone(), self.hash_and_inspect_canonical(dir, dir)))
                            .collect()
                    })
                })
                .collect();
            handles.into_iter().filter_map(|h| h.join().ok()).collect()
        });
        let mut out = HashMap::with_capacity(dirs.len());
        for part in parts {
            for (dir, info) in part {
                out.insert(dir, info);
            }
        }
        out
    }

    /// 主动丢弃某个目录（或其下目录）的缓存。
    pub fn invalidate_prefix(&self, prefix: &Path) {
        let real = canonical(prefix);
        let mut guard = self
            .entries
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        guard.retain(|dir, _| !dir.starts_with(&real) && !real.starts_with(dir));
    }

    pub fn clear(&self) {
        self.entries
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clear();
    }
}

fn unix_now_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| i64::try_from(d.as_secs()).unwrap_or(i64::MAX))
        .unwrap_or(0)
}

fn collect_stat_entries(
    dir: &Path,
    prefix: &str,
    root: &Path,
    ancestors: &mut Vec<PathBuf>,
    out: &mut Vec<StatEntry>,
) {
    let real = if prefix.is_empty() {
        root.to_path_buf()
    } else {
        canonical(dir)
    };
    if ancestors.contains(&real) {
        return;
    }
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    ancestors.push(real);
    for entry in entries.flatten() {
        let Ok(file_type) = entry.file_type() else {
            continue;
        };
        let name = entry.file_name().to_string_lossy().into_owned();
        if hash_excluded(&name, file_type.is_dir()) {
            continue;
        }
        let full = entry.path();
        let path = format!("{prefix}{name}");
        let mut is_dir = file_type.is_dir();
        let stamp = if file_type.is_symlink() {
            let Ok(target) = fs::canonicalize(&full) else {
                continue;
            };
            if !target.starts_with(root) {
                continue;
            }
            let Ok(meta) = fs::metadata(&target) else {
                continue;
            };
            is_dir = meta.is_dir();
            if is_dir && hash_excluded(&name, true) {
                continue;
            }
            if !is_dir && !meta.is_file() {
                continue;
            }
            FileStamp::from_meta(&meta)
        } else if !is_dir && !file_type.is_file() {
            continue;
        } else if !is_dir {
            entry.metadata().ok().and_then(|m| FileStamp::from_meta(&m))
        } else {
            None
        };
        if is_dir {
            collect_stat_entries(&full, &format!("{path}/"), root, ancestors, out);
        } else {
            out.push(StatEntry {
                rel: path,
                source: full,
                stamp,
            });
        }
    }
    ancestors.pop();
}

fn hash_stat_entries(entries: &[StatEntry]) -> (ContentHash, bool) {
    let mut hasher = Sha256::new();
    let mut has_scripts = false;
    for entry in entries {
        if let Ok(bytes) = fs::read(&entry.source) {
            if !has_scripts && is_script_rel(&entry.rel) {
                has_scripts = true;
            }
            let content = normalize_line_endings(&bytes);
            hasher.update(entry.rel.as_bytes());
            hasher.update([0]);
            hasher.update(content.len().to_string().as_bytes());
            hasher.update([0]);
            hasher.update(&content);
        }
    }
    (ContentHash(hex(&hasher.finalize())), has_scripts)
}

/// 参与哈希的文件，按相对路径的字节序排好。
pub fn hashed_files(dir: &Path) -> Vec<HashedFile> {
    let root = canonical(dir);
    let mut files = Vec::new();
    collect_hashed(dir, "", &root, &mut Vec::new(), &mut files);
    files.sort_by(|a, b| a.rel.cmp(&b.rel));
    files
}

/// 已经排好序的文件的哈希。
pub fn hash_files(files: &[HashedFile]) -> ContentHash {
    let mut hasher = Sha256::new();
    for file in files {
        let content = normalize_line_endings(&file.bytes);
        hasher.update(file.rel.as_bytes());
        hasher.update([0]);
        hasher.update(content.len().to_string().as_bytes());
        hasher.update([0]);
        hasher.update(&content);
    }
    ContentHash(hex(&hasher.finalize()))
}

fn hash_excluded(name: &str, is_dir: bool) -> bool {
    HASH_EXCLUDED_FILES.contains(&name) || (is_dir && HASH_EXCLUDED_DIRS.contains(&name))
}

/// 收集参与哈希的文件。`ancestors` 是当前这条路径上已进入的真实目录，
/// 防止软链成环。
fn collect_hashed(
    dir: &Path,
    prefix: &str,
    root: &Path,
    ancestors: &mut Vec<PathBuf>,
    out: &mut Vec<HashedFile>,
) {
    let real = canonical(dir);
    if ancestors.contains(&real) {
        return;
    }
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    ancestors.push(real);
    for entry in entries.flatten() {
        let Ok(file_type) = entry.file_type() else {
            continue;
        };
        let name = entry.file_name().to_string_lossy().into_owned();
        if hash_excluded(&name, file_type.is_dir()) {
            continue;
        }
        let full = entry.path();
        let path = format!("{prefix}{name}");
        let mut is_dir = file_type.is_dir();
        if file_type.is_symlink() {
            let Ok(target) = fs::canonicalize(&full) else {
                continue;
            };
            if !target.starts_with(root) {
                continue;
            }
            is_dir = target.is_dir();
            if is_dir && hash_excluded(&name, true) {
                continue;
            }
        } else if !is_dir && !file_type.is_file() {
            continue;
        }
        if is_dir {
            collect_hashed(&full, &format!("{path}/"), root, ancestors, out);
        } else if let Ok(bytes) = fs::read(&full) {
            out.push(HashedFile {
                rel: path,
                source: full,
                bytes,
            });
        }
    }
    ancestors.pop();
}

/// 不含 NUL 字节且有 CRLF 时，把 CRLF 换成 LF。
fn normalize_line_endings(content: &[u8]) -> std::borrow::Cow<'_, [u8]> {
    if content.contains(&0) || !content.windows(2).any(|w| w == b"\r\n") {
        return std::borrow::Cow::Borrowed(content);
    }
    let mut out = Vec::with_capacity(content.len());
    let mut i = 0;
    while i < content.len() {
        if content[i] == b'\r' && content.get(i + 1) == Some(&b'\n') {
            out.push(b'\n');
            i += 2;
        } else {
            out.push(content[i]);
            i += 1;
        }
    }
    std::borrow::Cow::Owned(out)
}

/// 旧版（v1）`skills-lock.json` 的目录哈希，只用来校验导入的旧锁（7.4），照 `skills` 1.9.0 的
/// `computeLegacySkillFolderHash`：
///
/// - 取目录下的普通文件，跳过 `.git`、`node_modules` 目录；软链（文件和目录）一律不算。
/// - 相对路径用 `/` 连接，按 JS 的 `localeCompare` 排序（见 [`locale_order`]）。
/// - 依次喂入「路径、内容」，不加分隔，不换行尾。SHA-256，小写十六进制。
pub fn legacy_hash_dir(dir: &Path) -> ContentHash {
    fn collect(dir: &Path, prefix: &str, out: &mut Vec<(String, PathBuf)>) {
        let Ok(entries) = fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let Ok(file_type) = entry.file_type() else {
                continue;
            };
            let name = entry.file_name().to_string_lossy().into_owned();
            let rel = format!("{prefix}{name}");
            if file_type.is_dir() {
                if name != ".git" && name != "node_modules" {
                    collect(&entry.path(), &format!("{rel}/"), out);
                }
            } else if file_type.is_file() {
                out.push((rel, entry.path()));
            }
        }
    }
    let mut files = Vec::new();
    collect(dir, "", &mut files);
    files.sort_by(|a, b| locale_order(&a.0, &b.0));
    let mut hasher = Sha256::new();
    for (rel, path) in &files {
        hasher.update(rel.as_bytes());
        if let Ok(bytes) = fs::read(path) {
            hasher.update(&bytes);
        }
    }
    ContentHash(hex(&hasher.finalize()))
}

/// JS `localeCompare` 的近似：ICU 根排序（CLDR root）对 ASCII 的规则。
///
/// 先比主权重：标点和空白按 ICU 的顺序排在最前，其次数字，再其次字母（不分大小写）；
/// 主权重相同再比大小写，小写在前。非 ASCII 字符排在最后，按码位。路径里常见的字符都覆盖了，
/// 本机 21 个 v1 锁的哈希全部对上（M1-08）。
pub fn locale_order(a: &str, b: &str) -> std::cmp::Ordering {
    /// ICU 根排序里 ASCII 标点与空白的先后。
    const PUNCT: &str = "\t\n\r _-,;:!?.'\"()[]{}@*/\\&#%`^+<=>|~$";
    fn primary(c: char) -> (u8, u32) {
        if let Some(i) = PUNCT.find(c) {
            (0, u32::try_from(i).unwrap_or(u32::MAX))
        } else if c.is_ascii_digit() {
            (1, u32::from(c))
        } else if c.is_ascii_alphabetic() {
            (2, u32::from(c.to_ascii_lowercase()))
        } else {
            (3, u32::from(c))
        }
    }
    let primaries = a.chars().map(primary).cmp(b.chars().map(primary));
    primaries.then_with(|| {
        a.chars()
            .map(|c| c.is_ascii_uppercase())
            .cmp(b.chars().map(|c| c.is_ascii_uppercase()))
    })
}

/// 一个文件的内容哈希。
pub fn hash_file(path: &Path) -> Option<ContentHash> {
    let bytes = fs::read(path).ok()?;
    Some(ContentHash(hex(&Sha256::digest(&bytes))))
}

/// 一段字节的内容哈希。
pub fn hash_bytes(bytes: &[u8]) -> ContentHash {
    ContentHash(hex(&Sha256::digest(bytes)))
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// Markdown 开头 `---` 之间的 frontmatter，按「键: 值」逐行读。只取单行的值。
pub fn frontmatter(text: &str) -> Vec<(String, String)> {
    let mut lines = text.lines();
    if lines.next().map(str::trim) != Some("---") {
        return Vec::new();
    }
    let mut out = Vec::new();
    for line in lines {
        if line.trim() == "---" {
            break;
        }
        if line.starts_with([' ', '\t', '-']) {
            continue;
        }
        if let Some((key, value)) = line.split_once(':') {
            let value = value.trim().trim_matches('"').trim_matches('\'');
            out.push((key.trim().to_owned(), value.to_owned()));
        }
    }
    out
}

pub fn frontmatter_value(text: &str, key: &str) -> Option<String> {
    frontmatter(text)
        .into_iter()
        .find(|(k, _)| k == key)
        .map(|(_, v)| v)
}

/// 工作目录里所有 `SKILL.md` 的相对路径（用 `/` 连接）。跳过 `.git`、`node_modules`、
/// `__pycache__`，不跟随软链，最深 8 层。
pub fn walk_skill_files(root: &Path, out: &mut Vec<String>) {
    fn walk(dir: &Path, prefix: &str, depth: u32, out: &mut Vec<String>) {
        if depth > 8 {
            return;
        }
        let Ok(entries) = fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            let name = entry.file_name().to_string_lossy().into_owned();
            if kind.is_dir() {
                if !matches!(name.as_str(), ".git" | "node_modules" | "__pycache__") {
                    walk(&entry.path(), &format!("{prefix}{name}/"), depth + 1, out);
                }
            } else if kind.is_file() && name == "SKILL.md" {
                out.push(format!("{prefix}{name}"));
            }
        }
    }
    walk(root, "", 0, out);
}

fn canonical(path: &Path) -> PathBuf {
    fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 期望值由照 `skills` 1.9.0 `computeSkillFolderHash` 写的独立参考实现（Python）对同一组文件
    /// 算出，样例见 [`super::super::hash_samples::write_v2_sample`]。CI 另外拿真正的 `skills`
    /// 命令行对同一组文件比对一次（W-13）。
    #[cfg(unix)]
    #[test]
    fn hash_dir_matches_skills_lock_v2() {
        let base = std::env::temp_dir().join(format!("fangcun-hash-v2-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let skill = base.join("outer/skill");
        crate::library::hash_samples::write_v2_sample(&skill).unwrap();
        std::os::unix::fs::symlink("outer/skill", base.join("alias")).unwrap();

        let expected = "b0704d40f9bcdc3f31b9b44dacfe1dc99e8e5483df353631ab831329c154b7cf";
        assert_eq!(hash_dir(&skill).0, expected);
        assert_eq!(hash_dir(&base.join("alias")).0, expected);
        let _ = fs::remove_dir_all(&base);
    }

    /// v1 的期望值由同一套排序规则的 Python 参考实现算出，样例见
    /// [`super::super::hash_samples::write_v1_sample`]。这套规则对上了本机
    /// `~/Project/article/skills-lock.json` 的全部 21 个 v1 哈希（M1-08）。
    #[cfg(unix)]
    #[test]
    fn legacy_hash_dir_matches_skills_lock_v1() {
        let dir = std::env::temp_dir().join(format!("fangcun-hash-v1-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        crate::library::hash_samples::write_v1_sample(&dir).unwrap();
        assert_eq!(
            legacy_hash_dir(&dir).0,
            "fe76ef5c8b19a373e0c107918cbeee7ccac65f30f2affd1462451bab0dc197bc"
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn locale_order_follows_icu_root() {
        let mut names = vec![
            "SKILL.md",
            "scripts/main.ts",
            "Z.md",
            "a-b",
            "a_b",
            "a.b",
            "a1",
            "ab",
        ];
        names.sort_by(|a, b| locale_order(a, b));
        assert_eq!(
            names,
            [
                "a_b",
                "a-b",
                "a.b",
                "a1",
                "ab",
                "scripts/main.ts",
                "SKILL.md",
                "Z.md"
            ]
        );
    }

    #[test]
    fn crlf_only_normalized_without_nul() {
        assert_eq!(&*normalize_line_endings(b"a\r\nb\r"), b"a\nb\r");
        assert_eq!(&*normalize_line_endings(b"\0\r\n"), b"\0\r\n");
    }

    #[test]
    fn dir_hash_cache_detects_nested_file_edits_and_script_changes() {
        let base = std::env::temp_dir().join(format!("fangcun-dircache-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let dir = base.join("skill");
        fs::create_dir_all(dir.join("refs/deep")).unwrap();
        fs::write(dir.join("SKILL.md"), "---\nname: s\n---\n").unwrap();
        fs::write(dir.join("refs/deep/note.md"), "v1\n").unwrap();

        let cache = DirHashCache::new();
        let (h1, s1) = cache.hash_and_inspect(&dir);
        assert_eq!(h1, hash_dir(&dir));
        assert!(!s1);

        // 模拟已过 racy 窗口的缓存项，再修改嵌套深层文件，验证缓存绝不漏检。
        let root = canonical(&dir);
        {
            let mut entries = cache.entries.write().unwrap();
            let mut stat_entries = Vec::new();
            collect_stat_entries(&dir, "", &root, &mut Vec::new(), &mut stat_entries);
            stat_entries.sort_by(|a, b| a.rel.cmp(&b.rel));
            let old_stamps = stat_entries
                .into_iter()
                .map(|e| {
                    let mut st = e.stamp.unwrap();
                    st.mtime_secs -= 60;
                    (e.rel, st)
                })
                .collect();
            entries.insert(
                root.clone(),
                CachedDirHash {
                    stamps: old_stamps,
                    hash: h1.clone(),
                    has_scripts: false,
                },
            );
        }

        // 修改深层文件：长度不变也要因 mtime/racy 立即失效并得到新哈希。
        fs::write(dir.join("refs/deep/note.md"), "v2\n").unwrap();
        let (h2, s2) = cache.hash_and_inspect(&dir);
        assert_ne!(h2, h1);
        assert_eq!(h2, hash_dir(&dir));
        assert!(!s2);

        // 新增脚本文件：哈希与 has_scripts 均立即更新。
        fs::create_dir_all(dir.join("scripts")).unwrap();
        fs::write(dir.join("scripts/run.sh"), "#!/bin/sh\n").unwrap();
        let (h3, s3) = cache.hash_and_inspect(&dir);
        assert_ne!(h3, h2);
        assert_eq!(h3, hash_dir(&dir));
        assert!(s3);

        let _ = fs::remove_dir_all(&base);
    }
}
