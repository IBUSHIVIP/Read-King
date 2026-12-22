use crate::db::{
    BookDetailRow, BookMeta, BookSourceSummary, BookSummary, ChapterRow, ChapterSummary, Db,
    ImportOutcome, NewChapter,
};
use crate::engine::{self, BookInfo, SearchBook, TocChapter};
use crate::source::parse_sources;
use serde::Serialize;
use std::sync::Arc;
use tauri::{AppHandle, Manager, State};

/// 共享应用状态：目前只有数据库句柄。
pub struct AppState {
    pub db: Arc<Db>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppInfo {
    pub name: String,
    pub version: String,
    pub data_dir: String,
    pub db_path: String,
    pub schema_version: i64,
}

fn db_err(err: impl std::fmt::Display) -> String {
    format!("数据库错误: {err}")
}

#[tauri::command]
pub fn app_info(app: AppHandle, state: State<'_, AppState>) -> Result<AppInfo, String> {
    let data_dir = app
        .path()
        .app_data_dir()
        .map(|p| p.to_string_lossy().to_string())
        .unwrap_or_default();
    let schema_version = state.db.schema_version().map_err(db_err)?;
    Ok(AppInfo {
        name: "Read King".to_string(),
        version: app.package_info().version.to_string(),
        data_dir,
        db_path: state.db.path.to_string_lossy().to_string(),
        schema_version,
    })
}

#[tauri::command]
pub fn list_book_sources(state: State<'_, AppState>) -> Result<Vec<BookSourceSummary>, String> {
    state.db.list_book_sources().map_err(db_err)
}

#[tauri::command]
pub fn list_books(state: State<'_, AppState>) -> Result<Vec<BookSummary>, String> {
    state.db.list_books().map_err(db_err)
}

#[tauri::command]
pub fn get_setting(state: State<'_, AppState>, key: String) -> Result<Option<String>, String> {
    state.db.get_setting(&key).map_err(db_err)
}

#[tauri::command]
pub fn set_setting(state: State<'_, AppState>, key: String, value: String) -> Result<(), String> {
    state.db.set_setting(&key, &value).map_err(db_err)
}

// ---------------------------------------------------------------------------
// 书源导入与管理
// ---------------------------------------------------------------------------

/// 导入 Legado 书源 JSON 文本（数组 / 单对象 / `{"bookSources":[...]}`）。
#[tauri::command]
pub fn import_book_sources(
    state: State<'_, AppState>,
    text: String,
) -> Result<ImportOutcome, String> {
    let report = parse_sources(&text)?;
    state
        .db
        .import_book_sources(&report.sources, report.invalid)
        .map_err(db_err)
}

#[tauri::command]
pub fn set_book_source_enabled(
    state: State<'_, AppState>,
    id: i64,
    enabled: bool,
) -> Result<bool, String> {
    state.db.set_book_source_enabled(id, enabled).map_err(db_err)
}

#[tauri::command]
pub fn delete_book_source(state: State<'_, AppState>, id: i64) -> Result<bool, String> {
    state.db.delete_book_source(id).map_err(db_err)
}

// ---------------------------------------------------------------------------
// 书源链路：搜索 / 详情 / 加入书架
// ---------------------------------------------------------------------------

#[tauri::command(async)]
pub fn search_book(
    state: State<'_, AppState>,
    source_id: i64,
    keyword: String,
) -> Result<Vec<SearchBook>, String> {
    let keyword = keyword.trim();
    if keyword.is_empty() {
        return Ok(Vec::new());
    }
    let source = state
        .db
        .get_book_source(source_id)
        .map_err(db_err)?
        .ok_or_else(|| "书源不存在或已被删除".to_string())?;
    engine::search(&source, keyword)
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoteBookDetail {
    pub info: BookInfo,
    pub chapters: Vec<TocChapter>,
}

/// 在线拉取书籍详情 + 目录（不写入书架）。
#[tauri::command(async)]
pub fn fetch_book_detail(
    state: State<'_, AppState>,
    source_id: i64,
    book_url: String,
) -> Result<RemoteBookDetail, String> {
    let source = state
        .db
        .get_book_source(source_id)
        .map_err(db_err)?
        .ok_or_else(|| "书源不存在或已被删除".to_string())?;
    let info = engine::book_info(&source, &book_url)?;
    let chapters = engine::toc(&source, &info.toc_url)?;
    Ok(RemoteBookDetail { info, chapters })
}

fn to_new_chapters(chapters: &[TocChapter]) -> Vec<NewChapter> {
    chapters
        .iter()
        .enumerate()
        .map(|(i, c)| NewChapter {
            idx: i as i64,
            title: c.title.clone(),
            url: c.url.clone(),
            is_volume: c.is_volume,
        })
        .collect()
}

fn prefer(new: String, old: &str) -> String {
    if new.trim().is_empty() {
        old.to_string()
    } else {
        new
    }
}

/// 把在线书籍保存到书架（已存在则刷新信息与目录，保留阅读进度与已缓存章节）。
/// `name` / `author` 来自搜索结果，当书源的详情规则没写书名/作者规则时作为兜底。
#[tauri::command(async)]
pub fn add_to_shelf(
    state: State<'_, AppState>,
    source_id: i64,
    book_url: String,
    name: Option<String>,
    author: Option<String>,
) -> Result<i64, String> {
    let source = state
        .db
        .get_book_source(source_id)
        .map_err(db_err)?
        .ok_or_else(|| "书源不存在或已被删除".to_string())?;
    let info = engine::book_info(&source, &book_url)?;
    let final_name = prefer(info.name.clone(), name.as_deref().unwrap_or(""));
    if final_name.trim().is_empty() {
        return Err("书籍详情解析失败：书名为空，书源规则可能已失效".to_string());
    }
    let chapters = engine::toc(&source, &info.toc_url)?;
    let list = to_new_chapters(&chapters);
    let BookInfo {
        author: info_author,
        cover_url,
        intro,
        kind,
        latest_chapter,
        book_url: final_url,
        ..
    } = info;
    let meta = BookMeta {
        name: final_name,
        author: prefer(info_author, author.as_deref().unwrap_or("")),
        cover_url,
        intro,
        kind,
        book_url: final_url,
        latest_chapter,
    };
    state.db.save_book(source_id, &meta, &list).map_err(db_err)
}

/// 刷新书架中某本书的详情与目录。
#[tauri::command(async)]
pub fn refresh_book(state: State<'_, AppState>, book_id: i64) -> Result<BookDetailRow, String> {
    let detail = state
        .db
        .get_book_detail(book_id)
        .map_err(db_err)?
        .ok_or_else(|| "书籍不存在".to_string())?;
    let source_id = detail
        .source_id
        .ok_or_else(|| "这本书没有关联书源，无法刷新".to_string())?;
    let source = state
        .db
        .get_book_source(source_id)
        .map_err(db_err)?
        .ok_or_else(|| "书源不存在或已被删除".to_string())?;
    let info = engine::book_info(&source, &detail.book_url)?;
    let chapters = engine::toc(&source, &info.toc_url)?;
    let list = to_new_chapters(&chapters);
    let meta = BookMeta {
        name: prefer(info.name, &detail.name),
        author: prefer(info.author, &detail.author),
        cover_url: prefer(info.cover_url, &detail.cover_url),
        intro: prefer(info.intro, &detail.intro),
        kind: prefer(info.kind, &detail.kind),
        book_url: detail.book_url.clone(),
        latest_chapter: prefer(info.latest_chapter, &detail.latest_chapter),
    };
    state
        .db
        .save_book(source_id, &meta, &list)
        .map_err(db_err)?;
    state
        .db
        .get_book_detail(book_id)
        .map_err(db_err)?
        .ok_or_else(|| "书籍不存在".to_string())
}

fn first_non_empty(parts: &[&str]) -> String {
    for p in parts {
        if !p.trim().is_empty() {
            return p.to_string();
        }
    }
    String::new()
}

/// 换源：把书架里的某本书切换到另一个书源（重新解析详情与目录；失败时不改动原数据）。
#[allow(clippy::too_many_arguments)]
#[tauri::command(async)]
pub fn switch_book_source(
    state: State<'_, AppState>,
    book_id: i64,
    source_id: i64,
    book_url: String,
    name: Option<String>,
    author: Option<String>,
    cover_url: Option<String>,
    intro: Option<String>,
    kind: Option<String>,
    latest_chapter: Option<String>,
) -> Result<BookDetailRow, String> {
    let detail = state
        .db
        .get_book_detail(book_id)
        .map_err(db_err)?
        .ok_or_else(|| "书籍不存在".to_string())?;
    let source = state
        .db
        .get_book_source(source_id)
        .map_err(db_err)?
        .ok_or_else(|| "书源不存在或已被删除".to_string())?;
    let info = engine::book_info(&source, &book_url)?;
    let final_name = first_non_empty(&[
        info.name.as_str(),
        name.as_deref().unwrap_or(""),
        detail.name.as_str(),
    ]);
    if final_name.trim().is_empty() {
        return Err("书籍详情解析失败：书名为空，书源规则可能已失效".to_string());
    }
    let chapters = engine::toc(&source, &info.toc_url)?;
    if chapters.is_empty() {
        return Err("新书源目录为空（目录规则可能已失效），未切换".to_string());
    }
    let list = to_new_chapters(&chapters);
    let meta = BookMeta {
        name: final_name,
        author: first_non_empty(&[
            info.author.as_str(),
            author.as_deref().unwrap_or(""),
            detail.author.as_str(),
        ]),
        cover_url: first_non_empty(&[
            info.cover_url.as_str(),
            cover_url.as_deref().unwrap_or(""),
            detail.cover_url.as_str(),
        ]),
        intro: first_non_empty(&[
            info.intro.as_str(),
            intro.as_deref().unwrap_or(""),
            detail.intro.as_str(),
        ]),
        kind: first_non_empty(&[
            info.kind.as_str(),
            kind.as_deref().unwrap_or(""),
            detail.kind.as_str(),
        ]),
        book_url: if info.book_url.trim().is_empty() {
            detail.book_url.clone()
        } else {
            info.book_url
        },
        latest_chapter: first_non_empty(&[
            info.latest_chapter.as_str(),
            latest_chapter.as_deref().unwrap_or(""),
            detail.latest_chapter.as_str(),
        ]),
    };
    state
        .db
        .switch_book_source(book_id, source_id, &meta, &list)
        .map_err(db_err)?;
    state
        .db
        .get_book_detail(book_id)
        .map_err(db_err)?
        .ok_or_else(|| "书籍不存在".to_string())
}

// ---------------------------------------------------------------------------
// 书架 / 目录 / 正文 / 进度
// ---------------------------------------------------------------------------

#[tauri::command]
pub fn get_book_detail(
    state: State<'_, AppState>,
    book_id: i64,
) -> Result<Option<BookDetailRow>, String> {
    state.db.get_book_detail(book_id).map_err(db_err)
}

#[tauri::command]
pub fn list_chapters(
    state: State<'_, AppState>,
    book_id: i64,
) -> Result<Vec<ChapterSummary>, String> {
    state.db.list_chapters(book_id).map_err(db_err)
}

/// 读取章节正文：已缓存直接返回；否则按书源规则在线抓取并写入缓存。
#[tauri::command(async)]
pub fn get_chapter_content(
    state: State<'_, AppState>,
    book_id: i64,
    idx: i64,
) -> Result<ChapterRow, String> {
    let db = &state.db;
    let row = db
        .get_chapter(book_id, idx)
        .map_err(db_err)?
        .ok_or_else(|| "章节不存在，请刷新目录后重试".to_string())?;
    if row.cached {
        if let Some(content) = &row.content {
            if !content.trim().is_empty() {
                return Ok(row);
            }
        }
    }
    let detail = db
        .get_book_detail(book_id)
        .map_err(db_err)?
        .ok_or_else(|| "书籍不存在".to_string())?;
    let source_id = detail
        .source_id
        .ok_or_else(|| "这本书没有关联书源，无法加载正文".to_string())?;
    let source = db
        .get_book_source(source_id)
        .map_err(db_err)?
        .ok_or_else(|| "书源不存在或已被删除".to_string())?;
    let content = engine::chapter_content(&source, &row.url)?;
    db.save_chapter_content(book_id, idx, &content)
        .map_err(db_err)?;
    let mut row = row;
    row.cached = true;
    row.content = Some(content);
    Ok(row)
}

#[tauri::command]
pub fn update_read_progress(
    state: State<'_, AppState>,
    book_id: i64,
    chapter_index: i64,
    position: i64,
) -> Result<bool, String> {
    state
        .db
        .update_read_progress(book_id, chapter_index, position.max(0))
        .map_err(db_err)
}

#[tauri::command]
pub fn delete_book(state: State<'_, AppState>, book_id: i64) -> Result<bool, String> {
    state.db.delete_book(book_id).map_err(db_err)
}