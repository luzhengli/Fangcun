//! 资产库的索引 `~/.fangcun/index.sqlite`（7.2）：每项资产的来源、各个版本、含不含脚本。
//!
//! 同名、同类、同来源算同一项资产；来源未知时 `source` 存空字符串（SQLite 的唯一约束不把
//! `NULL` 当作相等）。版本按哈希去重，`seq` 记先后。写入用 `BEGIN IMMEDIATE`，
//! 桌面应用和命令行同时收编时由 SQLite 排队，`busy_timeout` 5 秒。

use std::collections::BTreeMap;
use std::path::Path;
use std::time::Duration;

use rusqlite::{Connection, OpenFlags, OptionalExtension, params};

use crate::model::{AssetKind, ContentHash, SourceRef, Timestamp, Version};
use crate::{Error, Result};

/// 表结构的版本，存在 `PRAGMA user_version`。改表结构时加一，并在 `migrate` 里补升级。
const SCHEMA: i32 = 2;

pub(super) struct IndexedAsset {
    pub name: String,
    pub kind: AssetKind,
    pub source: Option<SourceRef>,
    pub has_scripts: bool,
    pub versions: Vec<Version>,
}

/// 单次 `LEFT JOIN` 读全部资产和每个版本的存入时间，消除 N+1 查询与重复建连。
/// 索引文件不存在时返回空集合，绝不创建文件或 WAL。
pub(super) fn read_with_dates(
    file: &Path,
) -> Result<(Vec<IndexedAsset>, BTreeMap<String, Timestamp>)> {
    if !file.exists() {
        return Ok((Vec::new(), BTreeMap::new()));
    }
    let conn =
        Connection::open_with_flags(file, OpenFlags::SQLITE_OPEN_READ_ONLY).map_err(db(file))?;
    conn.busy_timeout(Duration::from_secs(5))
        .map_err(db(file))?;
    let mut stmt = conn
        .prepare(
            "SELECT a.id, a.name, a.kind, a.source, a.has_scripts,
                    v.hash, v.commit_id, v.tag, v.added
             FROM assets a
             LEFT JOIN versions v ON v.asset_id = a.id
             ORDER BY a.id, v.seq",
        )
        .map_err(db(file))?;
    let rows = stmt
        .query_map([], |row| {
            Ok((
                row.get::<_, i64>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, String>(3)?,
                row.get::<_, bool>(4)?,
                row.get::<_, Option<String>>(5)?,
                row.get::<_, Option<String>>(6)?,
                row.get::<_, Option<String>>(7)?,
                row.get::<_, Option<String>>(8)?,
            ))
        })
        .map_err(db(file))?;

    let mut assets: Vec<IndexedAsset> = Vec::new();
    let mut dates: BTreeMap<String, Timestamp> = BTreeMap::new();
    let mut last_id: Option<i64> = None;
    for row in rows {
        let (id, name, kind, source, has_scripts, hash, commit, tag, added) =
            row.map_err(db(file))?;
        if last_id != Some(id) {
            assets.push(IndexedAsset {
                name,
                kind: parse_kind(&kind, file)?,
                source: (!source.is_empty()).then_some(SourceRef(source)),
                has_scripts,
                versions: Vec::new(),
            });
            last_id = Some(id);
        }
        if let Some(hash) = hash {
            if let Some(added) = added {
                dates.insert(hash.clone(), Timestamp(added));
            }
            if let Some(current) = assets.last_mut() {
                current.versions.push(Version {
                    hash: ContentHash(hash),
                    commit,
                    tag,
                });
            }
        }
    }
    Ok((assets, dates))
}

/// 每个版本存进来的时间，按哈希。资产库页的版本轨道用（6.4）。索引不存在时是空的。
pub(super) fn read_added(file: &Path) -> Result<Vec<(String, Timestamp)>> {
    if !file.exists() {
        return Ok(Vec::new());
    }
    let conn =
        Connection::open_with_flags(file, OpenFlags::SQLITE_OPEN_READ_ONLY).map_err(db(file))?;
    conn.busy_timeout(Duration::from_secs(5))
        .map_err(db(file))?;
    let mut stmt = conn
        .prepare("SELECT hash, added FROM versions")
        .map_err(db(file))?;
    let rows = stmt
        .query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                Timestamp(row.get::<_, String>(1)?),
            ))
        })
        .map_err(db(file))?
        .collect::<std::result::Result<Vec<_>, _>>()
        .map_err(db(file))?;
    Ok(rows)
}

/// 索引现在记得进去吗：打得开可写（不改内容和时间），读得出表结构。还没有索引时算可以。
pub(super) fn ensure_writable(file: &Path) -> Result<()> {
    if !file.exists() {
        return Ok(());
    }
    std::fs::OpenOptions::new()
        .append(true)
        .open(file)
        .map_err(|source| Error::Io {
            path: file.to_path_buf(),
            source,
        })?;
    let conn =
        Connection::open_with_flags(file, OpenFlags::SQLITE_OPEN_READ_ONLY).map_err(db(file))?;
    conn.busy_timeout(Duration::from_secs(5))
        .map_err(db(file))?;
    conn.query_row("SELECT count(*) FROM sqlite_master", [], |row| {
        row.get::<_, i64>(0)
    })
    .map_err(db(file))?;
    Ok(())
}

/// 记一个版本：资产没有就建，版本已有就不重复记。
pub(super) fn record(
    file: &Path,
    name: &str,
    kind: AssetKind,
    source: Option<&SourceRef>,
    has_scripts: bool,
    version: &Version,
) -> Result<()> {
    let mut conn = open_rw(file)?;
    let tx = conn
        .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
        .map_err(db(file))?;
    let source = source.map_or("", |s| s.0.as_str());
    tx.execute(
        "INSERT INTO assets (name, kind, source, has_scripts) VALUES (?1, ?2, ?3, ?4)
         ON CONFLICT (name, kind, source) DO UPDATE SET has_scripts = has_scripts OR excluded.has_scripts",
        params![name, kind_str(kind), source, has_scripts],
    )
    .map_err(db(file))?;
    let id: i64 = tx
        .query_row(
            "SELECT id FROM assets WHERE name = ?1 AND kind = ?2 AND source = ?3",
            params![name, kind_str(kind), source],
            |row| row.get(0),
        )
        .map_err(db(file))?;
    let known: Option<i64> = tx
        .query_row(
            "SELECT seq FROM versions WHERE asset_id = ?1 AND hash = ?2",
            params![id, version.hash.0],
            |row| row.get(0),
        )
        .optional()
        .map_err(db(file))?;
    if known.is_none() {
        tx.execute(
            "INSERT INTO versions (asset_id, hash, commit_id, tag, added) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![id, version.hash.0, version.commit, version.tag, Timestamp::now().0],
        )
        .map_err(db(file))?;
    }
    tx.commit().map_err(db(file))
}

/// 为资产库里的一项资产绑定（或更改）来源（§6.1 #11）。
/// 优先更新当前来源未知（`source = ''`）的记录；若目标 `(name, kind, new_source)` 已存在则合并版本记录。
pub(super) fn bind_source(
    file: &Path,
    name: &str,
    kind: AssetKind,
    new_source: &SourceRef,
) -> Result<()> {
    let mut conn = open_rw(file)?;
    let tx = conn
        .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
        .map_err(db(file))?;
    let kind_s = kind_str(kind);
    let target_src = new_source.0.as_str();

    // 先找来源未知的记录；没有再找同名同类的任意记录。
    let old: Option<(i64, String, bool)> = tx
        .query_row(
            "SELECT id, source, has_scripts FROM assets
             WHERE name = ?1 AND kind = ?2 AND source = ''
             LIMIT 1",
            params![name, kind_s],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .optional()
        .map_err(db(file))?
        .or(tx
            .query_row(
                "SELECT id, source, has_scripts FROM assets
                 WHERE name = ?1 AND kind = ?2
                 ORDER BY id LIMIT 1",
                params![name, kind_s],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .optional()
            .map_err(db(file))?);

    let Some((old_id, old_source, old_scripts)) = old else {
        return Err(Error::NotFound(format!("资产库里的 {name}")));
    };
    if old_source == target_src {
        return Ok(());
    }

    let existing_target: Option<i64> = tx
        .query_row(
            "SELECT id FROM assets WHERE name = ?1 AND kind = ?2 AND source = ?3",
            params![name, kind_s, target_src],
            |row| row.get(0),
        )
        .optional()
        .map_err(db(file))?;

    if let Some(target_id) = existing_target {
        // 合并到已有来源记录，避免违反 UNIQUE(name, kind, source)。
        tx.execute(
            "UPDATE assets SET has_scripts = has_scripts OR ?1 WHERE id = ?2",
            params![old_scripts, target_id],
        )
        .map_err(db(file))?;
        tx.execute(
            "INSERT OR IGNORE INTO versions (asset_id, hash, commit_id, tag, added)
             SELECT ?1, hash, commit_id, tag, added FROM versions WHERE asset_id = ?2",
            params![target_id, old_id],
        )
        .map_err(db(file))?;
        tx.execute("DELETE FROM versions WHERE asset_id = ?1", params![old_id])
            .map_err(db(file))?;
        tx.execute("DELETE FROM assets WHERE id = ?1", params![old_id])
            .map_err(db(file))?;
    } else {
        tx.execute(
            "UPDATE assets SET source = ?1 WHERE id = ?2",
            params![target_src, old_id],
        )
        .map_err(db(file))?;
    }
    tx.commit().map_err(db(file))
}

fn open_rw(file: &Path) -> Result<Connection> {
    if let Some(parent) = file.parent() {
        std::fs::create_dir_all(parent).map_err(|source| Error::Io {
            path: parent.to_path_buf(),
            source,
        })?;
    }
    let conn = Connection::open(file).map_err(db(file))?;
    conn.busy_timeout(Duration::from_secs(5))
        .map_err(db(file))?;
    // 只在可写连接开启 WAL 与 NORMAL 同步；只读连接绝不写 WAL/SHM 文件。
    conn.execute_batch(
        "PRAGMA journal_mode = WAL;
         PRAGMA synchronous = NORMAL;
         PRAGMA temp_store = MEMORY;",
    )
    .map_err(db(file))?;
    migrate(&conn, file)?;
    Ok(conn)
}

fn migrate(conn: &Connection, file: &Path) -> Result<()> {
    let version: i32 = conn
        .query_row("PRAGMA user_version", [], |row| row.get(0))
        .map_err(db(file))?;
    if version >= SCHEMA {
        return Ok(());
    }
    if version < 1 {
        conn.execute_batch(
            "BEGIN IMMEDIATE;
             CREATE TABLE IF NOT EXISTS assets (
                 id          INTEGER PRIMARY KEY,
                 name        TEXT NOT NULL,
                 kind        TEXT NOT NULL,
                 source      TEXT NOT NULL DEFAULT '',
                 has_scripts INTEGER NOT NULL DEFAULT 0,
                 UNIQUE (name, kind, source)
             );
             CREATE TABLE IF NOT EXISTS versions (
                 seq       INTEGER PRIMARY KEY AUTOINCREMENT,
                 asset_id  INTEGER NOT NULL REFERENCES assets (id),
                 hash      TEXT NOT NULL,
                 commit_id TEXT,
                 tag       TEXT,
                 added     TEXT NOT NULL,
                 UNIQUE (asset_id, hash)
             );
             CREATE INDEX IF NOT EXISTS idx_versions_asset_seq
                 ON versions (asset_id, seq);
             PRAGMA user_version = 2;
             COMMIT;",
        )
        .map_err(db(file))?;
    } else if version < 2 {
        conn.execute_batch(
            "BEGIN IMMEDIATE;
             CREATE INDEX IF NOT EXISTS idx_versions_asset_seq
                 ON versions (asset_id, seq);
             PRAGMA user_version = 2;
             COMMIT;",
        )
        .map_err(db(file))?;
    }
    Ok(())
}

fn kind_str(kind: AssetKind) -> &'static str {
    match kind {
        AssetKind::Skill => "skill",
        AssetKind::Mcp => "mcp",
        AssetKind::Instruction => "instruction",
    }
}

fn parse_kind(text: &str, file: &Path) -> Result<AssetKind> {
    match text {
        "skill" => Ok(AssetKind::Skill),
        "mcp" => Ok(AssetKind::Mcp),
        "instruction" => Ok(AssetKind::Instruction),
        other => Err(Error::Parse {
            origin: file.display().to_string(),
            message: format!("不认识的资产类型 {other}"),
        }),
    }
}

fn db(file: &Path) -> impl FnOnce(rusqlite::Error) -> Error {
    let path = file.to_path_buf();
    move |e| Error::Database {
        path,
        message: e.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn migrates_v1_schema_idempotently_to_v2_and_preserves_data() {
        let base = std::env::temp_dir().join(format!("fangcun-idx-mig-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(&base).unwrap();
        let file = base.join("index.sqlite");

        // 构造 v1 库并写入一条既有资产与版本。
        {
            let conn = Connection::open(&file).unwrap();
            conn.execute_batch(
                "CREATE TABLE assets (
                     id          INTEGER PRIMARY KEY,
                     name        TEXT NOT NULL,
                     kind        TEXT NOT NULL,
                     source      TEXT NOT NULL DEFAULT '',
                     has_scripts INTEGER NOT NULL DEFAULT 0,
                     UNIQUE (name, kind, source)
                 );
                 CREATE TABLE versions (
                     seq       INTEGER PRIMARY KEY AUTOINCREMENT,
                     asset_id  INTEGER NOT NULL REFERENCES assets (id),
                     hash      TEXT NOT NULL,
                     commit_id TEXT,
                     tag       TEXT,
                     added     TEXT NOT NULL,
                     UNIQUE (asset_id, hash)
                 );
                 INSERT INTO assets (id, name, kind, source, has_scripts)
                 VALUES (1, 'tdd', 'skill', 'github:obra/superpowers', 0);
                 INSERT INTO versions (asset_id, hash, commit_id, tag, added)
                 VALUES (1, 'abcd', '1234', 'v1', '2026-11-20T00:00:00Z');
                 PRAGMA user_version = 1;",
            )
            .unwrap();
        }

        // 只读打开 v1 库不应改 schema 也不报错。
        let (before, dates_before) = read_with_dates(&file).unwrap();
        assert_eq!(before.len(), 1);
        assert_eq!(before[0].versions[0].hash.0, "abcd");
        assert_eq!(dates_before["abcd"].0, "2026-11-20T00:00:00Z");

        // 写入触发 v1 -> v2 迁移并建索引。
        record(
            &file,
            "tdd",
            AssetKind::Skill,
            Some(&SourceRef("github:obra/superpowers".to_owned())),
            true,
            &Version {
                hash: ContentHash("ef01".to_owned()),
                commit: Some("5678".to_owned()),
                tag: None,
            },
        )
        .unwrap();

        let conn = Connection::open_with_flags(&file, OpenFlags::SQLITE_OPEN_READ_ONLY).unwrap();
        let ver: i32 = conn
            .query_row("PRAGMA user_version", [], |r| r.get(0))
            .unwrap();
        assert_eq!(ver, 2);
        let idx_count: i64 = conn
            .query_row(
                "SELECT count(*) FROM sqlite_master WHERE type='index' AND name='idx_versions_asset_seq'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(idx_count, 1);

        let (after, dates_after) = read_with_dates(&file).unwrap();
        assert_eq!(after.len(), 1);
        assert!(after[0].has_scripts);
        let hashes: Vec<&str> = after[0]
            .versions
            .iter()
            .map(|v| v.hash.0.as_str())
            .collect();
        assert_eq!(hashes, ["abcd", "ef01"]);
        assert!(dates_after.contains_key("abcd") && dates_after.contains_key("ef01"));
        let _ = std::fs::remove_dir_all(&base);
    }
}
