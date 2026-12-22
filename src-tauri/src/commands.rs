use crate::db::{BookSourceSummary, BookSummary, Db};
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