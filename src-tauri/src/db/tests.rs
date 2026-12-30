use super::*;
use crate::models::Settings;
use base64::Engine as _;

struct TempDir(PathBuf);

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn temp_dir(name: &str) -> TempDir {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_nanos())
        .unwrap_or(0);
    let dir = std::env::temp_dir().join(format!("zylra-db-{name}-{}-{nanos}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    TempDir(dir)
}

fn sample_item(url: &str) -> NewQueueItem {
    NewQueueItem {
        url: url.to_string(),
        title: "Example".to_string(),
        extractor: "youtube".to_string(),
        video_id: "abc".to_string(),
        preset: "best".to_string(),
        template: "%(title)s.%(ext)s".to_string(),
        download_dir: "/tmp/zylra-downloads".to_string(),
        concurrent_fragments: 4,
        sponsorblock_enabled: false,
        sponsorblock_mode: "mark".to_string(),
        sponsorblock_categories: "sponsor".to_string(),
        trim_start: String::new(),
        trim_end: String::new(),
        proxy: String::new(),
        rate_limit: String::new(),
        engine: "auto".to_string(),
        thumbnail_url: String::new(),
        connections: 8,
        allow_playlist: false,
        download_subtitles: false,
        subtitle_langs: String::new(),
        category: "Videos".to_string(),
        video_format_id: String::new(),
        audio_format_id: String::new(),
        batch_id: String::new(),
        group_id: String::new(),
        playlist_title: String::new(),
        archive_json: String::new(),
        not_before: 0,
        download_mode: "auto".to_string(),
        video_codec: "auto".to_string(),
        video_container: "auto".to_string(),
        embed_metadata: false,
        embed_thumbnail: false,
        expected_sha256: String::new(),
    }
}

#[test]
fn resume_state_is_limited_to_incomplete_items() {
    assert_eq!(resume_target("paused"), Some("queued"));
    assert_eq!(resume_target("error"), Some("queued"));
    assert_eq!(resume_target("canceled"), Some("queued"));
    assert_eq!(resume_target("downloading"), None);
    assert_eq!(resume_target("queued"), None);
    assert_eq!(resume_target("completed"), None);
}

#[test]
fn playlist_placeholder_marker_clears_once_resolved() {
    let db = Db::in_memory().unwrap();
    db.init("/tmp/zylra-downloads").unwrap();
    let mut first = sample_item("https://example.com/list-1");
    first.extractor.clear();
    first.video_id = PLAYLIST_PENDING_ID.to_string();
    let mut second = first.clone();
    second.url = "https://example.com/list-2".to_string();
    // The marker lives in video_id with an empty extractor, so multiple
    // playlist placeholders can exist without tripping the identity index.
    let first_id = db.insert_queue(&first).unwrap();
    let second_id = db.insert_queue(&second).unwrap();
    assert_ne!(first_id, second_id);
    assert_eq!(
        db.get_queue_row(first_id).unwrap().unwrap().video_id,
        PLAYLIST_PENDING_ID
    );

    db.clear_playlist_pending(first_id).unwrap();
    assert!(db
        .get_queue_row(first_id)
        .unwrap()
        .unwrap()
        .video_id
        .is_empty());
    assert_eq!(
        db.get_queue_row(second_id).unwrap().unwrap().video_id,
        PLAYLIST_PENDING_ID
    );
}

#[test]
fn retry_resets_progress_and_keeps_destination() {
    let db = Db::in_memory().unwrap();
    db.init("/tmp/zylra-downloads").unwrap();
    let id = db
        .insert_queue(&sample_item("https://example.com/retry"))
        .unwrap();
    db.mark_downloading(id).unwrap();
    db.set_file_path(id, "/tmp/zylra-downloads/retry.mp4")
        .unwrap();
    db.write_progress_batch(&[ProgressWrite {
        id,
        downloaded_bytes: 640,
        total_bytes: 1000,
        percent: 64.0,
        speed_bps: 2048,
        speed_label: String::new(),
        eta: String::new(),
        fragment_index: None,
        fragment_count: None,
        connections: Some(4),
        segments: Some(vec![SegmentRecord {
            index: 0,
            start: 0,
            end: 999,
            downloaded: 640,
        }]),
        final_write: false,
    }])
    .unwrap();
    db.mark_error(id, "network dropped").unwrap();

    db.mark_retry(id).unwrap();
    let row = db.get_queue_row(id).unwrap().unwrap();
    assert_eq!(row.status, "queued");
    assert_eq!(row.progress, 0.0);
    assert_eq!(row.downloaded_bytes, 0);
    assert_eq!(row.total_bytes, 0);
    assert_eq!(row.file_path, "/tmp/zylra-downloads/retry.mp4");
    assert_eq!(row.retry_count, 1);
    assert!(db.load_segments(id).unwrap().is_empty());
}

#[test]
fn retry_requeues_without_discarding_saved_progress() {
    let db = Db::in_memory().unwrap();
    db.init("/tmp/zylra-downloads").unwrap();
    let id = db
        .insert_queue(&sample_item("https://example.com/retry-keep"))
        .unwrap();
    db.mark_downloading(id).unwrap();
    db.set_file_path(id, "/tmp/zylra-downloads/keep.mp4")
        .unwrap();
    db.write_progress_batch(&[ProgressWrite {
        id,
        downloaded_bytes: 640,
        total_bytes: 1000,
        percent: 64.0,
        speed_bps: 2048,
        speed_label: String::new(),
        eta: String::new(),
        fragment_index: None,
        fragment_count: None,
        connections: Some(4),
        segments: Some(vec![SegmentRecord {
            index: 0,
            start: 0,
            end: 999,
            downloaded: 640,
        }]),
        final_write: false,
    }])
    .unwrap();
    db.mark_error(id, "segment failed with HTTP 503").unwrap();

    let row = db.get_queue_row(id).unwrap().unwrap();
    crate::commands::requeue_for_retry(&db, &row).unwrap();
    let row = db.get_queue_row(id).unwrap().unwrap();
    assert_eq!(row.status, "queued");
    assert_eq!(row.progress, 64.0);
    assert_eq!(row.downloaded_bytes, 640);
    assert_eq!(row.total_bytes, 1000);
    assert_eq!(row.file_path, "/tmp/zylra-downloads/keep.mp4");
    assert!(row.error.is_empty());
    let segments = db.load_segments(id).unwrap();
    assert_eq!(segments.len(), 1);
    assert_eq!(segments[0].downloaded, 640);
}

#[test]
fn interrupted_downloads_become_paused() {
    assert_eq!(recover_interrupted_status("downloading"), "paused");
    assert_eq!(recover_interrupted_status("queued"), "queued");
    assert_eq!(recover_interrupted_status("completed"), "completed");
    assert_eq!(recover_interrupted_status("error"), "error");
}

#[test]
fn legacy_download_dir_moves_to_the_new_default() {
    let db = Db::in_memory().unwrap();
    db.init("/tmp/zylra-legacy/Downloads").unwrap();
    db.adopt_download_dir(
        std::path::Path::new("/tmp/zylra-legacy/Downloads"),
        "/home/u/Downloads",
    )
    .unwrap();
    assert_eq!(db.get_settings().unwrap().download_dir, "/home/u/Downloads");

    // A folder the user picked is never rewritten.
    let mut settings = db.get_settings().unwrap();
    settings.download_dir = "/mnt/media".to_string();
    db.save_settings(&settings).unwrap();
    db.adopt_download_dir(
        std::path::Path::new("/tmp/zylra-legacy/Downloads"),
        "/home/u/Downloads",
    )
    .unwrap();
    assert_eq!(db.get_settings().unwrap().download_dir, "/mnt/media");
}

#[test]
fn settings_round_trip() {
    let db = Db::in_memory().unwrap();
    db.init("/tmp/zylra-downloads").unwrap();
    let mut settings = db.get_settings().unwrap();
    assert_eq!(settings.download_dir, "/tmp/zylra-downloads");
    assert_eq!(settings.theme, "dark");
    assert_eq!(settings.accent, "coral");
    settings.language = "ar".to_string();
    settings.concurrent_fragments = 8;
    settings.accent = "coral".to_string();
    settings.max_concurrent_downloads = 5;
    settings.turtle_mode = true;
    db.save_settings(&settings).unwrap();
    let loaded = db.get_settings().unwrap();
    assert_eq!(loaded.language, "ar");
    assert_eq!(loaded.concurrent_fragments, 8);
    assert_eq!(loaded.accent, "coral");
    assert_eq!(loaded.max_concurrent_downloads, 5);
    assert!(loaded.turtle_mode);
}

#[test]
fn migration_reaches_v12_and_adds_columns() {
    let db = Db::in_memory().unwrap();
    db.init("/tmp/zylra-downloads").unwrap();
    let version: i64 = db
        .conn
        .lock()
        .unwrap()
        .pragma_query_value(None, "user_version", |row| row.get(0))
        .unwrap();
    assert_eq!(version, 20);
    let guard = db.conn.lock().unwrap();
    let index: i64 = guard
        .query_row(
            "SELECT count(*) FROM sqlite_master
                 WHERE type = 'index' AND name = 'history_completed_id_idx'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(index, 1);
    let legacy_index: i64 = guard
        .query_row(
            "SELECT count(*) FROM sqlite_master
                 WHERE type = 'index' AND name = 'history_completed_idx'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(legacy_index, 0);
    assert!(column_exists(&guard, "history", "thumbnail_url").unwrap());
    assert!(column_exists(&guard, "queue", "engine").unwrap());
    assert!(column_exists(&guard, "queue", "video_format_id").unwrap());
    assert!(column_exists(&guard, "queue", "audio_format_id").unwrap());
    assert!(column_exists(&guard, "settings", "accent").unwrap());
    assert!(column_exists(&guard, "settings", "auto_install_tools").unwrap());
    assert!(column_exists(&guard, "settings", "auto_update_tools").unwrap());
    assert!(column_exists(&guard, "queue", "batch_id").unwrap());
    assert!(column_exists(&guard, "queue", "archive_json").unwrap());
    assert!(column_exists(&guard, "queue", "not_before").unwrap());
    assert!(column_exists(&guard, "settings", "archive_default_format").unwrap());
    assert!(column_exists(&guard, "settings", "site_profiles").unwrap());
    assert!(column_exists(&guard, "settings", "run_in_background").unwrap());
    assert!(column_exists(&guard, "settings", "density").unwrap());
    assert!(column_exists(&guard, "settings", "video_codec").unwrap());
    assert!(column_exists(&guard, "settings", "video_container").unwrap());
    assert!(column_exists(&guard, "settings", "template_style").unwrap());
    assert!(column_exists(&guard, "settings", "embed_metadata").unwrap());
    assert!(column_exists(&guard, "settings", "embed_thumbnail").unwrap());
    assert!(column_exists(&guard, "settings", "paste_starts_download").unwrap());
    assert!(column_exists(&guard, "settings", "cookies_from_browser").unwrap());
    assert!(column_exists(&guard, "settings", "memory_saving_mode").unwrap());
    assert!(column_exists(&guard, "queue", "download_mode").unwrap());
    assert!(column_exists(&guard, "queue", "video_codec").unwrap());
    assert!(column_exists(&guard, "queue", "video_container").unwrap());
    assert!(column_exists(&guard, "queue", "embed_metadata").unwrap());
    assert!(column_exists(&guard, "queue", "embed_thumbnail").unwrap());
    assert!(column_exists(&guard, "queue", "last_modified").unwrap());
    assert!(column_exists(&guard, "queue", "mirrors").unwrap());
    assert!(table_exists(&guard, "archive_jobs"));
}

#[test]
fn migration_from_v10_preserves_rows_and_adds_last_modified() {
    let db = Db::in_memory().unwrap();
    db.init("/tmp/zylra-downloads").unwrap();
    let item = sample_item("https://example.com/legacy");
    let id = db.insert_queue(&item).unwrap();
    let legacy_row = db.get_queue_row(id).unwrap().unwrap();
    db.insert_history(id, &legacy_row).unwrap();
    {
        let guard = db.conn.lock().unwrap();
        // Recreate the exact 0.6.3 schema: no last_modified column yet.
        guard
            .execute_batch(
                "ALTER TABLE queue DROP COLUMN last_modified;
                     DROP INDEX IF EXISTS history_completed_id_idx;
                     CREATE INDEX history_completed_idx ON history(completed_at DESC);",
            )
            .unwrap();
        guard.pragma_update(None, "user_version", 10_i64).unwrap();
        migrate(&guard).unwrap();
        assert!(column_exists(&guard, "queue", "last_modified").unwrap());
        assert!(column_exists(&guard, "queue", "mirrors").unwrap());
        let version: i64 = guard
            .pragma_query_value(None, "user_version", |row| row.get(0))
            .unwrap();
        assert_eq!(version, 20);
    }
    let history = db.history_page("", None, 100).unwrap();
    assert_eq!(history.items.len(), 1);
    assert_eq!(history.items[0].url, "https://example.com/legacy");
    let row = db.get_queue_row(id).unwrap().unwrap();
    assert_eq!(row.url, "https://example.com/legacy");
    assert_eq!(row.last_modified, "");
    db.set_engine_info(
        id,
        &EngineInfo {
            engine: "idm",
            etag: "\"v1\"",
            last_modified: "Wed, 21 Oct 2015 07:28:00 GMT",
            source_url: "https://example.com/legacy",
            total_bytes: 42,
            connections: 8,
        },
    )
    .unwrap();
    let row = db.get_queue_row(id).unwrap().unwrap();
    assert_eq!(row.last_modified, "Wed, 21 Oct 2015 07:28:00 GMT");
}

#[test]
fn migration_from_v13_adds_cookies_from_browser_and_round_trips() {
    let db = Db::in_memory().unwrap();
    db.init("/tmp/zylra-downloads").unwrap();
    {
        let guard = db.conn.lock().unwrap();
        // Recreate the 0.6.3 settings table: no cookies_from_browser column.
        guard
            .execute_batch("ALTER TABLE settings DROP COLUMN cookies_from_browser;")
            .unwrap();
        guard.pragma_update(None, "user_version", 13_i64).unwrap();
        assert!(!column_exists(&guard, "settings", "cookies_from_browser").unwrap());
        migrate(&guard).unwrap();
        assert!(column_exists(&guard, "settings", "cookies_from_browser").unwrap());
        let version: i64 = guard
            .pragma_query_value(None, "user_version", |row| row.get(0))
            .unwrap();
        assert_eq!(version, 20);
    }
    let mut settings = db.get_settings().unwrap();
    assert_eq!(settings.download_dir, "/tmp/zylra-downloads");
    assert_eq!(settings.cookies_from_browser, "");
    settings.cookies_from_browser = "firefox".to_string();
    db.save_settings(&settings).unwrap();
    let loaded = db.get_settings().unwrap();
    assert_eq!(loaded.cookies_from_browser, "firefox");
    assert_eq!(loaded.download_dir, "/tmp/zylra-downloads");
}

#[test]
fn clipboard_watch_defaults_off_and_v15_resets_legacy_rows() {
    let db = Db::in_memory().unwrap();
    db.init("/tmp/zylra-downloads").unwrap();
    assert!(!db.get_settings().unwrap().clipboard_watch);

    {
        let guard = db.conn.lock().unwrap();
        // Legacy rows carried the unused v2 default of 1.
        guard
            .execute(
                "UPDATE settings SET clipboard_watch = 1, language = 'ar' WHERE id = 1",
                [],
            )
            .unwrap();
        guard.pragma_update(None, "user_version", 14_i64).unwrap();
    }
    // Re-run the migration with the database pinned back to v14.
    let conn = db.conn.lock().unwrap();
    migrate(&conn).unwrap();
    let version: i64 = conn
        .pragma_query_value(None, "user_version", |row| row.get(0))
        .unwrap();
    assert_eq!(version, 20);
    let watch: bool = conn
        .query_row(
            "SELECT clipboard_watch FROM settings WHERE id = 1",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert!(!watch);
    drop(conn);
    let settings = db.get_settings().unwrap();
    assert!(!settings.clipboard_watch);
    assert_eq!(settings.language, "ar");
    let mut enabled = settings;
    enabled.clipboard_watch = true;
    db.save_settings(&enabled).unwrap();
    assert!(db.get_settings().unwrap().clipboard_watch);
}

#[test]
fn memory_saving_mode_defaults_on_and_migrates_from_v15() {
    let db = Db::in_memory().unwrap();
    db.init("/tmp/zylra-downloads").unwrap();
    assert!(db.get_settings().unwrap().memory_saving_mode);
    let mut settings = db.get_settings().unwrap();
    settings.memory_saving_mode = false;
    db.save_settings(&settings).unwrap();
    assert!(!db.get_settings().unwrap().memory_saving_mode);

    {
        let guard = db.conn.lock().unwrap();
        // Exact 0.6.3 settings shape: no memory_saving_mode column yet, schema v15.
        guard
            .execute_batch("ALTER TABLE settings DROP COLUMN memory_saving_mode;")
            .unwrap();
        guard.pragma_update(None, "user_version", 15_i64).unwrap();
        migrate(&guard).unwrap();
        assert!(column_exists(&guard, "settings", "memory_saving_mode").unwrap());
        let version: i64 = guard
            .pragma_query_value(None, "user_version", |row| row.get(0))
            .unwrap();
        assert_eq!(version, 20);
    }
    // Existing installs keep the previous default (memory saving on) after upgrade.
    assert!(db.get_settings().unwrap().memory_saving_mode);
    let mut settings = db.get_settings().unwrap();
    settings.memory_saving_mode = false;
    db.save_settings(&settings).unwrap();
    assert!(!db.get_settings().unwrap().memory_saving_mode);
}

#[test]
fn path_in_use_finds_other_rows_only() {
    let db = Db::in_memory().unwrap();
    db.init("/tmp/zylra-downloads").unwrap();
    let first = db
        .insert_queue(&sample_item("https://example.com/one"))
        .unwrap();
    let mut second_item = sample_item("https://example.com/two");
    second_item.video_id = "def".to_string();
    let second = db.insert_queue(&second_item).unwrap();
    let path = "/tmp/zylra-downloads/setup.exe";
    db.set_file_path(first, path).unwrap();
    assert_eq!(db.path_in_use(path, second).unwrap(), Some(first));
    assert_eq!(db.path_in_use(path, first).unwrap(), None);
    db.mark_completed(first, path).unwrap();
    assert_eq!(db.path_in_use(path, second).unwrap(), Some(first));
    assert_eq!(db.path_in_use("", second).unwrap(), None);
}

#[test]
fn palette_migration_maps_legacy_names_and_keeps_later_choices() {
    let db = Db::in_memory().unwrap();
    db.init("/tmp/zylra-downloads").unwrap();
    {
        let guard = db.conn.lock().unwrap();
        guard
            .execute(
                "UPDATE settings SET theme = 'light', accent = 'emerald' WHERE id = 1",
                [],
            )
            .unwrap();
        guard.pragma_update(None, "user_version", 6_i64).unwrap();
        migrate(&guard).unwrap();
        let (theme, accent): (String, String) = guard
            .query_row(
                "SELECT theme, accent FROM settings WHERE id = 1",
                [],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .unwrap();
        assert_eq!(theme, "dark");
        assert_eq!(accent, "coral");
        let version: i64 = guard
            .pragma_query_value(None, "user_version", |row| row.get(0))
            .unwrap();
        assert_eq!(version, 20);
        guard
            .execute("UPDATE settings SET theme = 'light' WHERE id = 1", [])
            .unwrap();
        migrate(&guard).unwrap();
    }
    assert_eq!(db.get_settings().unwrap().theme, "light");
}

#[test]
fn coral_palette_migration_maps_every_stored_accent_and_theme() {
    let db = Db::in_memory().unwrap();
    db.init("/tmp/zylra-downloads").unwrap();
    for stored in [
        "mint",
        "amber",
        "hum",
        "brass",
        "cobalt",
        "folio",
        "emerald",
        "tenth",
        "vermilion",
        "argot",
        "sky",
    ] {
        let guard = db.conn.lock().unwrap();
        guard
            .execute(
                "UPDATE settings SET theme = 'light', accent = ?1 WHERE id = 1",
                [stored],
            )
            .unwrap();
        guard.pragma_update(None, "user_version", 16_i64).unwrap();
        migrate(&guard).unwrap();
        let (theme, accent): (String, String) = guard
            .query_row(
                "SELECT theme, accent FROM settings WHERE id = 1",
                [],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .unwrap();
        assert_eq!(
            accent, "coral",
            "stored accent {stored} should map to coral"
        );
        assert_eq!(theme, "dark", "stored theme should move to dark once");
        let version: i64 = guard
            .pragma_query_value(None, "user_version", |row| row.get(0))
            .unwrap();
        assert_eq!(version, 20);
    }
}

#[test]
fn seeded_idm_connections_matches_the_documented_default() {
    let db = Db::in_memory().unwrap();
    db.init("/tmp/zylra-downloads").unwrap();
    let settings = db.get_settings().unwrap();
    assert_eq!(
        settings.idm_connections, 0,
        "a fresh database must seed automatic connections (0 = auto, up to 32) like Settings::defaults and the UI"
    );
}

#[test]
fn accidental_eight_connection_default_moves_to_auto_once() {
    let db = Db::in_memory().unwrap();
    db.init("/tmp/zylra-downloads").unwrap();
    {
        let guard = db.conn.lock().unwrap();
        guard
            .execute("UPDATE settings SET idm_connections = 8 WHERE id = 1", [])
            .unwrap();
        // Simulate a pre-v19 database row: v19 moves 8 to 12 once, then v20
        // moves the old default 12 to automatic (0).
        guard.pragma_update(None, "user_version", 18_i64).unwrap();
        migrate(&guard).unwrap();
        let value: u32 = guard
            .query_row(
                "SELECT idm_connections FROM settings WHERE id = 1",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(value, 0);
        // A later explicit choice of 8 is not touched again.
        guard
            .execute("UPDATE settings SET idm_connections = 8 WHERE id = 1", [])
            .unwrap();
        migrate(&guard).unwrap();
        let kept: u32 = guard
            .query_row(
                "SELECT idm_connections FROM settings WHERE id = 1",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(kept, 8);
        let version: i64 = guard
            .pragma_query_value(None, "user_version", |row| row.get(0))
            .unwrap();
        assert_eq!(version, 20);
    }
}

#[test]
fn previous_twelve_connection_default_moves_to_auto_once() {
    let db = Db::in_memory().unwrap();
    db.init("/tmp/zylra-downloads").unwrap();
    {
        let guard = db.conn.lock().unwrap();
        guard
            .execute("UPDATE settings SET idm_connections = 12 WHERE id = 1", [])
            .unwrap();
        guard.pragma_update(None, "user_version", 19_i64).unwrap();
        migrate(&guard).unwrap();
        let value: u32 = guard
            .query_row(
                "SELECT idm_connections FROM settings WHERE id = 1",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(value, 0);
        // An explicit 12 chosen after the migration stays manual.
        guard
            .execute("UPDATE settings SET idm_connections = 12 WHERE id = 1", [])
            .unwrap();
        migrate(&guard).unwrap();
        let kept: u32 = guard
            .query_row(
                "SELECT idm_connections FROM settings WHERE id = 1",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(kept, 12);
    }
}

#[test]
fn duplicate_metadata_is_detected_in_queue_and_history() {
    let db = Db::in_memory().unwrap();
    db.init("/tmp/zylra-downloads").unwrap();
    let item = sample_item("https://example.com/v");
    let id = db.insert_queue(&item).unwrap();
    assert_eq!(
        db.find_duplicate_metadata("YouTube", "abc")
            .unwrap()
            .as_deref(),
        Some("Example")
    );
    assert_eq!(
        db.find_duplicate_url("https://example.com/v")
            .unwrap()
            .as_deref(),
        Some("Example")
    );
    let row = db.get_queue_row(id).unwrap().unwrap();
    db.insert_history(id, &row).unwrap();
    db.delete_queue(id).unwrap();
    assert_eq!(
        db.find_duplicate_metadata("youtube", "abc")
            .unwrap()
            .as_deref(),
        Some("Example")
    );
    assert_eq!(
        db.history_page("EXAMPLE", None, 100).unwrap().items.len(),
        1
    );
    assert_eq!(
        db.history_page("example.com", None, 100)
            .unwrap()
            .items
            .len(),
        1
    );
    assert!(db
        .history_page("no-such-title", None, 100)
        .unwrap()
        .items
        .is_empty());
}

#[test]
fn duplicate_history_requires_the_downloaded_file_to_exist() {
    let dir = temp_dir("duplicate-history-file");
    let db = Db::open(&dir.0.join("test.db")).unwrap();
    db.init(&dir.0.to_string_lossy()).unwrap();
    let url = "https://example.com/gone.bin";
    let id = db.insert_queue(&sample_item(url)).unwrap();
    let file = dir.0.join("gone.bin");
    std::fs::write(&file, b"downloaded bytes").unwrap();
    db.mark_completed(id, &file.to_string_lossy()).unwrap();
    let row = db.get_queue_row(id).unwrap().unwrap();
    db.insert_history(id, &row).unwrap();
    db.delete_queue(id).unwrap();

    assert_eq!(
        db.find_duplicate_url(url).unwrap().as_deref(),
        Some("Example"),
        "history entry with its file still on disk is a real duplicate"
    );
    std::fs::remove_file(&file).unwrap();
    assert!(
        db.find_duplicate_url(url).unwrap().is_none(),
        "deleted history file must not block a new download"
    );
}

#[test]
fn completed_queue_row_with_deleted_file_is_not_duplicate() {
    let dir = temp_dir("deleted-completed-queue");
    let db = Db::open(&dir.0.join("test.db")).unwrap();
    db.init(&dir.0.to_string_lossy()).unwrap();
    let url = "https://example.com/removed.bin";
    let id = db.insert_queue(&sample_item(url)).unwrap();
    let file = dir.0.join("removed.bin");
    std::fs::write(&file, b"bytes").unwrap();
    db.mark_completed(id, &file.to_string_lossy()).unwrap();
    assert_eq!(
        db.find_duplicate_url(url).unwrap().as_deref(),
        Some("Example")
    );
    std::fs::remove_file(&file).unwrap();
    assert!(db.find_duplicate_url(url).unwrap().is_none());
}

#[test]
fn active_duplicate_url_only_matches_active_queue_statuses() {
    let db = Db::in_memory().unwrap();
    db.init("/tmp/zylra-downloads").unwrap();
    let insert_direct = |url: &str| {
        let mut item = sample_item(url);
        item.extractor.clear();
        item.video_id.clear();
        db.insert_queue(&item).unwrap()
    };

    for status in ["queued", "scheduled", "expanding", "downloading", "paused"] {
        let url = format!("https://example.com/active-{status}");
        let id = insert_direct(&url);
        {
            let conn = db.lock().unwrap();
            conn.execute(
                "UPDATE queue SET status = ?2 WHERE id = ?1",
                params![id, status],
            )
            .unwrap();
        }
        assert_eq!(
            db.find_active_duplicate_url(&url).unwrap().as_deref(),
            Some("Example"),
            "status {status} is active"
        );
        assert!(
            db.find_duplicate_url(&url).unwrap().is_some(),
            "manual duplicate check still sees status {status}"
        );
    }
}

#[test]
fn capture_duplicate_check_ignores_inactive_rows_and_history() {
    let dir = temp_dir("capture-duplicate-statuses");
    let db = Db::open(&dir.0.join("test.db")).unwrap();
    db.init(&dir.0.to_string_lossy()).unwrap();
    let insert_direct = |url: &str| {
        let mut item = sample_item(url);
        item.extractor.clear();
        item.video_id.clear();
        db.insert_queue(&item).unwrap()
    };

    let failed_url = "https://example.com/failed.bin";
    let failed_id = insert_direct(failed_url);
    db.mark_error(failed_id, "network failed").unwrap();
    assert!(db.find_active_duplicate_url(failed_url).unwrap().is_none());
    assert!(db.find_duplicate_url(failed_url).unwrap().is_some());

    let canceled_url = "https://example.com/canceled.bin";
    let canceled_id = insert_direct(canceled_url);
    {
        let conn = db.lock().unwrap();
        conn.execute(
            "UPDATE queue SET status = 'canceled' WHERE id = ?1",
            params![canceled_id],
        )
        .unwrap();
    }
    assert!(db
        .find_active_duplicate_url(canceled_url)
        .unwrap()
        .is_none());

    let completed_url = "https://example.com/completed.bin";
    let completed_id = insert_direct(completed_url);
    let completed_file = dir.0.join("completed.bin");
    std::fs::write(&completed_file, b"done").unwrap();
    db.mark_completed(completed_id, &completed_file.to_string_lossy())
        .unwrap();
    assert!(db
        .find_active_duplicate_url(completed_url)
        .unwrap()
        .is_none());
    assert!(db.find_duplicate_url(completed_url).unwrap().is_some());

    let history_url = "https://example.com/history.bin";
    let history_id = insert_direct(history_url);
    let history_file = dir.0.join("history.bin");
    std::fs::write(&history_file, b"done").unwrap();
    db.mark_completed(history_id, &history_file.to_string_lossy())
        .unwrap();
    let row = db.get_queue_row(history_id).unwrap().unwrap();
    db.insert_history(history_id, &row).unwrap();
    db.delete_queue(history_id).unwrap();
    assert!(db.find_active_duplicate_url(history_url).unwrap().is_none());
    assert!(db.find_duplicate_url(history_url).unwrap().is_some());

    let capture_id = insert_direct(completed_url);
    assert_eq!(
        db.find_active_duplicate_url(completed_url)
            .unwrap()
            .as_deref(),
        Some("Example")
    );
    assert_eq!(
        db.get_queue_row(capture_id).unwrap().unwrap().status,
        "queued"
    );
}

#[test]
fn capture_style_insert_is_not_blocked_by_failed_or_completed_identity() {
    let db = Db::in_memory().unwrap();
    db.init("/tmp/zylra-downloads").unwrap();

    for status in ["error", "completed"] {
        let url = format!("https://example.com/identity-{status}");
        let mut stale = sample_item(&url);
        stale.video_id = format!("vid-{status}");
        let stale_id = db.insert_queue(&stale).unwrap();
        match status {
            "error" => db.mark_error(stale_id, "failed").unwrap(),
            _ => db
                .mark_completed(stale_id, "/tmp/zylra-downloads/done.bin")
                .unwrap(),
        }
        assert!(db
            .find_active_duplicate_identity("youtube", &format!("vid-{status}"))
            .unwrap()
            .is_none());

        // Capture rows carry no extractor/video_id identity, so the unique
        // index does not cover them and a stale row cannot block the insert.
        let mut capture = sample_item(&url);
        capture.extractor.clear();
        capture.video_id.clear();
        let capture_id = db.insert_queue(&capture).unwrap();
        assert_ne!(capture_id, stale_id);
        assert_eq!(
            db.find_active_duplicate_url(&url).unwrap().as_deref(),
            Some("Example")
        );
    }

    let active_identity = sample_item("https://example.com/active-identity");
    let active_id = db.insert_queue(&active_identity).unwrap();
    assert_eq!(
        db.find_active_duplicate_identity("youtube", "abc")
            .unwrap()
            .as_deref(),
        Some("Example")
    );
    db.mark_paused(active_id).unwrap();
    assert!(db
        .find_active_duplicate_identity("youtube", "abc")
        .unwrap()
        .is_some());
}

#[test]
fn segments_round_trip_and_cascade() {
    let db = Db::in_memory().unwrap();
    db.init("/tmp/zylra-downloads").unwrap();
    let id = db
        .insert_queue(&sample_item("https://example.com/a"))
        .unwrap();
    let segments = vec![
        SegmentRecord {
            index: 0,
            start: 0,
            end: 499,
            downloaded: 200,
        },
        SegmentRecord {
            index: 1,
            start: 500,
            end: 999,
            downloaded: 0,
        },
    ];
    db.write_progress_batch(&[ProgressWrite {
        id,
        downloaded_bytes: 0,
        total_bytes: 0,
        percent: 0.0,
        speed_bps: 0,
        speed_label: String::new(),
        eta: String::new(),
        fragment_index: None,
        fragment_count: None,
        connections: None,
        segments: Some(segments),
        final_write: false,
    }])
    .unwrap();
    let loaded = db.load_segments(id).unwrap();
    assert_eq!(loaded.len(), 2);
    assert_eq!(loaded[0].downloaded, 200);
    db.update_segments(
        id,
        &[SegmentRecord {
            index: 0,
            start: 0,
            end: 499,
            downloaded: 500,
        }],
    )
    .unwrap();
    assert_eq!(db.load_segments(id).unwrap()[0].downloaded, 500);
    db.delete_queue(id).unwrap();
    assert!(db.load_segments(id).unwrap().is_empty());
}

#[test]
fn segment_plan_replacement_removes_stale_rows() {
    let db = Db::in_memory().unwrap();
    db.init("/tmp/zylra-downloads").unwrap();
    let id = db
        .insert_queue(&sample_item("https://example.com/plan"))
        .unwrap();
    db.mark_downloading(id).unwrap();
    let write = |segments: Vec<SegmentRecord>| ProgressWrite {
        id,
        downloaded_bytes: 0,
        total_bytes: 0,
        percent: 0.0,
        speed_bps: 0,
        speed_label: String::new(),
        eta: String::new(),
        fragment_index: None,
        fragment_count: None,
        connections: None,
        segments: Some(segments),
        final_write: false,
    };
    db.write_progress_batch(&[write(vec![
        SegmentRecord {
            index: 0,
            start: 0,
            end: 99,
            downloaded: 10,
        },
        SegmentRecord {
            index: 1,
            start: 100,
            end: 199,
            downloaded: 20,
        },
        SegmentRecord {
            index: 2,
            start: 200,
            end: 299,
            downloaded: 30,
        },
    ])])
    .unwrap();
    // A new plan with fewer segments must not leave stale rows behind.
    db.write_progress_batch(&[write(vec![
        SegmentRecord {
            index: 0,
            start: 0,
            end: 149,
            downloaded: 40,
        },
        SegmentRecord {
            index: 1,
            start: 150,
            end: 299,
            downloaded: 50,
        },
    ])])
    .unwrap();
    let loaded = db.load_segments(id).unwrap();
    assert_eq!(loaded.len(), 2);
    assert_eq!((loaded[0].end, loaded[0].downloaded), (149, 40));
    assert_eq!((loaded[1].end, loaded[1].downloaded), (299, 50));

    // update_segments replaces the set the same way.
    db.update_segments(
        id,
        &[SegmentRecord {
            index: 0,
            start: 0,
            end: 299,
            downloaded: 75,
        }],
    )
    .unwrap();
    let loaded = db.load_segments(id).unwrap();
    assert_eq!(loaded.len(), 1);
    assert_eq!((loaded[0].end, loaded[0].downloaded), (299, 75));
    db.delete_queue(id).unwrap();
}

#[test]
fn idm_progress_updates_queue_totals() {
    let db = Db::in_memory().unwrap();
    db.init("/tmp/zylra-downloads").unwrap();
    let id = db
        .insert_queue(&sample_item("https://example.com/b"))
        .unwrap();
    db.mark_downloading(id).unwrap();
    db.write_progress_batch(&[ProgressWrite {
        id,
        downloaded_bytes: 500,
        total_bytes: 1000,
        percent: 50.0,
        speed_bps: 1024,
        speed_label: String::new(),
        eta: String::new(),
        fragment_index: None,
        fragment_count: None,
        connections: Some(8),
        segments: None,
        final_write: false,
    }])
    .unwrap();
    let row = db.get_queue_row(id).unwrap().unwrap();
    assert_eq!(row.downloaded_bytes, 500);
    assert_eq!(row.total_bytes, 1000);
    assert_eq!(row.speed_bps, 1024);
    assert!((row.progress - 50.0).abs() < f64::EPSILON);
    let telemetry = db.telemetry().unwrap();
    assert_eq!(telemetry.active_count, 1);
    assert_eq!(telemetry.total_speed_bps, 1024);
}

#[test]
fn default_settings_template_is_safe() {
    let settings = Settings::defaults("/tmp".to_string());
    assert_eq!(settings.preset, "best");
    assert!(settings.template.contains("%(title)s"));
    assert_eq!(settings.idm_connections, 0);
}

#[test]
fn history_crud_and_metadata_conflict_tolerance() {
    let db = Db::in_memory().unwrap();
    db.init("/tmp/zylra-downloads").unwrap();
    let mut item1 = sample_item("https://example.com/1");
    item1.extractor.clear();
    item1.video_id.clear();
    let mut item2 = sample_item("https://example.com/2");
    item2.extractor.clear();
    item2.video_id.clear();
    let id1 = db.insert_queue(&item1).unwrap();
    let id2 = db.insert_queue(&item2).unwrap();
    db.update_metadata_extended(id1, "youtube", "dup-id", "First Title", "https://img/1.jpg")
        .unwrap();
    // Updating id2 with the same (extractor, video_id) must keep its title instead of failing.
    db.update_metadata_extended(id2, "youtube", "dup-id", "Second Title", "")
        .unwrap();
    let row2 = db.get_queue_row(id2).unwrap().unwrap();
    assert_eq!(row2.title, "Second Title");

    db.insert_history(id1, &db.get_queue_row(id1).unwrap().unwrap())
        .unwrap();
    let list = db.history_page("", None, 100).unwrap().items;
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].thumbnail_url, "https://img/1.jpg");
    let hist_id = list[0].id;
    // A frame captured after completion replaces both copies.
    db.set_completed_thumbnail(id1, "data:image/jpeg;base64,AAAA")
        .unwrap();
    assert_eq!(
        db.get_queue_row(id1).unwrap().unwrap().thumbnail_url,
        "data:image/jpeg;base64,AAAA"
    );
    assert_eq!(
        db.get_history(hist_id).unwrap().unwrap().thumbnail_url,
        "data:image/jpeg;base64,AAAA"
    );
    assert!(db.get_history(hist_id).unwrap().is_some());
    assert!(db.delete_history(hist_id).unwrap());
    assert!(db.get_history(hist_id).unwrap().is_none());
}

#[test]
fn history_page_walks_cursor_without_duplicates_and_filters() {
    let db = Db::in_memory().unwrap();
    db.init("/tmp/zylra-downloads").unwrap();
    let timestamps = [100_i64, 100, 90, 90, 80];
    for (index, _completed_at) in timestamps.into_iter().enumerate() {
        let mut item = sample_item(&format!("https://example.com/page/{index}"));
        item.title = format!("Entry {index}");
        item.extractor.clear();
        item.video_id.clear();
        let id = db.insert_queue(&item).unwrap();
        let row = db.get_queue_row(id).unwrap().unwrap();
        db.insert_history(id, &row).unwrap();
    }
    {
        let guard = db.conn.lock().unwrap();
        for (index, completed_at) in timestamps.into_iter().enumerate() {
            guard
                .execute(
                    "UPDATE history SET completed_at = ?2 WHERE url = ?1",
                    params![format!("https://example.com/page/{index}"), completed_at],
                )
                .unwrap();
        }
    }
    let mut seen: Vec<i64> = Vec::new();
    let mut cursor: Option<(i64, i64)> = None;
    let mut pages = 0;
    loop {
        let page = db.history_page("", cursor, 2).unwrap();
        pages += 1;
        for item in &page.items {
            assert!(
                !seen.contains(&item.id),
                "duplicate history id across pages"
            );
            seen.push(item.id);
        }
        match page.next_cursor {
            Some(next) => cursor = Some((next.completed_at, next.id)),
            None => break,
        }
        assert!(pages < 10, "pagination did not terminate");
    }
    assert_eq!(pages, 3);
    assert_eq!(seen.len(), 5);
    let first_page = db.history_page("", None, 2).unwrap();
    assert_eq!(first_page.items.len(), 2);
    assert_eq!(first_page.items[0].completed_at, 100);
    assert!(first_page.items[0].id > first_page.items[1].id);
    assert_eq!(first_page.next_cursor.as_ref().unwrap().completed_at, 100);
    let second_page = db
        .history_page(
            "",
            first_page.next_cursor.map(|c| (c.completed_at, c.id)),
            2,
        )
        .unwrap();
    assert_eq!(second_page.items.len(), 2);
    assert_eq!(second_page.items[0].completed_at, 90);
    assert!(second_page.items[0].id > second_page.items[1].id);
    let last_page = db
        .history_page(
            "",
            second_page.next_cursor.map(|c| (c.completed_at, c.id)),
            2,
        )
        .unwrap();
    assert_eq!(last_page.items.len(), 1);
    assert_eq!(last_page.items[0].completed_at, 80);
    assert!(last_page.next_cursor.is_none());

    let filtered = db.history_page("entry 3", None, 100).unwrap();
    assert_eq!(filtered.items.len(), 1);
    assert_eq!(filtered.items[0].title, "Entry 3");
    assert!(filtered.next_cursor.is_none());
    let url_match = db.history_page("page/4", None, 100).unwrap();
    assert_eq!(url_match.items.len(), 1);
    assert_eq!(url_match.items[0].title, "Entry 4");
    let filtered_page = db.history_page("entry", None, 2).unwrap();
    assert_eq!(filtered_page.items.len(), 2);
    assert!(filtered_page.next_cursor.is_some());
}

#[test]
fn init_moves_legacy_base64_thumbnails_to_files() {
    let temp = temp_dir("thumbnail-migration");
    let db_path = temp.0.join("zylra.db");
    let db = Db::open(&db_path).unwrap();
    db.init("/tmp/zylra-downloads").unwrap();

    let jpeg_bytes = vec![0xFF, 0xD8, 0xFF, 0xE0, 0x00, 0x10, b'J', b'F', b'I', b'F'];
    let data_url = format!(
        "data:image/jpeg;base64,{}",
        base64::engine::general_purpose::STANDARD.encode(&jpeg_bytes)
    );

    let mut legacy_item = sample_item("https://example.com/legacy-thumb");
    legacy_item.title = "Legacy Frame".to_string();
    legacy_item.extractor.clear();
    legacy_item.video_id.clear();
    legacy_item.thumbnail_url = data_url.clone();
    let legacy_id = db.insert_queue(&legacy_item).unwrap();
    let legacy_row = db.get_queue_row(legacy_id).unwrap().unwrap();
    db.insert_history(legacy_id, &legacy_row).unwrap();

    let mut remote_item = sample_item("https://example.com/remote-thumb");
    remote_item.title = "Remote Frame".to_string();
    remote_item.extractor.clear();
    remote_item.video_id.clear();
    remote_item.thumbnail_url = "https://img.example/remote.jpg".to_string();
    let remote_id = db.insert_queue(&remote_item).unwrap();
    let remote_row = db.get_queue_row(remote_id).unwrap().unwrap();
    db.insert_history(remote_id, &remote_row).unwrap();

    let mut orphan_item = sample_item("https://example.com/orphan-thumb");
    orphan_item.title = "Orphan Frame".to_string();
    orphan_item.extractor.clear();
    orphan_item.video_id.clear();
    let orphan_queue_id = db.insert_queue(&orphan_item).unwrap();
    let mut orphan_row = db.get_queue_row(orphan_queue_id).unwrap().unwrap();
    orphan_row.thumbnail_url = data_url.clone();
    db.insert_history(9_999, &orphan_row).unwrap();

    let mut broken_item = sample_item("https://example.com/broken-thumb");
    broken_item.title = "Broken Frame".to_string();
    broken_item.extractor.clear();
    broken_item.video_id.clear();
    broken_item.thumbnail_url = "data:image/jpeg;base64,%%%not-base64%%%".to_string();
    let broken_id = db.insert_queue(&broken_item).unwrap();

    // The first init created the schema; the next startup migrates the rows.
    db.init("/tmp/zylra-downloads").unwrap();
    db.init("/tmp/zylra-downloads").unwrap();

    let thumbnails_dir = temp.0.join("thumbnails");
    let legacy_path = thumbnails_dir.join(format!("q{legacy_id}.jpg"));
    assert_eq!(std::fs::read(&legacy_path).unwrap(), jpeg_bytes);
    let legacy_path = legacy_path.to_string_lossy().into_owned();
    let legacy_row = db.get_queue_row(legacy_id).unwrap().unwrap();
    assert_eq!(legacy_row.thumbnail_url, legacy_path);
    assert!(!legacy_row.thumbnail_url.starts_with("data:"));

    let remote_row = db.get_queue_row(remote_id).unwrap().unwrap();
    assert_eq!(remote_row.thumbnail_url, "https://img.example/remote.jpg");
    let broken_row = db.get_queue_row(broken_id).unwrap().unwrap();
    assert_eq!(
        broken_row.thumbnail_url,
        "data:image/jpeg;base64,%%%not-base64%%%"
    );

    let history = db.history_page("", None, 100).unwrap().items;
    let legacy_history = history
        .iter()
        .find(|entry| entry.title == "Legacy Frame")
        .unwrap();
    assert_eq!(legacy_history.thumbnail_url, legacy_path);
    assert!(!thumbnails_dir
        .join(format!("h{}.jpg", legacy_history.id))
        .exists());
    let remote_history = history
        .iter()
        .find(|entry| entry.title == "Remote Frame")
        .unwrap();
    assert_eq!(
        remote_history.thumbnail_url,
        "https://img.example/remote.jpg"
    );
    let orphan_history = history
        .iter()
        .find(|entry| entry.title == "Orphan Frame")
        .unwrap();
    let orphan_path = thumbnails_dir.join(format!("h{}.jpg", orphan_history.id));
    assert_eq!(std::fs::read(&orphan_path).unwrap(), jpeg_bytes);
    assert_eq!(
        orphan_history.thumbnail_url,
        orphan_path.to_string_lossy().into_owned()
    );
}
#[test]
fn thumbnail_files_are_removed_when_the_last_owner_disappears() {
    let temp = temp_dir("thumbnail-cleanup");
    let db_path = temp.0.join("zylra.db");
    let db = Db::open(&db_path).unwrap();
    db.init("/tmp/zylra-downloads").unwrap();
    let thumbnails_dir = temp.0.join("thumbnails");
    std::fs::create_dir_all(&thumbnails_dir).unwrap();

    // A queue row and its history entry share one local preview file.
    let shared_path = thumbnails_dir.join("q1.jpg");
    std::fs::write(&shared_path, b"queue-thumb").unwrap();
    let mut item = sample_item("https://example.com/shared-thumb");
    item.thumbnail_url = shared_path.to_string_lossy().into_owned();
    let queue_id = db.insert_queue(&item).unwrap();
    let row = db.get_queue_row(queue_id).unwrap().unwrap();
    db.insert_history(queue_id, &row).unwrap();
    let history_id = db
        .history_page("", None, 100)
        .unwrap()
        .items
        .first()
        .unwrap()
        .id;
    db.delete_queue(queue_id).unwrap();
    assert!(shared_path.exists(), "history still owns the preview");
    assert!(db.delete_history(history_id).unwrap());
    assert!(!shared_path.exists(), "last owner removed the preview");

    // Clearing finished rows removes previews owned only by the queue.
    let finished_path = thumbnails_dir.join("q2.jpg");
    std::fs::write(&finished_path, b"finished-thumb").unwrap();
    let mut finished = sample_item("https://example.com/finished-thumb");
    finished.thumbnail_url = finished_path.to_string_lossy().into_owned();
    let finished_id = db.insert_queue(&finished).unwrap();
    db.mark_completed(finished_id, "/tmp/zylra-downloads/finished.mp4")
        .unwrap();
    let finished_row = db.get_queue_row(finished_id).unwrap().unwrap();
    db.insert_history(finished_id, &finished_row).unwrap();
    let finished_history_id = db
        .history_page("", None, 100)
        .unwrap()
        .items
        .first()
        .unwrap()
        .id;
    db.delete_history(finished_history_id).unwrap();
    assert!(finished_path.exists(), "queue still owns the preview");
    assert_eq!(db.clear_finished().unwrap(), 1);
    assert!(
        !finished_path.exists(),
        "clear_finished removed the preview"
    );

    // A history-only entry (its queue row is gone) is cleaned by clear_history.
    let orphan_path = thumbnails_dir.join("h9999.jpg");
    std::fs::write(&orphan_path, b"history-thumb").unwrap();
    let orphan_source = sample_item("https://example.com/orphan-history-thumb");
    let orphan_queue_id = db.insert_queue(&orphan_source).unwrap();
    let mut orphan_row = db.get_queue_row(orphan_queue_id).unwrap().unwrap();
    orphan_row.thumbnail_url = orphan_path.to_string_lossy().into_owned();
    db.delete_queue(orphan_queue_id).unwrap();
    db.insert_history(9_999, &orphan_row).unwrap();
    assert_eq!(db.clear_history().unwrap(), 1);
    assert!(!orphan_path.exists(), "clear_history removed the preview");

    // Files outside `<data dir>/thumbnails/` are never deleted by cleanup.
    let outside_path = temp.0.join("keep.txt");
    std::fs::write(&outside_path, b"user-file").unwrap();
    let mut outside = sample_item("https://example.com/outside-thumb");
    outside.thumbnail_url = outside_path.to_string_lossy().into_owned();
    let outside_id = db.insert_queue(&outside).unwrap();
    db.delete_queue(outside_id).unwrap();
    assert!(outside_path.exists());
}

#[test]
fn active_download_count_counts_only_downloading_and_expanding() {
    let db = Db::in_memory().unwrap();
    db.init("/tmp/zylra-downloads").unwrap();
    let insert_unique = |url: &str, video_id: &str| {
        let mut item = sample_item(url);
        item.video_id = video_id.to_string();
        db.insert_queue(&item).unwrap()
    };
    let a = insert_unique("https://example.com/a", "vid-a");
    let b = insert_unique("https://example.com/b", "vid-b");
    let c = insert_unique("https://example.com/c", "vid-c");
    let d = insert_unique("https://example.com/d", "vid-d");
    let _e = insert_unique("https://example.com/e", "vid-e"); // queued

    db.mark_downloading(a).unwrap();
    db.mark_paused(c).unwrap();
    // Force `b` into expanding (active playlist expansion) directly.
    {
        let conn = db.lock().unwrap();
        conn.execute(
            "UPDATE queue SET status = 'expanding' WHERE id = ?1",
            params![b],
        )
        .unwrap();
    }
    // a=downloading, b=expanding, c=paused, d=queued, e=queued
    assert_eq!(db.active_download_count().unwrap(), 2);

    db.mark_completed(a, "/tmp/zylra-downloads/a.bin").unwrap();
    assert_eq!(db.active_download_count().unwrap(), 1);

    // paused/queued don't count
    assert_eq!(db.get_queue_row(c).unwrap().unwrap().status, "paused");
    assert_eq!(db.get_queue_row(d).unwrap().unwrap().status, "queued");

    // an error row is not active either
    {
        let conn = db.lock().unwrap();
        conn.execute(
            "UPDATE queue SET status = 'error' WHERE id = ?1",
            params![b],
        )
        .unwrap();
    }
    assert_eq!(db.active_download_count().unwrap(), 0);
}

#[test]
fn replace_link_keeps_segments_and_mirrors_round_trip() {
    let db = Db::in_memory().unwrap();
    db.init("/tmp/zylra-downloads").unwrap();
    let id = db
        .insert_queue(&sample_item("https://example.com/old"))
        .unwrap();
    db.update_segments(
        id,
        &[SegmentRecord {
            index: 0,
            start: 0,
            end: 99,
            downloaded: 40,
        }],
    )
    .unwrap();
    db.set_queue_mirrors(id, r#"["https://mirror.example.com/file"]"#)
        .unwrap();
    let row = db.get_queue_row(id).unwrap().unwrap();
    assert_eq!(row.mirrors, r#"["https://mirror.example.com/file"]"#);
    db.replace_queue_link(
        id,
        "https://example.com/new",
        "https://cdn.example.com/new",
        "\"v1\"",
        "Wed, 01 Jan 2026 00:00:00 GMT",
        100,
        8,
    )
    .unwrap();
    let row = db.get_queue_row(id).unwrap().unwrap();
    assert_eq!(row.url, "https://example.com/new");
    assert_eq!(row.source_url, "https://cdn.example.com/new");
    assert_eq!(row.etag, "\"v1\"");
    assert_eq!(row.last_modified, "Wed, 01 Jan 2026 00:00:00 GMT");
    assert_eq!(row.total_bytes, 100);
    assert_eq!(row.status, "queued");
    assert_eq!(row.error, "");
    let segments = db.load_segments(id).unwrap();
    assert_eq!(segments.len(), 1);
    assert_eq!(segments[0].downloaded, 40);
}
