use super::{
    capture_probe_error_reason, capture_probe_rejection, clear_request_context,
    download_options_from_settings, lookup_request_context, DuplicatePolicy,
};
use crate::db::Db;
use crate::models::{NewQueueItem, Settings};
use crate::AppState;

fn capture_item(url: &str) -> NewQueueItem {
    NewQueueItem {
        url: url.to_string(),
        title: "Example".to_string(),
        extractor: String::new(),
        video_id: String::new(),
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

fn probe(content_type: &str, content_length: Option<u64>) -> crate::idm_engine::ProbeResult {
    crate::idm_engine::ProbeResult {
        url: "https://site.example/file.bin".to_string(),
        final_url: "https://site.example/file.bin".to_string(),
        content_length,
        accepts_ranges: false,
        etag: String::new(),
        last_modified: String::new(),
        content_type: content_type.to_string(),
        file_name: "file.bin".to_string(),
        requires_https: true,
    }
}

#[test]
fn capture_duplicate_policy_ignores_failed_rows() {
    let db = Db::in_memory().unwrap();
    db.init("/tmp/zylra-downloads").unwrap();
    let url = "https://site.example/file.bin";
    let id = db.insert_queue(&capture_item(url)).unwrap();
    assert_eq!(
        DuplicatePolicy::Capture
            .find_url_duplicate(&db, url)
            .unwrap()
            .as_deref(),
        Some("Example")
    );
    assert_eq!(
        DuplicatePolicy::Manual
            .find_url_duplicate(&db, url)
            .unwrap()
            .as_deref(),
        Some("Example")
    );

    db.mark_error(id, "network failed").unwrap();
    assert!(DuplicatePolicy::Capture
        .find_url_duplicate(&db, url)
        .unwrap()
        .is_none());
    assert!(DuplicatePolicy::Manual
        .find_url_duplicate(&db, url)
        .unwrap()
        .is_some());
}

#[test]
fn capture_probe_rejects_html_and_too_small_files() {
    assert_eq!(
        capture_probe_rejection(&probe("text/html; charset=utf-8", Some(999_999)), 1024),
        Some("html")
    );
    assert_eq!(
        capture_probe_rejection(&probe("application/xhtml+xml", None), 1024),
        Some("html")
    );
    assert_eq!(
        capture_probe_rejection(&probe("application/octet-stream", Some(500)), 1024),
        Some("too_small")
    );
    assert_eq!(
        capture_probe_rejection(&probe("application/octet-stream", Some(1024)), 1024),
        None
    );
    assert_eq!(
        capture_probe_rejection(&probe("application/octet-stream", None), 1024),
        None
    );
    assert_eq!(
        capture_probe_rejection(&probe("application/octet-stream", Some(10)), 0),
        None
    );
}

#[test]
fn capture_probe_errors_classify_auth_failures() {
    assert_eq!(
        capture_probe_error_reason("URL probe failed with HTTP status 401"),
        "auth"
    );
    assert_eq!(
        capture_probe_error_reason("URL probe failed with HTTP status 403"),
        "auth"
    );
    assert_eq!(
        capture_probe_error_reason("URL probe failed with HTTP status 404"),
        "unavailable"
    );
    assert_eq!(
        capture_probe_error_reason("URL probe failed: connection refused"),
        "unavailable"
    );
}

#[test]
fn download_options_from_settings_uses_expected_defaults() {
    let mut settings = Settings::defaults("/tmp/downloads".to_string());
    settings.preset = "audio_mp3".to_string();
    let options = download_options_from_settings(&settings);
    assert_eq!(options.preset, "best");
    assert!(!options.allow_playlist);
    assert_eq!(options.engine, "auto");
    assert_eq!(options.download_mode, "auto");
    assert_eq!(options.scheduled_at, 0);
    assert!(options.trim_start.is_empty());
    assert!(options.video_format_id.is_empty());
    assert_eq!(options.connections, settings.idm_connections);

    settings.proxy = "http://127.0.0.1:8080".to_string();
    settings.rate_limit = "2M".to_string();
    let with_network = download_options_from_settings(&settings);
    assert_eq!(with_network.proxy, "http://127.0.0.1:8080");
    assert_eq!(with_network.rate_limit, "2M");
}

#[test]
fn request_context_moves_from_pending_to_queue_and_survives_cache_clear() {
    let dir = std::env::temp_dir().join(format!("zylra-ctx-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let db = Db::open(&dir.join("test.db")).unwrap();
    db.init(&dir.to_string_lossy()).unwrap();
    let state = AppState {
        db: std::sync::Arc::new(db),
        app_data_dir: dir.clone(),
        default_download_dir: dir.clone(),
        bridge_token: std::sync::Arc::new("test".to_string()),
        bridge_port: std::sync::Arc::new(std::sync::atomic::AtomicU16::new(0)),
        running: Default::default(),
        children: Default::default(),
        idm_cancels: Default::default(),
        turtle: Default::default(),
        rate: crate::idm_engine::rate_handle(None),
        scheduler: Default::default(),
        archive_notify: Default::default(),
        archive_busy: Default::default(),
        archive_cancels: Default::default(),
        playlist_expansions: Default::default(),
        media_prep_cancels: Default::default(),
        player_children: Default::default(),
        mpv: Default::default(),
        progress: Default::default(),
        request_contexts: Default::default(),
        pending_contexts: Default::default(),
        quit_prompt_open: std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
    };
    let url = "https://site.example/file.bin";
    state.pending_contexts.lock().unwrap().insert(
        url.to_string(),
        crate::models::RequestContext {
            referrer: "https://site.example/".to_string(),
            user_agent: "UA".to_string(),
            cookie: "a=b".to_string(),
            captured_url: url.to_string(),
        },
    );
    let context = lookup_request_context(&state, 42, url).unwrap();
    assert_eq!(context.cookie, "a=b");
    assert!(state.pending_contexts.lock().unwrap().is_empty());
    assert_eq!(
        lookup_request_context(&state, 42, url).unwrap().cookie,
        "a=b"
    );
    // Evicting the memory cache (scheduler after a failure/exit) must not lose
    // the captured context before the user can retry or restart the app.
    clear_request_context(&state, 42);
    let blob = state
        .db
        .load_request_context(42)
        .unwrap()
        .expect("encrypted context row");
    assert!(
        !blob.windows(b"a=b".len()).any(|window| window == b"a=b"),
        "cookie must never be stored in plaintext"
    );
    assert_eq!(
        lookup_request_context(&state, 42, url).unwrap().cookie,
        "a=b"
    );
    // Permanent cleanup happens with the queue row (completion/removal).
    clear_request_context(&state, 42);
    state.db.delete_request_context(42).unwrap();
    assert!(lookup_request_context(&state, 42, url).is_none());
    let _ = std::fs::remove_dir_all(dir);
}
