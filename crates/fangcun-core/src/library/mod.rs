//! 资产库（F2、7.2）：本机唯一正本，内容寻址，多版本并存。
//!
//! - 正本在 `~/.fangcun/library/objects/<哈希>`：skill 是一个目录，指令是一个文件。
//!   同样的内容只存一份；正本只增不删，回滚也不删（6.7 回滚规则第 5 条）。
//! - 索引是 `~/.fangcun/index.sqlite`（7.2），见 `index`。
//! - 来源见 [`source`]：git 来源走 `~/.fangcun/git/` 下的本地裸仓库缓存；本地来源的名字记在
//!   `~/.fangcun/sources.toml`。市场搜索见 [`market`]。
//! - 「被哪些项目使用」不存在索引里，从各项目的锁算（M1-07）。
//!
//! 写的都是方寸自己的目录，不经变更计划；由收编、同步这些写入用例在 `apply` 时调用。

pub mod content;
pub mod diff;
mod git;
#[doc(hidden)]
pub mod hash_samples;
mod index;
pub mod market;
pub mod mcp;
pub mod source;

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use crate::model::{AssetKind, ContentHash, SourceRef, Version};
use crate::paths::FangcunHome;
use crate::{Error, Result};

use content::{HashedFile, SCRIPT_EXTENSIONS, hash_bytes, hash_dir, hash_files, hashed_files};

/// 资产库里的一项资产。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LibraryEntry {
    pub name: String,
    pub kind: AssetKind,
    /// 来源未知的资产没有来源，等待收编。
    pub source: Option<SourceRef>,
    /// 先存进来的在前。
    pub versions: Vec<Version>,
    pub has_scripts: bool,
}

/// 存进来的这一份从哪来。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Origin {
    /// 来源未知时为空。
    pub source: Option<SourceRef>,
    pub commit: Option<String>,
    pub tag: Option<String>,
}

/// 延迟入库的单个文件快照（QA-02：干跑时只保存在内存，`apply` 时才落盘 `objects/`）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct IngestFile {
    pub rel: String,
    pub bytes: Vec<u8>,
    pub mode: u32,
}

/// 延迟到 `Kernel::apply` 时才落盘的资产库写入（QA-02：保证所有 `plan_*` 干跑零副作用）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum PendingIngest {
    /// 从磁盘已有目录入库 skill（如 `adopt` / `Promote` / 无版本本地源）。
    SkillDir {
        name: String,
        dir: PathBuf,
        origin: Origin,
        expected_hash: ContentHash,
        /// 若关联回流提交（`Promote`），在 `apply` 生成真实 commit SHA 后回填 `origin.commit`。
        from_promotion: bool,
    },
    /// 从内存文件快照入库 skill（如 `plan_add` / `plan_lock` / `plan_init` 预览时从 git 导出的内容）。
    SkillFiles {
        name: String,
        origin: Origin,
        expected_hash: ContentHash,
        has_scripts: bool,
        files: Vec<IngestFile>,
    },
    /// 入库一个已替换为 `secret:` 引用的 MCP 规格。
    McpSpec {
        name: String,
        spec: mcp::McpSpec,
        origin: Origin,
        expected_hash: ContentHash,
    },
}

/// 正本已经存好、还没记进索引的一版：应用计划时等文件和提交都写成了才记。
#[derive(Debug, Clone)]
pub(crate) struct Unrecorded {
    name: String,
    kind: AssetKind,
    origin: Origin,
    has_scripts: bool,
    version: Version,
}

/// 读取一个 skill 目录里参与哈希的全部文件快照（纯只读，不写任何磁盘文件）。
pub(crate) fn snapshot_dir_files(from: &Path) -> Result<(ContentHash, bool, Vec<IngestFile>)> {
    if !from.is_dir() {
        return Err(Error::NotFound(from.display().to_string()));
    }
    let files = hashed_files(from);
    let hash = hash_files(&files);
    let has_scripts = files.iter().any(is_script);
    let mut out = Vec::with_capacity(files.len());
    for file in files {
        let mode = file_mode(&file.source);
        out.push(IngestFile {
            rel: file.rel,
            bytes: file.bytes,
            mode,
        });
    }
    Ok((hash, has_scripts, out))
}

#[derive(Debug, Clone)]
pub struct Library {
    root: PathBuf,
    index: PathBuf,
}

impl Library {
    /// 只算路径，不创建目录。
    pub fn open(home: &FangcunHome) -> Result<Self> {
        Ok(Self {
            root: home.library_dir(),
            index: home.index_db(),
        })
    }

    /// 正本所在的目录：`objects/<哈希>`。指向这里的软链就是受管链接。
    pub fn objects_dir(&self) -> PathBuf {
        self.objects()
    }

    fn objects(&self) -> PathBuf {
        self.root.join("objects")
    }

    /// 按种类、名字排序。
    pub fn entries(&self) -> Result<Vec<LibraryEntry>> {
        Ok(self.entries_with_dates()?.0)
    }

    /// 一次查询同时返回按种类、名字排好的全部资产及各版本存入时间（避免双开 SQLite）。
    pub fn entries_with_dates(
        &self,
    ) -> Result<(
        Vec<LibraryEntry>,
        std::collections::BTreeMap<String, crate::model::Timestamp>,
    )> {
        let (raw, dates) = index::read_with_dates(&self.index)?;
        let mut entries: Vec<LibraryEntry> = raw
            .into_iter()
            .map(|asset| LibraryEntry {
                name: asset.name,
                kind: asset.kind,
                source: asset.source,
                versions: asset.versions,
                has_scripts: asset.has_scripts,
            })
            .collect();
        entries.sort_by(|a, b| (a.kind, &a.name).cmp(&(b.kind, &b.name)));
        Ok((entries, dates))
    }

    /// 每个版本存进来的时间，按哈希（6.4 版本轨道）。
    pub fn version_dates(
        &self,
    ) -> Result<std::collections::BTreeMap<String, crate::model::Timestamp>> {
        Ok(index::read_added(&self.index)?.into_iter().collect())
    }

    /// 按内容哈希算出正本路径（不创建目录，不检查是否存在）。干跑阶段算软链目标用。
    pub fn object_path(&self, hash: &ContentHash) -> PathBuf {
        self.objects().join(&hash.0)
    }

    /// 按内容哈希取正本：skill 是目录，指令是文件。没有就是 `None`。
    pub fn locate(&self, hash: &ContentHash) -> Result<Option<PathBuf>> {
        // 哈希来自锁文件，可能被手改过；只认十六进制，防止拼出库外的路径。
        if hash.0.is_empty() || !hash.0.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Ok(None);
        }
        let path = self.objects().join(&hash.0);
        Ok(path.exists().then_some(path))
    }

    /// 为资产库里的某项资产绑定来源（§6.1 #11）。
    pub fn bind_source(&self, name: &str, kind: AssetKind, source: &SourceRef) -> Result<()> {
        index::bind_source(&self.index, name, kind, source)
    }

    /// 把 [`Library::commit_ingest`] 留下的那一版记进索引。
    pub(crate) fn record(&self, pending: &Unrecorded) -> Result<()> {
        index::record(
            &self.index,
            &pending.name,
            pending.kind,
            pending.origin.source.as_ref(),
            pending.has_scripts,
            &pending.version,
        )
    }

    /// 现在记不进索引（只读、损坏）时报错。只读检查，索引还没有时算可以。
    pub(crate) fn ensure_index_writable(&self) -> Result<()> {
        index::ensure_writable(&self.index)
    }

    /// 在 `Kernel::apply` 阶段把干跑期间暂存的入库项落盘（QA-02）。内容和预览时的哈希对不上的
    /// 一个字节都不入库。这里只存正本、不记索引：返回的那一版由调用方在其余写入都成功后
    /// [`Library::record`]。
    pub(crate) fn commit_ingest(
        &self,
        pending: &PendingIngest,
        override_commit: Option<&str>,
    ) -> Result<Unrecorded> {
        match pending {
            PendingIngest::SkillDir {
                name,
                dir,
                origin,
                expected_hash,
                from_promotion,
            } => {
                let mut origin = origin.clone();
                if *from_promotion && let Some(sha) = override_commit {
                    origin.commit = Some(sha.to_owned());
                }
                if hash_dir(dir) != *expected_hash {
                    return Err(Error::StalePlan(dir.clone()));
                }
                let (hash, has_scripts) = self.store_dir(dir)?;
                if hash != *expected_hash {
                    return Err(Error::StalePlan(dir.clone()));
                }
                Ok(Unrecorded {
                    name: name.clone(),
                    kind: AssetKind::Skill,
                    version: Version {
                        hash,
                        commit: origin.commit.clone(),
                        tag: origin.tag.clone(),
                    },
                    origin,
                    has_scripts,
                })
            }
            PendingIngest::SkillFiles {
                name,
                origin,
                expected_hash,
                has_scripts,
                files,
            } => {
                let object = self.objects().join(&expected_hash.0);
                if !object.exists() {
                    let tmp = self.staging()?;
                    let result = (|| {
                        for file in files {
                            let path = tmp.join(&file.rel);
                            if let Some(parent) = path.parent() {
                                fs::create_dir_all(parent).map_err(io(parent))?;
                            }
                            fs::write(&path, &file.bytes).map_err(io(&path))?;
                            set_mode(&path, file.mode)?;
                        }
                        if hash_dir(&tmp) != *expected_hash {
                            return Err(Error::Parse {
                                origin: name.clone(),
                                message: "存进资产库时内容哈希不一致，请重试".to_owned(),
                            });
                        }
                        self.commit(&tmp, &object)
                    })();
                    if tmp.exists() {
                        let _ = fs::remove_dir_all(&tmp);
                    }
                    result?;
                }
                Ok(Unrecorded {
                    name: name.clone(),
                    kind: AssetKind::Skill,
                    version: Version {
                        hash: expected_hash.clone(),
                        commit: origin.commit.clone(),
                        tag: origin.tag.clone(),
                    },
                    origin: origin.clone(),
                    has_scripts: *has_scripts,
                })
            }
            PendingIngest::McpSpec {
                name,
                spec,
                origin,
                expected_hash,
            } => {
                if spec.hash()? != *expected_hash {
                    return Err(Error::Parse {
                        origin: name.clone(),
                        message: "MCP 正本哈希不一致".to_owned(),
                    });
                }
                self.store_mcp(name, spec, origin)
            }
        }
    }

    /// 把一份副本存进库，返回它的版本。原位置的替换由物化器做，不在这里。
    ///
    /// - skill：`from` 是目录。存的是参与哈希的那些文件（`.git`、`__pycache__`、
    ///   `metadata.json` 不存），软链按内容存成普通文件，保留可执行权限。存完再算一遍哈希，
    ///   对不上（存的时候源目录在变）就不收。
    /// - 指令：`from` 是文件，原样存。
    /// - MCP：`from` 是 [`mcp::McpSpec`] 的 TOML 文件，见 [`Library::ingest_mcp`]。
    ///
    /// 内容已经在库里时不再复制；索引里同名、同类、同来源的资产已有这个版本时不重复记。
    pub fn ingest(
        &self,
        name: &str,
        kind: AssetKind,
        from: &Path,
        origin: &Origin,
    ) -> Result<Version> {
        let (hash, has_scripts) = match kind {
            AssetKind::Skill => self.store_dir(from)?,
            AssetKind::Instruction => (self.store_file(from)?, false),
            AssetKind::Mcp => {
                let bytes = fs::read(from).map_err(io(from))?;
                let spec = mcp::McpSpec::parse(&from.display().to_string(), &bytes)?;
                return self.ingest_mcp(name, &spec, origin);
            }
        };
        let version = Version {
            hash: hash.clone(),
            commit: origin.commit.clone(),
            tag: origin.tag.clone(),
        };
        index::record(
            &self.index,
            name,
            kind,
            origin.source.as_ref(),
            has_scripts,
            &version,
        )?;
        Ok(version)
    }

    /// 把一个 MCP 服务存进库（M1-20）。`env` 里还有明文密钥就不收：调用方先用
    /// [`mcp::McpSpec::from_config`] 换成 `secret:` 引用，明文在应用时存进钥匙串。
    /// 存的是 [`mcp::McpSpec::to_bytes`] 的字节；带启动命令，算「含脚本」（6.4、6.6 标红）。
    pub fn ingest_mcp(&self, name: &str, spec: &mcp::McpSpec, origin: &Origin) -> Result<Version> {
        let stored = self.store_mcp(name, spec, origin)?;
        self.record(&stored)?;
        Ok(stored.version)
    }

    /// 只存 MCP 的正本，不记索引。
    fn store_mcp(&self, name: &str, spec: &mcp::McpSpec, origin: &Origin) -> Result<Unrecorded> {
        let plain = spec.plaintext_vars();
        if !plain.is_empty() {
            return Err(Error::Secret(format!(
                "{name} 的 {} 还是明文，先换成 secret: 引用再存进资产库",
                plain.join("、")
            )));
        }
        let hash = self.store_bytes(&spec.to_bytes()?)?;
        Ok(Unrecorded {
            name: name.to_owned(),
            kind: AssetKind::Mcp,
            version: Version {
                hash,
                commit: origin.commit.clone(),
                tag: origin.tag.clone(),
            },
            origin: origin.clone(),
            has_scripts: true,
        })
    }

    /// 资产库里一个 MCP 版本的启动配置。没有这一版时为空。
    pub fn read_mcp(&self, hash: &ContentHash) -> Result<Option<mcp::McpSpec>> {
        let Some(path) = self.locate(hash)? else {
            return Ok(None);
        };
        let bytes = fs::read(&path).map_err(io(&path))?;
        mcp::McpSpec::parse(&path.display().to_string(), &bytes).map(Some)
    }

    /// 向来源查有没有新版本。只查不改。M1-16。
    pub fn check_upstream(&self, _name: &str) -> Result<Option<Version>> {
        Err(Error::NotImplemented("library::Library::check_upstream"))
    }

    fn store_dir(&self, from: &Path) -> Result<(ContentHash, bool)> {
        if !from.is_dir() {
            return Err(Error::NotFound(from.display().to_string()));
        }
        let files = hashed_files(from);
        let hash = hash_files(&files);
        let has_scripts = files.iter().any(is_script);
        let object = self.objects().join(&hash.0);
        if object.exists() {
            return Ok((hash, has_scripts));
        }
        let tmp = self.staging()?;
        let result = (|| {
            for file in &files {
                let path = tmp.join(&file.rel);
                if let Some(parent) = path.parent() {
                    fs::create_dir_all(parent).map_err(io(parent))?;
                }
                fs::write(&path, &file.bytes).map_err(io(&path))?;
                copy_mode(&file.source, &path)?;
            }
            if hash_dir(&tmp) != hash {
                return Err(Error::Parse {
                    origin: from.display().to_string(),
                    message: "存进资产库时内容变了，请重试".to_owned(),
                });
            }
            self.commit(&tmp, &object)
        })();
        if tmp.exists() {
            let _ = fs::remove_dir_all(&tmp);
        }
        result.map(|()| (hash, has_scripts))
    }

    fn store_file(&self, from: &Path) -> Result<ContentHash> {
        let bytes = fs::read(from).map_err(io(from))?;
        self.store_bytes(&bytes)
    }

    fn store_bytes(&self, bytes: &[u8]) -> Result<ContentHash> {
        let hash = hash_bytes(bytes);
        let object = self.objects().join(&hash.0);
        if object.exists() {
            return Ok(hash);
        }
        let tmp = self.staging()?;
        fs::remove_dir(&tmp).map_err(io(&tmp))?;
        fs::write(&tmp, bytes).map_err(io(&tmp))?;
        let result = self.commit(&tmp, &object);
        if tmp.exists() {
            let _ = fs::remove_file(&tmp);
        }
        result.map(|()| hash)
    }

    /// 暂存目录：存一半的东西不会出现在 `objects/` 里。
    ///
    /// 名字在本进程里永不重复。用完的目录改名进 `objects/` 后名字就空了，调用方随后按名字
    /// 清理；名字要是会被别的线程重新领走，就会删掉别人复制到一半的目录（2026-11-19 CI 上
    /// `concurrent_ingests_all_reach_the_index` 偶发失败就是这样）。
    pub(crate) fn staging(&self) -> Result<PathBuf> {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let dir = self.root.join("tmp");
        fs::create_dir_all(&dir).map_err(io(&dir))?;
        fs::create_dir_all(self.objects()).map_err(io(&self.objects()))?;
        let mut attempts = 0;
        loop {
            let n = NEXT.fetch_add(1, Ordering::Relaxed);
            let tmp = dir.join(format!("{}-{n}", std::process::id()));
            match fs::create_dir(&tmp) {
                Ok(()) => return Ok(tmp),
                // 上次崩溃留下的同名目录：跳过这个号。
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists && attempts < 10_000 => {
                    attempts += 1;
                }
                Err(source) => return Err(Error::Io { path: tmp, source }),
            }
        }
    }

    /// 改名进 `objects/`。别人刚好存了同样的内容时，用别人的那份。
    fn commit(&self, tmp: &Path, object: &Path) -> Result<()> {
        match fs::rename(tmp, object) {
            Ok(()) => Ok(()),
            Err(_) if object.exists() => Ok(()),
            Err(source) => Err(Error::Io {
                path: object.to_path_buf(),
                source,
            }),
        }
    }
}

fn is_script(file: &HashedFile) -> bool {
    file.rel.split('/').next() == Some("scripts")
        || Path::new(&file.rel)
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| SCRIPT_EXTENSIONS.contains(&e))
}

fn file_mode(path: &Path) -> u32 {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::metadata(path).map_or(0o644, |m| m.permissions().mode() & 0o777)
    }
    #[cfg(not(unix))]
    {
        let _ = path;
        0o644
    }
}

fn set_mode(to: &Path, mode: u32) -> Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(to, fs::Permissions::from_mode(mode)).map_err(io(to))?;
    }
    #[cfg(not(unix))]
    let _ = (to, mode);
    Ok(())
}

fn copy_mode(from: &Path, to: &Path) -> Result<()> {
    set_mode(to, file_mode(from))
}

fn io(path: &Path) -> impl FnOnce(std::io::Error) -> Error {
    let path = path.to_path_buf();
    move |source| Error::Io { path, source }
}

#[cfg(all(test, unix))]
mod tests;

/// 文件有没有可执行位。回流写 git 时用。
pub(crate) fn diff_executable(path: &Path) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::metadata(path).is_ok_and(|m| m.permissions().mode() & 0o111 != 0)
    }
    #[cfg(not(unix))]
    {
        let _ = path;
        false
    }
}
