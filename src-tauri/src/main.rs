#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[cfg(target_os = "linux")]
use std::path::{Path, PathBuf};

/// `WEBKIT_DMABUF_RENDERER_*`, `WEBKIT_DISABLE_DMABUF_RENDERER`,
/// `WEBKIT_FORCE_DMABUF_RENDERER` and compositing switches a user may already
/// have set. Any explicit value wins (even `0`, which WebKit reads as off).
#[cfg(target_os = "linux")]
const WEBKIT_RENDERER_OVERRIDES: [&str; 7] = [
    "WEBKIT_DISABLE_DMABUF_RENDERER",
    "WEBKIT_FORCE_DMABUF_RENDERER",
    "WEBKIT_DMABUF_RENDERER_FORCE_SHM",
    "WEBKIT_DMABUF_RENDERER_DISABLE_GBM",
    "WEBKIT_DMABUF_RENDERER_BUFFER_FORMAT",
    "WEBKIT_DISABLE_COMPOSITING_MODE",
    "WEBKIT_FORCE_COMPOSITING_MODE",
];

/// Matches `identifier` in `tauri.conf.json`; Tauri resolves
/// `app_data_dir()` to `$XDG_DATA_HOME/app.zylra.desktop` on Linux.
#[cfg(target_os = "linux")]
const APP_IDENTIFIER: &str = "app.zylra.desktop";

/// WebKitGTK's DMA-BUF renderer keeps large accelerated-surface buffers mapped
/// in both the UI process and the web process. Zylra's UI is light, so falling
/// back to software rendering cuts roughly a third off the combined memory of
/// the app and its WebKit processes in local testing (about 230 MiB RSS on
/// WebKitGTK 2.52.6). This is the "Memory saving mode" setting (default on);
/// set `ZYLRA_ENABLE_DMABUF_RENDERER=1` to keep the DMA-BUF renderer, or turn
/// the setting off for hardware-accelerated compositing/video. Explicit
/// WebKitGTK renderer variables are always left untouched.
#[cfg(target_os = "linux")]
fn should_disable_dmabuf(
    env: impl Fn(&str) -> Option<std::ffi::OsString>,
    memory_saving_mode: bool,
) -> bool {
    let webkit_overridden = WEBKIT_RENDERER_OVERRIDES
        .iter()
        .any(|name| env(name).is_some());
    let zylra_opt_in =
        env("ZYLRA_ENABLE_DMABUF_RENDERER").is_some_and(|value| value.to_string_lossy() == "1");
    !webkit_overridden && !zylra_opt_in && memory_saving_mode
}

/// Reads the persisted UI setting before Tauri starts. Fallback `true` keeps
/// the previous default when the database or column is missing (first run or
/// a 0.6.3 database before its migration runs).
#[cfg(target_os = "linux")]
fn stored_memory_saving_mode() -> bool {
    let data_home = std::env::var_os("XDG_DATA_HOME")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
        .or_else(|| {
            std::env::var_os("HOME")
                .filter(|value| !value.is_empty())
                .map(|home| PathBuf::from(home).join(".local").join("share"))
        });
    let Some(data_home) = data_home else {
        return true;
    };
    read_memory_saving_mode(&data_home.join(APP_IDENTIFIER).join("zylra.db")).unwrap_or(true)
}

#[cfg(target_os = "linux")]
fn read_memory_saving_mode(db_path: &Path) -> Option<bool> {
    if !db_path.is_file() {
        return None;
    }
    let conn = rusqlite::Connection::open_with_flags(
        db_path,
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY | rusqlite::OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .ok()?;
    let value: i64 = conn
        .query_row(
            "SELECT memory_saving_mode FROM settings WHERE id = 1",
            [],
            |row| row.get(0),
        )
        .ok()?;
    Some(value != 0)
}

#[cfg(target_os = "linux")]
fn configure_webkit_renderer() {
    if should_disable_dmabuf(|name| std::env::var_os(name), stored_memory_saving_mode()) {
        std::env::set_var("WEBKIT_DISABLE_DMABUF_RENDERER", "1");
    }
}

fn main() {
    #[cfg(target_os = "linux")]
    zylra_lib::sanitize_appimage_env();
    zylra_lib::memory::tune_allocator();
    #[cfg(target_os = "linux")]
    configure_webkit_renderer();
    zylra_lib::run();
}

#[cfg(all(test, target_os = "linux"))]
mod webkit_renderer_tests {
    use super::{read_memory_saving_mode, should_disable_dmabuf, WEBKIT_RENDERER_OVERRIDES};
    use std::ffi::OsString;

    fn check(vars: &[(&str, &str)], memory_saving_mode: bool) -> bool {
        should_disable_dmabuf(
            |name| {
                vars.iter()
                    .find(|(key, _)| *key == name)
                    .map(|(_, value)| OsString::from(*value))
            },
            memory_saving_mode,
        )
    }

    #[test]
    fn disables_dmabuf_when_nothing_is_set() {
        assert!(check(&[], true));
    }

    #[test]
    fn memory_saving_mode_off_leaves_dmabuf_to_webkit() {
        assert!(!check(&[], false));
        assert!(!check(&[("ZYLRA_ENABLE_DMABUF_RENDERER", "0")], false));
    }

    #[test]
    fn explicit_webkit_values_win() {
        for name in WEBKIT_RENDERER_OVERRIDES {
            assert!(!check(&[(name, "1")], true), "{name}=1 should win");
            assert!(!check(&[(name, "0")], true), "{name}=0 should win");
            assert!(!check(&[(name, "")], true), "{name}=empty should win");
        }
    }

    #[test]
    fn zylra_opt_in_requires_exact_one() {
        assert!(!check(&[("ZYLRA_ENABLE_DMABUF_RENDERER", "1")], true));
        assert!(check(&[("ZYLRA_ENABLE_DMABUF_RENDERER", "0")], true));
        assert!(check(&[("ZYLRA_ENABLE_DMABUF_RENDERER", "")], true));
        assert!(check(&[("ZYLRA_ENABLE_DMABUF_RENDERER", "true")], true));
    }

    #[test]
    fn explicit_webkit_value_beats_zylra_opt_in() {
        assert!(!check(
            &[
                ("WEBKIT_DISABLE_DMABUF_RENDERER", "1"),
                ("ZYLRA_ENABLE_DMABUF_RENDERER", "1"),
            ],
            true,
        ));
    }

    #[test]
    fn reads_memory_saving_mode_from_database() {
        let dir = std::env::temp_dir().join(format!("zylra-main-test-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.join("zylra.db");
        let _ = std::fs::remove_file(&path);
        let conn = rusqlite::Connection::open(&path).unwrap();
        conn.execute_batch(
            "CREATE TABLE settings (
                 id INTEGER PRIMARY KEY,
                 memory_saving_mode INTEGER NOT NULL DEFAULT 1
             );
             INSERT INTO settings (id, memory_saving_mode) VALUES (1, 0);",
        )
        .unwrap();
        assert_eq!(read_memory_saving_mode(&path), Some(false));
        conn.execute(
            "UPDATE settings SET memory_saving_mode = 1 WHERE id = 1",
            [],
        )
        .unwrap();
        assert_eq!(read_memory_saving_mode(&path), Some(true));
        drop(conn);
        let _ = std::fs::remove_file(&path);
        assert_eq!(read_memory_saving_mode(&path), None);

        // An old database without the column falls back to the caller default.
        let conn = rusqlite::Connection::open(&path).unwrap();
        conn.execute_batch("CREATE TABLE settings (id INTEGER PRIMARY KEY);")
            .unwrap();
        assert_eq!(read_memory_saving_mode(&path), None);
        drop(conn);
        let _ = std::fs::remove_file(&path);
        let _ = std::fs::remove_dir(&dir);
    }
}
