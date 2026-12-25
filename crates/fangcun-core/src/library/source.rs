//! 来源（F2、4.4、9.3「来源」）：把清单里的一项解析到确切的提交、标签、仓库里的目录，
//! 并把那一份存进资产库。
//!
//! - `github:<owner>/<repo>`：裸仓库缓存在 `~/.fangcun/git/github.com/<owner>/<repo>.git`，
//!   每次解析先拉一次。
//! - `local:<名字>`：名字对应的目录记在 `~/.fangcun/sources.toml` 的 `[local]` 里。写了 `pin`
//!   或 `track` 时按那个目录的 git 历史解析；都没写时取工作目录现在的样子，没有提交。
//! - 仓库里按 `SKILL.md` 的 `name` 找目录，和 `skills` 命令行一致；找到多个就要求清单写 `path`。
//! - 开发模式（`fangcun.local.toml` 的 `[dev]`）直接链到 [`Sources::local_dir`]，不经这里解析。
//! - 市场（skills.sh）只用来搜索，见 [`super::market`]，搜到的项落成 `github:` 来源。

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use serde::{Deserialize, Serialize};

use super::content::{frontmatter_value, hash_dir, hashed_files};
use super::{Library, Origin, git};
use crate::journal::FileOp;
use crate::model::{AssetKind, ContentHash, SourceRef, Version, VersionPolicy};
use crate::paths::FangcunHome;
use crate::{Error, Result};

/// 清单里一个来源的写法拆开后的样子。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Source {
    Github { owner: String, repo: String },
    Local { name: String },
}

impl Source {
    pub fn parse(source: &SourceRef) -> Result<Self> {
        let text = source.0.as_str();
        if let Some(rest) = text.strip_prefix("github:") {
            let (owner, repo) = rest
                .split_once('/')
                .filter(|(o, r)| is_plain(o) && is_plain(r))
                .ok_or_else(|| {
                    Error::Source(format!("来源写法不对：{text}，应为 github:<owner>/<repo>"))
                })?;
            return Ok(Self::Github {
                owner: owner.to_owned(),
                repo: repo.trim_end_matches(".git").to_owned(),
            });
        }
        if let Some(name) = text.strip_prefix("local:").filter(|n| is_plain(n)) {
            return Ok(Self::Local {
                name: name.to_owned(),
            });
        }
        Err(Error::Source(format!(
            "不认识的来源：{text}。支持 github:<owner>/<repo> 和 local:<名字>"
        )))
    }
}

/// 名字里只许字母、数字和 `-_.`，不许以 `.` 或 `-` 开头：拼进路径和 git 参数都安全。
fn is_plain(part: &str) -> bool {
    !part.is_empty()
        && !part.starts_with(['.', '-'])
        && part
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
}

/// 解析结果，写锁用（7.4）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Resolved {
    /// 本地来源没写 `pin`/`track` 时为空。
    pub commit: Option<String>,
    pub tag: Option<String>,
    /// skill 在仓库里的目录，用 `/` 连接；在仓库根目录时为空字符串。
    pub path: String,
    /// 存进资产库的版本。
    pub version: Version,
}

/// `~/.fangcun/sources.toml`。
#[derive(Debug, Default, Serialize, Deserialize)]
struct SourcesFile {
    #[serde(default)]
    local: BTreeMap<String, PathBuf>,
}

impl SourcesFile {
    fn to_text(&self) -> Result<String> {
        toml::to_string(self).map_err(|e| Error::Parse {
            origin: "本地来源表".to_owned(),
            message: e.to_string(),
        })
    }
}

#[derive(Debug, Clone)]
pub struct Sources {
    home: FangcunHome,
    github_base: String,
    /// B17：只读模式下严禁触发 `fetch_github` 网络拉取或写入裸仓库缓存。
    read_only: bool,
    /// N01：使用本地来源时复核真实目录仍不在敏感系统/配置目录内。
    user_home: Option<PathBuf>,
    /// 打开 [`Sources::fetching_once`] 后，这一轮已经拉过的裸仓库。
    fetched: Option<Arc<Mutex<BTreeSet<PathBuf>>>>,
    /// 打开 [`Sources::deferring_ingests`] 后（QA-02 干跑模式），解析出的资产不直接写
    /// `library/objects` 与 `index.sqlite`，而是暂存到这里由 `PlanBuilder` 延后到 `apply` 落盘。
    deferred: Option<Arc<Mutex<Vec<crate::library::PendingIngest>>>>,
    /// 解析时要告诉用户的话（例如本地来源有未提交的改动），由 [`Sources::take_notes`] 取走。
    notes: Arc<Mutex<BTreeSet<String>>>,
    /// 打开 [`Sources::refreshing_local`] 后，写锁时把本地来源的新内容带进锁。
    refresh_local: bool,
    /// 干跑时认出的本机来源（名字 → 目录）：不写 `sources.toml`，由 [`Sources::take_bound`] 交给计划写。
    bound: Arc<Mutex<BTreeMap<String, PathBuf>>>,
    /// `bound` 里真的解析出过东西的名字。只有它们写进 `sources.toml`。
    used: Arc<Mutex<BTreeSet<String>>>,
}

/// [`Sources::skills_in_dir`] 找到的一个 skill。
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct FoundSkill {
    pub name: String,
    pub description: Option<String>,
    /// 相对来源根目录；就在根目录时为空。
    pub path: String,
}

/// 本地来源工作目录里一个 skill 现在的样子。
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct WorkingTree {
    /// 相对来源根目录。
    pub path: String,
    pub hash: ContentHash,
    /// 内容和来源仓库当前提交里的一样时才有。
    pub commit: Option<String>,
    pub tag: Option<String>,
}

/// 本机已经装着的一份 skill，要找它对应上游的哪个提交（`fangcun init --from-existing`）。
#[derive(Debug, Clone)]
pub struct Installed<'a> {
    pub name: &'a str,
    pub source: &'a SourceRef,
    /// 装的时候指定的分支或标签。
    pub git_ref: Option<&'a str>,
    /// 锁里记过的提交，先试它。
    pub commit: Option<&'a str>,
    /// 仓库里的目录。不知道时按名字找。
    pub path: Option<&'a str>,
    /// 本机那一份的内容哈希。
    pub hash: &'a ContentHash,
}

/// [`Sources::match_installed`] 的结果。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Matched {
    /// 写进清单的约束：装的时候指定了分支就跟随它，指定了标签或提交就固定；都没有时为空（默认分支）。
    pub policy: Option<VersionPolicy>,
    pub resolved: Resolved,
    /// 找到了内容一样的提交。为假时 `resolved` 是约束下最新的那一版。
    pub exact: bool,
    /// 约束下最新的那一版里已经没有这个 skill（改名或删掉了），是在历史里找到的。
    pub upstream_missing: bool,
}

/// 回流造好的提交，应用时把分支挪过去（[`Sources::finish_promote`]）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Promotion {
    pub repo: PathBuf,
    pub branch: String,
    pub parent: String,
    pub commit: String,
    /// skill 在仓库里的目录。
    pub path: String,
    /// 这次提交改动的文件，相对 `repo`。挪分支后只有它们的索引条目跟着更新。
    pub files: Vec<String>,
}

/// 干跑阶段校验完的待回流信息（QA-02）：出计划时不写 `.git/objects`，直到 `apply` 才真正构造并推进提交。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingPromotion {
    pub repo: PathBuf,
    pub branch: String,
    pub parent: String,
    pub path: String,
    pub from: PathBuf,
    pub message: String,
    /// 预览时 `from` 里参与哈希的文件（路径、内容、可执行位）。应用前对不上就作废。
    pub fingerprint: ContentHash,
    /// 预览时算出的提交清单（相对 skill 目录）。应用前重算对不上就作废，提交照这一份写。
    pub files: Vec<(String, FileOp)>,
}

impl PendingPromotion {
    /// 要写回的内容还是不是预览时那一份。
    pub(crate) fn unchanged(&self) -> bool {
        fingerprint(&self.from) == self.fingerprint
    }
}

fn fingerprint(dir: &Path) -> ContentHash {
    let listing: String = hashed_files(dir)
        .iter()
        .map(|f| {
            format!(
                "{}\0{}\0{}\0",
                f.rel,
                git_mode(&f.source),
                super::content::hash_bytes(&f.bytes).0
            )
        })
        .collect();
    super::content::hash_bytes(listing.as_bytes())
}

/// 回流会改什么、碰不得什么。路径都相对 skill 目录。
#[derive(Debug, Default)]
pub(crate) struct PromoteChanges {
    /// 写进提交、并按需改到来源工作目录里的文件。
    pub files: Vec<(String, FileOp)>,
    /// 改动落在软链或子模块上：写不回去。
    pub refused: Vec<String>,
    /// 被来源仓库的忽略规则挡住、内容又和来源里不一样：不写。
    pub ignored: Vec<String>,
}

impl PromoteChanges {
    /// 有写不回去的改动时整个拒绝：提交出来的内容会和锁里记的哈希对不上。
    pub(crate) fn check(&self) -> Result<()> {
        const UNTOUCHED: &str = "源仓库和项目都没有改动";
        if !self.refused.is_empty() {
            return Err(Error::Blocked(format!(
                "写回源仓库：{} 在源仓库里是软链或子模块，方寸不改它们，这处改动写不回去。可还原锁定版或转为项目独立文件。{UNTOUCHED}",
                self.refused.join("、")
            )));
        }
        if self.files.is_empty() && !self.ignored.is_empty() {
            return Err(Error::Blocked(format!(
                "写回源仓库：改过的 {} 被源仓库的忽略规则挡住，没有可写回的内容。{UNTOUCHED}",
                self.ignored.join("、")
            )));
        }
        Ok(())
    }
}

/// 干跑回流计划里 `fangcun.lock` / `fangcun.toml` 的占位符，`apply` 生成真实 commit 后原地替换。
pub const PROMOTE_COMMIT_PLACEHOLDER: &str = "«fangcun-promote-commit»";
pub const PROMOTE_SHORT_PLACEHOLDER: &str = "«fangcun-promote-short»";

/// 往回找多少个改过这个目录的提交。
const HISTORY_DEPTH: &str = "200";

/// 找原版时往回看多少个改过这个目录的提交。漂移检查在读路径上，不能太深。
const ORIGINAL_DEPTH: &str = "50";

impl Sources {
    pub fn open(home: &FangcunHome) -> Self {
        Self {
            home: home.clone(),
            github_base: "https://github.com".to_owned(),
            read_only: false,
            user_home: None,
            fetched: None,
            deferred: None,
            notes: Arc::default(),
            refresh_local: false,
            bound: Arc::default(),
            used: Arc::default(),
        }
    }

    /// 写锁时让没写版本的本地来源跟上来源目录现在的内容。只有用户明确要求重新写锁时才打开；
    /// 其他顺带重算锁的操作沿用锁里的版本。
    #[must_use]
    pub fn refreshing_local(mut self) -> Self {
        self.refresh_local = true;
        self
    }

    pub(crate) fn refreshes_local(&self) -> bool {
        self.refresh_local
    }

    /// 标记只读模式（B17）：禁止联网拉取或新建 git 缓存目录。
    #[must_use]
    pub fn read_only(mut self) -> Self {
        self.read_only = true;
        self
    }

    /// 绑定用户主目录，便于每次解析本地来源时复核安全边界（N01）。
    #[must_use]
    pub fn with_user_home(mut self, user_home: PathBuf) -> Self {
        self.user_home = Some(user_home);
        self
    }

    /// 同一个仓库只拉一次。一份清单里同一个仓库常有几十项，写锁、登记这样一轮解析一批时用；
    /// 默认每次解析都拉。
    #[must_use]
    pub fn fetching_once(mut self) -> Self {
        self.fetched = Some(Arc::default());
        self
    }

    /// 开启干跑延迟入库（QA-02）：`resolve_skill` / `match_installed` 只读 git 缓存并在内存里算哈希，
    /// 绝不向 `~/.fangcun/library` 或 `index.sqlite` 落盘，所有入库任务暂存在内存等待 `apply`。
    #[must_use]
    pub fn deferring_ingests(mut self) -> Self {
        self.deferred = Some(Arc::default());
        self
    }

    /// 取出干跑期间暂存的全部待入库任务。
    pub(crate) fn take_deferred(&self) -> Vec<crate::library::PendingIngest> {
        self.deferred
            .as_ref()
            .and_then(|d| d.lock().ok())
            .map(|mut v| std::mem::take(&mut *v))
            .unwrap_or_default()
    }

    /// 按哈希查找干跑期间已经导出到内存里的 skill 文件快照（`Vendor` 同步直接读内存）。
    pub(crate) fn deferred_files(
        &self,
        hash: &ContentHash,
    ) -> Option<Vec<crate::library::IngestFile>> {
        let guard = self.deferred.as_ref()?.lock().ok()?;
        guard.iter().find_map(|item| match item {
            crate::library::PendingIngest::SkillFiles {
                expected_hash,
                files,
                ..
            } if expected_hash == hash => Some(files.clone()),
            _ => None,
        })
    }

    /// 取走解析期间攒下的提示。
    pub fn take_notes(&self) -> Vec<String> {
        self.notes
            .lock()
            .map(|mut n| std::mem::take(&mut *n).into_iter().collect())
            .unwrap_or_default()
    }

    pub(crate) fn note(&self, text: String) {
        if let Ok(mut notes) = self.notes.lock() {
            notes.insert(text);
        }
    }

    /// 解析结果还要核对时用的分身：解析出的东西先攒在它那里，核对过了再 [`Sources::accept`]。
    pub(crate) fn probe(&self) -> Self {
        Self {
            deferred: Some(Arc::default()),
            notes: Arc::default(),
            used: Arc::default(),
            ..self.clone()
        }
    }

    /// 收下分身解析出的东西：干跑时接着攒着，否则直接入库。
    pub(crate) fn accept(&self, library: &Library, probe: &Self) -> Result<()> {
        for ingest in probe.take_deferred() {
            if self.deferred.is_some() {
                self.push_deferred(ingest);
            } else {
                library.record(&library.commit_ingest(&ingest, None)?)?;
            }
        }
        for note in probe.take_notes() {
            self.note(note);
        }
        let resolved = probe.used.lock().map(|u| u.clone()).unwrap_or_default();
        if let Ok(mut used) = self.used.lock() {
            used.extend(resolved);
        }
        Ok(())
    }

    /// 本地来源的工作目录里这一项现在的内容。清单写了 `declared` 时就用它；否则先看上次锁的目录
    /// `last`，那里没有 `SKILL.md` 了再按名字找。只读。
    pub(crate) fn working_tree(
        &self,
        source: &SourceRef,
        name: &str,
        declared: Option<&str>,
        last: Option<&str>,
    ) -> Result<WorkingTree> {
        let Source::Local { name: local } = Source::parse(source)? else {
            return Err(Error::Source(format!("{} 不是本地来源", source.0)));
        };
        let root = self.local_dir(&local)?;
        if !root.is_dir() {
            return Err(Error::Source(format!(
                "来源 {local} 的目录 {} 不存在",
                root.display()
            )));
        }
        let path = match (declared, last) {
            (Some(path), _) => checked_path(path)?,
            (None, Some(path)) if root.join(path).join("SKILL.md").is_file() => checked_path(path)?,
            _ => find_in_working_tree(&root, name)?,
        };
        let from = root.join(&path);
        if !from.join("SKILL.md").is_file() {
            return Err(Error::Source(format!(
                "来源 {local} 的 {path} 里没有 SKILL.md"
            )));
        }
        let hash = hash_dir(&from);
        let (commit, tag) = match commit_matching(&root, &path, &hash) {
            Some((commit, tag)) => (Some(commit), tag),
            None => (None, None),
        };
        Ok(WorkingTree {
            path,
            hash,
            commit,
            tag,
        })
    }

    /// 按内容哈希找回锁定的那一版原样（漂移处理、差异用）：本地来源先看工作目录，再看锁里记的
    /// 提交，最后沿着改过这个目录的提交往回找。返回目录和它是不是临时导出的（用完要删）。
    /// 找不回时返回原因。只读来源，导出只落在系统临时目录。
    pub(crate) fn find_original(
        &self,
        source: &SourceRef,
        path: &str,
        commit: Option<&str>,
        hash: &ContentHash,
    ) -> std::result::Result<(PathBuf, bool), String> {
        let parsed = Source::parse(source).map_err(|e| e.to_string())?;
        let path = checked_path(path).map_err(|e| e.to_string())?;
        let local = match &parsed {
            Source::Local { name } => {
                let root = self.local_dir(name).map_err(|e| e.to_string())?;
                if !root.is_dir() {
                    return Err(format!("来源 {name} 的目录 {} 不存在", root.display()));
                }
                let dir = root.join(&path);
                if dir.is_dir() && hash_dir(&dir) == *hash {
                    return Ok((dir, false));
                }
                Some(root)
            }
            Source::Github { .. } => None,
        };
        if self.read_only {
            return Err("只读模式下不从来源导出原版".to_owned());
        }
        let repo = match local {
            Some(root) => root,
            None => self.repo_of(source, false).map_err(|e| e.to_string())?,
        };
        let prefix = git::run_text(Some(&repo), &["rev-parse", "--show-prefix"])
            .map_err(|_| "来源目录不是 git 仓库，现在的内容也和锁定版不同".to_owned())?;
        let tree = format!("{prefix}{path}").trim_end_matches('/').to_owned();
        let staging = os_staging().map_err(|e| e.to_string())?;
        let matches = |repo: &Path, commit: &str| {
            let _ = fs::remove_dir_all(&staging);
            fs::create_dir_all(&staging).is_ok()
                && git::export(repo, commit, &tree, &staging).is_ok()
                && hash_dir(&staging) == *hash
        };
        if let Some(commit) = commit {
            let mut from = repo.clone();
            if git::commit_of(&from, commit).is_none() && matches!(parsed, Source::Github { .. }) {
                match self.repo_of(source, true) {
                    Ok(fetched) => from = fetched,
                    Err(e) => {
                        let _ = fs::remove_dir_all(&staging);
                        return Err(e.to_string());
                    }
                }
            }
            if matches(&from, commit) {
                return Ok((staging, true));
            }
        }
        let pathspec = if path.is_empty() { "." } else { &path };
        let log = git::run_text(
            Some(&repo),
            &[
                "log",
                "--all",
                "--format=%H",
                "-n",
                ORIGINAL_DEPTH,
                "--",
                pathspec,
            ],
        );
        if let Ok(log) = &log {
            for candidate in log.lines() {
                if matches(&repo, candidate) {
                    return Ok((staging, true));
                }
            }
        }
        let _ = fs::remove_dir_all(&staging);
        Err(match log {
            Ok(_) => "来源的 git 历史里找不到内容和锁定版一样的提交".to_owned(),
            Err(e) => e.to_string(),
        })
    }

    fn push_deferred(&self, ingest: crate::library::PendingIngest) {
        if let Some(deferred) = &self.deferred
            && let Ok(mut list) = deferred.lock()
            && !list.iter().any(|existing| existing == &ingest)
        {
            list.push(ingest);
        }
    }

    /// 列出已登记的全部本地来源（`~/.fangcun/sources.toml`）。
    pub fn list_local(&self) -> Result<Vec<(String, PathBuf)>> {
        Ok(self.read()?.local.into_iter().collect())
    }

    /// 目录里能找到的 skill，按名称、路径排。只读，口径和按名字解析本地来源时一样。
    pub(crate) fn skills_in_dir(root: &Path) -> Vec<FoundSkill> {
        let mut files = Vec::new();
        crate::library::content::walk_skill_files(root, &mut files);
        let mut found: Vec<FoundSkill> = files
            .iter()
            .filter_map(|rel| {
                let dir = skill_dir_of(rel)?;
                let text = fs::read_to_string(root.join(rel)).ok()?;
                Some(FoundSkill {
                    name: declared_name(&text, dir).into_owned(),
                    description: frontmatter_value(&text, "description"),
                    path: dir.to_owned(),
                })
            })
            .collect();
        found.sort_by(|a, b| (&a.name, &a.path).cmp(&(&b.name, &b.path)));
        found
    }

    /// 给一个目录定来源名：登记过的用原名；没登记过的用目录名，被别的目录占用时加序号。
    /// 占用的那个目录已经不在了，就沿用这个名字（多半是挪了位置）。返回名字和是否登记过。
    pub(crate) fn name_for_dir(&self, canon: &Path) -> Result<(String, bool)> {
        let listed = self.read()?.local;
        if let Some((name, _)) = listed
            .iter()
            .find(|(_, dir)| crate::scanner::fsutil::canonical(dir) == canon)
        {
            return Ok((name.clone(), true));
        }
        let base: String = canon
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default()
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.') {
                    c
                } else {
                    '-'
                }
            })
            .collect();
        let base = base.trim_matches(['-', '.']);
        let base = if base.is_empty() { "skills" } else { base };
        let free = |name: &str| listed.get(name).is_none_or(|dir| !dir.is_dir());
        let mut name = base.to_owned();
        let mut n = 2;
        while !free(&name) {
            name = format!("{base}-{n}");
            n += 1;
        }
        Ok((name, false))
    }

    /// 用户明确选了这个目录：就算这次没从它解析出东西，也写进来源表。
    pub(crate) fn keep_bound(&self, name: &str) {
        if let Ok(mut used) = self.used.lock() {
            used.insert(name.to_owned());
        }
    }

    /// 校验本地来源目录是否安全（§6.1 #11）：拒绝 `/`、`$HOME` 及系统/凭据敏感目录。
    pub fn validate_local_dir(dir: &Path, user_home: &Path) -> Result<PathBuf> {
        if !dir.exists() {
            return Err(Error::NotFound(format!("目录 {}", dir.display())));
        }
        if !dir.is_dir() {
            return Err(Error::Source(format!("{} 不是目录", dir.display())));
        }
        let canon = crate::scanner::fsutil::canonical(dir);
        let home_canon = crate::scanner::fsutil::canonical(user_home);
        if canon == Path::new("/") || canon.parent().is_none() {
            return Err(Error::Source(
                "不能将文件系统根目录添加为本地来源".to_owned(),
            ));
        }
        if canon == home_canon {
            return Err(Error::Source(
                "不能将用户主目录本身添加为本地来源，请选具体的技能仓库子目录".to_owned(),
            ));
        }
        const FORBIDDEN_SYSTEM: &[&str] = &[
            "/System",
            "/Library",
            "/usr",
            "/bin",
            "/sbin",
            "/etc",
            "/private/etc",
            "/Applications",
            "/Volumes",
            "/dev",
            "/proc",
            "/sys",
        ];
        for blocked in FORBIDDEN_SYSTEM {
            let blocked_path = Path::new(blocked);
            if canon == blocked_path || canon.starts_with(blocked_path) {
                return Err(Error::Source(format!(
                    "不能将系统目录 {} 添加为本地来源",
                    dir.display()
                )));
            }
        }
        const FORBIDDEN_HOME_SUBDIRS: &[&str] = &[
            ".ssh", ".gnupg", ".aws", ".kube", ".fangcun", ".claude", ".codex", ".gemini",
            ".agents", ".config", "Library",
        ];
        for sub in FORBIDDEN_HOME_SUBDIRS {
            let blocked = home_canon.join(sub);
            if canon == blocked || canon.starts_with(&blocked) {
                return Err(Error::Source(format!(
                    "不能将敏感配置目录 {} 添加为本地来源，请选择独立的技能仓库目录",
                    dir.display()
                )));
            }
        }
        Ok(canon)
    }

    /// 换掉 GitHub 的地址。测试用本地的裸仓库。
    #[must_use]
    pub fn with_github_base(mut self, base: impl Into<String>) -> Self {
        self.github_base = base.into();
        self
    }

    /// `local:<名字>` 对应的目录。没记过时报「本机没有来源」；使用时重新校验安全边界，防后续软链替换（N01）。
    pub fn local_dir(&self, name: &str) -> Result<PathBuf> {
        // 本次认出的在前：它只在原来记的目录用不了时才会有。
        let bound = self.bound.lock().ok().and_then(|b| b.get(name).cloned());
        let dir = match bound {
            Some(dir) => Some(dir),
            None => self.read()?.local.get(name).cloned(),
        }
        .ok_or_else(|| Error::Source(format!("本机没有来源 {name}，请选它所在的目录")))?;
        if let Some(user_home) = &self.user_home {
            Self::validate_local_dir(&dir, user_home)?;
        }
        Ok(dir)
    }

    /// 记下一个本地来源。同名已记成别的目录时覆盖。干跑时只记在内存里。
    pub fn remember_local(&self, name: &str, dir: &Path) -> Result<()> {
        if !is_plain(name) {
            return Err(Error::Source(format!("来源名字不合适：{name}")));
        }
        if let Some(user_home) = &self.user_home {
            Self::validate_local_dir(dir, user_home)?;
        }
        if self.deferred.is_some() {
            if let Ok(mut bound) = self.bound.lock() {
                bound.insert(name.to_owned(), dir.to_path_buf());
            }
            return Ok(());
        }
        // 读改写整份表：和别的进程排队，免得互相盖掉。
        let _lock = crate::process_lock::acquire(&self.home, crate::process_lock::DEFAULT_TIMEOUT)?;
        let mut file = self.read()?;
        file.local.insert(name.to_owned(), dir.to_path_buf());
        let path = self.home.sources_file();
        let text = file.to_text()?;
        fs::create_dir_all(self.home.root()).map_err(io(self.home.root()))?;
        let tmp = path.with_extension(format!("toml.{}.tmp", std::process::id()));
        fs::write(&tmp, text).map_err(io(&tmp))?;
        fs::rename(&tmp, &path).map_err(io(&path))
    }

    /// 撤掉干跑时刚记的绑定：按它什么都没解析出来，不能让后面同名的另一个目录撞上它。
    /// 已经解析出过东西的不撤。
    pub(crate) fn forget_unused(&self, name: &str) {
        let used = self.used.lock().is_ok_and(|u| u.contains(name));
        if !used && let Ok(mut bound) = self.bound.lock() {
            bound.remove(name);
        }
    }

    /// 干跑时认出的本机来源：（名字，写进 `sources.toml` 的全文）。没有新认出的时为空。
    pub(crate) fn take_bound(&self) -> Result<Option<(Vec<String>, String)>> {
        let mut bound = self
            .bound
            .lock()
            .map(|mut b| std::mem::take(&mut *b))
            .unwrap_or_default();
        if let Ok(used) = self.used.lock() {
            bound.retain(|name, _| used.contains(name));
        }
        if bound.is_empty() {
            return Ok(None);
        }
        let names = bound.keys().cloned().collect();
        let mut file = self.read()?;
        file.local.extend(bound);
        Ok(Some((names, file.to_text()?)))
    }

    fn read(&self) -> Result<SourcesFile> {
        let path = self.home.sources_file();
        match fs::read_to_string(&path) {
            Ok(text) => toml::from_str(&text).map_err(|e| Error::Parse {
                origin: path.display().to_string(),
                message: e.to_string(),
            }),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(SourcesFile::default()),
            Err(source) => Err(Error::Io { path, source }),
        }
    }

    /// 解析一项 skill 并存进资产库。
    ///
    /// `path` 是清单里写的仓库内目录；不写时按名字找。
    pub fn resolve_skill(
        &self,
        library: &Library,
        name: &str,
        source: &SourceRef,
        policy: Option<&VersionPolicy>,
        path: Option<&str>,
    ) -> Result<Resolved> {
        let resolved = self.resolve_from(library, name, source, policy, path)?;
        if let Ok(Source::Local { name: local }) = Source::parse(source)
            && let Ok(mut used) = self.used.lock()
        {
            used.insert(local);
        }
        Ok(resolved)
    }

    fn resolve_from(
        &self,
        library: &Library,
        name: &str,
        source: &SourceRef,
        policy: Option<&VersionPolicy>,
        path: Option<&str>,
    ) -> Result<Resolved> {
        let repo = match Source::parse(source)? {
            Source::Github { owner, repo } => self.fetch_github(&owner, &repo)?,
            Source::Local { name: local } => {
                let dir = self.local_dir(&local)?;
                if policy.is_none() {
                    return resolve_working_tree(library, self, name, source, &dir, path);
                }
                dir
            }
        };
        let (commit, tag) = resolve_policy(&repo, policy)?;
        let dir = match path {
            Some(path) => checked_path(path)?,
            None => find_in_commit(&repo, &commit, name)?,
        };
        if self.deferred.is_some() {
            let staging = os_staging()?;
            let result = git::export(&repo, &commit, &dir, &staging).and_then(|()| {
                if !staging.join("SKILL.md").is_file() {
                    return Err(Error::Source(format!(
                        "{} 的 {dir} 里没有 SKILL.md",
                        source.0
                    )));
                }
                let (hash, has_scripts, files) = crate::library::snapshot_dir_files(&staging)?;
                let origin = Origin {
                    source: Some(source.clone()),
                    commit: Some(commit.clone()),
                    tag: tag.clone(),
                };
                self.push_deferred(crate::library::PendingIngest::SkillFiles {
                    name: name.to_owned(),
                    origin,
                    expected_hash: hash.clone(),
                    has_scripts,
                    files,
                });
                Ok(Version {
                    hash,
                    commit: Some(commit.clone()),
                    tag: tag.clone(),
                })
            });
            let _ = fs::remove_dir_all(&staging);
            return Ok(Resolved {
                commit: Some(commit),
                tag,
                path: dir,
                version: result?,
            });
        }
        let staging = library.staging()?;
        let result = git::export(&repo, &commit, &dir, &staging).and_then(|()| {
            if !staging.join("SKILL.md").is_file() {
                return Err(Error::Source(format!(
                    "{} 的 {dir} 里没有 SKILL.md",
                    source.0
                )));
            }
            library.ingest(
                name,
                AssetKind::Skill,
                &staging,
                &Origin {
                    source: Some(source.clone()),
                    commit: Some(commit.clone()),
                    tag: tag.clone(),
                },
            )
        });
        let _ = fs::remove_dir_all(&staging);
        Ok(Resolved {
            commit: Some(commit),
            tag,
            path: dir,
            version: result?,
        })
    }

    /// 来源对应的本机 git 仓库：GitHub 是缓存的裸仓库（`fetch` 为真时先拉），本地是登记的目录。
    fn repo_of(&self, source: &SourceRef, fetch: bool) -> Result<PathBuf> {
        match Source::parse(source)? {
            Source::Github { owner, repo } if fetch => {
                if self.read_only {
                    return Err(Error::ReadOnly("fetch_github"));
                }
                self.fetch_github(&owner, &repo)
            }
            Source::Github { owner, repo } => {
                let dir = self
                    .home
                    .git_cache_dir()
                    .join("github.com")
                    .join(&owner)
                    .join(format!("{repo}.git"));
                if dir.join("HEAD").exists() {
                    Ok(dir)
                } else if self.read_only {
                    Err(Error::ReadOnly("fetch_github"))
                } else {
                    self.fetch_github(&owner, &repo)
                }
            }
            Source::Local { name } => self.local_dir(&name),
        }
    }

    /// 把某个提交里的 skill 目录导出到 `to`（已存在、为空），不存进资产库。漂移处理取原版用：
    /// 先用本机的仓库，缺这个提交时 GitHub 再拉一次。
    pub fn export_version(
        &self,
        source: &SourceRef,
        commit: &str,
        path: &str,
        to: &Path,
    ) -> Result<()> {
        let mut repo = self.repo_of(source, false)?;
        if git::commit_of(&repo, commit).is_none() {
            repo = self.repo_of(source, true)?;
        }
        git::export(&repo, commit, &checked_path(path)?, to)
    }

    /// 上游检查（M1-16）：`track` 取那个分支最新的提交，否则取默认分支最新的提交。GitHub 先拉一次。
    pub fn upstream_commit(&self, source: &SourceRef, track: Option<&str>) -> Result<String> {
        let repo = self.repo_of(source, true)?;
        let policy = track.map(|t| VersionPolicy::Track(t.to_owned()));
        Ok(resolve_policy(&repo, policy.as_ref())?.0)
    }

    /// 回流（M1-15、QA-02）只读前置校验：检查本地源仓库处于分支上、有提交且设好了 git 作者信息。
    /// 绝不往源仓库 `.git/objects` 写任何对象；真正的 git 对象构造推迟到 `apply` 时由 [`Self::execute_prepare_promote`] 完成。
    pub fn check_promote(
        &self,
        source: &SourceRef,
        path: &str,
        from: &Path,
        message: &str,
    ) -> Result<PendingPromotion> {
        let Source::Local { name } = Source::parse(source)? else {
            return Err(Error::Source("只有本地来源才能写回源仓库".to_owned()));
        };
        const UNTOUCHED: &str = "源仓库和项目都没有改动";
        let repo = self
            .local_dir(&name)
            .map_err(|e| Error::Source(format!("写回源仓库：{e}。{UNTOUCHED}")))?;
        let path = checked_path(path)?;
        if !repo.is_dir() {
            return Err(Error::Source(format!(
                "写回源仓库：来源 {name} 的目录 {} 不存在。{UNTOUCHED}",
                repo.display()
            )));
        }
        git::run(Some(&repo), &["rev-parse", "--git-dir"]).map_err(|e| {
            Error::Source(format!(
                "写回源仓库：读取来源 {name}（{}）的 git 仓库失败（{e}）。{UNTOUCHED}",
                repo.display()
            ))
        })?;
        let branch = git::run_text(Some(&repo), &["symbolic-ref", "--quiet", "--short", "HEAD"])
            .map_err(|_| {
                Error::Source(format!(
                    "来源 {name} 不在任何分支上（detached HEAD），无法写回源仓库。{UNTOUCHED}"
                ))
            })?;
        let parent = git::commit_of(&repo, "HEAD")
            .ok_or_else(|| Error::Source(format!("来源 {name} 还没有提交。{UNTOUCHED}")))?;
        for key in ["user.name", "user.email"] {
            if git::run_text(Some(&repo), &["config", key])
                .unwrap_or_default()
                .is_empty()
            {
                return Err(Error::Source(format!(
                    "来源 {name} 的 git 没设 {key}，写回源仓库的提交没有作者。先运行 git config {key} …。{UNTOUCHED}"
                )));
            }
        }
        Ok(PendingPromotion {
            repo,
            branch,
            parent,
            path,
            from: from.to_path_buf(),
            message: message.to_owned(),
            fingerprint: fingerprint(from),
            files: Vec::new(),
        })
    }

    /// 来源仓库里这一项的目录是不是干净的（没有未提交、没跟踪的改动）。只读。
    fn is_clean(pending: &PendingPromotion) -> Result<bool> {
        let path = if pending.path.is_empty() {
            "."
        } else {
            pending.path.as_str()
        };
        Ok(git::run(
            Some(&pending.repo),
            &["--no-optional-locks", "status", "--porcelain", "--", path],
        )?
        .is_empty())
    }

    /// 写回会用 `from` 覆盖来源工作目录里的这一项。那里有未提交的改动、内容又和 `from`
    /// 不一样时拒绝；内容完全一样时覆盖不丢东西，放行。只读。
    pub(crate) fn guard_uncommitted(pending: &PendingPromotion) -> Result<()> {
        const UNTOUCHED: &str = "源仓库和项目都没有改动";
        let dir = pending.repo.join(&pending.path);
        let clean = Self::is_clean(pending).map_err(|e| {
            Error::Source(format!(
                "写回源仓库：查看 {} 里未提交的改动失败（{e}）。{UNTOUCHED}",
                pending.repo.display()
            ))
        })?;
        let contents = |dir: &Path| -> Vec<(String, Vec<u8>)> {
            hashed_files(dir)
                .into_iter()
                .map(|f| (f.rel, f.bytes))
                .collect()
        };
        if clean || contents(&dir) == contents(&pending.from) {
            return Ok(());
        }
        Err(Error::Blocked(format!(
            "写回源仓库：源仓库 {} 里的 {} 有还没提交的改动，写回会覆盖它们。先提交或撤掉这些改动再写回。{UNTOUCHED}",
            pending.repo.display(),
            if pending.path.is_empty() {
                "这一项"
            } else {
                &pending.path
            }
        )))
    }

    /// 来源当前提交里这一项的内容哈希；取不出来（例如提交里已经没有这个目录）时为空。只读。
    pub(crate) fn committed_hash(pending: &PendingPromotion) -> Option<ContentHash> {
        let top = git::run_text(Some(&pending.repo), &["rev-parse", "--show-toplevel"]).ok()?;
        let dir = repo_path(&pending.repo, &pending.path).ok()?;
        let staging = os_staging().ok()?;
        let hash = git::export(Path::new(&top), &pending.parent, &dir, &staging)
            .is_ok()
            .then(|| hash_dir(&staging));
        let _ = fs::remove_dir_all(&staging);
        hash
    }

    /// 回流的提交会改哪些文件（相对 skill 目录）：和父提交里这个目录比。计划里的行、来源工作目录
    /// 里的改写和应用时写的提交都用这一份。不参与内容哈希的文件（`metadata.json` 等）、软链、
    /// 子模块和被忽略的文件一律不动。只读。
    pub(crate) fn promote_changes(pending: &PendingPromotion) -> Result<PromoteChanges> {
        let repo = &pending.repo;
        let top = repo_path(repo, &pending.path)?;
        let mut args = vec!["ls-tree", "-r", "-z", "--full-tree", &pending.parent];
        if !top.is_empty() {
            args.extend(["--", top.as_str()]);
        }
        let listing = git::run(Some(repo), &args)?;
        let prefix = if top.is_empty() {
            String::new()
        } else {
            format!("{top}/")
        };
        // 相对路径 → （权限，blob）。
        let mut before: BTreeMap<String, (String, String)> = listing
            .split(|b| *b == 0)
            .filter_map(|entry| {
                let entry = String::from_utf8_lossy(entry);
                let (meta, path) = entry.split_once('\t')?;
                let mut meta = meta.split(' ');
                let (mode, _, sha) = (meta.next()?, meta.next()?, meta.next()?);
                let rel = path.strip_prefix(&prefix)?;
                Some((rel.to_owned(), (mode.to_owned(), sha.to_owned())))
            })
            .filter(|(rel, _)| !unhashed(rel))
            .collect();
        // 软链和子模块不由这里增删改。
        let protected: Vec<(String, String)> = before
            .iter()
            .filter(|(_, (mode, _))| !mode.starts_with("100"))
            .map(|(rel, (mode, _))| (rel.clone(), mode.clone()))
            .collect();
        before.retain(|_, (mode, _)| mode.starts_with("100"));
        let below = |path: &str, dir: &str| {
            path.strip_prefix(dir)
                .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
        };
        let dir = if pending.path.is_empty() {
            repo.clone()
        } else {
            repo.join(&pending.path)
        };
        let through_link = |from: &Path, rel: &str| {
            let mut at = from.to_path_buf();
            Path::new(rel).components().any(|part| {
                at.push(part);
                fs::symlink_metadata(&at).is_ok_and(|m| m.file_type().is_symlink())
            })
        };
        let linked = |rel: &str| through_link(&dir, rel);
        let mut out = PromoteChanges::default();
        // 这一项的目录本身经过软链：写进去就是改软链那头，整项不动。
        if through_link(repo, &pending.path) {
            out.refused.push(pending.path.clone());
            return Ok(out);
        }
        let tracked: BTreeSet<String> = before.keys().cloned().collect();
        let incoming = hashed_files(&pending.from);
        for file in &incoming {
            if file.rel.split('/').any(|part| part == ".git") {
                continue;
            }
            let unchanged_there = fs::read(dir.join(&file.rel)).is_ok_and(|b| b == file.bytes);
            let guarded = protected
                .iter()
                .any(|(p, _)| below(&file.rel, p) || below(p, &file.rel))
                || linked(&file.rel);
            if guarded {
                before.remove(&file.rel);
                if !unchanged_there {
                    out.refused.push(file.rel.clone());
                }
                continue;
            }
            let full = format!("{prefix}{}", file.rel);
            let known = before.remove(&file.rel);
            if known.is_none() {
                let here = if pending.path.is_empty() {
                    file.rel.clone()
                } else {
                    format!("{}/{}", pending.path, file.rel)
                };
                if git::is_ignored(repo, &here)? {
                    if !unchanged_there {
                        out.ignored.push(file.rel.clone());
                    }
                    continue;
                }
            }
            let blob = git::run_env(
                repo,
                &[
                    "hash-object",
                    "--path",
                    &full,
                    "--",
                    &file.source.to_string_lossy(),
                ],
                &[],
            )?;
            match known {
                None => out.files.push((file.rel.clone(), FileOp::Add)),
                Some((mode, sha)) => {
                    if sha != blob || mode != git_mode(&file.source) {
                        out.files.push((file.rel.clone(), FileOp::Modify));
                    }
                }
            }
        }
        // 软链在目录里指着的内容，项目里那份是实体文件：删掉它们等于删软链。
        let links: Vec<&String> = protected
            .iter()
            .filter(|(_, mode)| mode == "120000")
            .map(|(rel, _)| rel)
            .collect();
        if !links.is_empty() {
            let incoming: BTreeSet<&str> = incoming.iter().map(|f| f.rel.as_str()).collect();
            let real_dir = crate::scanner::fsutil::canonical(&dir);
            for file in hashed_files(&dir) {
                // 只算指着跟踪文件的：没跟踪的，项目里那份本来就可能没有。
                let points_at_tracked = || {
                    crate::scanner::fsutil::canonical(&file.source)
                        .strip_prefix(&real_dir)
                        .is_ok_and(|rel| tracked.contains(rel.to_string_lossy().as_ref()))
                };
                if !incoming.contains(file.rel.as_str())
                    && links.iter().any(|p| below(&file.rel, p))
                    && points_at_tracked()
                {
                    out.refused.push(file.rel);
                }
            }
        }
        for (rel, _) in before {
            if linked(&rel) {
                out.refused.push(rel);
            } else {
                out.files.push((rel, FileOp::Remove));
            }
        }
        out.files.sort_by(|a, b| a.0.cmp(&b.0));
        out.refused.sort();
        out.ignored.sort();
        Ok(out)
    }

    /// `apply` 在留快照之前核对一次：这时项目和源仓库都还没写过。预览之后才出现的未提交改动
    /// 同样阻断；要提交的清单和预览时不一样（例如忽略规则改了）就作废重来。只读。
    pub(crate) fn recheck_promote(pending: &PendingPromotion) -> Result<()> {
        Self::guard_uncommitted(pending)?;
        let changes = Self::promote_changes(pending).map_err(|e| {
            Error::Source(format!(
                "写回源仓库：对比 {} 当前提交里的内容失败（{e}）。源仓库和项目都没有改动",
                pending.repo.display()
            ))
        })?;
        changes.check()?;
        if changes.files != pending.files {
            return Err(Error::StalePlan(pending.repo.join(&pending.path)));
        }
        Ok(())
    }

    /// 在 `apply` 阶段把核对过的 [`PendingPromotion`] 真正写进源仓库 git 对象，返回包含真实 commit SHA 的 [`Promotion`]。
    pub fn execute_prepare_promote(pending: &PendingPromotion) -> Result<Promotion> {
        Self::build_promotion(pending).map_err(|e| {
            Error::Source(format!(
                "写回源仓库：在 {} 生成提交失败（{e}）。源仓库的分支和工作区没有改动，项目文件没有改动",
                pending.repo.display()
            ))
        })
    }

    fn build_promotion(pending: &PendingPromotion) -> Result<Promotion> {
        let repo = &pending.repo;
        let parent = &pending.parent;
        let changes = &pending.files;
        let top = repo_path(repo, &pending.path)?;
        let join = |base: &str, rel: &str| {
            if base.is_empty() {
                rel.to_owned()
            } else {
                format!("{base}/{rel}")
            }
        };
        // 序号让同一进程里两个父提交相同的仓库也各用各的临时索引。
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let index = std::env::temp_dir().join(format!(
            "fangcun-promote-{}-{}-{parent}.index",
            std::process::id(),
            NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        ));
        let index_s = index.to_string_lossy().into_owned();
        let env = [("GIT_INDEX_FILE", index_s.as_str())];
        let result = (|| {
            git::run_env(repo, &["read-tree", parent], &env)?;
            // 先删后加：文件换成目录（或反过来）时不会撞在一起。
            for (rel, _) in changes.iter().filter(|(_, op)| *op == FileOp::Remove) {
                git::run_env(
                    repo,
                    &["update-index", "--force-remove", "--", &join(&top, rel)],
                    &env,
                )?;
            }
            for (rel, _) in changes.iter().filter(|(_, op)| *op != FileOp::Remove) {
                let full = join(&top, rel);
                let source = pending.from.join(rel);
                let blob = git::run_env(
                    repo,
                    &[
                        "hash-object",
                        "-w",
                        "--path",
                        &full,
                        "--",
                        &source.to_string_lossy(),
                    ],
                    &env,
                )?;
                git::run_env(
                    repo,
                    &[
                        "update-index",
                        "--add",
                        "--replace",
                        "--cacheinfo",
                        &format!("{},{blob},{full}", git_mode(&source)),
                    ],
                    &env,
                )?;
            }
            let tree = git::run_env(repo, &["write-tree"], &env)?;
            let secs = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_secs())
                .unwrap_or(0);
            let when = format!("{secs} +0000");
            let commit = git::run_env(
                repo,
                &["commit-tree", &tree, "-p", parent, "-m", &pending.message],
                &[("GIT_AUTHOR_DATE", &when), ("GIT_COMMITTER_DATE", &when)],
            )?;
            Ok(commit)
        })();
        let _ = fs::remove_file(&index);
        let commit = result?;
        Ok(Promotion {
            repo: pending.repo.clone(),
            branch: pending.branch.clone(),
            parent: pending.parent.clone(),
            commit,
            path: pending.path.clone(),
            files: changes
                .iter()
                .map(|(rel, _)| join(&pending.path, rel))
                .collect(),
        })
    }

    /// 回流（M1-15，9.3）直接构造提交（仅供测试或立即执行的调用方使用；干跑请用 [`Self::check_promote`]）。
    pub fn prepare_promote(
        &self,
        source: &SourceRef,
        path: &str,
        from: &Path,
        message: &str,
    ) -> Result<Promotion> {
        let mut pending = self.check_promote(source, path, from, message)?;
        pending.files = Self::promote_changes(&pending)?.files;
        Self::recheck_promote(&pending)?;
        Self::execute_prepare_promote(&pending)
    }

    /// 回流第二步，应用计划写完文件后做：把分支挪到新提交（分支还在原处才挪），再让索引里这个目录
    /// 跟上新提交，工作目录这时已经是新内容。
    pub fn finish_promote(promotion: &Promotion) -> Result<()> {
        let refname = format!("refs/heads/{}", promotion.branch);
        let move_ref = |to: &str, from: &str| {
            git::run(
                Some(&promotion.repo),
                &[
                    "update-ref",
                    "-m",
                    "fangcun: 写回源仓库",
                    &refname,
                    to,
                    from,
                ],
            )
        };
        move_ref(&promotion.commit, &promotion.parent).map_err(|e| {
            Error::Source(format!(
                "写回源仓库：{} 的分支 {} 没有挪到新提交，预览之后可能有了别的提交（{e}）。\
                 分支停在原处；这次写过的文件按快照还原",
                promotion.repo.display(),
                promotion.branch
            ))
        })?;
        // 只让这次提交的文件跟上，别的暂存内容不动。没有改动时不能跑 `reset`：不带路径会重置整个索引。
        if promotion.files.is_empty() {
            return Ok(());
        }
        let mut args = vec!["reset", "-q", "--"];
        args.extend(promotion.files.iter().map(String::as_str));
        git::run(Some(&promotion.repo), &args).map_err(|e| {
            let state = match move_ref(&promotion.parent, &promotion.commit) {
                Ok(_) => "分支已挪回原处；这次写过的文件按快照还原".to_owned(),
                Err(back) => format!(
                    "分支 {} 停在新提交 {}，挪回原处也失败（{back}）；这次写过的文件按快照还原",
                    promotion.branch, promotion.commit
                ),
            };
            Error::Source(format!(
                "写回源仓库：更新 {} 的 git 索引失败（{e}）。{state}",
                promotion.repo.display()
            ))
        })?;
        Ok(())
    }

    /// 本机装着的一份 GitHub skill 对应上游的哪个提交：先试锁里记的提交，再沿着改过这个目录的
    /// 提交往回找，取内容哈希和本机一样的那一个，存进资产库。都对不上时取约束下最新的一版，
    /// `exact` 为假。
    pub fn match_installed(&self, library: &Library, installed: &Installed<'_>) -> Result<Matched> {
        let Source::Github { owner, repo } = Source::parse(installed.source)? else {
            return Err(Error::Source(format!(
                "{} 不是 GitHub 来源",
                installed.source.0
            )));
        };
        let repo = self.fetch_github(&owner, &repo)?;
        let policy = match installed.git_ref {
            None => None,
            Some(r) if git::commit_of(&repo, &format!("refs/heads/{r}")).is_some() => {
                Some(VersionPolicy::Track(r.to_owned()))
            }
            Some(r) => Some(VersionPolicy::Pin(r.to_owned())),
        };
        let (head, _) = resolve_policy(&repo, policy.as_ref())?;
        let mut upstream_missing = false;
        let dir = match installed.path {
            Some(path) => checked_path(path)?,
            None => match find_in_commit(&repo, &head, installed.name) {
                Ok(dir) => dir,
                Err(e) => {
                    upstream_missing = true;
                    find_in_history(&repo, &head, installed.name).ok_or(e)?
                }
            },
        };

        let mut candidates: Vec<String> = installed
            .commit
            .and_then(|c| git::commit_of(&repo, c))
            .into_iter()
            .collect();
        let log = git::run_text(
            Some(&repo),
            &["log", "--format=%H", "-n", HISTORY_DEPTH, &head, "--", &dir],
        )?;
        candidates.extend(log.lines().map(str::to_owned));
        let mut seen = BTreeSet::new();
        for commit in candidates {
            if !seen.insert(commit.clone()) {
                continue;
            }
            if let Some(resolved) = self.ingest_if_same(library, installed, &repo, &commit, &dir)? {
                return Ok(Matched {
                    policy,
                    resolved,
                    exact: true,
                    upstream_missing,
                });
            }
        }
        let resolved = self.resolve_skill(
            library,
            installed.name,
            installed.source,
            policy.as_ref(),
            Some(&dir),
        )?;
        Ok(Matched {
            policy,
            resolved,
            exact: false,
            upstream_missing,
        })
    }

    /// 导出某个提交里的目录，内容哈希和本机一样时存进资产库（干跑模式仅暂存内存）。
    fn ingest_if_same(
        &self,
        library: &Library,
        installed: &Installed<'_>,
        repo: &Path,
        commit: &str,
        dir: &str,
    ) -> Result<Option<Resolved>> {
        let staging = if self.deferred.is_some() {
            os_staging()?
        } else {
            library.staging()?
        };
        let result = (|| {
            // 这个提交里没有这个目录（改名前、删掉后）时 git archive 会失败，跳过。
            if git::export(repo, commit, dir, &staging).is_err()
                || hash_dir(&staging) != *installed.hash
            {
                return Ok(None);
            }
            let tag = git::run_text(Some(repo), &["tag", "--points-at", commit])?
                .lines()
                .next()
                .map(str::to_owned);
            let origin = Origin {
                source: Some(installed.source.clone()),
                commit: Some(commit.to_owned()),
                tag: tag.clone(),
            };
            let version = if self.deferred.is_some() {
                let (hash, has_scripts, files) = crate::library::snapshot_dir_files(&staging)?;
                self.push_deferred(crate::library::PendingIngest::SkillFiles {
                    name: installed.name.to_owned(),
                    origin,
                    expected_hash: hash.clone(),
                    has_scripts,
                    files,
                });
                Version {
                    hash,
                    commit: Some(commit.to_owned()),
                    tag: tag.clone(),
                }
            } else {
                library.ingest(installed.name, AssetKind::Skill, &staging, &origin)?
            };
            Ok(Some(Resolved {
                commit: Some(commit.to_owned()),
                tag,
                path: dir.to_owned(),
                version,
            }))
        })();
        let _ = fs::remove_dir_all(&staging);
        result
    }

    /// 裸仓库缓存：没有就克隆，有就拉一次（[`Sources::fetching_once`] 时一轮只拉一次）。
    fn fetch_github(&self, owner: &str, repo: &str) -> Result<PathBuf> {
        let dir = self
            .home
            .git_cache_dir()
            .join("github.com")
            .join(owner)
            .join(format!("{repo}.git"));
        let mut fetched = self
            .fetched
            .as_ref()
            .map(|f| f.lock().unwrap_or_else(std::sync::PoisonError::into_inner));
        if fetched.as_ref().is_some_and(|f| f.contains(&dir)) {
            return Ok(dir);
        }
        // 网络偶尔抖一下（例如 TLS 握手断开），重试一次。
        let result = self.fetch_or_clone(owner, repo, &dir);
        let result = match result {
            Err(_) => self.fetch_or_clone(owner, repo, &dir),
            ok => ok,
        };
        result?;
        if let Some(fetched) = fetched.as_mut() {
            fetched.insert(dir.clone());
        }
        Ok(dir)
    }

    fn fetch_or_clone(&self, owner: &str, repo: &str, dir: &Path) -> Result<()> {
        if dir.join("HEAD").exists() {
            git::run(
                Some(dir),
                &[
                    "fetch",
                    "--quiet",
                    "--prune",
                    "--tags",
                    "--force",
                    "origin",
                    "+refs/heads/*:refs/heads/*",
                ],
            )?;
        } else {
            let url = format!("{}/{owner}/{repo}.git", self.github_base);
            if let Some(parent) = dir.parent() {
                fs::create_dir_all(parent).map_err(io(parent))?;
            }
            let target = dir.to_string_lossy().into_owned();
            git::run(None, &["clone", "--bare", "--quiet", "--", &url, &target])?;
        }
        Ok(())
    }
}

/// `track` 取分支上最新的提交；`pin` 先当标签找，再当提交找。标签另外按提交反查。
/// 都没写时取默认分支（`HEAD`）。
fn resolve_policy(repo: &Path, policy: Option<&VersionPolicy>) -> Result<(String, Option<String>)> {
    let (commit, tag) = match policy {
        Some(VersionPolicy::Track(branch)) => {
            let commit = git::commit_of(repo, &format!("refs/heads/{branch}"))
                .ok_or_else(|| Error::Source(format!("找不到分支 {branch}")))?;
            (commit, None)
        }
        Some(VersionPolicy::Pin(rev)) => {
            if let Some(commit) = git::commit_of(repo, &format!("refs/tags/{rev}")) {
                (commit, Some(rev.clone()))
            } else if rev.len() >= 4 && rev.bytes().all(|b| b.is_ascii_hexdigit()) {
                let commit = git::commit_of(repo, rev)
                    .ok_or_else(|| Error::Source(format!("找不到提交 {rev}")))?;
                (commit, None)
            } else {
                return Err(Error::Source(format!("找不到标签或提交 {rev}")));
            }
        }
        None => {
            let commit = git::commit_of(repo, "HEAD")
                .ok_or_else(|| Error::Source("仓库没有默认分支".to_owned()))?;
            (commit, None)
        }
    };
    let tag = match tag {
        Some(tag) => Some(tag),
        None => git::run_text(Some(repo), &["tag", "--points-at", &commit])?
            .lines()
            .next()
            .map(str::to_owned),
    };
    Ok((commit, tag))
}

/// 在某个提交里按名字找 skill 目录。
fn find_in_commit(repo: &Path, commit: &str, name: &str) -> Result<String> {
    let listing = git::run(Some(repo), &["ls-tree", "-r", "-z", "--name-only", commit])?;
    let paths: Vec<String> = listing
        .split(|b| *b == 0)
        .filter(|p| !p.is_empty())
        .map(|p| String::from_utf8_lossy(p).into_owned())
        .filter(|p| skill_dir_of(p).is_some())
        .collect();
    let specs: Vec<String> = paths.iter().map(|p| format!("{commit}:{p}")).collect();
    let texts = git::cat_batch(repo, &specs)?;
    let mut found = Vec::new();
    for (path, text) in paths.iter().zip(texts) {
        let (Some(dir), Some(text)) = (skill_dir_of(path), text) else {
            continue;
        };
        if declared_name(&String::from_utf8_lossy(&text), dir) == name {
            found.push(dir.to_owned());
        }
    }
    pick(found, name)
}

/// 最新版里没有这个名字时，到历史里找最近一次出现过的、目录名就是这个名字的 skill 目录。
fn find_in_history(repo: &Path, head: &str, name: &str) -> Option<String> {
    let pattern = format!(":(glob)**/{name}/SKILL.md");
    let listing = git::run_text(
        Some(repo),
        &[
            "log",
            "-n",
            "1",
            "--format=",
            "--name-only",
            head,
            "--",
            &pattern,
        ],
    )
    .ok()?;
    listing.lines().find_map(skill_dir_of).map(str::to_owned)
}

/// 本地来源没写版本：在工作目录里按名字找，取现在的样子。
fn resolve_working_tree(
    library: &Library,
    sources: &Sources,
    name: &str,
    source: &SourceRef,
    root: &Path,
    path: Option<&str>,
) -> Result<Resolved> {
    let dir = match path {
        Some(path) => checked_path(path)?,
        None => find_in_working_tree(root, name)?,
    };
    let from = if dir.is_empty() {
        root.to_path_buf()
    } else {
        root.join(&dir)
    };
    if !from.join("SKILL.md").is_file() {
        return Err(Error::Source(format!(
            "{} 的 {dir} 里没有 SKILL.md",
            source.0
        )));
    }
    let hash = hash_dir(&from);
    let (commit, tag) = match commit_matching(root, &dir, &hash) {
        Some((commit, tag)) => (Some(commit), tag),
        None => {
            if git::run_text(Some(root), &["rev-parse", "--show-prefix"])
                .is_ok_and(|p| p.is_empty())
                && git::commit_of(root, "HEAD").is_some()
            {
                sources.note(format!(
                    "{name}：来源目录和最新提交内容不一致（有未提交或没纳入 git 的文件），按内容哈希锁定，没有记提交"
                ));
            }
            (None, None)
        }
    };
    let origin = Origin {
        source: Some(source.clone()),
        commit: commit.clone(),
        tag: tag.clone(),
    };
    let version = if sources.deferred.is_some() {
        let (hash, has_scripts, files) = crate::library::snapshot_dir_files(&from)?;
        sources.push_deferred(crate::library::PendingIngest::SkillFiles {
            name: name.to_owned(),
            origin,
            expected_hash: hash.clone(),
            has_scripts,
            files,
        });
        Version {
            hash,
            commit: commit.clone(),
            tag: tag.clone(),
        }
    } else {
        library.ingest(name, AssetKind::Skill, &from, &origin)?
    };
    Ok(Resolved {
        commit,
        tag,
        path: dir,
        version,
    })
}

/// 工作目录里名字是 `name` 的 skill 目录。
fn find_in_working_tree(root: &Path, name: &str) -> Result<String> {
    let mut files = Vec::new();
    crate::library::content::walk_skill_files(root, &mut files);
    let found = files
        .iter()
        .filter_map(|rel| {
            let dir = skill_dir_of(rel)?;
            let text = fs::read_to_string(root.join(rel)).ok()?;
            (declared_name(&text, dir) == name).then(|| dir.to_owned())
        })
        .collect();
    pick(found, name)
}

/// 来源仓库当前提交里的这个目录和内容哈希一样时，返回那个提交和它的标签。
/// 来源目录不是 git 仓库的根目录时没有：锁里的 `path` 是相对来源目录的。
fn commit_matching(root: &Path, dir: &str, hash: &ContentHash) -> Option<(String, Option<String>)> {
    let prefix = git::run_text(Some(root), &["rev-parse", "--show-prefix"]).ok()?;
    if !prefix.is_empty() {
        return None;
    }
    let commit = git::commit_of(root, "HEAD")?;
    let staging = os_staging().ok()?;
    let same = git::export(root, &commit, dir, &staging).is_ok() && hash_dir(&staging) == *hash;
    let _ = fs::remove_dir_all(&staging);
    if !same {
        return None;
    }
    let tag = git::run_text(Some(root), &["tag", "--points-at", &commit])
        .ok()
        .and_then(|t| t.lines().next().map(str::to_owned));
    Some((commit, tag))
}

/// 相对路径 `path`（相对来源目录）换成相对仓库根目录的写法。
fn repo_path(repo: &Path, path: &str) -> Result<String> {
    let prefix = git::run_text(Some(repo), &["rev-parse", "--show-prefix"])?;
    Ok(format!("{prefix}{path}").trim_end_matches('/').to_owned())
}

fn git_mode(path: &Path) -> &'static str {
    if super::diff_executable(path) {
        "100755"
    } else {
        "100644"
    }
}

/// 不参与内容哈希的路径（和 [`super::content::hash_dir`] 同口径）。
fn unhashed(rel: &str) -> bool {
    let mut parts = rel.split('/').rev();
    parts.next() == Some("metadata.json")
        || parts.any(|p| matches!(p, ".git" | "__pycache__" | "__pypackages__"))
}

/// 系统临时目录下的隔离导出目录：干跑模式使用它，绝不创建 `~/.fangcun/library`。
fn os_staging() -> Result<PathBuf> {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let base = std::env::temp_dir();
    let mut attempts = 0;
    loop {
        let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let dir = base.join(format!("fangcun-preview-{}-{n}", std::process::id()));
        match fs::create_dir(&dir) {
            Ok(()) => return Ok(dir),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists && attempts < 10_000 => {
                attempts += 1;
            }
            Err(source) => return Err(Error::Io { path: dir, source }),
        }
    }
}

/// `a/b/SKILL.md` → `a/b`，根目录的 `SKILL.md` → 空字符串，别的文件 → `None`。
fn skill_dir_of(path: &str) -> Option<&str> {
    if path == "SKILL.md" {
        return Some("");
    }
    path.strip_suffix("/SKILL.md")
}

/// frontmatter 的 `name`，没写时用目录名。
fn declared_name<'a>(skill_md: &str, dir: &'a str) -> std::borrow::Cow<'a, str> {
    match frontmatter_value(skill_md, "name") {
        Some(name) => std::borrow::Cow::Owned(name),
        None => std::borrow::Cow::Borrowed(dir.rsplit('/').next().unwrap_or(dir)),
    }
}

fn pick(mut found: Vec<String>, name: &str) -> Result<String> {
    found.sort();
    found.dedup();
    match found.len() {
        0 => Err(Error::Source(format!("仓库里没有名为 {name} 的 skill"))),
        1 => Ok(found.remove(0)),
        _ => Err(Error::Source(format!(
            "仓库里有 {} 个名为 {name} 的 skill：{}。请在清单里写 path",
            found.len(),
            found.join("、")
        ))),
    }
}

/// 清单里写的 `path` 只许是仓库里的相对路径。
fn checked_path(path: &str) -> Result<String> {
    let path = path.trim_matches('/');
    let ok = path
        .split('/')
        .all(|part| !part.is_empty() && part != "." && part != ".." && !part.starts_with('-'))
        || path.is_empty();
    if ok {
        Ok(path.to_owned())
    } else {
        Err(Error::Source(format!("path 写法不对：{path}")))
    }
}

fn io(path: &Path) -> impl FnOnce(std::io::Error) -> Error {
    let path = path.to_path_buf();
    move |source| Error::Io { path, source }
}

#[cfg(all(test, unix))]
mod tests;
