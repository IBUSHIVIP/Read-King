mod commands;
mod db;
mod engine;
mod source;
mod storage;

use commands::AppState;
use db::Db;
use std::sync::Arc;
use tauri::Manager;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            let data_dir = storage::clean_path(app.path().app_data_dir()?);
            std::fs::create_dir_all(&data_dir)?;
            // 首次以安装版启动时，把旧版本留在 %APPDATA% 的数据库迁移到安装目录的 data 文件夹。
            storage::migrate_legacy_data(&data_dir);
            let db_path = data_dir.join("readking.db");
            let db = Db::open(&db_path)?;
            app.manage(AppState { db: Arc::new(db) });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::app_info,
            commands::list_book_sources,
            commands::list_books,
            commands::get_setting,
            commands::set_setting,
            commands::import_book_sources,
            commands::set_book_source_enabled,
            commands::delete_book_source,
            commands::search_book,
            commands::fetch_book_detail,
            commands::add_to_shelf,
            commands::refresh_book,
            commands::switch_book_source,
            commands::get_book_detail,
            commands::list_chapters,
            commands::get_chapter_content,
            commands::update_read_progress,
            commands::delete_book,
            commands::check_update,
            commands::install_update,
            commands::take_update_result,
            commands::set_window_theme,
            commands::get_autostart,
            commands::set_autostart,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}