use crate::db::{
    BookDetailRow, BookMeta, BookSourceSummary, BookSummary, ChapterRow, ChapterSummary, Db,
    ImportOutcome, NewChapter,
};
use crate::engine::{self, BookInfo, SearchBook, TocChapter};
use crate::source::parse_sources;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fs::File;
use std::io::{Read, Write};
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager, State, Theme};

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
    pub build_commit: String,
    pub exe_path: String,
}

fn db_err(err: impl std::fmt::Display) -> String {
    format!("数据库错误: {err}")
}

#[tauri::command]
pub fn app_info(app: AppHandle, state: State<'_, AppState>) -> Result<AppInfo, String> {
    let data_dir = app
        .path()
        .app_data_dir()
        .map(|path| crate::storage::clean_path(path).to_string_lossy().to_string())
        .unwrap_or_default();
    let schema_version = state.db.schema_version().map_err(db_err)?;
    Ok(AppInfo {
        name: "Read King".to_string(),
        version: app.package_info().version.to_string(),
        data_dir,
        db_path: state.db.path.to_string_lossy().to_string(),
        schema_version,
        build_commit: BUILD_COMMIT.to_string(),
        exe_path: std::env::current_exe()
            .map(|p| p.to_string_lossy().to_string())
            .unwrap_or_default(),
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
// 开机自启动（与安装器共用 HKCU Run 下的 "Read King" 值）
// ---------------------------------------------------------------------------

const AUTOSTART_RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const AUTOSTART_VALUE_NAME: &str = "Read King";

/// 读取当前用户是否已开启开机自启动。
#[tauri::command]
pub fn get_autostart() -> Result<bool, String> {
    #[cfg(windows)]
    {
        use winreg::enums::{HKEY_CURRENT_USER, KEY_READ};
        use winreg::RegKey;
        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        let run = match hkcu.open_subkey_with_flags(AUTOSTART_RUN_KEY, KEY_READ) {
            Ok(key) => key,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(false),
            Err(err) => return Err(format!("读取开机自启动设置失败：{err}")),
        };
        match run.get_value::<String, _>(AUTOSTART_VALUE_NAME) {
            Ok(value) => Ok(!value.trim().is_empty()),
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(false),
            Err(err) => Err(format!("读取开机自启动设置失败：{err}")),
        }
    }
    #[cfg(not(windows))]
    {
        Ok(false)
    }
}

/// 开启或关闭当前用户的开机自启动（写入 HKCU Run，指向当前正在运行的程序路径）。
#[tauri::command]
pub fn set_autostart(enabled: bool) -> Result<bool, String> {
    #[cfg(windows)]
    {
        use winreg::enums::{HKEY_CURRENT_USER, KEY_READ, KEY_SET_VALUE};
        use winreg::RegKey;
        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        if enabled {
            let exe = std::env::current_exe()
                .map_err(|e| format!("获取程序路径失败：{e}"))?;
            let command = format!("\"{}\"", exe.to_string_lossy());
            let run = hkcu
                .open_subkey_with_flags(AUTOSTART_RUN_KEY, KEY_READ | KEY_SET_VALUE)
                .or_else(|_| hkcu.create_subkey(AUTOSTART_RUN_KEY).map(|(key, _)| key))
                .map_err(|e| format!("写入开机自启动设置失败：{e}"))?;
            run.set_value(AUTOSTART_VALUE_NAME, &command)
                .map_err(|e| format!("写入开机自启动设置失败：{e}"))?;
            Ok(true)
        } else {
            let run = match hkcu.open_subkey_with_flags(AUTOSTART_RUN_KEY, KEY_READ | KEY_SET_VALUE) {
                Ok(key) => key,
                Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(false),
                Err(err) => return Err(format!("读取开机自启动设置失败：{err}")),
            };
            match run.delete_value(AUTOSTART_VALUE_NAME) {
                Ok(()) => Ok(false),
                Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(false),
                Err(err) => Err(format!("关闭开机自启动失败：{err}")),
            }
        }
    }
    #[cfg(not(windows))]
    {
        let _ = enabled;
        Err("开机自启动目前仅支持 Windows".to_string())
    }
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

// ---------------------------------------------------------------------------
// 应用内更新 / 窗口标题栏主题
// ---------------------------------------------------------------------------

const RELEASE_MANIFEST_URL: &str =
    "https://github.com/IBUSHIVIP/Read-King/releases/download/latest/latest.json";
const BUILD_COMMIT: &str = env!("READKING_BUILD_COMMIT");

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RemoteManifest {
    #[serde(default)]
    version: String,
    #[serde(default)]
    commit: String,
    #[serde(default)]
    published_at: String,
    #[serde(default)]
    installer_url: String,
    #[serde(default)]
    installer_size: u64,
    #[serde(default)]
    installer_sha256: String,
    #[serde(default)]
    notes: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateInfo {
    pub available: bool,
    pub current_version: String,
    pub current_commit: String,
    pub latest_version: String,
    pub latest_commit: String,
    pub published_at: String,
    pub notes: String,
    pub download_url: String,
    pub size: u64,
    pub sha256: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct UpdateProgress {
    downloaded: u64,
    total: u64,
    percent: u32,
}

/// 读取 GitHub Release 里的 latest.json，与本机编译时写入的 Git 提交号比较。
#[tauri::command(async)]
pub fn check_update(app: AppHandle) -> Result<UpdateInfo, String> {
    let client = reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(20))
        .user_agent("ReadKing-Updater")
        .build()
        .map_err(|e| format!("初始化更新客户端失败：{e}"))?;
    let resp = client
        .get(RELEASE_MANIFEST_URL)
        .header("Cache-Control", "no-cache")
        .header("Pragma", "no-cache")
        .send()
        .map_err(|e| format!("无法连接 GitHub 更新服务：{e}"))?;
    if !resp.status().is_success() {
        return Err(format!(
            "获取更新信息失败（HTTP {}）",
            resp.status().as_u16()
        ));
    }
    let text = resp
        .text()
        .map_err(|e| format!("读取更新清单失败：{e}"))?;
    let manifest: RemoteManifest =
        serde_json::from_str(&text).map_err(|e| format!("更新清单格式错误：{e}"))?;
    if manifest.commit.trim().is_empty() || manifest.installer_url.trim().is_empty() {
        return Err("更新清单缺少安装包信息，请到 GitHub Releases 手动下载最新安装包".to_string());
    }
    let current_version = app.package_info().version.to_string();
    let current_commit = BUILD_COMMIT.to_string();
    let version_changed =
        !manifest.version.trim().is_empty() && manifest.version.trim() != current_version;
    let available = manifest.commit != current_commit || version_changed;
    Ok(UpdateInfo {
        available,
        current_version,
        current_commit,
        latest_version: if manifest.version.trim().is_empty() {
            "开发预览版".to_string()
        } else {
            manifest.version
        },
        latest_commit: manifest.commit,
        published_at: manifest.published_at,
        notes: manifest.notes,
        download_url: manifest.installer_url,
        size: manifest.installer_size,
        sha256: manifest.installer_sha256,
    })
}

fn sha256_file(path: &Path) -> Result<String, String> {
    let mut file = File::open(path).map_err(|e| format!("读取更新文件失败：{e}"))?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    loop {
        let n = file
            .read(&mut buf)
            .map_err(|e| format!("读取更新文件失败：{e}"))?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(format!("{:x}", hasher.finalize()))
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateResult {
    pub status: String,
    pub message: String,
}

/// 读取并清除上一次更新 helper 留在安装目录 `data` 文件夹中的结果（成功或失败），供启动时提示。
#[tauri::command]
pub fn take_update_result(app: AppHandle) -> Result<Option<UpdateResult>, String> {
    let data_dir = match app.path().app_data_dir() {
        Ok(path) => crate::storage::clean_path(path),
        Err(_) => return Ok(None),
    };
    let path = data_dir.join("update_result.json");
    let meta = match std::fs::metadata(&path) {
        Ok(meta) => meta,
        Err(_) => return Ok(None),
    };
    let fresh = meta
        .modified()
        .ok()
        .and_then(|time| time.elapsed().ok())
        .map(|elapsed| elapsed.as_secs() <= 3600)
        .unwrap_or(false);
    let text = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(_) => return Ok(None),
    };
    let _ = std::fs::remove_file(&path);
    if !fresh {
        return Ok(None);
    }
    let trimmed = text.trim_start_matches('\u{feff}').trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    serde_json::from_str::<UpdateResult>(trimmed)
        .map(Some)
        .map_err(|err| format!("读取更新结果失败：{err}"))
}

const UPDATE_HELPER_SCRIPT: &str = r#"param([int]$OldPid, [string]$InstallerPath, [string]$InstallDir, [string]$TargetExe, [string]$ResultPath)
$ErrorActionPreference = 'Stop'

function Write-Result([string]$status, [string]$message) {
  try {
    $payload = @{ status = $status; message = $message } | ConvertTo-Json -Compress
    $utf8 = New-Object System.Text.UTF8Encoding($false)
    [System.IO.File]::WriteAllText($ResultPath, $payload, $utf8)
  } catch {}
}

function Start-OldApp {
  try {
    if (Test-Path -LiteralPath $TargetExe -PathType Leaf) {
      Start-Process -FilePath $TargetExe -WorkingDirectory $InstallDir -ErrorAction SilentlyContinue
    }
  } catch {}
}

# 1. 等待旧进程完全退出，避免安装程序覆盖文件时仍被占用。
$exited = $false
for ($i = 0; $i -lt 120; $i++) {
  if (-not (Get-Process -Id $OldPid -ErrorAction SilentlyContinue)) { $exited = $true; break }
  Start-Sleep -Milliseconds 250
}
if (-not $exited) {
  Write-Result 'failed' '旧版本进程未在 30 秒内退出，更新已取消，请关闭软件后重试'
  Remove-Item -LiteralPath $PSCommandPath -Force -ErrorAction SilentlyContinue
  exit 1
}
Start-Sleep -Milliseconds 800

if (-not (Test-Path -LiteralPath $InstallerPath -PathType Leaf)) {
  Write-Result 'failed' '更新安装包已被移除，更新已取消，请重新检查更新'
  Start-OldApp
  Remove-Item -LiteralPath $PSCommandPath -Force -ErrorAction SilentlyContinue
  exit 1
}

# 2. 静默运行官方 NSIS 安装包并覆盖原安装目录。
#    /D= 必须是最后一个参数且不能加引号（路径中可以有空格），这是 NSIS 的硬性要求。
$psi = New-Object System.Diagnostics.ProcessStartInfo
$psi.FileName = $InstallerPath
$psi.Arguments = "/S /UPDATE /D=$InstallDir"
$psi.UseShellExecute = $false
$psi.CreateNoWindow = $true
$installer = $null
try {
  $installer = [System.Diagnostics.Process]::Start($psi)
} catch {
  Write-Result 'failed' ('启动更新安装包失败：' + $_.Exception.Message)
  Start-OldApp
  Remove-Item -LiteralPath $PSCommandPath -Force -ErrorAction SilentlyContinue
  exit 1
}
if (-not $installer.WaitForExit(180000)) {
  try { $installer.Kill() } catch {}
  Write-Result 'failed' '更新安装超时，请关闭软件后重新检查更新'
  Start-OldApp
  Remove-Item -LiteralPath $PSCommandPath -Force -ErrorAction SilentlyContinue
  exit 1
}
$exitCode = $installer.ExitCode
if ($exitCode -ne 0) {
  Write-Result 'failed' ('更新安装失败（退出码 ' + $exitCode + '），请稍后重试或到 GitHub 下载安装包手动安装')
  Start-OldApp
  Remove-Item -LiteralPath $PSCommandPath -Force -ErrorAction SilentlyContinue
  exit 1
}
if (-not (Test-Path -LiteralPath $TargetExe -PathType Leaf)) {
  Write-Result 'failed' '更新安装完成但未找到新版本程序文件，请到 GitHub 下载安装包重新安装'
  Remove-Item -LiteralPath $PSCommandPath -Force -ErrorAction SilentlyContinue
  exit 1
}

# 3. 记录更新结果、清理下载的安装包与脚本，然后启动新版本。
Write-Result 'success' '已更新到最新版本'
Remove-Item -LiteralPath $InstallerPath -Force -ErrorAction SilentlyContinue
$updatesDir = Split-Path -Parent $InstallerPath
try {
  if ((Test-Path -LiteralPath $updatesDir) -and -not (Get-ChildItem -LiteralPath $updatesDir -Force -ErrorAction SilentlyContinue)) {
    Remove-Item -LiteralPath $updatesDir -Force -ErrorAction SilentlyContinue
  }
} catch {}
Remove-Item -LiteralPath $PSCommandPath -Force -ErrorAction SilentlyContinue
Start-Process -FilePath $TargetExe -WorkingDirectory $InstallDir
"#;

/// 下载最新安装包到安装目录的 `data\updates`，校验后在退出时静默覆盖原安装目录并重启。
#[tauri::command(async)]
pub fn install_update(
    app: AppHandle,
    url: String,
    sha256: Option<String>,
    size: Option<u64>,
) -> Result<bool, String> {
    if cfg!(debug_assertions) {
        return Err("开发模式下不执行自动更新，请使用 Release 版本".to_string());
    }
    if !url.starts_with("https://github.com/IBUSHIVIP/Read-King/releases/download/") {
        return Err("更新地址不受信任".to_string());
    }
    let current_exe = std::env::current_exe().map_err(|e| format!("获取程序路径失败：{e}"))?;
    let install_dir = current_exe
        .parent()
        .ok_or_else(|| "无法确定软件安装目录".to_string())?;
    let data_dir = app
        .path()
        .app_data_dir()
        .map(crate::storage::clean_path)
        .map_err(|e| format!("无法确定数据目录：{e}"))?;
    let updates_dir = data_dir.join("updates");
    std::fs::create_dir_all(&updates_dir)
        .map_err(|e| format!("无法创建更新目录（{}）：{e}", updates_dir.display()))?;

    // 只接受纯文件名，防止更新地址中的路径片段影响写入位置。
    let raw_name = url
        .rsplit('/')
        .next()
        .unwrap_or("")
        .split('?')
        .next()
        .unwrap_or("");
    let installer_name = if raw_name.len() > 4
        && raw_name.to_ascii_lowercase().ends_with(".exe")
        && raw_name
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '.' | '-' | '_'))
    {
        raw_name.to_string()
    } else {
        "Read.King.setup.exe".to_string()
    };
    let update_path = updates_dir.join(&installer_name);
    let _ = std::fs::remove_file(&update_path);

    let client = reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(300))
        .user_agent("ReadKing-Updater")
        .build()
        .map_err(|e| format!("初始化下载客户端失败：{e}"))?;
    let mut resp = client
        .get(&url)
        .send()
        .map_err(|e| format!("下载更新失败：{e}"))?;
    if !resp.status().is_success() {
        return Err(format!("下载更新失败（HTTP {}）", resp.status().as_u16()));
    }
    let total = size
        .filter(|v| *v > 0)
        .unwrap_or_else(|| resp.content_length().unwrap_or(0));
    let mut file = File::create(&update_path).map_err(|e| {
        format!(
            "无法写入更新安装包（{}）：{e}。请确认软件安装目录可写后重试",
            update_path.display()
        )
    })?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    let mut downloaded: u64 = 0;
    let mut last_emit = Instant::now();
    loop {
        let n = resp
            .read(&mut buf)
            .map_err(|e| format!("下载更新中断：{e}"))?;
        if n == 0 {
            break;
        }
        file.write_all(&buf[..n])
            .map_err(|e| format!("写入更新文件失败：{e}"))?;
        hasher.update(&buf[..n]);
        downloaded += n as u64;
        if last_emit.elapsed() >= Duration::from_millis(120) {
            last_emit = Instant::now();
            let percent = if total > 0 {
                ((downloaded.min(total) * 100) / total) as u32
            } else {
                0
            };
            let _ = app.emit(
                "update-progress",
                UpdateProgress {
                    downloaded,
                    total,
                    percent,
                },
            );
        }
    }
    file.flush().ok();
    drop(file);

    let cleanup = |path: &Path| {
        let _ = std::fs::remove_file(path);
    };
    if downloaded < 1024 * 1024 {
        cleanup(&update_path);
        return Err("下载的更新文件异常（体积过小）".to_string());
    }
    if let Some(expected) = size.filter(|v| *v > 0) {
        if downloaded != expected {
            cleanup(&update_path);
            return Err(format!(
                "更新文件大小不一致（期望 {expected}，实际 {downloaded}）"
            ));
        }
    }
    let actual_hash = match sha256_file(&update_path) {
        Ok(h) => h,
        Err(e) => {
            cleanup(&update_path);
            return Err(e);
        }
    };
    if let Some(expected) = sha256.filter(|s| !s.trim().is_empty()) {
        if !actual_hash.eq_ignore_ascii_case(expected.trim()) {
            cleanup(&update_path);
            return Err("更新文件校验失败（SHA-256 不匹配）".to_string());
        }
    } else if actual_hash != format!("{:x}", hasher.finalize()) {
        cleanup(&update_path);
        return Err("更新文件写入校验失败".to_string());
    }
    let mut header = [0u8; 2];
    if File::open(&update_path)
        .and_then(|mut f| f.read_exact(&mut header))
        .is_err()
        || &header != b"MZ"
    {
        cleanup(&update_path);
        return Err("下载的更新包不是有效的 Windows 安装程序".to_string());
    }

    let helper_path = data_dir.join("readking_update_helper.ps1");
    let result_path = data_dir.join("update_result.json");
    let _ = std::fs::remove_file(&result_path);
    // Windows PowerShell 5.1 会把不带 BOM 的脚本按系统 ANSI 代码页读取，
    // 脚本内的中文提示会因此解析失败；写入时加上 UTF-8 BOM。
    std::fs::write(&helper_path, format!("\u{feff}{UPDATE_HELPER_SCRIPT}"))
        .map_err(|e| format!("写入更新脚本失败：{e}"))?;
    let pid = std::process::id().to_string();
    let mut cmd = std::process::Command::new("powershell.exe");
    cmd.args([
        "-NoProfile",
        "-WindowStyle",
        "Hidden",
        "-ExecutionPolicy",
        "Bypass",
        "-File",
        helper_path.to_string_lossy().as_ref(),
        "-OldPid",
        &pid,
        "-InstallerPath",
        update_path.to_string_lossy().as_ref(),
        "-InstallDir",
        install_dir.to_string_lossy().as_ref(),
        "-TargetExe",
        current_exe.to_string_lossy().as_ref(),
        "-ResultPath",
        result_path.to_string_lossy().as_ref(),
    ]);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
    }
    if let Err(e) = cmd.spawn() {
        cleanup(&update_path);
        cleanup(&helper_path);
        return Err(format!("启动更新程序失败：{e}"));
    }

    let app_handle = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(1800));
        app_handle.exit(0);
    });
    Ok(true)
}

/// Windows 原生标题栏明暗切换的兜底：直接写 DWM 属性并重绘非客户区。
#[cfg(windows)]
fn apply_windows_titlebar(raw_hwnd: isize, dark: bool) {
    use std::ffi::c_void;

    #[link(name = "dwmapi")]
    unsafe extern "system" {
        fn DwmSetWindowAttribute(hwnd: isize, attr: u32, pv: *const c_void, cb: u32) -> i32;
    }
    #[link(name = "user32")]
    unsafe extern "system" {
        fn SendMessageW(hwnd: isize, msg: u32, wparam: usize, lparam: isize) -> isize;
        fn GetActiveWindow() -> isize;
        fn SetWindowPos(
            hwnd: isize,
            after: isize,
            x: i32,
            y: i32,
            cx: i32,
            cy: i32,
            flags: u32,
        ) -> i32;
    }

    let value: i32 = if dark { 1 } else { 0 };
    unsafe {
        // Windows 10 20H1+ / Windows 11 使用 20，旧版本回退到 19。
        let hr = DwmSetWindowAttribute(
            raw_hwnd,
            20,
            &value as *const i32 as *const c_void,
            std::mem::size_of::<i32>() as u32,
        );
        if hr != 0 {
            DwmSetWindowAttribute(
                raw_hwnd,
                19,
                &value as *const i32 as *const c_void,
                std::mem::size_of::<i32>() as u32,
            );
        }
        // 触发标题栏重绘（WM_NCACTIVATE = 0x0086）。
        let active = GetActiveWindow() == raw_hwnd;
        if active {
            SendMessageW(raw_hwnd, 0x0086, 0, 0);
            SendMessageW(raw_hwnd, 0x0086, 1, 0);
        } else {
            SendMessageW(raw_hwnd, 0x0086, 1, 0);
            SendMessageW(raw_hwnd, 0x0086, 0, 0);
        }
        // SWP_NOSIZE | SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED
        SetWindowPos(raw_hwnd, 0, 0, 0, 0, 0, 0x0001 | 0x0002 | 0x0004 | 0x0010 | 0x0020);
    }
}

/// 切换原生窗口标题栏的明暗主题（system 跟随系统）。
#[tauri::command]
pub fn set_window_theme(app: AppHandle, mode: String) -> Result<(), String> {
    let is_system = mode != "dark" && mode != "light";
    let is_dark = mode == "dark";
    let theme = match mode.as_str() {
        "dark" => Some(Theme::Dark),
        "light" => Some(Theme::Light),
        _ => None,
    };
    if let Some(window) = app.get_webview_window("main") {
        window
            .set_theme(theme)
            .map_err(|e| format!("设置窗口主题失败：{e}"))?;
        #[cfg(windows)]
        {
            let hwnd = window
                .hwnd()
                .map_err(|e| format!("获取窗口句柄失败：{e}"))?;
            let raw = hwnd.0 as isize;
            let dark = if is_system {
                // 跟随系统时由当前 WebView 是否处于深色模式推断
                window
                    .theme()
                    .map(|t| matches!(t, Theme::Dark))
                    .unwrap_or(false)
            } else {
                is_dark
            };
            apply_windows_titlebar(raw, dark);
        }
        #[cfg(not(windows))]
        let _ = (is_system, is_dark);
    }
    Ok(())
}