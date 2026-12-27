use super::{
    allocate_destination, cleanup_partial_files, ensure_free_space, is_link_expired_error,
    mirror_probe_compatible, normalize_mirrors, restartable_status, source_candidates, MAX_MIRRORS,
};
use crate::db::Db;
use crate::idm_engine::{segment_store_path, segmented_part_path, single_part_path};
use std::path::Path;

fn test_queue_item(url: &str) -> crate::models::NewQueueItem {
    crate::models::NewQueueItem {
        url: url.to_string(),
        title: String::new(),
        extractor: String::new(),
        video_id: String::new(),
        preset: "best".to_string(),
        template: "%(title)s.%(ext)s".to_string(),
        download_dir: "/tmp/zylra-downloads".to_string(),
        concurrent_fragments: 4,
        sponsorblock_enabled: false,
        sponsorblock_mode: "mark".to_string(),
        sponsorblock_categories: String::new(),
        trim_start: String::new(),
        trim_end: String::new(),
        proxy: String::new(),
        rate_limit: String::new(),
        engine: "idm".to_string(),
        thumbnail_url: String::new(),
        connections: 4,
        allow_playlist: false,
        download_subtitles: false,
        subtitle_langs: String::new(),
        category: String::new(),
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
fn restartable_statuses_cover_failed_canceled_and_paused() {
    assert!(restartable_status("error"));
    assert!(restartable_status("canceled"));
    assert!(restartable_status("paused"));
    assert!(!restartable_status("downloading"));
    assert!(!restartable_status("queued"));
    assert!(!restartable_status("completed"));
}

#[test]
fn restart_cleanup_removes_every_partial_file() {
    let dir = std::env::temp_dir().join(format!("zylra-restart-cleanup-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let dest = dir.join("movie.mp4");
    std::fs::write(single_part_path(&dest), b"partial").unwrap();
    std::fs::write(segment_store_path(&dest), b"segments").unwrap();
    std::fs::write(segmented_part_path(&dest, 0), b"old").unwrap();
    std::fs::write(segmented_part_path(&dest, 63), b"old").unwrap();
    std::fs::write(&dest, b"complete file must survive").unwrap();

    cleanup_partial_files(Path::new(&dest));

    assert!(!single_part_path(&dest).exists());
    assert!(!segment_store_path(&dest).exists());
    assert!(!segmented_part_path(&dest, 0).exists());
    assert!(!segmented_part_path(&dest, 63).exists());
    assert!(dest.exists());
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn destination_allocation_reserves_unique_names() {
    let db = Db::in_memory().unwrap();
    db.init("/tmp/zylra-downloads").unwrap();
    let dir = std::env::temp_dir().join(format!("zylra-allocation-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let first = allocate_destination(&db, 1, &dir, "setup.exe", true).unwrap();
    let second = allocate_destination(&db, 2, &dir, "setup.exe", true).unwrap();
    assert_eq!(first, dir.join("setup.exe"));
    assert_eq!(second, dir.join("setup (1).exe"));
    assert!(segment_store_path(&first).exists());
    assert!(segment_store_path(&second).exists());
    // A final file that appears later also forces a new name.
    std::fs::write(&first, b"already here").unwrap();
    let third = allocate_destination(&db, 3, &dir, "setup.exe", false).unwrap();
    assert_eq!(third, dir.join("setup (2).exe"));
    assert!(single_part_path(&third).exists());
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn free_space_check_rejects_impossible_reservations() {
    let dir = std::env::temp_dir().join(format!("zylra-space-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let available = fs2::available_space(&dir).unwrap();
    ensure_free_space(&dir, 0).unwrap();
    // Free space can change between the measurement and the check while other
    // tests and runner processes write to the same disk, so leave a margin.
    let comfortable = available.saturating_sub(64 * 1024 * 1024);
    ensure_free_space(&dir, comfortable).unwrap();
    let impossible = available.saturating_add(1024 * 1024 * 1024);
    let error = ensure_free_space(&dir, impossible).unwrap_err();
    assert!(error.starts_with("disk.full:"), "unexpected error: {error}");
    assert!(error.contains("not enough free space"));
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn remaining_bytes_subtracts_checkpointed_segments() {
    use crate::models::SegmentRecord;
    let resume = vec![
        SegmentRecord {
            index: 0,
            start: 0,
            end: 99,
            downloaded: 40,
        },
        SegmentRecord {
            index: 1,
            start: 100,
            end: 199,
            downloaded: 100,
        },
    ];
    assert_eq!(super::remaining_bytes(200, &resume), 60);
    assert_eq!(super::remaining_bytes(200, &[]), 200);
    assert_eq!(super::remaining_bytes(50, &resume), 0);
}

#[test]
fn mirror_lists_are_validated_and_deduplicated() {
    let primary = "https://example.com/file.bin";
    let cleaned = normalize_mirrors(
        primary,
        vec![
            " https://mirror.example.com/file.bin ".to_string(),
            "https://mirror.example.com/file.bin".to_string(),
            primary.to_string(),
            "".to_string(),
        ],
    )
    .unwrap();
    assert_eq!(cleaned, vec!["https://mirror.example.com/file.bin"]);
    assert!(normalize_mirrors(primary, vec!["ftp://example.com/file.bin".to_string()]).is_err());
    assert!(normalize_mirrors(primary, vec!["file:///etc/passwd".to_string()]).is_err());
    let many: Vec<String> = (0..(MAX_MIRRORS + 1))
        .map(|index| format!("https://mirror{index}.example.com/file.bin"))
        .collect();
    let error = normalize_mirrors(primary, many).unwrap_err();
    assert!(
        error.starts_with("url.too_many:"),
        "unexpected error: {error}"
    );
}

#[test]
fn source_candidates_order_working_then_primary_then_mirrors() {
    let db = Db::in_memory().unwrap();
    db.init("/tmp/zylra-downloads").unwrap();
    let id = db
        .insert_queue(&test_queue_item("https://example.com/file.bin"))
        .unwrap();
    db.set_engine_info(
        id,
        &crate::db::EngineInfo {
            engine: "idm",
            etag: "\"abc\"",
            last_modified: "",
            source_url: "https://working.example.com/file.bin",
            total_bytes: 10,
            connections: 4,
        },
    )
    .unwrap();
    db.set_queue_mirrors(
        id,
        r#"["https://mirror1.example.com/file.bin","https://mirror2.example.com/file.bin"]"#,
    )
    .unwrap();
    let row = db.get_queue_row(id).unwrap().unwrap();
    assert_eq!(
        source_candidates(&row),
        vec![
            "https://working.example.com/file.bin",
            "https://example.com/file.bin",
            "https://mirror1.example.com/file.bin",
            "https://mirror2.example.com/file.bin",
        ]
    );
}

#[test]
fn mirror_probe_requires_matching_size_and_validator_for_progress() {
    let probe = crate::idm_engine::ProbeResult {
        url: "https://mirror.example.com/file.bin".to_string(),
        final_url: "https://mirror.example.com/file.bin".to_string(),
        content_length: Some(100),
        accepts_ranges: true,
        etag: "\"v1\"".to_string(),
        last_modified: String::new(),
        content_type: String::new(),
        file_name: "file.bin".to_string(),
        requires_https: true,
    };
    assert!(mirror_probe_compatible(100, "\"v1\"", "", &probe));
    assert!(!mirror_probe_compatible(100, "\"v2\"", "", &probe));
    assert!(!mirror_probe_compatible(101, "\"v1\"", "", &probe));
    assert!(mirror_probe_compatible(100, "", "", &probe));
    let mut no_length = probe.clone();
    no_length.content_length = None;
    assert!(!mirror_probe_compatible(100, "", "", &no_length));
    assert!(mirror_probe_compatible(0, "\"v1\"", "", &no_length));
    // Last-Modified is used only when no ETag was saved.
    let by_date = crate::idm_engine::ProbeResult {
        etag: String::new(),
        last_modified: "Wed, 01 Jan 2026 00:00:00 GMT".to_string(),
        ..probe.clone()
    };
    assert!(mirror_probe_compatible(
        100,
        "",
        "Wed, 01 Jan 2026 00:00:00 GMT",
        &by_date
    ));
}

#[test]
fn expired_link_error_matches_http_statuses() {
    assert!(is_link_expired_error(
        "download failed with HTTP status 403"
    ));
    assert!(is_link_expired_error(
        "segment 2 failed with http status 410"
    ));
    // Segmented chunks report a Refused/403 as `HTTP 403 Forbidden` without
    // the word "status"; mirrors must still switch instead of failing.
    assert!(is_link_expired_error(
        "segment failed with HTTP 403 Forbidden"
    ));
    assert!(is_link_expired_error(
        "download failed with HTTP 403 Forbidden"
    ));
    assert!(is_link_expired_error(
        "segment failed with HTTP 451 Unavailable For Legal Reasons"
    ));
    assert!(!is_link_expired_error(
        "download failed with HTTP status 500"
    ));
    assert!(!is_link_expired_error("disk full"));
}
