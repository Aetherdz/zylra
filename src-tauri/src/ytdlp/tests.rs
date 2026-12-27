use super::*;

#[test]
fn progress_marker_is_structured() {
    let parsed = parse_progress_marker("ZYLRAPROG: 42.5%| 3.20MiB/s|00:07|4|30").unwrap();
    assert_eq!(parsed.percent, 42.5);
    assert_eq!(parsed.speed.as_deref(), Some("3.20MiB/s"));
    assert_eq!(parsed.eta.as_deref(), Some("00:07"));
    assert_eq!(parsed.fragment_index, Some(4));
    assert_eq!(parsed.fragment_count, Some(30));

    let unknown =
        parse_progress_marker("[download] ZYLRAPROG:  0.0%| Unknown B/s|Unknown|NA|NA").unwrap();
    assert_eq!(unknown.percent, 0.0);
    assert_eq!(unknown.speed, None);
    assert_eq!(unknown.eta, None);
    assert_eq!(unknown.fragment_index, None);
    assert_eq!(unknown.fragment_count, None);
    assert!(parse_progress_marker("[download]  12.3% of 1MiB").is_none());
}

#[test]
fn progress_standard_line() {
    let parsed =
        parse_progress_line("[download]  12.3% of  100.00MiB at  5.00MiB/s ETA 00:10").unwrap();
    assert_eq!(parsed.percent, 12.3);
    assert_eq!(parsed.speed.as_deref(), Some("5.00MiB/s"));
    assert_eq!(parsed.eta.as_deref(), Some("00:10"));
    assert_eq!(parsed.fragment_index, None);
}

#[test]
fn progress_fragment_line() {
    let parsed =
        parse_progress_line("[download]  45.3% of ~ 10.00MiB at 1.20MiB/s ETA 00:12 (frag 3/20)")
            .unwrap();
    assert_eq!(parsed.percent, 45.3);
    assert_eq!(parsed.speed.as_deref(), Some("1.20MiB/s"));
    assert_eq!(parsed.eta.as_deref(), Some("00:12"));
    assert_eq!(parsed.fragment_index, Some(3));
    assert_eq!(parsed.fragment_count, Some(20));
}

#[test]
fn progress_unknown_speed_and_completed() {
    let parsed =
        parse_progress_line("[download]   0.0% of 1.23GiB at Unknown speed ETA Unknown").unwrap();
    assert_eq!(parsed.percent, 0.0);
    assert_eq!(parsed.speed, None);
    assert_eq!(parsed.eta, None);

    let completed = parse_progress_line("[download] 100% of 10.00MiB in 00:10").unwrap();
    assert_eq!(completed.percent, 100.0);
}

#[test]
fn progress_marker_includes_status_and_format() {
    let parsed = parse_progress_marker(
        "ZYLRAPROG: 58.1%| 7.54MiB/s|00:00|NA|NA|130048|223779|NA|downloading|395",
    )
    .unwrap();
    assert_eq!(parsed.downloaded_bytes, Some(130_048));
    assert_eq!(parsed.total_bytes, Some(223_779));
    assert_eq!(parsed.status.as_deref(), Some("downloading"));
    assert_eq!(parsed.format_id.as_deref(), Some("395"));

    let estimated = parse_progress_marker(
        "ZYLRAPROG: 5.8%|0.00B/s|Unknown|0|10|31744|NA|548400.0|downloading|0",
    )
    .unwrap();
    assert_eq!(estimated.downloaded_bytes, Some(31_744));
    assert_eq!(estimated.total_bytes, None);
    assert_eq!(estimated.total_bytes_estimate, Some(548_400));
    assert_eq!(estimated.fragment_index, Some(0));
    assert_eq!(estimated.fragment_count, Some(10));
}

#[test]
fn plan_line_parses_merged_and_single_formats() {
    let plan = parse_plan_line(
        "ZYLRAPLAN:395|223779|223778|251|252182|252180|NA|NA|NA|NA|NA|NA|395+251|NA|475961",
    )
    .unwrap();
    assert_eq!(plan.streams.len(), 2);
    assert_eq!(plan.streams[0].format_id, "395");
    assert_eq!(plan.streams[0].total_bytes, Some(223_779));
    assert!(plan.streams[0].total_exact);
    assert_eq!(plan.streams[1].format_id, "251");
    assert_eq!(plan.streams[1].total_bytes, Some(252_182));
    assert_eq!(plan.total_bytes, Some(223_779 + 252_182));

    let single =
        parse_plan_line("ZYLRAPLAN:NA|NA|NA|NA|NA|NA|NA|NA|NA|NA|NA|NA|395|NA|223780").unwrap();
    assert_eq!(single.streams.len(), 1);
    assert_eq!(single.streams[0].format_id, "395");
    assert_eq!(single.streams[0].total_bytes, Some(223_780));
    assert!(!single.streams[0].total_exact);
    assert_eq!(single.total_bytes, Some(223_780));

    // One missing stream size falls back to the merged approximation.
    let partial =
        parse_plan_line("ZYLRAPLAN:137|1000|NA|140|NA|NA|NA|NA|NA|NA|NA|NA|137+140|NA|1200")
            .unwrap();
    assert_eq!(partial.streams.len(), 2);
    assert_eq!(partial.streams[0].total_bytes, Some(1000));
    assert_eq!(partial.streams[1].total_bytes, None);
    assert_eq!(partial.total_bytes, Some(1200));

    assert!(parse_plan_line("ZYLRAPLAN:NA|NA|NA").is_none());
    assert!(parse_plan_line("nope").is_none());
}

fn marker(line: &str) -> ProgressUpdate {
    parse_progress_marker(line).unwrap()
}

#[test]
fn aggregator_keeps_merged_stream_totals_monotonic() {
    let mut aggregator = ProgressAggregator::new();
    aggregator.set_plan(
        parse_plan_line(
            "ZYLRAPLAN:395|223779|223778|251|252182|252180|NA|NA|NA|NA|NA|NA|395+251|NA|475961",
        )
        .unwrap(),
    );
    let lines = [
        "ZYLRAPROG:  0.5%|   1.00MiB/s|00:01|NA|NA|1024|223779|NA|downloading|395",
        "ZYLRAPROG:100.0%|  10.00MiB/s|00:00|NA|NA|223779|223779|NA|downloading|395",
        "ZYLRAPROG:100.0%|   4.00MiB/s|NA|NA|NA|223779|223779|NA|finished|395",
        "ZYLRAPROG:  0.4%|   1.00MiB/s|00:01|NA|NA|1024|252182|NA|downloading|251",
        "ZYLRAPROG: 50.0%|   1.00MiB/s|00:01|NA|NA|126091|252182|NA|downloading|251",
        "ZYLRAPROG:100.0%|   4.00MiB/s|NA|NA|NA|252182|252182|NA|finished|251",
    ];
    let mut previous_downloaded = 0;
    let mut previous_percent = 0.0;
    let mut last = None;
    for line in lines {
        let update = aggregator.push(marker(line));
        let downloaded = update.downloaded_bytes.unwrap();
        let total = update.total_bytes.unwrap();
        assert_eq!(total, 223_779 + 252_182);
        assert!(
            downloaded >= previous_downloaded,
            "{downloaded} < {previous_downloaded}"
        );
        assert!(update.percent >= previous_percent);
        previous_downloaded = downloaded;
        previous_percent = update.percent;
        last = Some(update);
    }
    let last = last.unwrap();
    assert_eq!(last.downloaded_bytes, Some(223_779 + 252_182));
    assert_eq!(last.percent, 100.0);
    assert_eq!(last.eta, None);
}

#[test]
fn aggregator_stabilises_fragment_estimates() {
    let mut aggregator = ProgressAggregator::new();
    aggregator.set_plan(
        parse_plan_line("ZYLRAPLAN:NA|NA|NA|NA|NA|NA|NA|NA|NA|NA|NA|NA|0|NA|NA").unwrap(),
    );
    let lines = [
        "ZYLRAPROG:  0.3%|     0.00B/s|Unknown|0|10|1024|NA|394800.0|downloading|0",
        "ZYLRAPROG:  5.8%|     0.00B/s|Unknown|0|10|31744|NA|548400.0|downloading|0",
        "ZYLRAPROG:  5.5%|     0.00B/s|Unknown|0|10|39480|NA|712240.0|downloading|0",
        "ZYLRAPROG:  5.0%|     0.00B/s|Unknown|1|10|39480|NA|789600.0|downloading|0",
        "ZYLRAPROG: 10.5%|     0.00B/s|Unknown|1|10|40504|NA|385400.0|downloading|0",
        "ZYLRAPROG: 13.4%|     0.00B/s|Unknown|2|10|77080|NA|573400.0|downloading|0",
        "ZYLRAPROG: 84.4%|   1.42MiB/s|Unknown|8|10|341004|NA|404137.7|downloading|0",
        "ZYLRAPROG: 90.9%|   1.42MiB/s|Unknown|10|10|387280|NA|426196.0|downloading|0",
        "ZYLRAPROG:100.0%|2.04MiB/s|NA|NA|NA|387280|387280|NA|finished|0",
    ];
    let mut previous_percent = 0.0;
    let mut total_after_estimate = None;
    let mut last = None;
    for line in lines {
        let update = aggregator.push(marker(line));
        assert!(update.percent >= previous_percent);
        previous_percent = update.percent;
        if let Some(total) = update.total_bytes {
            if total_after_estimate.is_none() && update.percent < 100.0 {
                total_after_estimate = Some(total);
            }
            // While downloading, the estimate stays locked instead of
            // following yt-dlp's swings between 385 KB and 789 KB.
            if update.percent < 100.0 {
                assert_eq!(Some(total), total_after_estimate);
            }
        }
        last = Some(update);
    }
    let last = last.unwrap();
    assert_eq!(total_after_estimate, Some(394_800));
    assert_eq!(last.total_bytes, Some(387_280));
    assert_eq!(last.downloaded_bytes, Some(387_280));
    assert_eq!(last.percent, 100.0);
}

#[test]
fn aggregator_clamps_retry_rewinds_and_handles_unknown_total() {
    let mut aggregator = ProgressAggregator::new();
    aggregator.set_plan(
        parse_plan_line("ZYLRAPLAN:NA|NA|NA|NA|NA|NA|NA|NA|NA|NA|NA|NA|mp4|NA|NA").unwrap(),
    );
    let mut previous_downloaded = 0;
    for line in [
        "ZYLRAPROG:  0.0%|1.00MiB/s|Unknown|NA|NA|1024|NA|NA|downloading|mp4",
        "ZYLRAPROG:  0.0%|1.00MiB/s|Unknown|NA|NA|130048|NA|NA|downloading|mp4",
        "ZYLRAPROG:  0.0%|1.00MiB/s|Unknown|NA|NA|2048|NA|NA|downloading|mp4",
        "ZYLRAPROG:  0.0%|1.00MiB/s|Unknown|NA|NA|523264|NA|NA|downloading|mp4",
    ] {
        let update = aggregator.push(marker(line));
        let downloaded = update.downloaded_bytes.unwrap();
        assert_eq!(update.total_bytes, None);
        assert!(downloaded >= previous_downloaded);
        previous_downloaded = downloaded;
    }
    let finished = aggregator.push(marker(
        "ZYLRAPROG:100.0%|1.00MiB/s|NA|NA|NA|983040|983040|NA|finished|mp4",
    ));
    assert_eq!(finished.downloaded_bytes, Some(983_040));
    assert_eq!(finished.total_bytes, Some(983_040));
    assert_eq!(finished.percent, 100.0);
}

#[test]
fn aggregator_resets_for_next_playlist_entry() {
    let mut aggregator = ProgressAggregator::new();
    aggregator.set_plan(
        parse_plan_line("ZYLRAPLAN:NA|NA|NA|NA|NA|NA|NA|NA|NA|NA|NA|NA|18|1000|NA").unwrap(),
    );
    let first = aggregator.push(marker(
        "ZYLRAPROG:100.0%|1.00MiB/s|NA|NA|NA|1000|1000|NA|finished|18",
    ));
    assert_eq!(first.percent, 100.0);

    aggregator.set_plan(
        parse_plan_line("ZYLRAPLAN:NA|NA|NA|NA|NA|NA|NA|NA|NA|NA|NA|NA|18|2000|NA").unwrap(),
    );
    let second = aggregator.push(marker(
        "ZYLRAPROG:  5.0%|1.00MiB/s|00:02|NA|NA|100|2000|NA|downloading|18",
    ));
    assert_eq!(second.downloaded_bytes, Some(100));
    assert_eq!(second.total_bytes, Some(2000));
    assert_eq!(second.percent, 5.0);
}

#[test]
fn aggregator_accepts_legacy_markers_without_plan() {
    let mut aggregator = ProgressAggregator::new();
    let first =
        aggregator.push(parse_progress_marker("ZYLRAPROG: 42.5%| 3.20MiB/s|00:07|4|30").unwrap());
    assert_eq!(first.percent, 42.5);
    assert_eq!(first.downloaded_bytes, None);
    assert_eq!(first.total_bytes, None);
}

#[test]
fn progress_rejects_non_progress_lines() {
    assert!(parse_progress_line("[download] Destination: file.mp4").is_none());
    assert!(parse_progress_line("[youtube] abc: Downloading webpage").is_none());
}

#[test]
fn metadata_and_file_markers_parse() {
    let meta = parse_metadata_line("ZYLRAMETA:youtube\tabc123\tMy title").unwrap();
    assert_eq!(meta.extractor, "youtube");
    assert_eq!(meta.id, "abc123");
    assert_eq!(meta.title, "My title");
    assert!(meta.thumbnail.is_empty());
    let meta = parse_metadata_line(
        "ZYLRAMETA:youtube\tabc123\tMy title\thttps://i.ytimg.com/vi/abc123/hq.jpg",
    )
    .unwrap();
    assert_eq!(meta.title, "My title");
    assert_eq!(meta.thumbnail, "https://i.ytimg.com/vi/abc123/hq.jpg");
    // yt-dlp writes "NA" when a video has no thumbnail.
    let meta = parse_metadata_line("ZYLRAMETA:youtube\tabc123\tMy title\tNA").unwrap();
    assert_eq!(meta.title, "My title");
    assert!(meta.thumbnail.is_empty());
    // A title with tabs still leaves the URL thumbnail at the end.
    let meta =
        parse_metadata_line("ZYLRAMETA:youtube\tabc123\tPart\tone\thttps://img/t.jpg").unwrap();
    assert_eq!(meta.title, "Part\tone");
    assert_eq!(meta.thumbnail, "https://img/t.jpg");
    assert!(is_video_path(Path::new("/tmp/Clip.MP4")));
    assert!(!is_video_path(Path::new("/tmp/song.mp3")));
    assert_eq!(
        parse_file_line("ZYLRAFILE:/tmp/a.mp4").as_deref(),
        Some("/tmp/a.mp4")
    );
    assert!(parse_file_line("nope").is_none());
    assert_eq!(
        parse_destination_line("[download] Destination: /tmp/a.mp4").as_deref(),
        Some("/tmp/a.mp4")
    );
    assert_eq!(
        parse_destination_line("[download] /tmp/a.mp4 has already been downloaded").as_deref(),
        Some("/tmp/a.mp4")
    );
}

#[test]
fn probe_output_parses_first_line() {
    let meta = parse_probe_output("youtube\tabc123\tHello\n").unwrap();
    assert_eq!(meta.extractor, "youtube");
    assert_eq!(meta.id, "abc123");
    assert_eq!(meta.title, "Hello");
}

#[test]
fn download_args_put_url_after_double_dash() {
    let item = QueueRow {
        id: 1,
        url: "https://example.com/v".to_string(),
        title: String::new(),
        extractor: String::new(),
        video_id: String::new(),
        status: "queued".to_string(),
        progress: 0.0,
        speed: String::new(),
        eta: String::new(),
        fragment_index: None,
        fragment_count: None,
        file_path: String::new(),
        error: String::new(),
        preset: "720p".to_string(),
        template: "%(title)s.%(ext)s".to_string(),
        download_dir: "/tmp".to_string(),
        concurrent_fragments: 4,
        sponsorblock_enabled: true,
        sponsorblock_mode: "mark".to_string(),
        sponsorblock_categories: "sponsor".to_string(),
        trim_start: "00:00:10".to_string(),
        trim_end: "00:01:00".to_string(),
        proxy: "socks5://127.0.0.1:1080".to_string(),
        rate_limit: "2M".to_string(),
        retry_count: 0,
        created_at: 0,
        updated_at: 0,
        engine: "ytdlp".to_string(),
        thumbnail_url: String::new(),
        total_bytes: 0,
        downloaded_bytes: 0,
        connections: 8,
        speed_bps: 0,
        expected_sha256: String::new(),
        verified_sha256: String::new(),
        allow_playlist: false,
        download_subtitles: false,
        subtitle_langs: String::new(),
        category: "Videos".to_string(),
        etag: String::new(),
        last_modified: String::new(),
        source_url: String::new(),
        video_format_id: String::new(),
        audio_format_id: String::new(),
        batch_id: "b1".to_string(),
        group_id: "b1.1".to_string(),
        playlist_title: String::new(),
        archive_json: String::new(),
        archive_state: String::new(),
        archive_path: String::new(),
        not_before: 0,
        download_mode: "auto".to_string(),
        video_codec: "auto".to_string(),
        video_container: "auto".to_string(),
        embed_metadata: false,
        embed_thumbnail: false,
        mirrors: String::new(),
    };
    let args = build_download_args(&item, Path::new("/tmp/%(title)s.%(ext)s")).unwrap();
    let position = args.iter().position(|arg| arg == "--").unwrap();
    assert_eq!(position, args.len() - 2);
    assert_eq!(args[position + 1], "https://example.com/v");
    assert!(args.contains(&"--concurrent-fragments".to_string()));
    assert!(args.contains(&"--progress-template".to_string()));
    assert!(args.contains(&PROGRESS_TEMPLATE.to_string()));
    assert!(args.contains(&"--no-quiet".to_string()));
    assert!(args.contains(&"--progress".to_string()));
    assert!(args.contains(&"--sponsorblock-mark".to_string()));
    assert!(args.contains(&"--download-sections".to_string()));
}

#[test]
fn custom_video_and_audio_formats_build_selector() {
    let mut item = QueueRow {
        id: 1,
        url: "https://example.com/v".to_string(),
        title: String::new(),
        extractor: String::new(),
        video_id: String::new(),
        status: "queued".to_string(),
        progress: 0.0,
        speed: String::new(),
        eta: String::new(),
        fragment_index: None,
        fragment_count: None,
        file_path: String::new(),
        error: String::new(),
        preset: "best".to_string(),
        template: "%(title)s.%(ext)s".to_string(),
        download_dir: "/tmp".to_string(),
        concurrent_fragments: 4,
        sponsorblock_enabled: false,
        sponsorblock_mode: "mark".to_string(),
        sponsorblock_categories: String::new(),
        trim_start: String::new(),
        trim_end: String::new(),
        proxy: String::new(),
        rate_limit: String::new(),
        retry_count: 0,
        created_at: 0,
        updated_at: 0,
        engine: "ytdlp".to_string(),
        thumbnail_url: String::new(),
        total_bytes: 0,
        downloaded_bytes: 0,
        connections: 8,
        speed_bps: 0,
        expected_sha256: String::new(),
        verified_sha256: String::new(),
        allow_playlist: false,
        download_subtitles: false,
        subtitle_langs: String::new(),
        category: "Videos".to_string(),
        etag: String::new(),
        last_modified: String::new(),
        source_url: String::new(),
        video_format_id: "137".to_string(),
        audio_format_id: "251".to_string(),
        batch_id: "b1".to_string(),
        group_id: "b1.1".to_string(),
        playlist_title: String::new(),
        archive_json: String::new(),
        archive_state: String::new(),
        archive_path: String::new(),
        not_before: 0,
        download_mode: "auto".to_string(),
        video_codec: "auto".to_string(),
        video_container: "auto".to_string(),
        embed_metadata: false,
        embed_thumbnail: false,
        mirrors: String::new(),
    };
    let args = build_download_args(&item, Path::new("/tmp/out.mp4")).unwrap();
    let idx = args.iter().position(|a| a == "-f").unwrap();
    assert_eq!(args[idx + 1], "137+251/137+ba/b");

    item.video_format_id = "audio_only".to_string();
    item.audio_format_id = "opus".to_string();
    let audio_args = build_download_args(&item, Path::new("/tmp/out.opus")).unwrap();
    assert!(audio_args.contains(&"--audio-format".to_string()));
    assert!(audio_args.contains(&"opus".to_string()));
}

#[test]
fn probe_cache_is_keyed_by_url() {
    let dir = std::env::temp_dir().join(format!("zylra-probe-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let url = "https://example.com/watch?v=1";
    let path = probe_cache_path(&dir, url);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, b"{\"title\":\"x\"}").unwrap();
    assert_eq!(
        fresh_probe_cache(&dir, url).as_deref(),
        Some(path.as_path())
    );
    assert!(fresh_probe_cache(&dir, "https://example.com/watch?v=2").is_none());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn probe_json_extracts_sorted_video_and_audio_formats() {
    let json = r#"{
            "extractor": "youtube",
            "id": "xyz",
            "title": "Demo Video",
            "duration": 125,
            "formats": [
                {"format_id": "18", "ext": "mp4", "height": 360, "vcodec": "avc1", "acodec": "mp4a", "tbr": 450.0},
                {"format_id": "137", "ext": "mp4", "height": 1080, "fps": 60, "vcodec": "avc1.640028", "acodec": "none", "tbr": 3200.0},
                {"format_id": "251", "ext": "webm", "vcodec": "none", "acodec": "opus", "abr": 160.0, "language": "en"}
            ]
        }"#;
    let (meta, formats) = parse_probe_json_formats(json).unwrap();
    assert_eq!(meta.title, "Demo Video");
    assert_eq!(meta.duration, "02:05");
    assert_eq!(formats.len(), 3);
    assert_eq!(formats[0].format_id, "137");
    assert_eq!(formats[0].height, Some(1080));
    assert_eq!(formats[2].format_id, "251");
    assert_eq!(formats[2].kind, "audio");
}

#[test]
fn flat_playlist_json_expands_http_entries_only() {
    let json = r#"{
            "entries": [
                {"_type": "playlist", "url": "https://example.com/sub"},
                {"id": "v1", "title": "First", "url": "https://www.youtube.com/watch?v=v1", "extractor_key": "Youtube"},
                {"id": "v2", "title": "Second", "webpage_url": "https://www.youtube.com/watch?v=v2", "extractor": "youtube"},
                {"id": "bad", "title": "Relative", "url": "bad-id-only"}
            ]
        }"#;
    let entries = parse_flat_playlist_document(json).1;
    assert_eq!(entries.len(), 2);
    assert_eq!(entries[0].video_id, "v1");
    assert_eq!(entries[0].extractor, "Youtube");
    assert_eq!(entries[1].url, "https://www.youtube.com/watch?v=v2");
}

#[test]
fn flat_playlist_reader_streams_more_than_the_probe_buffer() {
    let mut raw = String::from(r#"{"title":"Big list","entries":["#);
    for index in 0..20_000 {
        if index > 0 {
            raw.push(',');
        }
        raw.push_str(&format!(
                r#"{{"id":"v{index}","title":"Entry {index}","url":"https://example.com/v{index}","extractor_key":"Generic","formats":[{{"url":"https://cdn.example.com/{index}","filesize":123456}}]}}"#
            ));
    }
    raw.push_str("]}");
    assert!(raw.len() > MAX_DRAIN_BYTES);
    let (title, entries) = parse_flat_playlist_reader(raw.as_bytes()).unwrap();
    assert_eq!(title, "Big list");
    assert_eq!(entries.len(), 20_000);
    assert_eq!(entries[19_999].video_id, "v19999");
}

#[cfg(unix)]
#[test]
fn probe_playlist_parses_from_the_stdout_pipe() {
    use std::os::unix::fs::PermissionsExt;
    let dir = std::env::temp_dir().join(format!(
        "zylra-playlist-stub-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let stub = dir.join("yt-dlp");
    std::fs::write(
            &stub,
            "#!/bin/sh\nprintf '%s' '{\"title\":\"Pipe\",\"entries\":[{\"id\":\"a\",\"title\":\"A\",\"url\":\"https://example.com/a\"}]}'\n",
        )
        .unwrap();
    std::fs::set_permissions(&stub, std::fs::Permissions::from_mode(0o755)).unwrap();
    let (title, entries) = probe_playlist_with_title(&stub, "https://example.com/list");
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(title, "Pipe");
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].url, "https://example.com/a");
}

fn preference_item() -> QueueRow {
    QueueRow {
        id: 1,
        url: "https://example.com/v".to_string(),
        title: String::new(),
        extractor: String::new(),
        video_id: String::new(),
        status: "queued".to_string(),
        progress: 0.0,
        speed: String::new(),
        eta: String::new(),
        fragment_index: None,
        fragment_count: None,
        file_path: String::new(),
        error: String::new(),
        preset: "best".to_string(),
        template: "%(title)s.%(ext)s".to_string(),
        download_dir: "/tmp".to_string(),
        concurrent_fragments: 4,
        sponsorblock_enabled: false,
        sponsorblock_mode: "mark".to_string(),
        sponsorblock_categories: String::new(),
        trim_start: String::new(),
        trim_end: String::new(),
        proxy: String::new(),
        rate_limit: String::new(),
        retry_count: 0,
        created_at: 0,
        updated_at: 0,
        engine: "ytdlp".to_string(),
        thumbnail_url: String::new(),
        total_bytes: 0,
        downloaded_bytes: 0,
        connections: 8,
        speed_bps: 0,
        expected_sha256: String::new(),
        verified_sha256: String::new(),
        allow_playlist: false,
        download_subtitles: false,
        subtitle_langs: String::new(),
        category: "Videos".to_string(),
        etag: String::new(),
        last_modified: String::new(),
        source_url: String::new(),
        video_format_id: String::new(),
        audio_format_id: String::new(),
        batch_id: "b1".to_string(),
        group_id: "b1.1".to_string(),
        playlist_title: String::new(),
        archive_json: String::new(),
        archive_state: String::new(),
        archive_path: String::new(),
        not_before: 0,
        download_mode: "auto".to_string(),
        video_codec: "auto".to_string(),
        video_container: "auto".to_string(),
        embed_metadata: false,
        embed_thumbnail: false,
        mirrors: String::new(),
    }
}

fn flag_value<'a>(args: &'a [String], flag: &str) -> Option<&'a str> {
    let index = args.iter().position(|arg| arg == flag)?;
    args.get(index + 1).map(String::as_str)
}

#[test]
fn codec_and_container_preferences_build_expected_args() {
    let mut item = preference_item();
    item.video_codec = "h264".to_string();
    item.video_container = "mp4".to_string();
    item.embed_metadata = true;
    item.embed_thumbnail = true;
    let args = build_download_args(&item, Path::new("/tmp/out.%(ext)s")).unwrap();
    assert_eq!(flag_value(&args, "-S"), Some("vcodec:h264"));
    assert_eq!(flag_value(&args, "--merge-output-format"), Some("mp4"));
    assert_eq!(flag_value(&args, "--remux-video"), Some("mp4"));
    assert!(args.contains(&"--embed-metadata".to_string()));
    assert!(args.contains(&"--embed-thumbnail".to_string()));
    assert_eq!(flag_value(&args, "--convert-thumbnails"), Some("jpg"));

    let mut av1 = preference_item();
    av1.video_codec = "av1".to_string();
    av1.video_container = "mkv".to_string();
    let args = build_download_args(&av1, Path::new("/tmp/out.%(ext)s")).unwrap();
    assert_eq!(flag_value(&args, "-S"), Some("vcodec:av01"));
    assert_eq!(flag_value(&args, "--remux-video"), Some("mkv"));

    let mut webm = preference_item();
    webm.video_container = "webm".to_string();
    webm.embed_thumbnail = true;
    let args = build_download_args(&webm, Path::new("/tmp/out.%(ext)s")).unwrap();
    assert_eq!(flag_value(&args, "-S"), Some("vcodec:vp9"));
    assert_eq!(flag_value(&args, "--merge-output-format"), Some("webm"));
    assert_eq!(flag_value(&args, "--remux-video"), Some("webm"));
    // WebM has no usable cover slot for yt-dlp, so cover embedding is skipped.
    assert!(!args.contains(&"--embed-thumbnail".to_string()));
}

#[test]
fn explicit_video_format_overrides_codec_sort() {
    let mut item = preference_item();
    item.video_format_id = "137".to_string();
    item.video_codec = "h264".to_string();
    item.video_container = "mp4".to_string();
    let args = build_download_args(&item, Path::new("/tmp/out.%(ext)s")).unwrap();
    assert_eq!(flag_value(&args, "-f"), Some("137+ba/b"));
    assert!(!args.contains(&"-S".to_string()));
    assert_eq!(flag_value(&args, "--remux-video"), Some("mp4"));
}

#[test]
fn audio_mode_extracts_and_ignores_video_preferences() {
    let mut item = preference_item();
    item.preset = "1080p".to_string();
    item.video_format_id = "137".to_string();
    item.download_mode = "audio".to_string();
    item.video_codec = "av1".to_string();
    item.video_container = "webm".to_string();
    item.embed_metadata = true;
    item.embed_thumbnail = true;
    let args = build_download_args(&item, Path::new("/tmp/out.%(ext)s")).unwrap();
    assert_eq!(flag_value(&args, "-f"), Some("ba/b"));
    assert!(args.contains(&"-x".to_string()));
    assert_eq!(flag_value(&args, "--audio-format"), Some("mp3"));
    assert!(!args.contains(&"-S".to_string()));
    assert!(!args.contains(&"--merge-output-format".to_string()));
    assert!(!args.contains(&"--remux-video".to_string()));
    assert!(args.contains(&"--embed-metadata".to_string()));
    assert!(args.contains(&"--embed-thumbnail".to_string()));

    item.audio_format_id = "flac".to_string();
    let args = build_download_args(&item, Path::new("/tmp/out.%(ext)s")).unwrap();
    assert_eq!(flag_value(&args, "--audio-format"), Some("flac"));
    assert!(!args.contains(&"--embed-thumbnail".to_string()));
}

#[test]
fn mute_mode_uses_video_only_selectors() {
    let mut item = preference_item();
    item.download_mode = "mute".to_string();
    let args = build_download_args(&item, Path::new("/tmp/out.%(ext)s")).unwrap();
    assert_eq!(flag_value(&args, "-f"), Some("bv*/b"));

    item.preset = "720p".to_string();
    let args = build_download_args(&item, Path::new("/tmp/out.%(ext)s")).unwrap();
    assert_eq!(
        flag_value(&args, "-f"),
        Some("bv*[height<=720]/b[height<=720]/b")
    );

    item.preset = "audio_mp3".to_string();
    let args = build_download_args(&item, Path::new("/tmp/out.%(ext)s")).unwrap();
    assert_eq!(flag_value(&args, "-f"), Some("bv*/b"));
    assert!(!args.contains(&"-x".to_string()));

    item.preset = "best".to_string();
    item.video_format_id = "137".to_string();
    item.audio_format_id = "251".to_string();
    let args = build_download_args(&item, Path::new("/tmp/out.%(ext)s")).unwrap();
    assert_eq!(flag_value(&args, "-f"), Some("137/b"));
}

#[cfg(unix)]
#[test]
fn strip_audio_registers_and_cancels_child() {
    use std::os::unix::fs::PermissionsExt;
    let base = std::env::temp_dir().join(format!("zylra-strip-track-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let bin = base.join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    let pid_file = base.join("ffmpeg.pid");
    let ffmpeg = bin.join("ffmpeg");
    std::fs::write(
        &ffmpeg,
        format!("#!/bin/sh\necho $$ > '{}'\nsleep 30\n", pid_file.display()),
    )
    .unwrap();
    std::fs::set_permissions(&ffmpeg, std::fs::Permissions::from_mode(0o755)).unwrap();
    let media = base.join("video.mp4");
    std::fs::write(&media, b"fake media").unwrap();
    let children: Arc<Mutex<std::collections::HashMap<i64, crate::ChildHandle>>> =
        Arc::new(Mutex::new(std::collections::HashMap::new()));
    let app_data = base.clone();
    let handle_children = children.clone();
    let worker =
        thread::spawn(move || strip_audio_tracked(&app_data, &media, Some(&handle_children), 77));
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        if let Ok(text) = std::fs::read_to_string(&pid_file) {
            if text.trim().parse::<i32>().is_ok() {
                break;
            }
        }
        assert!(Instant::now() < deadline, "ffmpeg stub did not start");
        thread::sleep(Duration::from_millis(20));
    }
    let registered = loop {
        if let Ok(map) = children.lock() {
            if let Some(handle) = map.get(&77).cloned() {
                break handle;
            }
        }
        assert!(Instant::now() < deadline, "ffmpeg child was not registered");
        thread::sleep(Duration::from_millis(20));
    };
    {
        let mut child = registered.lock().unwrap();
        let pid = child.id() as i32;
        unsafe {
            libc::kill(-pid, libc::SIGTERM);
        }
        let _ = child.wait();
    }
    let result = worker.join().unwrap();
    assert!(result.is_err());
    assert!(!children.lock().unwrap().contains_key(&77));
    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn strip_audio_classifies_missing_file() {
    let error = strip_audio_tracked(
        Path::new("/tmp"),
        Path::new("/tmp/zylra-missing-file.mp4"),
        None,
        0,
    )
    .unwrap_err();
    let (code, detail) = crate::errors::parse(&error).expect("tagged error");
    assert_eq!(code, "download.postprocess_failed");
    assert!(detail.contains("missing"));
}

#[test]
fn postprocess_output_lines_report_final_media() {
    assert_eq!(
        parse_postprocess_file_line("[Merger] Merging formats into \"/tmp/Video [abc].mp4\""),
        Some("/tmp/Video [abc].mp4".to_string())
    );
    assert_eq!(
        parse_postprocess_file_line("[ExtractAudio] Destination: /tmp/Song [abc].mp3"),
        Some("/tmp/Song [abc].mp3".to_string())
    );
    assert_eq!(parse_postprocess_file_line("[Merger] something else"), None);
}

#[test]
fn explicit_video_never_falls_back_to_a_silent_stream() {
    let mut item = preference_item();
    item.video_format_id = "137".to_string();
    let args = build_download_args(&item, Path::new("/tmp/out.%(ext)s")).unwrap();
    assert_eq!(flag_value(&args, "-f"), Some("137+ba/b"));

    item.audio_format_id = "251".to_string();
    let args = build_download_args(&item, Path::new("/tmp/out.%(ext)s")).unwrap();
    assert_eq!(flag_value(&args, "-f"), Some("137+251/137+ba/b"));

    item.preset = "1080p".to_string();
    item.video_format_id.clear();
    item.audio_format_id = "251".to_string();
    let args = build_download_args(&item, Path::new("/tmp/out.%(ext)s")).unwrap();
    assert_eq!(
        flag_value(&args, "-f"),
        Some("bv*[height<=1080]+251/bv*[height<=1080]+ba/b[height<=1080]/b")
    );
}

#[test]
fn audio_only_mode_honours_a_raw_audio_stream() {
    let mut item = preference_item();
    item.video_format_id = "audio_only".to_string();
    item.audio_format_id = "251".to_string();
    let args = build_download_args(&item, Path::new("/tmp/out.%(ext)s")).unwrap();
    assert_eq!(flag_value(&args, "-f"), Some("251/ba/b"));
    assert!(args.contains(&"-x".to_string()));
    assert_eq!(flag_value(&args, "--audio-format"), Some("mp3"));

    item.video_format_id.clear();
    item.preset = "audio_mp3".to_string();
    let args = build_download_args(&item, Path::new("/tmp/out.%(ext)s")).unwrap();
    assert_eq!(flag_value(&args, "-f"), Some("251/ba/b"));
    assert_eq!(flag_value(&args, "--audio-format"), Some("mp3"));
}

#[cfg(unix)]
#[test]
fn run_with_timeout_drains_large_output_without_deadlock() {
    let args: Vec<String> = vec![
        "-c".to_string(),
        "i=0; while [ $i -lt 2000 ]; do printf '%0100d\\n' 0; i=$((i+1)); done".to_string(),
    ];
    let started = Instant::now();
    let output = run_with_timeout(Path::new("sh"), &args, Duration::from_secs(10))
        .expect("verbose output must not time out");
    assert!(output.status.success());
    assert!(
        output.stdout.len() > 200_000,
        "expected the full output, got {} bytes",
        output.stdout.len()
    );
    assert!(started.elapsed() < Duration::from_secs(8));
}

#[cfg(unix)]
#[test]
fn run_with_timeout_returns_promptly_after_killing_a_slow_child() {
    let args: Vec<String> = vec!["-c".to_string(), "sleep 5".to_string()];
    let started = Instant::now();
    let output = run_with_timeout(Path::new("sh"), &args, Duration::from_millis(150));
    assert!(output.is_none());
    assert!(started.elapsed() < Duration::from_secs(2));
}

#[cfg(unix)]
#[test]
fn cover_embedding_requires_ffprobe_next_to_managed_ffmpeg() {
    use std::os::unix::fs::PermissionsExt;
    let dir = std::env::temp_dir().join(format!("zylra-ffprobe-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let bin = dir.join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    let ffmpeg = bin.join("ffmpeg");
    std::fs::write(&ffmpeg, b"#!/bin/sh\n").unwrap();
    std::fs::set_permissions(&ffmpeg, std::fs::Permissions::from_mode(0o755)).unwrap();
    assert!(!ffprobe_available(Some(&dir)));

    let mut item = preference_item();
    item.embed_thumbnail = true;
    item.video_codec = "h264".to_string();
    item.video_container = "mp4".to_string();
    let args =
        build_download_args_with_tools(&item, Path::new("/tmp/out.%(ext)s"), Some(&dir)).unwrap();
    assert!(!args.contains(&"--embed-thumbnail".to_string()));

    let ffprobe = bin.join("ffprobe");
    std::fs::write(&ffprobe, b"#!/bin/sh\n").unwrap();
    std::fs::set_permissions(&ffprobe, std::fs::Permissions::from_mode(0o755)).unwrap();
    assert!(ffprobe_available(Some(&dir)));
    let args =
        build_download_args_with_tools(&item, Path::new("/tmp/out.%(ext)s"), Some(&dir)).unwrap();
    assert!(args.contains(&"--embed-thumbnail".to_string()));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn context_args_carry_referrer_user_agent_and_cookies() {
    use crate::models::RequestContext;

    let item = preference_item();
    let context = RequestContext {
        referrer: "https://origin.example/page".to_string(),
        user_agent: "ZylraCapture/1.0".to_string(),
        cookie: "session=topsecret".to_string(),
        captured_url: "https://origin.example/page".to_string(),
    };
    let cookies_file = Path::new("/tmp/zylra-capture-cookies.txt");
    let args = build_download_args_with_context(
        &item,
        Path::new("/tmp/out.%(ext)s"),
        None,
        Some(&context),
        Some(cookies_file),
        "firefox",
    )
    .unwrap();
    assert_eq!(
        flag_value(&args, "--referer"),
        Some("https://origin.example/page")
    );
    assert_eq!(flag_value(&args, "--user-agent"), Some("ZylraCapture/1.0"));
    assert_eq!(
        flag_value(&args, "--cookies"),
        Some("/tmp/zylra-capture-cookies.txt")
    );
    assert!(!args.contains(&"--cookies-from-browser".to_string()));
    let output_index = args.iter().position(|arg| arg == "-o").unwrap();
    for flag in ["--referer", "--user-agent", "--cookies"] {
        assert!(args.iter().position(|arg| arg == flag).unwrap() < output_index);
    }
    assert_eq!(
        args.iter().position(|arg| arg == "--").unwrap(),
        args.len() - 2
    );

    let empty = RequestContext {
        referrer: "  ".to_string(),
        user_agent: String::new(),
        cookie: String::new(),
        captured_url: "https://origin.example/page".to_string(),
    };
    let args = build_download_args_with_context(
        &item,
        Path::new("/tmp/out.%(ext)s"),
        None,
        Some(&empty),
        None,
        "",
    )
    .unwrap();
    assert!(!args.contains(&"--referer".to_string()));
    assert!(!args.contains(&"--user-agent".to_string()));
    assert!(!args.contains(&"--cookies".to_string()));
    assert!(!args.contains(&"--cookies-from-browser".to_string()));
}

#[test]
fn context_rejects_header_injection_characters() {
    use crate::models::RequestContext;

    let item = preference_item();
    for bad in [
        "https://a.example\r\nX-Injected: 1",
        "https://a.example\n",
        "a\0b",
    ] {
        let context = RequestContext {
            referrer: bad.to_string(),
            user_agent: "Agent".to_string(),
            cookie: String::new(),
            captured_url: "https://origin.example/page".to_string(),
        };
        assert!(build_download_args_with_context(
            &item,
            Path::new("/tmp/out.%(ext)s"),
            None,
            Some(&context),
            None,
            "",
        )
        .is_err());
    }
    for bad in ["Agent\r\nX-Injected: 1", "Agent\n", "Agent\0"] {
        let context = RequestContext {
            referrer: "https://a.example".to_string(),
            user_agent: bad.to_string(),
            cookie: String::new(),
            captured_url: "https://origin.example/page".to_string(),
        };
        assert!(build_download_args_with_context(
            &item,
            Path::new("/tmp/out.%(ext)s"),
            None,
            Some(&context),
            None,
            "",
        )
        .is_err());
    }
}

#[test]
fn manual_links_allow_browser_cookies_but_captured_jobs_ignore_them() {
    use crate::models::RequestContext;

    let item = preference_item();
    let args = build_download_args_with_context(
        &item,
        Path::new("/tmp/out.%(ext)s"),
        None,
        None,
        None,
        " Firefox ",
    )
    .unwrap();
    assert_eq!(flag_value(&args, "--cookies-from-browser"), Some("firefox"));

    let args = build_download_args_with_context(
        &item,
        Path::new("/tmp/out.%(ext)s"),
        None,
        None,
        None,
        "",
    )
    .unwrap();
    assert!(!args.contains(&"--cookies-from-browser".to_string()));

    assert!(build_download_args_with_context(
        &item,
        Path::new("/tmp/out.%(ext)s"),
        None,
        None,
        None,
        "lynx",
    )
    .is_err());

    let context = RequestContext {
        referrer: String::new(),
        user_agent: String::new(),
        cookie: "session=topsecret".to_string(),
        captured_url: "https://origin.example/page".to_string(),
    };
    let args = build_download_args_with_context(
        &item,
        Path::new("/tmp/out.%(ext)s"),
        None,
        Some(&context),
        None,
        "firefox",
    )
    .unwrap();
    assert!(!args.contains(&"--cookies-from-browser".to_string()));
}

#[test]
fn temp_cookie_file_writes_netscape_jar_and_removes_on_drop() {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_nanos())
        .unwrap_or(0);
    let dir = std::env::temp_dir().join(format!("zylra-cookie-jar-{}-{nanos}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();

    let jar = write_temp_cookies(
        &dir,
        "https://example.com/watch?v=1",
        "sid=abc123; theme=dark; bad\t=val; =empty; ctrl=a\nb; nul\0=x",
    )
    .unwrap();
    let path = jar.path().to_path_buf();
    assert_eq!(path.parent(), Some(dir.join("tmp").as_path()));
    assert!(path
        .file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| name.starts_with("cookies-") && name.ends_with(".txt")));
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(
            std::fs::metadata(&path).unwrap().permissions().mode() & 0o777,
            0o600
        );
        assert_eq!(
            std::fs::metadata(dir.join("tmp"))
                .unwrap()
                .permissions()
                .mode()
                & 0o777,
            0o700
        );
    }
    let body = std::fs::read_to_string(&path).unwrap();
    assert!(body.starts_with("# Netscape HTTP Cookie File\n"));
    assert!(body.contains(".example.com\tTRUE\t/\tTRUE\t0\tsid\tabc123\n"));
    assert!(body.contains(".example.com\tTRUE\t/\tTRUE\t0\ttheme\tdark\n"));
    assert!(!body.contains("bad\t"));
    assert!(!body.contains("=empty"));
    assert!(!body.contains("ctrl"));
    assert!(!body.contains("nul"));
    assert_eq!(body.lines().count(), 3);
    drop(jar);
    assert!(!path.exists());

    let http_jar = write_temp_cookies(&dir, "http://127.0.0.1:8080/v", "token=xyz").unwrap();
    let http_body = std::fs::read_to_string(http_jar.path()).unwrap();
    assert!(http_body.contains("127.0.0.1\tFALSE\t/\tFALSE\t0\ttoken\txyz\n"));
    drop(http_jar);

    assert!(write_temp_cookies(&dir, "file:///etc/passwd", "a=b").is_err());
    assert!(write_temp_cookies(&dir, "https://example.com/v", "bad-header").is_err());
    assert!(write_temp_cookies(&dir, "https://example.com/v", "a=b\rc=d").is_err());
    let _ = std::fs::remove_dir_all(&dir);
}
