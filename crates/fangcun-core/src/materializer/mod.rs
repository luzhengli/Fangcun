//! 物化器（F4、7.2）：计划、应用、快照、回滚，并记录所有权。
//!
//! 这是内核里唯一允许改动「方寸目录以外」文件的模块。规则：
//!
//! 1. 预览先于写入。任何落盘动作先得到一份 [`ChangePlan`]，确认后才 [`apply`]。
//! 2. 一切可撤销。每次 `apply` 之前留快照，受影响的每个范围各留一个。
//! 3. 只动自己的东西。写入前查所有权；共享的 JSON 与 TOML 按键合并，不整文件覆盖。
//! 4. 写入范围限定在已登记项目与适配器声明的工具配置目录（7.5），见 [`WriteScope`]。
//! 5. 每次写入记一条到活动记录。
//!
//! M1-04 有的是骨架：计划的动作、范围检查、应用前核对磁盘、快照、写入、失败时还原、记活动。
//! 具体的用例（同步、收编、回滚……）往计划里填动作，见 [`PlanBuilder`]。
//! 所有权台账（`~/.fangcun/state/`）和按键合并随 M1-10 补上。

pub mod adopt;
pub mod drift;
pub mod global_remove;
pub mod jsonc;
pub mod ledger;
pub mod rollback;
pub(crate) mod scope;
pub mod secret_migrate;
pub mod snapshot;
pub mod sync;

pub use scope::{Target, WriteScope};
pub use snapshot::SnapshotScope;

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::journal::{
    FileOp, Journal, Record, RecordFile, RecordKind, RecordSnapshot, RecordStatus, Trigger,
};
use crate::model::{ContentHash, PlanNote, ProjectId, SnapshotId, Timestamp};
use crate::paths::FangcunHome;
use crate::{Error, Result};

use snapshot::{io, sha256_hex};

/// 变更计划里一行的操作，对应 6.8 线框图的 `+`、`~`、`−`。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "kebab-case")]
#[ts(export)]
pub enum ChangeOp {
    Add,
    Modify,
    Remove,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Change {
    pub op: ChangeOp,
    pub path: PathBuf,
    /// 这一行做什么，例如「链接到 tdd@a1b2c3」「新增键 mcpServers.github」。
    pub detail: String,
    /// 可选的脱敏统一差异预览（§6.1 #14，严守规则 9：已经过台账与敏感模式双重脱敏）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub diff: Option<String>,
}

/// 变更计划（6.8）。同步、收编、升级、回滚、转成套装、从全局移除都用它。
///
/// 界面和命令行看到的是标题和每一行；要执行的动作留在内核里，按 `id` 找回。
/// 所以计划经过 IPC 来回一趟也不会被改写：`apply` 只认内核自己出的计划。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ChangePlan {
    /// 内核给的编号。应用时凭它找回动作。
    pub id: u32,
    /// 标题，例如「即将对 evals_studio 做 4 处变更」。
    pub title: String,
    pub changes: Vec<Change>,
    /// 计划上方的提示：没纳入的项、要人留意的事。
    pub notes: Vec<PlanNote>,
    /// 不能应用：例如回滚时有文件被后来的变更改过（6.7 回滚规则第 6 条）。原因在 `notes` 里，
    /// 界面把「应用」置灰。
    pub blocked: bool,
    /// 计划是否包含钥匙串写入（回滚预览须提醒钥匙串条目不会自动删除）。
    #[serde(default)]
    pub writes_keychain: bool,
    /// 计划是否包含不可通过快照自动撤销的外部变更（如推送回本地源仓库、覆写钥匙串）。
    #[serde(default)]
    pub irrevocable: bool,
    /// 计划触及的主项目目录以外的展示路径（例如 `~/.claude.json`），供前端底条判断是否升级确认弹层。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub external_paths: Vec<String>,
    #[serde(skip)]
    #[ts(skip)]
    pub(crate) body: Option<PlanBody>,
}

/// 计划里不给界面看的部分。
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PlanBody {
    pub kind: RecordKind,
    /// 写 `~/.fangcun` 里的文件时，快照记在哪个范围下。
    pub primary: SnapshotScope,
    /// 这份计划登记的项目：应用时算在写入范围里。
    pub registers: Vec<PathBuf>,
    pub command: Option<String>,
    /// 回滚计划撤销的是哪条记录。
    pub reverts: Option<String>,
    pub actions: Vec<Action>,
    /// 计划的内容是照哪些文件算出来的、当时是什么内容（跟随软链；不存在为 `None`）。
    /// 应用前再读一遍，不一样就按过期处理。
    pub basis: Vec<(PathBuf, Option<ContentHash>)>,
    /// 要存进钥匙串的密钥（M1-17：登记时把明文迁进去）。应用时先存，各记一条密钥记录。
    pub secrets: Vec<SecretWrite>,
    /// 干跑期间延迟的资产库写入，直到 `apply` 才真正落盘 `library/objects` 与 `index.sqlite`（QA-02）。
    pub ingests: Vec<crate::library::PendingIngest>,
    /// 回流（M1-15）：直接构造好的提交（保留兼容）。
    pub promotions: Vec<crate::library::source::Promotion>,
    /// 干跑延迟回流（QA-02）：直到 `apply` 才构造 git 对象、回填 commit 并推进分支。
    pub pending_promotions: Vec<crate::library::source::PendingPromotion>,
    /// 计划包含不可撤销动作（推送源仓库、覆写钥匙串等）。
    pub irrevocable: bool,
    /// 不可撤销的原因说明（落入活动记录）。
    pub irrevocable_reason: Option<String>,
    /// 处理的是哪项资产（漂移、升级）：记进活动记录，待处理那条据此算已处理。
    pub subject: Option<crate::journal::Subject>,
    /// 体检报告的一键动作处理的是哪条发现（M1-28）：记进活动记录，体检的处理进度据此算。
    pub finding: Option<String>,
    /// 存快照前另外要换成占位的明文（规则 9）：例如从全局移除的 MCP 配置里用户自己写的密钥，
    /// 值已经在钥匙串里（或这份计划会存进去），回滚时从钥匙串取回。
    pub redactions: Vec<snapshot::Redaction>,
}

/// 一个要存进钥匙串的密钥（B12：携带预览时的预期存在性与指纹及显式覆盖授权）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SecretWrite {
    pub name: String,
    pub value: crate::secrets::SecretValue,
    /// 预览时钥匙串里该条目的预期内容 SHA-256 指纹；`None` 表示预期不存在。
    pub expected_hash: Option<String>,
    /// 是否获得用户显式覆盖授权。为 `false` 时若 apply 发现钥匙串已有不同值则报 `StalePlan`。
    pub allow_overwrite: bool,
}

/// 钥匙串里一个条目在计划和记录里的写法，例如「钥匙串 · fangcun / github-token」。
pub fn keychain_label(name: &str) -> String {
    format!("钥匙串 · {} / {name}", crate::secrets::KEYCHAIN_SERVICE)
}

/// 密钥的操作：存入、替换、删除（9.3）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SecretOp {
    Store,
    Replace,
    Delete,
}

/// 一条密钥记录。只记名称和位置，从不记值，不能回滚（9.3）。
pub(crate) fn secret_record(
    op: SecretOp,
    name: &str,
    title: String,
    project: Option<&Path>,
    trigger: Trigger,
) -> Record {
    let at = Timestamp::now();
    let (file_op, note) = match op {
        SecretOp::Store => (FileOp::Add, "存入 · 值不记录"),
        SecretOp::Replace => (FileOp::Modify, "替换 · 值不记录"),
        SecretOp::Delete => (FileOp::Remove, "删除"),
    };
    let command = match op {
        SecretOp::Delete => format!("fangcun secret rm {name}"),
        _ => format!("fangcun secret set {name}"),
    };
    // 同一秒里对同一个密钥做几次操作（存入再替换）时编号也不重。
    static SEQ: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let seq = SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    Record {
        id: format!("secret-{}-{}-{seq}-{name}", at.0, std::process::id()),
        at,
        kind: RecordKind::Secret,
        title,
        project: project.map(|p| ProjectId(p.to_string_lossy().into_owned())),
        project_label: project.map_or_else(|| "本机".to_owned(), crate::scanner::project_name),
        trigger,
        snapshot: None,
        snapshots: Vec::new(),
        reverts: None,
        status: RecordStatus::Applied,
        summary: "只记名称和位置，不记值。钥匙串条目不留快照，不能回滚".to_owned(),
        files: vec![RecordFile {
            op: file_op,
            path: keychain_label(name),
            note: Some(note.to_owned()),
        }],
        command: Some(command),
        output: None,
        subject: None,
        finding: None,
        irrevocable_reason: Some("钥匙串条目不留快照，不能回滚".to_owned()),
        revert_hint: None,
    }
}

/// 一个路径从什么样变成什么样。
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Action {
    pub path: PathBuf,
    /// 出计划时磁盘上的样子。应用前再看一遍，不一样就拒绝。
    pub before: State,
    pub after: After,
    /// 上级目录在这份计划里由软链或文件换成目录：这个路径原来「不存在」是推出来的
    /// （磁盘上读会顺着旧软链读到别处），不核对原磁盘状态，但按 `Absent` 记入快照（B15）。
    pub implied: bool,
    /// 全局层专属操作标记（B04）：apply 时强制要求 `scope.check_global`，绝不允许落入项目目录。
    pub require_global: bool,
}

/// 一个路径现在的样子。文件只记哈希。
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum State {
    Absent,
    File(ContentHash),
    Symlink(PathBuf),
    Dir,
}

impl State {
    /// 不跟随软链。
    pub fn read(path: &Path) -> Result<Self> {
        let meta = match fs::symlink_metadata(path) {
            Ok(meta) => meta,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Self::Absent),
            Err(source) => {
                return Err(Error::Io {
                    path: path.to_path_buf(),
                    source,
                });
            }
        };
        if meta.file_type().is_symlink() {
            return Ok(Self::Symlink(fs::read_link(path).map_err(io(path))?));
        }
        if meta.is_dir() {
            return Ok(Self::Dir);
        }
        let bytes = fs::read(path).map_err(io(path))?;
        Ok(Self::File(ContentHash(sha256_hex(&bytes))))
    }
}

/// 应用后的样子。
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum After {
    Absent,
    /// `mode` 为空时：改已有文件保留原权限，新文件用默认权限。
    File {
        bytes: Vec<u8>,
        mode: Option<u32>,
    },
    Symlink(PathBuf),
    Dir,
}

/// 往计划里填动作。每加一个路径就读一次它现在的样子，作为应用前核对的依据。
///
/// 一份计划里一个路径只出现一次。
#[derive(Debug)]
pub struct PlanBuilder {
    title: String,
    body: PlanBody,
    changes: Vec<Change>,
    notes: Vec<PlanNote>,
    blocked: bool,
    /// 打开时加的动作不单独列一行：例如替换整个目录时里面的每个文件，由目录那一行概括。
    /// 动作照样进快照、照样核对。
    quiet: bool,
    /// 全局层专属模式（B04）：开启期间加入的动作强制要求落入 `Target::Global`。
    require_global: bool,
    /// O(1) 路径索引：消除大计划（adopt/vendor/rollback）构造时的 O(N² × depth) 扫描。
    touched: HashSet<PathBuf>,
    planned_dirs: HashSet<PathBuf>,
    replaced_dirs: HashSet<PathBuf>,
    /// 计划要删掉的路径，按小写归组。只改大小写的改名靠它认出「读到的是要删掉的那一个」。
    removed: HashMap<String, Vec<PathBuf>>,
    /// 第一次读某个文件之前它的内容指纹。[`PlanBuilder::planned_bytes`] 拿的是 `&self`，所以用 `RefCell`。
    seen: RefCell<BTreeMap<PathBuf, Option<ContentHash>>>,
    /// 就算计划不改它，应用前也要核对的文件。
    required: BTreeSet<PathBuf>,
}

impl PlanBuilder {
    pub fn new(title: impl Into<String>, kind: RecordKind, primary: SnapshotScope) -> Self {
        Self {
            title: title.into(),
            body: PlanBody {
                kind,
                primary,
                registers: Vec::new(),
                command: None,
                reverts: None,
                actions: Vec::new(),
                basis: Vec::new(),
                secrets: Vec::new(),
                ingests: Vec::new(),
                promotions: Vec::new(),
                pending_promotions: Vec::new(),
                irrevocable: false,
                irrevocable_reason: None,
                subject: None,
                finding: None,
                redactions: Vec::new(),
            },
            changes: Vec::new(),
            notes: Vec::new(),
            blocked: false,
            quiet: false,
            require_global: false,
            touched: HashSet::new(),
            planned_dirs: HashSet::new(),
            replaced_dirs: HashSet::new(),
            removed: HashMap::new(),
            seen: RefCell::new(BTreeMap::new()),
            required: BTreeSet::new(),
        }
    }

    /// 加一条计划上方的提示。
    pub fn note(&mut self, note: PlanNote) {
        self.notes.push(note);
    }

    /// 这份计划是照这个文件现在的内容算的，即使不改它：应用前内容变了就作废。
    /// 要在读这个文件**之前**调用。
    pub(crate) fn depends_on(&mut self, path: &Path) {
        self.remember(path);
        self.required.insert(path.to_path_buf());
    }

    /// 记下文件此刻的内容指纹；已经记过的保留最早那次。读不了（是目录、没权限）时不记。
    fn remember(&self, path: &Path) {
        let mut seen = self.seen.borrow_mut();
        if !seen.contains_key(path)
            && let Some(hash) = content_hash(path)
        {
            seen.insert(path.to_path_buf(), hash);
        }
    }

    /// 已经加上的提示。
    pub(crate) fn notes(&self) -> &[PlanNote] {
        &self.notes
    }

    /// 改标题，例如数完变更再写「同步 3 处变更」。
    pub fn set_title(&mut self, title: impl Into<String>) {
        self.title = title.into();
    }

    /// 列出来的行数。
    pub fn change_count(&self) -> usize {
        self.changes.len()
    }

    /// 之后加的动作不列行（见 `quiet` 字段），直到再调一次 `set_quiet(false)`。
    pub fn set_quiet(&mut self, quiet: bool) {
        self.quiet = quiet;
    }

    /// 切换全局层专属校验模式（B04）：开启后写入的动作在 apply 时必须通过 `scope.check_global`。
    pub fn set_require_global(&mut self, require_global: bool) {
        self.require_global = require_global;
    }

    /// 这份计划不能应用，原因写在提示里。
    pub fn block(&mut self) {
        self.blocked = true;
    }

    /// 这是一次回滚，撤销的是 `record` 那条记录。
    pub fn reverts(&mut self, record: impl Into<String>) {
        self.body.reverts = Some(record.into());
    }

    /// 计划里已经有动作的路径。
    pub fn touches(&self, path: &Path) -> bool {
        self.touched.contains(path)
    }

    /// 计划里已经排进来的文件字节内容（同一份计划里多次修改共享配置如 `~/.claude.json` 时，后续步骤在此基础上合并）。
    ///
    /// 改写一个已有文件的写法是：先调这里，返回 `None` 才读磁盘。返回 `None` 时这里顺手记下
    /// 文件此刻的内容；如果计划最后改了它，应用前内容对不上就作废，不会用旧内容盖掉别人刚写的。
    pub fn planned_bytes(&self, path: &Path) -> Option<&[u8]> {
        if !self.touched.contains(path) {
            self.remember(path);
            return None;
        }
        self.body.actions.iter().rev().find_map(|action| {
            if action.path == path {
                match &action.after {
                    After::File { bytes, .. } => Some(bytes.as_slice()),
                    _ => None,
                }
            } else {
                None
            }
        })
    }

    /// 计划里已经排进来的待存密钥（如全局下沉同笔把明文迁入钥匙串时，后续项目同步可直接复用）。
    pub fn planned_secret(&self, name: &str) -> Option<&crate::secrets::SecretValue> {
        self.body
            .secrets
            .iter()
            .rev()
            .find(|s| s.name == name)
            .map(|s| &s.value)
    }

    /// 计划里有没有要写的东西。
    pub fn is_empty(&self) -> bool {
        self.body.actions.is_empty()
            && self.body.secrets.is_empty()
            && self.body.ingests.is_empty()
            && self.body.promotions.is_empty()
            && self.body.pending_promotions.is_empty()
    }

    /// 延迟到 `apply` 时执行的资产库入库（QA-02：干跑零副作用）。
    pub(crate) fn defer_ingest(&mut self, ingest: crate::library::PendingIngest) {
        if !self.body.ingests.iter().any(|existing| existing == &ingest) {
            self.body.ingests.push(ingest);
        }
    }

    /// 批量追加延迟入库项。
    pub(crate) fn defer_ingests(&mut self, ingests: Vec<crate::library::PendingIngest>) {
        for ingest in ingests {
            self.defer_ingest(ingest);
        }
    }

    /// 延迟入库并添加一条可见预览行（例如仅备份进技能库的 MCP）。
    pub(crate) fn defer_ingest_visible(
        &mut self,
        ingest: crate::library::PendingIngest,
        path: &Path,
        detail: impl Into<String>,
    ) {
        self.defer_ingest(ingest);
        if !self.quiet {
            self.changes.push(Change {
                op: ChangeOp::Add,
                path: path.to_path_buf(),
                detail: detail.into(),
                diff: None,
            });
        }
    }

    /// 查找本计划里已暂存的内存或目录 skill 快照（`Link`/`Vendor` 同步干跑时免落盘直接取文件）。
    pub(crate) fn pending_skill_files(
        &self,
        hash: &ContentHash,
    ) -> Option<Vec<crate::library::IngestFile>> {
        self.body.ingests.iter().find_map(|ingest| match ingest {
            crate::library::PendingIngest::SkillFiles {
                expected_hash,
                files,
                ..
            } if expected_hash == hash => Some(files.clone()),
            crate::library::PendingIngest::SkillDir {
                expected_hash, dir, ..
            } if expected_hash == hash => crate::library::snapshot_dir_files(dir)
                .ok()
                .map(|(_, _, files)| files),
            _ => None,
        })
    }

    /// 标记此计划包含不可撤销的外部动作（如覆写钥匙串）。
    pub fn mark_irrevocable(&mut self, reason: impl Into<String>) {
        self.body.irrevocable = true;
        if self.body.irrevocable_reason.is_none() {
            self.body.irrevocable_reason = Some(reason.into());
        }
    }

    #[must_use]
    pub fn command(mut self, command: impl Into<String>) -> Self {
        self.body.command = Some(command.into());
        self
    }

    /// 这份计划会登记这个项目，应用时它算在写入范围里。
    pub fn registers(&mut self, root: impl Into<PathBuf>) {
        self.body.registers.push(root.into());
    }

    /// 这份计划处理的是哪项资产（漂移、升级），记进活动记录。
    pub fn subject(&mut self, asset: impl Into<String>, version: Option<String>) {
        self.body.subject = Some(crate::journal::Subject {
            asset: asset.into(),
            version,
        });
    }

    /// 这份计划是体检报告里哪条发现的一键动作（M1-28）。
    pub fn finding(&mut self, id: impl Into<String>) {
        self.body.finding = Some(id.into());
    }

    /// 存快照前把这个明文换成 `secret:` 占位，回滚时从钥匙串取回。调用方保证钥匙串里是这个值，
    /// 或者这份计划会用 [`PlanBuilder::store_secret`] 存进去。
    pub fn redact(&mut self, name: &str, value: crate::secrets::SecretValue) {
        self.body.redactions.push((name.to_owned(), value));
    }

    /// 回流（9.3）：写本地来源目录（它这次算在写入范围里，快照单独一个范围），应用后挪分支。
    pub fn promotes(&mut self, promotion: crate::library::source::Promotion) {
        self.body.registers.push(promotion.repo.clone());
        self.body.irrevocable = true;
        self.body.irrevocable_reason = Some("已提交到本地源仓库，无法通过快照自动撤销".to_owned());
        self.changes.push(Change {
            op: ChangeOp::Modify,
            path: promotion.repo.join(".git"),
            detail: format!(
                "在 {} 分支上提交 {}（应用后挪分支；无法自动撤销）",
                promotion.branch,
                &promotion.commit[..promotion.commit.len().min(7)]
            ),
            diff: None,
        });
        self.body.promotions.push(promotion);
    }

    /// 干跑延迟回流（QA-02、QA-03）：出计划时不写 `.git/objects`，应用时构造提交并推进分支。
    pub fn defer_promote(&mut self, pending: crate::library::source::PendingPromotion) {
        self.body.registers.push(pending.repo.clone());
        self.body.irrevocable = true;
        self.body.irrevocable_reason = Some("已提交到本地源仓库，无法通过快照自动撤销".to_owned());
        self.changes.push(Change {
            op: ChangeOp::Modify,
            path: pending.repo.join(".git"),
            detail: format!(
                "在 {} 分支上生成新提交（应用时写入源仓库；无法自动撤销）",
                pending.branch
            ),
            diff: None,
        });
        self.body.pending_promotions.push(pending);
    }

    pub fn write_file(
        &mut self,
        path: &Path,
        bytes: Vec<u8>,
        detail: impl Into<String>,
    ) -> Result<()> {
        self.push(path, After::File { bytes, mode: None }, detail.into())
    }

    /// 写文件并指定权限，例如入库模式复制 skill 里的脚本。
    pub fn write_file_mode(
        &mut self,
        path: &Path,
        bytes: Vec<u8>,
        mode: u32,
        detail: impl Into<String>,
    ) -> Result<()> {
        let after = After::File {
            bytes,
            mode: Some(mode),
        };
        self.push(path, after, detail.into())
    }

    /// 建一个目录（原来是软链或文件时先删掉）。
    pub fn dir(&mut self, path: &Path, detail: impl Into<String>) -> Result<()> {
        self.push(path, After::Dir, detail.into())
    }

    pub fn symlink(&mut self, path: &Path, target: &Path, detail: impl Into<String>) -> Result<()> {
        self.push(path, After::Symlink(target.to_path_buf()), detail.into())
    }

    /// 应用时把一个密钥存进钥匙串（仅允许新增或值已相同；若并发被他人写入不同值则 apply 报 StalePlan，B12）。
    pub fn store_secret(&mut self, name: &str, value: crate::secrets::SecretValue) {
        self.changes.push(Change {
            op: ChangeOp::Add,
            path: PathBuf::from(keychain_label(name)),
            detail: "存入 · 值不记录".to_owned(),
            diff: None,
        });
        self.body.secrets.push(SecretWrite {
            name: name.to_owned(),
            value,
            expected_hash: None,
            allow_overwrite: false,
        });
    }

    /// 应用时显式覆盖钥匙串里的已有条目（不可撤销，apply 时复核预期指纹，B12）。
    pub fn replace_secret(
        &mut self,
        name: &str,
        value: crate::secrets::SecretValue,
        expected_hash: Option<String>,
    ) {
        self.mark_irrevocable(format!("覆盖钥匙串里的 {name}（不可自动撤销）"));
        self.changes.push(Change {
            op: ChangeOp::Modify,
            path: PathBuf::from(keychain_label(name)),
            detail: "覆盖已有条目 · 值不记录 · 不可撤销".to_owned(),
            diff: None,
        });
        self.body.secrets.push(SecretWrite {
            name: name.to_owned(),
            value,
            expected_hash,
            allow_overwrite: true,
        });
    }

    /// 删一个文件、软链或空目录。删整棵目录树时，由调用方先逐个删里面的。
    pub fn remove(&mut self, path: &Path, detail: impl Into<String>) -> Result<()> {
        self.push(path, After::Absent, detail.into())
    }

    fn push(&mut self, path: &Path, after: After, detail: String) -> Result<()> {
        if !matches!(after, After::Absent) {
            self.ensure_parents(path)?;
        }
        // 同一份计划里多次改写同一文件（如全局下沉同时改 ~/.claude.json 的全局键与项目个人键）：
        // 合并为单条 Action，保留磁盘原始 `before` 状态以确保单快照与原子回滚。
        if self.touched.contains(path)
            && matches!(after, After::File { .. })
            && let Some(existing) = self
                .body
                .actions
                .iter_mut()
                .rev()
                .find(|a| a.path == path && matches!(a.after, After::File { .. }))
        {
            existing.after = after;
            if !self.quiet {
                if let Some(change) = self.changes.iter_mut().rev().find(|c| c.path == path) {
                    if !detail.is_empty() && change.detail != detail {
                        change.detail.push('；');
                        change.detail.push_str(&detail);
                    }
                } else {
                    let op = if existing.before == State::Absent {
                        ChangeOp::Add
                    } else {
                        ChangeOp::Modify
                    };
                    self.changes.push(Change {
                        op,
                        path: path.to_path_buf(),
                        detail,
                        diff: None,
                    });
                }
            }
            return Ok(());
        }
        // 只改大小写的改名：这个名字要等旧名删掉后才建得出来，当作原来没有。
        let vacated = !matches!(after, After::Absent) && self.vacated(path);
        let implied = vacated || self.under_replaced(path);
        let before = if implied {
            State::Absent
        } else {
            State::read(path)?
        };
        let op = match (&before, &after) {
            (State::Absent, _) => ChangeOp::Add,
            (_, After::Absent) => ChangeOp::Remove,
            _ => ChangeOp::Modify,
        };
        let path_buf = path.to_path_buf();
        if !self.quiet {
            self.changes.push(Change {
                op,
                path: path_buf.clone(),
                detail,
                diff: None,
            });
        }
        self.touched.insert(path_buf.clone());
        if after == After::Absent {
            self.removed
                .entry(fold(path))
                .or_default()
                .push(path_buf.clone());
        }
        if after == After::Dir {
            self.planned_dirs.insert(path_buf.clone());
            if vacated || matches!(before, State::Symlink(_) | State::File(_)) {
                self.replaced_dirs.insert(path_buf.clone());
            }
        }
        self.body.actions.push(Action {
            path: path_buf,
            before,
            after,
            implied,
            require_global: self.require_global,
        });
        Ok(())
    }

    /// 某个上级目录在这份计划里由软链或文件换成了目录。
    pub(crate) fn under_replaced(&self, path: &Path) -> bool {
        if self.replaced_dirs.is_empty() {
            return false;
        }
        path.ancestors()
            .skip(1)
            .any(|dir| self.replaced_dirs.contains(dir))
    }

    /// `path` 现在读到的就是计划里要删掉的另一个名字（大小写不敏感的盘上只差大小写的两个
    /// 名字是同一个文件）。大小写敏感的盘上两者各是各的，这里是否。
    pub(crate) fn vacated(&self, path: &Path) -> bool {
        self.removed.get(&fold(path)).is_some_and(|gone| {
            gone.iter()
                .any(|other| other != path && same_file(other, path))
        })
    }

    /// 缺的上层目录也写成动作，这样它们进快照，回滚时一起删掉。
    fn ensure_parents(&mut self, path: &Path) -> Result<()> {
        let mut missing = Vec::new();
        for dir in path.ancestors().skip(1) {
            if self.planned_dirs.contains(dir) {
                break;
            }
            let replaced = self.vacated(dir) || self.under_replaced(dir);
            if !replaced && !matches!(State::read(dir)?, State::Absent) {
                break;
            }
            missing.push((dir.to_path_buf(), replaced));
        }
        for (dir, implied) in missing.into_iter().rev() {
            self.touched.insert(dir.clone());
            self.planned_dirs.insert(dir.clone());
            if implied {
                // 里面的东西现在读到的还是旧名下的，一律按原来没有算。
                self.replaced_dirs.insert(dir.clone());
            }
            self.body.actions.push(Action {
                path: dir,
                before: State::Absent,
                after: After::Dir,
                implied,
                require_global: false,
            });
        }
        Ok(())
    }

    pub fn build(mut self, id: u32) -> ChangePlan {
        self.body.basis = self
            .seen
            .into_inner()
            .into_iter()
            .filter(|(path, _)| self.touched.contains(path) || self.required.contains(path))
            .collect();
        let writes_keychain = !self.body.secrets.is_empty();
        let irrevocable = self.body.irrevocable
            || !self.body.promotions.is_empty()
            || !self.body.pending_promotions.is_empty();
        ChangePlan {
            id,
            title: self.title,
            changes: self.changes,
            notes: self.notes,
            blocked: self.blocked,
            writes_keychain,
            irrevocable,
            external_paths: Vec::new(),
            body: Some(self.body),
        }
    }
}

fn fold(path: &Path) -> String {
    path.to_string_lossy().to_lowercase()
}

/// 两个路径指的是不是盘上同一个东西，不跟随软链。
fn same_file(a: &Path, b: &Path) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        let id = |p: &Path| fs::symlink_metadata(p).map(|m| (m.dev(), m.ino())).ok();
        id(a).is_some_and(|one| id(b) == Some(one))
    }
    #[cfg(not(unix))]
    {
        let _ = (a, b);
        false
    }
}

/// 文件此刻的内容指纹，跟随软链。不存在是 `Some(None)`，读不了是 `None`。
fn content_hash(path: &Path) -> Option<Option<ContentHash>> {
    match fs::read(path) {
        Ok(bytes) => Some(Some(ContentHash(sha256_hex(&bytes)))),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Some(None),
        Err(_) => None,
    }
}

/// 要改的文件都还是原样（一个没写成，或写过的已经还原）：在原因后面说清楚。
/// 原因里已经说过的不再重复。
pub(crate) fn unchanged(error: Error) -> Error {
    let said = |text: &str| text.contains("没有变化") || text.contains("没有改动");
    match error {
        Error::Secret(text) if !said(&text) => Error::Secret(format!("{text}。磁盘没有变化")),
        Error::Source(text) if !said(&text) => Error::Source(format!("{text}。磁盘没有变化")),
        Error::Io { path, source } => Error::Io {
            path,
            source: std::io::Error::new(source.kind(), format!("{source}。磁盘没有变化")),
        },
        other => other,
    }
}

/// 应用到一半失败时按快照倒着还原。本来就和快照一样的路径不去动它：
/// 写失败的那个路径往往还是原样，再写一次只会因为同样的原因失败。
fn compensate(
    home: &FangcunHome,
    undo: &[Action],
    saved: &[snapshot::Entry],
    secrets: &dyn crate::secrets::SecretStore,
) -> Vec<String> {
    let mut errs = Vec::new();
    for action in undo.iter().rev() {
        let Some(entry) = saved.iter().find(|e| e.path == action.path) else {
            continue;
        };
        if snapshot::current(&entry.path).is_ok_and(|now| now == entry.state) {
            continue;
        }
        if let Err(error) = snapshot::restore(home, entry, secrets) {
            errs.push(format!("{} 恢复失败：{error}", entry.path.display()));
        }
    }
    errs
}

/// 统一把展示给界面/命令行的路径格式化为项目相对路径、`~/.fangcun/...` 或 `~/...`（QA-20）。
pub(crate) fn format_display_path(
    path: &Path,
    primary_project: Option<&Path>,
    user_home: &Path,
    fangcun_home: &FangcunHome,
) -> String {
    if !path.is_absolute() {
        return path.display().to_string();
    }
    if let Some(root) = primary_project {
        if let Ok(rel) = path.strip_prefix(root) {
            let s = rel.to_string_lossy().replace('\\', "/");
            if !s.is_empty() {
                return s;
            }
        }
        let canon_root = crate::scanner::fsutil::canonical(root);
        let canon_path = crate::scanner::fsutil::canonical(path);
        if let Ok(rel) = canon_path.strip_prefix(&canon_root) {
            let s = rel.to_string_lossy().replace('\\', "/");
            if !s.is_empty() {
                return s;
            }
        }
    }
    if let Ok(rel) = path.strip_prefix(fangcun_home.root()) {
        let s = rel.to_string_lossy().replace('\\', "/");
        return if s.is_empty() {
            "~/.fangcun".to_owned()
        } else {
            format!("~/.fangcun/{s}")
        };
    }
    crate::scanner::fsutil::display_path(path, user_home)
}

/// 给 `Kernel::issue` 调用：
/// 1. 计算项目外路径 `external_paths`（供前端底条判断是否升级确认弹层）；
/// 2. 为文本文件变更生成经双重脱敏（规则 9）的 `Change.diff`；
/// 3. 将 `Change.path` 规范为短展示路径（QA-20）。
pub(crate) fn prepare_plan_for_ipc(plan: &mut ChangePlan, home: &FangcunHome, user_home: &Path) {
    let Some(body) = &plan.body else {
        return;
    };
    let primary_project = match &body.primary {
        SnapshotScope::Project(root) => Some(root.as_path()),
        SnapshotScope::Global => None,
    };
    let primary_canon = primary_project.map(crate::scanner::fsutil::canonical);
    let home_root = home.root();
    let home_canon = crate::scanner::fsutil::canonical(home_root);

    // 收集本项目外被触及的路径（不含方寸自身 `~/.fangcun/` 状态目录）。
    let mut external = std::collections::BTreeSet::new();
    if let Some(proj_canon) = &primary_canon {
        for action in &body.actions {
            let path = &action.path;
            if path.starts_with(home_root) {
                continue;
            }
            let canon = crate::scanner::fsutil::canonical(path);
            if canon.starts_with(&home_canon) || canon.starts_with(proj_canon) {
                continue;
            }
            external.insert(format_display_path(path, primary_project, user_home, home));
        }
    }
    plan.external_paths = external.into_iter().collect();

    // 准备规则 9 脱敏用的已知明文表（台账个人层 + 计划红线 + 计划待存钥匙串）。
    let all_paths: Vec<&Path> = body.actions.iter().map(|a| a.path.as_path()).collect();
    let mut known = ledger::redactions(home, user_home, &all_paths);
    known.extend(body.redactions.iter().cloned());
    for secret in &body.secrets {
        known.push((secret.name.clone(), secret.value.clone()));
    }

    // 为可见文本变更生成脱敏 unified diff，并格式化 `Change.path`。
    for change in &mut plan.changes {
        if let Some(action) = body.actions.iter().rev().find(|a| {
            a.path == change.path && matches!(a.after, After::File { .. } | After::Absent)
        }) && change.diff.is_none()
        {
            change.diff = build_redacted_diff(action, &known);
        }
        change.path = PathBuf::from(format_display_path(
            &change.path,
            primary_project,
            user_home,
            home,
        ));
    }
}

const MAX_DIFF_LINES: usize = 64;
const MAX_DIFF_BYTES: usize = 8 * 1024;

fn build_redacted_diff(
    action: &Action,
    known: &[(String, crate::secrets::SecretValue)],
) -> Option<String> {
    // B06：工具个人层配置（如 ~/.claude.json）含本机明文密钥，仅展示字段级变更摘要，不吐原始 diff。
    if action
        .path
        .file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|n| n == ".claude.json")
    {
        return None;
    }
    let old_text = match &action.before {
        State::File(_) => {
            let bytes = fs::read(&action.path).ok()?;
            if bytes.len() > 64 * 1024 {
                return None;
            }
            String::from_utf8(bytes).ok()?
        }
        State::Absent => String::new(),
        _ => return None,
    };
    let new_text = match &action.after {
        After::File { bytes, .. } => {
            if bytes.len() > 64 * 1024 {
                return None;
            }
            String::from_utf8(bytes.clone()).ok()?
        }
        After::Absent => String::new(),
        _ => return None,
    };
    if old_text == new_text {
        return None;
    }
    // B05：对 JSON/JSONC/TOML 结构化脱敏；若敏感配置文件无法可靠解析则直接省略 diff，绝不泄露明文。
    let (old_safe, _) = if old_text.is_empty() {
        (String::new(), 0)
    } else {
        crate::secrets::redact_structured_text(&old_text, Some(&action.path), known)?
    };
    let (new_safe, _) = if new_text.is_empty() {
        (String::new(), 0)
    } else {
        crate::secrets::redact_structured_text(&new_text, Some(&action.path), known)?
    };
    let raw_diff = crate::library::diff::unified_lines(&old_safe, &new_safe, MAX_DIFF_LINES)?;
    // 对拼装后的 diff 再做一次兜底脱敏，杜绝跨行边界残留（规则 9）。
    let (mut safe_diff, _) = crate::secrets::redact_text(&raw_diff, known);
    if safe_diff.len() > MAX_DIFF_BYTES {
        let mut end = MAX_DIFF_BYTES;
        while end > 0 && !safe_diff.is_char_boundary(end) {
            end -= 1;
        }
        safe_diff.truncate(end);
        safe_diff.push_str("\n…（已截断）");
    }
    Some(safe_diff)
}

/// 应用一份计划的结果。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Applied {
    /// 受影响的每个范围各一个快照。
    pub snapshots: Vec<SnapshotId>,
    /// 这次写入的活动记录编号。界面的「撤销」凭它出回滚计划（`Kernel::plan_rollback_record`）。
    pub record: String,
}

/// 应用时要用到的内核状态。
pub(crate) struct ApplyContext<'a> {
    pub home: &'a FangcunHome,
    pub user_home: &'a Path,
    pub scope: &'a WriteScope,
    pub journal: &'a Journal,
    pub trigger: Trigger,
    pub secrets: &'a dyn crate::secrets::SecretStore,
}

/// 应用计划：查范围、核对磁盘、留快照、写入、记活动。
///
/// 任何一步不通过，一个文件都不写。写到一半出错时，按快照把已经写过的还原。
pub(crate) fn apply(plan: &ChangePlan, ctx: &ApplyContext<'_>) -> Result<Applied> {
    let body = plan.body.as_ref().ok_or(Error::PlanNotFound(plan.id))?;
    if plan.blocked {
        let why = plan
            .notes
            .iter()
            .find(|n| n.tone != crate::model::NoteTone::Info)
            .or(plan.notes.first());
        return Err(Error::Blocked(
            why.map_or_else(|| plan.title.clone(), |n| n.text.clone()),
        ));
    }

    // 记不进活动记录的写入撤不回来：记录读不了、写不进时一个文件都不写。
    ctx.journal.ensure_writable().map_err(unchanged)?;
    // 索引最后才记（见 3.6），坏了的要在写之前发现。
    if !body.ingests.is_empty() {
        crate::library::Library::open(ctx.home)
            .and_then(|library| library.ensure_index_writable())
            .map_err(unchanged)?;
    }

    // 1. 范围：计划登记的项目也算；全局操作强制走 `check_global`（B04）；`implied` 路径同样记入快照（B15）。
    let mut scope = ctx.scope.clone();
    scope.add_projects(body.registers.iter().cloned());
    let mut groups: BTreeMap<SnapshotScope, Vec<&Action>> = BTreeMap::new();
    // 这份计划里从软链或文件换成目录的路径，和它归在哪个范围。里面的东西跟着它归：
    // 按旧软链解析会归到软链那头（例如资产库），回滚时就被当成快照后新增的文件。
    let mut replaced: Vec<(&Path, SnapshotScope)> = Vec::new();
    for action in &body.actions {
        let replaces = action.after == After::Dir
            && matches!(action.before, State::File(_) | State::Symlink(_));
        if action.require_global {
            scope.check_global(&action.path)?;
            groups
                .entry(SnapshotScope::Global)
                .or_default()
                .push(action);
            if replaces {
                replaced.push((&action.path, SnapshotScope::Global));
            }
            continue;
        }
        let creates_dir = action.before == State::Absent && action.after == After::Dir;
        // 上级是这份计划里从软链换成的目录：按软链自身的位置判断，不跟进它现在指向的地方（C-02）。
        let above = replaced
            .iter()
            .rev()
            .find(|(dir, _)| action.implied && action.path != *dir && action.path.starts_with(dir))
            .cloned();
        let target = if let Some((dir, _)) = &above {
            scope.check_below(dir, &action.path)?
        } else if action.implied {
            scope
                .check_create_dir(&action.path)
                .or_else(|_| scope.check(&action.path))?
        } else if creates_dir {
            scope.check_create_dir(&action.path)?
        } else {
            scope.check(&action.path)?
        };
        let group = match target {
            Target::Own => body.primary.normalized(),
            Target::Project(root) => SnapshotScope::Project(root),
            Target::Global => SnapshotScope::Global,
        };
        let group = above.map_or(group, |(_, group)| group);
        if replaces {
            replaced.push((&action.path, group.clone()));
        }
        groups.entry(group).or_default().push(action);
    }

    // 2. 核对：出计划之后磁盘变了，让调用方重新出计划。
    for action in body.actions.iter().filter(|a| !a.implied) {
        let now = State::read(&action.path)?;
        // 要建的目录已经有人建好了（拿写锁时就会建 `~/.fangcun`）：结果一样，不算过期。
        // 里面的文件各有各的核对。
        let already_there =
            action.before == State::Absent && action.after == After::Dir && now == State::Dir;
        if now != action.before && !already_there {
            return Err(Error::StalePlan(action.path.clone()));
        }
    }
    for (path, expected) in &body.basis {
        if content_hash(path).as_ref() != Some(expected) {
            return Err(Error::StalePlan(path.clone()));
        }
    }
    // 要入库、要写回的目录：多了文件、少了文件也算过期。在留快照、写 git 对象和入库之前查完。
    for ingest in &body.ingests {
        if let crate::library::PendingIngest::SkillDir {
            dir, expected_hash, ..
        } = ingest
            && crate::library::content::hash_dir(dir) != *expected_hash
        {
            return Err(Error::StalePlan(dir.clone()));
        }
    }
    if let Some(pending) = body.pending_promotions.iter().find(|p| !p.unchanged()) {
        return Err(Error::StalePlan(pending.from.clone()));
    }
    for pending in &body.pending_promotions {
        crate::library::source::Sources::recheck_promote(pending).map_err(unchanged)?;
    }

    // 2.5 钥匙串前置条件复核（B12）：在动任何快照/钥匙串/文件之前复核预期存在性与指纹。
    let mut keychain_prev: Vec<(&SecretWrite, Option<crate::secrets::SecretValue>)> =
        Vec::with_capacity(body.secrets.len());
    for write in &body.secrets {
        let existing = ctx.secrets.get(&write.name)?;
        if existing.as_ref() != Some(&write.value) {
            let actual_hash = existing
                .as_ref()
                .map(|v| snapshot::sha256_hex(v.expose().as_bytes()));
            if !write.allow_overwrite && existing.is_some() {
                return Err(Error::StalePlan(PathBuf::from(keychain_label(&write.name))));
            }
            if write.allow_overwrite && actual_hash != write.expected_hash {
                return Err(Error::StalePlan(PathBuf::from(keychain_label(&write.name))));
            }
        }
        keychain_prev.push((write, existing));
    }

    // 3. 快照：每个范围一个。方寸写在个人层的明文换成编码感知占位（规则 9、B07）。
    let all: Vec<&Path> = body.actions.iter().map(|a| a.path.as_path()).collect();
    let mut redactions = ledger::redactions(ctx.home, ctx.user_home, &all);
    redactions.extend(body.redactions.iter().cloned());
    for write in &body.secrets {
        redactions.push((write.name.clone(), write.value.clone()));
    }
    let mut snapshots = Vec::new();
    let mut saved = Vec::new();
    for (group, group_actions) in &groups {
        let entries_in: Vec<(&Path, bool)> = group_actions
            .iter()
            .map(|a| (a.path.as_path(), a.implied))
            .collect();
        let id = snapshot::capture_entries(ctx.home, group, &plan.title, &entries_in, &redactions)
            .map_err(unchanged)?;
        saved.extend(
            snapshot::load(ctx.home, group, id)
                .map_err(unchanged)?
                .entries,
        );
        snapshots.push((group.clone(), id));
    }

    // 3.5 干跑延迟回流（QA-02）：直到 apply 才在源仓库构造 git 对象并拿到真实 commit SHA。
    let mut all_promotions = body.promotions.clone();
    for pending in &body.pending_promotions {
        all_promotions.push(
            crate::library::source::Sources::execute_prepare_promote(pending).map_err(unchanged)?,
        );
    }
    let promoted_commit = all_promotions.first().map(|p| p.commit.as_str());

    // 3.6 干跑延迟入库（QA-02）：在写软链与项目文件之前先把正本落盘到资产库。
    // 索引等文件和提交都写成了才记：中途回退时索引里不留下没落地的版本和没挂到分支的提交。
    let library = crate::library::Library::open(ctx.home).map_err(unchanged)?;
    let mut unrecorded = Vec::new();
    for ingest in &body.ingests {
        unrecorded.push(
            library
                .commit_ingest(ingest, promoted_commit)
                .map_err(unchanged)?,
        );
    }

    // 若有延迟回流，把动作里 `fangcun.lock` / `fangcun.toml` 的 commit 占位符替换成真实 SHA。
    let patched_actions: Option<Vec<Action>> = promoted_commit.map(|commit| {
        let short = &commit[..commit.len().min(7)];
        body.actions
            .iter()
            .map(|action| {
                let mut cloned = action.clone();
                if let After::File { bytes, .. } = &mut cloned.after
                    && let Ok(text) = std::str::from_utf8(bytes)
                    && (text.contains(crate::library::source::PROMOTE_COMMIT_PLACEHOLDER)
                        || text.contains(crate::library::source::PROMOTE_SHORT_PLACEHOLDER))
                {
                    let replaced = text
                        .replace(crate::library::source::PROMOTE_COMMIT_PLACEHOLDER, commit)
                        .replace(crate::library::source::PROMOTE_SHORT_PLACEHOLDER, short);
                    *bytes = replaced.into_bytes();
                }
                cloned
            })
            .collect()
    });
    let actions: &[Action] = patched_actions.as_deref().unwrap_or(&body.actions);

    // 4. 钥匙串写入（B12）：记录每条写入前的旧值；若后续任一钥匙串或文件写入失败则尽力补偿恢复并上报恢复结果。
    let mut secret_records = Vec::new();
    let mut applied_secrets: Vec<(String, Option<crate::secrets::SecretValue>)> = Vec::new();
    let rollback_secrets =
        |applied: &[(String, Option<crate::secrets::SecretValue>)]| -> Vec<String> {
            let mut errs = Vec::new();
            for (name, prev) in applied.iter().rev() {
                let res = match prev {
                    Some(old) => ctx.secrets.set(name, old),
                    None => ctx.secrets.delete(name).map(|_| ()),
                };
                if let Err(e) = res {
                    errs.push(format!("钥匙串 {name} 补偿恢复失败：{e}"));
                }
            }
            errs
        };
    for (write, existed) in keychain_prev {
        if existed.as_ref() == Some(&write.value) {
            continue;
        }
        if let Err(error) = ctx.secrets.set(&write.name, &write.value) {
            let comp_errs = rollback_secrets(&applied_secrets);
            if !comp_errs.is_empty() {
                return Err(Error::Secret(format!(
                    "{error}；另外补偿恢复时出现异常：{}",
                    comp_errs.join("；")
                )));
            }
            return Err(unchanged(error));
        }
        let op_and_title = if existed.is_some() {
            (SecretOp::Replace, format!("替换钥匙串里的 {}", write.name))
        } else {
            (SecretOp::Store, format!("{} 迁入钥匙串", write.name))
        };
        applied_secrets.push((write.name.clone(), existed));
        let project = match &body.primary {
            SnapshotScope::Project(root) => Some(root.as_path()),
            SnapshotScope::Global => None,
        };
        secret_records.push(secret_record(
            op_and_title.0,
            &write.name,
            op_and_title.1,
            project,
            ctx.trigger,
        ));
    }

    // 5. 写入。出错时倒着还原已写文件并补偿已写钥匙串，任何恢复失败都诚实上报（B12）。
    let undo = |error: Error, done: &[Action]| -> Error {
        let mut comp_errs = compensate(ctx.home, done, &saved, ctx.secrets);
        comp_errs.extend(rollback_secrets(&applied_secrets));
        if comp_errs.is_empty() {
            unchanged(error)
        } else {
            Error::Blocked(format!(
                "{error}；部分回退补偿失败，请检查当前状态：{}",
                comp_errs.join("；")
            ))
        }
    };
    for (done, action) in actions.iter().enumerate() {
        if let Err(error) = execute(action) {
            return Err(undo(error, &actions[..=done]));
        }
    }
    // 回流：文件写完再挪分支。挪不动（分支被别人动过）时按快照还原并补偿钥匙串。
    for promotion in &all_promotions {
        if let Err(error) = crate::library::source::Sources::finish_promote(promotion) {
            return Err(undo(error, actions));
        }
    }
    for entry in secret_records {
        let _ = ctx.journal.record(entry);
    }
    // 文件和提交都写好了，索引记不上不再回退，写进活动记录；一项记不上不耽误其余。
    let failed: Vec<Error> = unrecorded
        .iter()
        .filter_map(|pending| library.record(pending).err())
        .collect();
    // 这份计划只做了入库时，没有别的写入可记：直接报错。
    let only_ingests =
        body.actions.is_empty() && body.secrets.is_empty() && all_promotions.is_empty();
    let unindexed = (!failed.is_empty()).then(|| {
        let why: Vec<String> = failed.iter().map(ToString::to_string).collect();
        format!("资产库索引没记上新版本：{}", why.join("；"))
    });
    if only_ingests && let Some(error) = failed.into_iter().next() {
        return Err(error);
    }

    // 6. 把写入后的样子补进快照：回滚时据此判断后来有没有别的变更动过（6.7、N13）。
    let mut record_after_err: Option<String> = None;
    for (group, id) in &snapshots {
        if let Err(e) = snapshot::record_after(ctx.home, group, *id) {
            record_after_err = Some(format!(
                "快照 #{} 写入后校验状态记录失败（{e}），此记录不能自动回滚",
                id.0
            ));
        }
    }

    // 7. 活动记录。若 `record_after` 失败则标为不可自动回滚，防止盲目覆盖后续改动（N13）。
    let mut entry = record(plan, body, &snapshots, &all_promotions, ctx.trigger);
    if let Some(why) = unindexed {
        entry.summary = format!("{}。{why}", entry.summary);
    }
    if let Some(reason) = record_after_err
        && entry.irrevocable_reason.is_none()
    {
        entry.irrevocable_reason = Some(reason);
    }
    let record_id = entry.id.clone();
    let _ = ctx.journal.record(entry);
    Ok(Applied {
        snapshots: snapshots.into_iter().map(|(_, id)| id).collect(),
        record: record_id,
    })
}

fn execute(action: &Action) -> Result<()> {
    let path = &action.path;
    match &action.after {
        After::Absent => snapshot::remove(path),
        After::Dir => {
            if matches!(action.before, State::File(_) | State::Symlink(_)) {
                snapshot::remove(path)?;
            }
            fs::create_dir_all(path).map_err(io(path))
        }
        After::Symlink(target) => {
            snapshot::remove(path)?;
            snapshot::symlink(target, path)
        }
        After::File { bytes, mode } => {
            // 没指定权限时，改已有的文件保留原来的权限。
            let mode = mode.or_else(|| {
                matches!(action.before, State::File(_)).then(|| snapshot::file_mode(path))
            });
            if matches!(action.before, State::Symlink(_) | State::Dir) {
                snapshot::remove(path)?;
            }
            write_atomic(path, bytes, mode)
        }
    }
}

/// 写到同目录的临时文件再改名。改名不跟随软链，目标是软链时替换的是链接本身。
pub(crate) fn write_atomic(path: &Path, bytes: &[u8], mode: Option<u32>) -> Result<()> {
    let name = path
        .file_name()
        .map_or_else(Default::default, |n| n.to_string_lossy());
    let tmp = path.with_file_name(format!(".{name}.fangcun-{}.tmp", std::process::id()));
    fs::write(&tmp, bytes).map_err(io(&tmp))?;
    #[cfg(unix)]
    if let Some(mode) = mode {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&tmp, fs::Permissions::from_mode(mode)).map_err(io(&tmp))?;
    }
    #[cfg(not(unix))]
    let _ = mode;
    fs::rename(&tmp, path).map_err(|source| {
        let _ = fs::remove_file(&tmp);
        Error::Io {
            path: path.to_path_buf(),
            source,
        }
    })
}

fn record(
    plan: &ChangePlan,
    body: &PlanBody,
    snapshots: &[(SnapshotScope, SnapshotId)],
    promotions: &[crate::library::source::Promotion],
    trigger: Trigger,
) -> Record {
    let projects: Vec<&PathBuf> = snapshots
        .iter()
        .filter_map(|(scope, _)| match scope {
            SnapshotScope::Project(root) => Some(root),
            SnapshotScope::Global => None,
        })
        .collect();
    let has_global = snapshots.iter().any(|(s, _)| *s == SnapshotScope::Global);
    let name = |root: &PathBuf| {
        root.file_name().map_or_else(
            || root.display().to_string(),
            |n| n.to_string_lossy().into_owned(),
        )
    };
    let project_label = match (projects.as_slice(), has_global) {
        ([], _) => "全局层".to_owned(),
        ([one], false) => name(one),
        ([first, ..], _) => format!("{} 等 {} 个范围", name(first), snapshots.len()),
    };
    let at = Timestamp::now();
    // 编号要唯一：界面的「撤销」和命令行的回滚都按编号找记录。时间只到秒，计划编号每个进程
    // 都从 1 数起，命令行（每次一个新进程）在同一秒里连跑两次就会撞号，所以再加进程号和
    // 进程内递增的序号。
    static SEQ: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let seq = SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    Record {
        id: format!(
            "{}-{}-{}-{seq}-{}",
            kind_slug(body.kind),
            at.0,
            std::process::id(),
            plan.id
        ),
        at,
        kind: body.kind,
        title: plan.title.clone(),
        project: match projects.as_slice() {
            [one] if !has_global => Some(ProjectId(one.to_string_lossy().into_owned())),
            _ => None,
        },
        project_label,
        trigger,
        // 跨范围的记录列表里显示第一个编号（6.7「快照」）。
        snapshot: snapshots.first().map(|(_, id)| *id),
        snapshots: snapshots
            .iter()
            .map(|(scope, id)| RecordSnapshot {
                project: match scope {
                    SnapshotScope::Project(root) => {
                        Some(ProjectId(root.to_string_lossy().into_owned()))
                    }
                    SnapshotScope::Global => None,
                },
                id: *id,
            })
            .collect(),
        reverts: body.reverts.clone(),
        status: RecordStatus::Applied,
        summary: format!("{} 处变更 · 已留快照", plan.changes.len()),
        files: plan
            .changes
            .iter()
            .map(|c| RecordFile {
                op: match c.op {
                    ChangeOp::Add => FileOp::Add,
                    ChangeOp::Modify => FileOp::Modify,
                    ChangeOp::Remove => FileOp::Remove,
                },
                path: c.path.display().to_string(),
                note: Some(c.detail.clone()),
            })
            .collect(),
        command: body.command.clone(),
        output: None,
        subject: body.subject.clone(),
        finding: body.finding.clone(),
        irrevocable_reason: body.irrevocable_reason.clone().or_else(|| {
            (!promotions.is_empty()).then(|| "已提交到本地源仓库，无法通过快照自动撤销".to_owned())
        }),
        revert_hint: promotions.first().map(|p| {
            let short = &p.commit[..p.commit.len().min(7)];
            format!("git -C '{}' revert {short}", p.repo.display())
        }),
    }
}

fn kind_slug(kind: RecordKind) -> String {
    serde_json::to_value(kind)
        .ok()
        .and_then(|v| v.as_str().map(str::to_owned))
        .unwrap_or_else(|| "write".to_owned())
}

#[cfg(all(test, unix))]
mod tests;
