use std::path::{Path, PathBuf};

/// 把 Windows 的 `\\?\C:\...` / `\\?\UNC\server\share` 路径还原成普通路径字符串。
///
/// Tauri 的 `appDirectoriesOverride` 解析相对路径后可能带上 verbatim 前缀；用于文件读写没有问题，
/// 但显示在界面上或传给 PowerShell / NSIS 前需要去掉，避免出现 `\\?\C:\...` 或参数解析异常。
pub fn clean_path(path: PathBuf) -> PathBuf {
    let text = path.to_string_lossy();
    if let Some(rest) = text.strip_prefix(r"\\?\UNC\") {
        return PathBuf::from(format!(r"\\{rest}"));
    }
    if let Some(rest) = text.strip_prefix(r"\\?\") {
        return PathBuf::from(rest);
    }
    path
}

/// 旧版本（v0.1.x）使用的应用标识目录名，数据库默认位于 `%APPDATA%\com.readking.desktop`。
pub const LEGACY_IDENTIFIER: &str = "com.readking.desktop";

const DB_FILES: [&str; 3] = ["readking.db", "readking.db-wal", "readking.db-shm"];

/// 首次以安装版启动时，把旧版本留在 `%APPDATA%` 的数据库迁移到安装目录下的 `data` 文件夹。
///
/// 迁移策略：
/// - 如果新数据目录里已经有 `readking.db`，不做任何覆盖；
/// - 先把旧数据库（含 WAL / SHM）复制成新目录里的 `.migrating` 临时文件，全部成功后再原子改名；
/// - 新数据库就位后才删除旧目录中的数据库文件，并尽量清理旧的应用缓存目录；
/// - 任何一步失败都保留旧数据不动，应用会以空数据库启动，不会导致无法打开软件。
pub fn migrate_legacy_data(data_dir: &Path) {
    let Some(app_data) = env_dir("APPDATA") else {
        return;
    };
    let legacy_dir = app_data.join(LEGACY_IDENTIFIER);
    let legacy_local = env_dir("LOCALAPPDATA").map(|dir| dir.join(LEGACY_IDENTIFIER));
    migrate_from_paths(data_dir, &legacy_dir, legacy_local.as_deref());
}

fn env_dir(name: &str) -> Option<PathBuf> {
    std::env::var_os(name)
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
}

/// 可测试的迁移实现：显式传入旧数据目录与旧本地缓存目录。
pub fn migrate_from_paths(data_dir: &Path, legacy_dir: &Path, legacy_local: Option<&Path>) {
    let new_db = data_dir.join("readking.db");
    if new_db.exists() {
        return;
    }
    let legacy_db = legacy_dir.join("readking.db");
    if !legacy_db.is_file() {
        return;
    }

    // 1. 复制到新目录下的临时文件，避免复制一半留下损坏的数据库。
    let mut staged: Vec<(&'static str, PathBuf)> = Vec::new();
    for name in DB_FILES {
        let src = legacy_dir.join(name);
        if !src.is_file() {
            continue;
        }
        let tmp = data_dir.join(format!("{name}.migrating"));
        let _ = std::fs::remove_file(&tmp);
        match std::fs::copy(&src, &tmp) {
            Ok(_) => staged.push((name, tmp)),
            Err(err) => {
                eprintln!("[ReadKing] 迁移旧数据库失败（{name}）：{err}");
                cleanup_staged(&staged);
                return;
            }
        }
    }
    if !staged.iter().any(|(name, _)| *name == "readking.db") {
        cleanup_staged(&staged);
        return;
    }

    // 2. 先恢复 WAL / SHM，最后恢复主数据库文件；主数据库出现即代表迁移完成。
    let mut renamed: Vec<PathBuf> = Vec::new();
    for name in ["readking.db-wal", "readking.db-shm", "readking.db"] {
        let Some(pos) = staged.iter().position(|(staged_name, _)| *staged_name == name) else {
            continue;
        };
        let (_, tmp) = staged.remove(pos);
        let dst = data_dir.join(name);
        if let Err(err) = std::fs::rename(&tmp, &dst) {
            eprintln!("[ReadKing] 迁移旧数据库失败（恢复 {name}）：{err}");
            for path in &renamed {
                let _ = std::fs::remove_file(path);
            }
            if name != "readking.db" {
                let _ = std::fs::remove_file(&dst);
            }
            cleanup_staged(&staged);
            return;
        }
        renamed.push(dst);
    }
    if !new_db.is_file() {
        for path in &renamed {
            let _ = std::fs::remove_file(path);
        }
        return;
    }

    // 3. 新数据已经就位，删除旧数据库文件与空的旧数据目录。
    for name in DB_FILES {
        let _ = std::fs::remove_file(legacy_dir.join(name));
    }
    let _ = std::fs::remove_dir(legacy_dir);

    // 4. 旧版本 WebView 缓存保存在 `%LOCALAPPDATA%\com.readking.desktop`，改版后不再使用，尽量清掉。
    if let Some(local_dir) = legacy_local {
        if local_dir.is_dir() {
            let _ = std::fs::remove_dir_all(local_dir);
        }
    }
}

fn cleanup_staged(staged: &[(&'static str, PathBuf)]) {
    for (_, path) in staged {
        let _ = std::fs::remove_file(path);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_case(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "readking_storage_{name}_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn strips_windows_verbatim_prefix() {
        assert_eq!(
            clean_path(PathBuf::from(r"\\?\C:\Users\demo\Read King\data")),
            PathBuf::from(r"C:\Users\demo\Read King\data")
        );
        assert_eq!(
            clean_path(PathBuf::from(r"\\?\UNC\server\share\data")),
            PathBuf::from(r"\\server\share\data")
        );
        assert_eq!(
            clean_path(PathBuf::from(r"C:\already\clean")),
            PathBuf::from(r"C:\already\clean")
        );
    }

    #[test]
    fn migrates_db_wal_shm_and_cleans_legacy_cache() {
        let root = temp_case("migrate");
        let data_dir = root.join("install").join("data");
        let legacy_dir = root.join("appdata").join(LEGACY_IDENTIFIER);
        let legacy_local = root.join("localappdata").join(LEGACY_IDENTIFIER);
        std::fs::create_dir_all(&data_dir).unwrap();
        std::fs::create_dir_all(&legacy_dir).unwrap();
        std::fs::create_dir_all(legacy_local.join("EBWebView")).unwrap();
        std::fs::write(legacy_dir.join("readking.db"), b"db-main").unwrap();
        std::fs::write(legacy_dir.join("readking.db-wal"), b"wal").unwrap();
        std::fs::write(legacy_dir.join("readking.db-shm"), b"shm").unwrap();
        std::fs::write(legacy_local.join("EBWebView").join("cache"), b"cache").unwrap();

        migrate_from_paths(&data_dir, &legacy_dir, Some(&legacy_local));

        assert_eq!(std::fs::read(data_dir.join("readking.db")).unwrap(), b"db-main");
        assert_eq!(std::fs::read(data_dir.join("readking.db-wal")).unwrap(), b"wal");
        assert_eq!(std::fs::read(data_dir.join("readking.db-shm")).unwrap(), b"shm");
        assert!(!data_dir.join("readking.db.migrating").exists());
        assert!(!legacy_dir.join("readking.db").exists());
        assert!(!legacy_dir.join("readking.db-wal").exists());
        assert!(!legacy_local.exists());
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn does_not_overwrite_existing_new_database() {
        let root = temp_case("keep-new");
        let data_dir = root.join("data");
        let legacy_dir = root.join("legacy");
        std::fs::create_dir_all(&data_dir).unwrap();
        std::fs::create_dir_all(&legacy_dir).unwrap();
        std::fs::write(data_dir.join("readking.db"), b"new").unwrap();
        std::fs::write(legacy_dir.join("readking.db"), b"old").unwrap();

        migrate_from_paths(&data_dir, &legacy_dir, None);

        assert_eq!(std::fs::read(data_dir.join("readking.db")).unwrap(), b"new");
        assert!(legacy_dir.join("readking.db").exists());
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn noop_when_no_legacy_database() {
        let root = temp_case("none");
        let data_dir = root.join("data");
        let legacy_dir = root.join("legacy");
        std::fs::create_dir_all(&data_dir).unwrap();
        std::fs::create_dir_all(&legacy_dir).unwrap();

        migrate_from_paths(&data_dir, &legacy_dir, None);

        assert!(!data_dir.join("readking.db").exists());
        let _ = std::fs::remove_dir_all(root);
    }
}