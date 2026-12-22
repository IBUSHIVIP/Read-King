use crate::source::{BookSource, ParsedSource};
use rusqlite::{Connection, OptionalExtension, Result as SqlResult, params};
use serde::Serialize;
use std::collections::HashMap;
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

/// 导入书源的统计结果。
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportOutcome {
    pub total: i64,
    pub imported: i64,
    pub updated: i64,
    pub skipped: i64,
}

/// 目录章节摘要。
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChapterSummary {
    pub idx: i64,
    pub title: String,
    pub url: String,
    pub is_volume: bool,
    pub cached: bool,
}

/// 书架中的书籍详情（详情页 / 阅读页用）。
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BookDetailRow {
    pub id: i64,
    pub name: String,
    pub author: String,
    pub cover_url: String,
    pub intro: String,
    pub kind: String,
    pub book_url: String,
    pub source_id: Option<i64>,
    pub source_name: String,
    pub latest_chapter: String,
    pub read_chapter_index: i64,
    pub read_position: i64,
    pub updated_at: i64,
}

/// 单章内容（含缓存）。
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChapterRow {
    pub idx: i64,
    pub title: String,
    pub url: String,
    pub cached: bool,
    pub content: Option<String>,
}

/// 新增/更新目录时传入的一章。
#[derive(Debug, Clone)]
pub struct NewChapter {
    pub idx: i64,
    pub title: String,
    pub url: String,
    pub is_volume: bool,
}

/// 保存书籍基本信息所需字段。
#[derive(Debug, Clone, Default)]
pub struct BookMeta {
    pub name: String,
    pub author: String,
    pub cover_url: String,
    pub intro: String,
    pub kind: String,
    pub book_url: String,
    pub latest_chapter: String,
}

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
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

    // ------------------------------------------------------------------
    // 书源：导入 / 启停 / 删除 / 读取
    // ------------------------------------------------------------------

    /// 导入一批已解析的 Legado 书源。按 `url` 去重：已存在则更新内容并保留启停状态，
    /// 不存在则新增。返回新增 / 更新 / 跳过数量。
    pub fn import_book_sources(
        &self,
        parsed: &[ParsedSource],
        invalid: usize,
    ) -> SqlResult<ImportOutcome> {
        let mut conn = self.conn.lock().expect("db mutex poisoned");
        let tx = conn.transaction()?;
        let now = now_ms();
        let mut imported = 0i64;
        let mut updated = 0i64;
        for item in parsed {
            let s = &item.source;
            let name = s.name();
            let url = s.url();
            let group = s.group();
            let source_type = s.source_type();
            let enabled = if s.is_enabled() { 1i64 } else { 0i64 };
            let existing: Option<i64> = tx
                .query_row(
                    "SELECT id FROM book_sources WHERE url = ?1",
                    params![url],
                    |row| row.get(0),
                )
                .optional()?;
            match existing {
                Some(id) => {
                    tx.execute(
                        "UPDATE book_sources
                         SET name = ?2, group_name = ?3, source_type = ?4, raw_json = ?5, updated_at = ?6
                         WHERE id = ?1",
                        params![id, name, group, source_type, item.raw, now],
                    )?;
                    updated += 1;
                }
                None => {
                    tx.execute(
                        "INSERT INTO book_sources
                            (name, url, group_name, source_type, enabled, raw_json, created_at, updated_at)
                         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?7)",
                        params![name, url, group, source_type, enabled, item.raw, now],
                    )?;
                    imported += 1;
                }
            }
        }
        tx.commit()?;
        Ok(ImportOutcome {
            total: parsed.len() as i64 + invalid as i64,
            imported,
            updated,
            skipped: invalid as i64,
        })
    }

    pub fn get_book_source(&self, id: i64) -> SqlResult<Option<BookSource>> {
        let conn = self.conn.lock().expect("db mutex poisoned");
        let raw: Option<String> = conn
            .query_row(
                "SELECT raw_json FROM book_sources WHERE id = ?1",
                params![id],
                |row| row.get(0),
            )
            .optional()?;
        Ok(raw.and_then(|r| BookSource::from_raw(&r).ok()))
    }

    pub fn set_book_source_enabled(&self, id: i64, enabled: bool) -> SqlResult<bool> {
        let conn = self.conn.lock().expect("db mutex poisoned");
        let rows = conn.execute(
            "UPDATE book_sources SET enabled = ?2, updated_at = ?3 WHERE id = ?1",
            params![id, if enabled { 1i64 } else { 0i64 }, now_ms()],
        )?;
        Ok(rows > 0)
    }

    pub fn delete_book_source(&self, id: i64) -> SqlResult<bool> {
        let conn = self.conn.lock().expect("db mutex poisoned");
        let rows = conn.execute("DELETE FROM book_sources WHERE id = ?1", params![id])?;
        Ok(rows > 0)
    }

    pub fn list_enabled_book_sources(&self) -> SqlResult<Vec<BookSourceSummary>> {
        let conn = self.conn.lock().expect("db mutex poisoned");
        let mut stmt = conn.prepare(
            "SELECT id, name, url, group_name, source_type, enabled, updated_at
             FROM book_sources WHERE enabled = 1 ORDER BY id ASC",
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

    // ------------------------------------------------------------------
    // 书籍 / 目录 / 章节缓存 / 阅读进度
    // ------------------------------------------------------------------

    /// 新增或更新一本网络书，并写入目录。已存在的同书源同地址的书籍会保留阅读进度，
    /// 章节内容缓存按章节 url 保留。
    pub fn save_book(
        &self,
        source_id: i64,
        meta: &BookMeta,
        chapters: &[NewChapter],
    ) -> SqlResult<i64> {
        let mut conn = self.conn.lock().expect("db mutex poisoned");
        let tx = conn.transaction()?;
        let now = now_ms();
        let existing: Option<i64> = tx
            .query_row(
                "SELECT id FROM books WHERE source_id = ?1 AND book_url = ?2",
                params![source_id, meta.book_url],
                |row| row.get(0),
            )
            .optional()?;
        let book_id = match existing {
            Some(id) => {
                tx.execute(
                    "UPDATE books SET name = ?2, author = ?3, cover_url = ?4, intro = ?5, kind = ?6,
                            latest_chapter = CASE WHEN ?7 <> '' THEN ?7 ELSE latest_chapter END,
                            updated_at = ?8
                     WHERE id = ?1",
                    params![
                        id,
                        meta.name,
                        meta.author,
                        meta.cover_url,
                        meta.intro,
                        meta.kind,
                        meta.latest_chapter,
                        now
                    ],
                )?;
                id
            }
            None => {
                tx.execute(
                    "INSERT INTO books (name, author, cover_url, intro, kind, book_url, source_id,
                                        book_type, local_path, group_name, latest_chapter, read_chapter_index,
                                        read_position, is_top, created_at, updated_at)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, 0, '', '', ?8, 0, 0, 0, ?9, ?9)",
                    params![
                        meta.name,
                        meta.author,
                        meta.cover_url,
                        meta.intro,
                        meta.kind,
                        meta.book_url,
                        source_id,
                        meta.latest_chapter,
                        now
                    ],
                )?;
                tx.last_insert_rowid()
            }
        };

        if !chapters.is_empty() {
            let mut cached: HashMap<String, String> = HashMap::new();
            {
                let mut stmt = tx.prepare(
                    "SELECT url, content FROM chapters
                     WHERE book_id = ?1 AND cached = 1 AND content IS NOT NULL",
                )?;
                let rows = stmt.query_map(params![book_id], |row| {
                    Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
                })?;
                for row in rows {
                    let (url, content) = row?;
                    cached.insert(url, content);
                }
            }
            tx.execute("DELETE FROM chapters WHERE book_id = ?1", params![book_id])?;
            {
                let mut stmt = tx.prepare(
                    "INSERT INTO chapters (book_id, idx, title, url, is_volume, cached, content, updated_at)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                )?;
                for ch in chapters {
                    let content = cached.remove(&ch.url);
                    let is_cached = if content.is_some() { 1i64 } else { 0i64 };
                    stmt.execute(params![
                        book_id,
                        ch.idx,
                        ch.title,
                        ch.url,
                        if ch.is_volume { 1i64 } else { 0i64 },
                        is_cached,
                        content,
                        now
                    ])?;
                }
            }
            // 书的最新章节如果没填，用目录最后一章补上
            if meta.latest_chapter.is_empty() {
                if let Some(last) = chapters.last() {
                    tx.execute(
                        "UPDATE books SET latest_chapter = ?2 WHERE id = ?1 AND latest_chapter = ''",
                        params![book_id, last.title],
                    )?;
                }
            }
        }
        tx.commit()?;
        Ok(book_id)
    }

    /// 换源：把书架中的书切到另一个书源，替换详情信息与目录，并清空旧书源的章节缓存。
    /// 阅读进度按“正文章节序号”近似保留（新源章节数不足时落到最后一章），章内位置归零。
    pub fn switch_book_source(
        &self,
        book_id: i64,
        source_id: i64,
        meta: &BookMeta,
        chapters: &[NewChapter],
    ) -> SqlResult<()> {
        let mut conn = self.conn.lock().expect("db mutex poisoned");
        let tx = conn.transaction()?;
        let now = now_ms();
        let old_idx: i64 = tx.query_row(
            "SELECT read_chapter_index FROM books WHERE id = ?1",
            params![book_id],
            |row| row.get(0),
        )?;
        // 旧书当前读到的是第几个正文（跳过分卷）
        let ordinal: i64 = tx.query_row(
            "SELECT COUNT(*) FROM chapters WHERE book_id = ?1 AND is_volume = 0 AND idx < ?2",
            params![book_id, old_idx],
            |row| row.get(0),
        )?;
        let real: Vec<&NewChapter> = chapters.iter().filter(|c| !c.is_volume).collect();
        let new_idx = if real.is_empty() {
            0
        } else {
            let pos = (ordinal.max(0) as usize).min(real.len() - 1);
            real[pos].idx
        };
        let latest = if meta.latest_chapter.trim().is_empty() {
            chapters
                .last()
                .map(|c| c.title.clone())
                .unwrap_or_default()
        } else {
            meta.latest_chapter.clone()
        };
        tx.execute(
            "UPDATE books SET name = ?2, author = ?3, cover_url = ?4, intro = ?5, kind = ?6,
                    book_url = ?7, source_id = ?8, latest_chapter = ?9,
                    read_chapter_index = ?10, read_position = 0, updated_at = ?11
             WHERE id = ?1",
            params![
                book_id,
                meta.name,
                meta.author,
                meta.cover_url,
                meta.intro,
                meta.kind,
                meta.book_url,
                source_id,
                latest,
                new_idx,
                now
            ],
        )?;
        tx.execute("DELETE FROM chapters WHERE book_id = ?1", params![book_id])?;
        if !chapters.is_empty() {
            let mut stmt = tx.prepare(
                "INSERT INTO chapters (book_id, idx, title, url, is_volume, cached, content, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, 0, NULL, ?6)",
            )?;
            for ch in chapters {
                stmt.execute(params![
                    book_id,
                    ch.idx,
                    ch.title,
                    ch.url,
                    if ch.is_volume { 1i64 } else { 0i64 },
                    now
                ])?;
            }
        }
        tx.commit()
    }

    pub fn get_book_detail(&self, book_id: i64) -> SqlResult<Option<BookDetailRow>> {
        let conn = self.conn.lock().expect("db mutex poisoned");
        conn.query_row(
            "SELECT b.id, b.name, b.author, b.cover_url, b.intro, b.kind, b.book_url,
                    b.source_id, COALESCE(s.name, ''), b.latest_chapter,
                    b.read_chapter_index, b.read_position, b.updated_at
             FROM books b LEFT JOIN book_sources s ON s.id = b.source_id
             WHERE b.id = ?1",
            params![book_id],
            |row| {
                Ok(BookDetailRow {
                    id: row.get(0)?,
                    name: row.get(1)?,
                    author: row.get(2)?,
                    cover_url: row.get(3)?,
                    intro: row.get(4)?,
                    kind: row.get(5)?,
                    book_url: row.get(6)?,
                    source_id: row.get(7)?,
                    source_name: row.get(8)?,
                    latest_chapter: row.get(9)?,
                    read_chapter_index: row.get(10)?,
                    read_position: row.get(11)?,
                    updated_at: row.get(12)?,
                })
            },
        )
        .optional()
    }

    pub fn list_chapters(&self, book_id: i64) -> SqlResult<Vec<ChapterSummary>> {
        let conn = self.conn.lock().expect("db mutex poisoned");
        let mut stmt = conn.prepare(
            "SELECT idx, title, url, is_volume, cached FROM chapters
             WHERE book_id = ?1 ORDER BY idx ASC",
        )?;
        let rows = stmt.query_map(params![book_id], |row| {
            Ok(ChapterSummary {
                idx: row.get(0)?,
                title: row.get(1)?,
                url: row.get(2)?,
                is_volume: row.get::<_, i64>(3)? != 0,
                cached: row.get::<_, i64>(4)? != 0,
            })
        })?;
        rows.collect()
    }

    pub fn get_chapter(&self, book_id: i64, idx: i64) -> SqlResult<Option<ChapterRow>> {
        let conn = self.conn.lock().expect("db mutex poisoned");
        conn.query_row(
            "SELECT idx, title, url, cached, content FROM chapters
             WHERE book_id = ?1 AND idx = ?2",
            params![book_id, idx],
            |row| {
                Ok(ChapterRow {
                    idx: row.get(0)?,
                    title: row.get(1)?,
                    url: row.get(2)?,
                    cached: row.get::<_, i64>(3)? != 0,
                    content: row.get(4)?,
                })
            },
        )
        .optional()
    }

    pub fn save_chapter_content(&self, book_id: i64, idx: i64, content: &str) -> SqlResult<bool> {
        let conn = self.conn.lock().expect("db mutex poisoned");
        let rows = conn.execute(
            "UPDATE chapters SET content = ?3, cached = 1, updated_at = ?4
             WHERE book_id = ?1 AND idx = ?2",
            params![book_id, idx, content, now_ms()],
        )?;
        Ok(rows > 0)
    }

    pub fn update_read_progress(
        &self,
        book_id: i64,
        chapter_idx: i64,
        position: i64,
    ) -> SqlResult<bool> {
        let conn = self.conn.lock().expect("db mutex poisoned");
        let rows = conn.execute(
            "UPDATE books SET read_chapter_index = ?2, read_position = ?3, updated_at = ?4 WHERE id = ?1",
            params![book_id, chapter_idx, position, now_ms()],
        )?;
        Ok(rows > 0)
    }

    pub fn delete_book(&self, book_id: i64) -> SqlResult<bool> {
        let conn = self.conn.lock().expect("db mutex poisoned");
        let rows = conn.execute("DELETE FROM books WHERE id = ?1", params![book_id])?;
        Ok(rows > 0)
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
    fn switch_source_replaces_toc_and_keeps_progress_ordinal() {
        let db = Db::open_in_memory().unwrap();
        {
            let conn = db.conn.lock().unwrap();
            for (id, name) in [(1i64, "源A"), (2, "源B")] {
                conn.execute(
                    "INSERT INTO book_sources (id, name, url, raw_json, created_at, updated_at)
                     VALUES (?1, ?2, ?3, '{}', 0, 0)",
                    params![id, name, format!("http://source/{id}")],
                )
                .unwrap();
            }
        }
        let meta1 = BookMeta {
            name: "旧书".into(),
            author: "作者".into(),
            book_url: "http://a/1".into(),
            latest_chapter: "旧最新".into(),
            ..Default::default()
        };
        let chapters1 = vec![
            NewChapter { idx: 0, title: "卷一".into(), url: "u0".into(), is_volume: true },
            NewChapter { idx: 1, title: "第一章".into(), url: "u1".into(), is_volume: false },
            NewChapter { idx: 2, title: "第二章".into(), url: "u2".into(), is_volume: false },
            NewChapter { idx: 3, title: "第三章".into(), url: "u3".into(), is_volume: false },
        ];
        let id = db.save_book(1, &meta1, &chapters1).unwrap();
        db.save_chapter_content(id, 3, "旧源缓存").unwrap();
        assert!(db.update_read_progress(id, 3, 120).unwrap());

        let meta2 = BookMeta {
            name: "新书".into(),
            author: "新作者".into(),
            cover_url: "http://b/cover".into(),
            intro: "新简介".into(),
            kind: "玄幻".into(),
            book_url: "http://b/1".into(),
            latest_chapter: "新最新".into(),
        };
        let chapters2 = vec![
            NewChapter { idx: 0, title: "新1".into(), url: "n0".into(), is_volume: false },
            NewChapter { idx: 1, title: "新2".into(), url: "n1".into(), is_volume: false },
            NewChapter { idx: 2, title: "新3".into(), url: "n2".into(), is_volume: false },
        ];
        db.switch_book_source(id, 2, &meta2, &chapters2).unwrap();

        let d = db.get_book_detail(id).unwrap().unwrap();
        assert_eq!(d.name, "新书");
        assert_eq!(d.author, "新作者");
        assert_eq!(d.source_id, Some(2));
        assert_eq!(d.book_url, "http://b/1");
        assert_eq!(d.latest_chapter, "新最新");
        // 旧书读到第三章（第三个正文章节），换源后对应新源第三个正文章节
        assert_eq!(d.read_chapter_index, 2);
        assert_eq!(d.read_position, 0);

        let list = db.list_chapters(id).unwrap();
        assert_eq!(list.len(), 3);
        assert!(list.iter().all(|c| !c.cached));
        assert_eq!(list[2].title, "新3");
        assert_eq!(list[2].idx, 2);
    }

    #[test]
    fn empty_lists_on_fresh_database() {
        let db = Db::open_in_memory().unwrap();
        assert!(db.list_book_sources().unwrap().is_empty());
        assert!(db.list_books().unwrap().is_empty());
    }
}