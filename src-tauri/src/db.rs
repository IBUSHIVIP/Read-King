use rusqlite::{Connection, Result as SqlResult, params};
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// 当前数据库结构版本，每次结构变更时 +1 并追加对应迁移。
pub const SCHEMA_VERSION: i64 = 1;

pub struct Db {
    pub conn: Mutex<Connection>,
    pub path: PathBuf,
}

/// 书源摘要（书源列表展示用，不加载完整规则 JSON）。
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BookSourceSummary {
    pub id: i64,
    pub name: String,
    pub url: String,
    pub group_name: String,
    pub source_type: i64,
    pub enabled: bool,
    pub updated_at: i64,
}

/// 书籍摘要（书架展示用）。
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BookSummary {
    pub id: i64,
    pub name: String,
    pub author: String,
    pub cover_url: String,
    pub kind: String,
    pub book_type: i64,
    pub group_name: String,
    pub latest_chapter: String,
    pub read_chapter_index: i64,
    pub updated_at: i64,
}

const SCHEMA_V1: &str = r#"
-- 设置（主题、阅读偏好等键值对）
CREATE TABLE IF NOT EXISTS settings (
    key        TEXT PRIMARY KEY,
    value      TEXT NOT NULL
);

-- 书源（与 Legado 书源 JSON 字段对应，raw_json 保存完整原始数据）
CREATE TABLE IF NOT EXISTS book_sources (
    id          INTEGER PRIMARY KEY AUTOINCREMENT,
    name        TEXT    NOT NULL,
    url         TEXT    NOT NULL UNIQUE,
    group_name  TEXT    NOT NULL DEFAULT '',
    source_type INTEGER NOT NULL DEFAULT 0,   -- 0 文本 / 1 音频 / 2 图片 / 3 其他
    enabled     INTEGER NOT NULL DEFAULT 1,
    raw_json    TEXT    NOT NULL,
    created_at  INTEGER NOT NULL,
    updated_at  INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_book_sources_enabled ON book_sources(enabled);

-- 书籍（网络书与本地书共用，book_type 区分）
CREATE TABLE IF NOT EXISTS books (
    id                 INTEGER PRIMARY KEY AUTOINCREMENT,
    name               TEXT    NOT NULL,
    author             TEXT    NOT NULL DEFAULT '',
    cover_url          TEXT    NOT NULL DEFAULT '',
    intro              TEXT    NOT NULL DEFAULT '',
    kind               TEXT    NOT NULL DEFAULT '',
    book_url           TEXT    NOT NULL DEFAULT '',
    source_id          INTEGER REFERENCES book_sources(id) ON DELETE SET NULL,
    book_type          INTEGER NOT NULL DEFAULT 0,   -- 0 网络书 / 1 本地书
    local_path         TEXT    NOT NULL DEFAULT '',
    group_name         TEXT    NOT NULL DEFAULT '',
    latest_chapter     TEXT    NOT NULL DEFAULT '',
    read_chapter_index INTEGER NOT NULL DEFAULT 0,
    read_position      INTEGER NOT NULL DEFAULT 0,
    is_top             INTEGER NOT NULL DEFAULT 0,
    created_at         INTEGER NOT NULL,
    updated_at         INTEGER NOT NULL
);

-- 目录 / 章节缓存
CREATE TABLE IF NOT EXISTS chapters (
    id         INTEGER PRIMARY KEY AUTOINCREMENT,
    book_id    INTEGER NOT NULL REFERENCES books(id) ON DELETE CASCADE,
    idx        INTEGER NOT NULL DEFAULT 0,
    title      TEXT    NOT NULL,
    url        TEXT    NOT NULL DEFAULT '',
    is_volume  INTEGER NOT NULL DEFAULT 0,
    cached     INTEGER NOT NULL DEFAULT 0,
    content    TEXT,
    updated_at INTEGER
);
CREATE INDEX IF NOT EXISTS idx_chapters_book ON chapters(book_id, idx);

-- 书签
CREATE TABLE IF NOT EXISTS bookmarks (
    id            INTEGER PRIMARY KEY AUTOINCREMENT,
    book_id       INTEGER NOT NULL REFERENCES books(id) ON DELETE CASCADE,
    chapter_index INTEGER NOT NULL DEFAULT 0,
    chapter_title TEXT    NOT NULL DEFAULT '',
    position      INTEGER NOT NULL DEFAULT 0,
    excerpt       TEXT    NOT NULL DEFAULT '',
    created_at    INTEGER NOT NULL
);

-- 阅读记录
CREATE TABLE IF NOT EXISTS read_records (
    id            INTEGER PRIMARY KEY AUTOINCREMENT,
    book_id       INTEGER NOT NULL REFERENCES books(id) ON DELETE CASCADE,
    chapter_index INTEGER NOT NULL DEFAULT 0,
    chapter_title TEXT    NOT NULL DEFAULT '',
    position      INTEGER NOT NULL DEFAULT 0,
    read_at       INTEGER NOT NULL
);

-- 替换净化规则
CREATE TABLE IF NOT EXISTS replace_rules (
    id          INTEGER PRIMARY KEY AUTOINCREMENT,
    name        TEXT    NOT NULL DEFAULT '',
    pattern     TEXT    NOT NULL,
    replacement TEXT    NOT NULL DEFAULT '',
    is_regex    INTEGER NOT NULL DEFAULT 1,
    enabled     INTEGER NOT NULL DEFAULT 1,
    sort_order  INTEGER NOT NULL DEFAULT 0
);

-- RSS 订阅源
CREATE TABLE IF NOT EXISTS rss_sources (
    id         INTEGER PRIMARY KEY AUTOINCREMENT,
    name       TEXT    NOT NULL,
    url        TEXT    NOT NULL UNIQUE,
    group_name TEXT    NOT NULL DEFAULT '',
    enabled    INTEGER NOT NULL DEFAULT 1,
    raw_json   TEXT    NOT NULL DEFAULT '',
    created_at INTEGER NOT NULL
);
"#;

impl Db {
    /// 打开（不存在则创建）磁盘上的数据库并执行迁移。
    pub fn open(path: &Path) -> SqlResult<Self> {
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let conn = Connection::open(path)?;
        Self::init(conn, path.to_path_buf())
    }

    /// 仅用于单元测试的内存数据库。
    #[cfg(test)]
    pub fn open_in_memory() -> SqlResult<Self> {
        let conn = Connection::open_in_memory()?;
        Self::init(conn, PathBuf::from(":memory:"))
    }

    fn init(conn: Connection, path: PathBuf) -> SqlResult<Self> {
        conn.pragma_update(None, "foreign_keys", "ON")?;
        // 内存库下 WAL 会返回 "memory"，可正常设置。
        let _ = conn.pragma_update(None, "journal_mode", "WAL");
        let db = Self {
            conn: Mutex::new(conn),
            path,
        };
        db.migrate()?;
        Ok(db)
    }

    fn migrate(&self) -> SqlResult<()> {
        let conn = self.conn.lock().expect("db mutex poisoned");
        let mut version: i64 = conn.query_row("PRAGMA user_version", [], |row| row.get(0))?;
        if version < 1 {
            conn.execute_batch(SCHEMA_V1)?;
            version = 1;
        }
        if version != SCHEMA_VERSION {
            conn.pragma_update(None, "user_version", SCHEMA_VERSION)?;
        } else {
            conn.pragma_update(None, "user_version", SCHEMA_VERSION)?;
        }
        Ok(())
    }

    pub fn schema_version(&self) -> SqlResult<i64> {
        let conn = self.conn.lock().expect("db mutex poisoned");
        conn.query_row("PRAGMA user_version", [], |row| row.get(0))
    }

    pub fn get_setting(&self, key: &str) -> SqlResult<Option<String>> {
        let conn = self.conn.lock().expect("db mutex poisoned");
        match conn.query_row(
            "SELECT value FROM settings WHERE key = ?1",
            params![key],
            |row| row.get::<_, String>(0),
        ) {
            Ok(value) => Ok(Some(value)),
            Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
            Err(err) => Err(err),
        }
    }

    pub fn set_setting(&self, key: &str, value: &str) -> SqlResult<()> {
        let conn = self.conn.lock().expect("db mutex poisoned");
        conn.execute(
            "INSERT INTO settings (key, value) VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![key, value],
        )?;
        Ok(())
    }

    pub fn list_book_sources(&self) -> SqlResult<Vec<BookSourceSummary>> {
        let conn = self.conn.lock().expect("db mutex poisoned");
        let mut stmt = conn.prepare(
            "SELECT id, name, url, group_name, source_type, enabled, updated_at
             FROM book_sources
             ORDER BY enabled DESC, id ASC",
        )?;
        let rows = stmt.query_map([], |row| {
            let enabled: i64 = row.get(5)?;
            Ok(BookSourceSummary {
                id: row.get(0)?,
                name: row.get(1)?,
                url: row.get(2)?,
                group_name: row.get(3)?,
                source_type: row.get(4)?,
                enabled: enabled != 0,
                updated_at: row.get(6)?,
            })
        })?;
        rows.collect()
    }

    pub fn list_books(&self) -> SqlResult<Vec<BookSummary>> {
        let conn = self.conn.lock().expect("db mutex poisoned");
        let mut stmt = conn.prepare(
            "SELECT id, name, author, cover_url, kind, book_type, group_name,
                    latest_chapter, read_chapter_index, updated_at
             FROM books
             ORDER BY is_top DESC, updated_at DESC",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok(BookSummary {
                id: row.get(0)?,
                name: row.get(1)?,
                author: row.get(2)?,
                cover_url: row.get(3)?,
                kind: row.get(4)?,
                book_type: row.get(5)?,
                group_name: row.get(6)?,
                latest_chapter: row.get(7)?,
                read_chapter_index: row.get(8)?,
                updated_at: row.get(9)?,
            })
        })?;
        rows.collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn table_names(db: &Db) -> Vec<String> {
        let conn = db.conn.lock().unwrap();
        let mut stmt = conn
            .prepare("SELECT name FROM sqlite_master WHERE type = 'table' ORDER BY name")
            .unwrap();
        let names = stmt
            .query_map([], |row| row.get::<_, String>(0))
            .unwrap()
            .map(|r| r.unwrap())
            .collect();
        names
    }

    #[test]
    fn migrate_creates_all_tables() {
        let db = Db::open_in_memory().unwrap();
        assert_eq!(db.schema_version().unwrap(), SCHEMA_VERSION);
        let names = table_names(&db);
        for expected in [
            "settings",
            "book_sources",
            "books",
            "chapters",
            "bookmarks",
            "read_records",
            "replace_rules",
            "rss_sources",
        ] {
            assert!(names.iter().any(|n| n == expected), "缺少数据表: {expected}");
        }
    }

    #[test]
    fn migrate_is_idempotent() {
        let db = Db::open_in_memory().unwrap();
        db.migrate().unwrap();
        db.migrate().unwrap();
        assert_eq!(db.schema_version().unwrap(), SCHEMA_VERSION);
    }

    #[test]
    fn settings_roundtrip() {
        let db = Db::open_in_memory().unwrap();
        assert_eq!(db.get_setting("theme").unwrap(), None);
        db.set_setting("theme", "dark").unwrap();
        assert_eq!(db.get_setting("theme").unwrap().as_deref(), Some("dark"));
        db.set_setting("theme", "light").unwrap();
        assert_eq!(db.get_setting("theme").unwrap().as_deref(), Some("light"));
    }

    #[test]
    fn empty_lists_on_fresh_database() {
        let db = Db::open_in_memory().unwrap();
        assert!(db.list_book_sources().unwrap().is_empty());
        assert!(db.list_books().unwrap().is_empty());
    }
}