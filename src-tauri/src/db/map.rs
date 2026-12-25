use super::*;

pub(super) fn map_history(row: &Row<'_>) -> rusqlite::Result<HistoryItem> {
    Ok(HistoryItem {
        id: row.get(0)?,
        url: row.get(1)?,
        title: row.get(2)?,
        extractor: row.get(3)?,
        video_id: row.get(4)?,
        file_path: row.get(5)?,
        completed_at: row.get(6)?,
        thumbnail_url: row.get(7)?,
    })
}

pub(super) fn map_download_item(row: &Row<'_>) -> rusqlite::Result<DownloadItem> {
    let status: String = row.get(5)?;
    let raw_error: String = row.get(12)?;
    let (error_code, error) = if raw_error.trim().is_empty() {
        (String::new(), String::new())
    } else {
        crate::errors::classify(&raw_error)
    };
    Ok(DownloadItem {
        id: row.get(0)?,
        url: row.get(1)?,
        title: row.get(2)?,
        extractor: row.get(3)?,
        video_id: row.get(4)?,
        status: if status == "scheduled" {
            "queued".to_string()
        } else {
            status
        },
        progress: row.get(6)?,
        speed: row.get(7)?,
        eta: row.get(8)?,
        fragment_index: row
            .get::<_, Option<i64>>(9)?
            .and_then(|value| value.try_into().ok()),
        fragment_count: row
            .get::<_, Option<i64>>(10)?
            .and_then(|value| value.try_into().ok()),
        file_path: row.get(11)?,
        error,
        preset: row.get(13)?,
        created_at: row.get(14)?,
        updated_at: row.get(15)?,
        retry_count: row.get(16)?,
        engine: row.get(17)?,
        thumbnail_url: row.get(18)?,
        total_bytes: row.get(19)?,
        downloaded_bytes: row.get(20)?,
        connections: row.get(21)?,
        speed_bps: row.get(22)?,
        category: row.get(23)?,
        allow_playlist: row.get(24)?,
        download_subtitles: row.get(25)?,
        subtitle_langs: row.get(26)?,
        video_format_id: row.get(27)?,
        audio_format_id: row.get(28)?,
        batch_id: row.get(29)?,
        group_id: row.get(30)?,
        playlist_title: row.get(31)?,
        archive_state: row.get(32)?,
        archive_path: row.get(33)?,
        not_before: row.get(34)?,
        scheduled: row.get::<_, String>(5)? == "scheduled",
        error_code,
        mirrors: serde_json::from_str(&row.get::<_, String>(35)?).unwrap_or_default(),
        verified_checksum: row.get(36)?,
    })
}

pub(super) fn map_queue_row(row: &Row<'_>) -> rusqlite::Result<QueueRow> {
    Ok(QueueRow {
        id: row.get(0)?,
        url: row.get(1)?,
        title: row.get(2)?,
        extractor: row.get(3)?,
        video_id: row.get(4)?,
        status: row.get(5)?,
        progress: row.get(6)?,
        speed: row.get(7)?,
        eta: row.get(8)?,
        fragment_index: row
            .get::<_, Option<i64>>(9)?
            .and_then(|value| value.try_into().ok()),
        fragment_count: row
            .get::<_, Option<i64>>(10)?
            .and_then(|value| value.try_into().ok()),
        file_path: row.get(11)?,
        error: row.get(12)?,
        preset: row.get(13)?,
        created_at: row.get(14)?,
        updated_at: row.get(15)?,
        retry_count: row.get(16)?,
        template: row.get(17)?,
        download_dir: row.get(18)?,
        concurrent_fragments: row.get(19)?,
        sponsorblock_enabled: row.get(20)?,
        sponsorblock_mode: row.get(21)?,
        sponsorblock_categories: row.get(22)?,
        trim_start: row.get(23)?,
        trim_end: row.get(24)?,
        proxy: row.get(25)?,
        rate_limit: row.get(26)?,
        engine: row.get(27)?,
        thumbnail_url: row.get(28)?,
        total_bytes: row.get(29)?,
        downloaded_bytes: row.get(30)?,
        connections: row.get(31)?,
        speed_bps: row.get(32)?,
        expected_sha256: row.get(33)?,
        verified_sha256: row.get(34)?,
        allow_playlist: row.get(35)?,
        download_subtitles: row.get(36)?,
        subtitle_langs: row.get(37)?,
        category: row.get(38)?,
        etag: row.get(39)?,
        source_url: row.get(40)?,
        video_format_id: row.get(41)?,
        audio_format_id: row.get(42)?,
        batch_id: row.get(43)?,
        group_id: row.get(44)?,
        playlist_title: row.get(45)?,
        archive_json: row.get(46)?,
        archive_state: row.get(47)?,
        archive_path: row.get(48)?,
        not_before: row.get(49)?,
        download_mode: row.get(50)?,
        video_codec: row.get(51)?,
        video_container: row.get(52)?,
        embed_metadata: row.get(53)?,
        embed_thumbnail: row.get(54)?,
        last_modified: row.get(55)?,
        mirrors: row.get(56)?,
    })
}

pub(super) fn map_archive_job(row: &Row<'_>) -> rusqlite::Result<crate::models::ArchiveJob> {
    let failures_json: String = row.get(12)?;
    let failures = serde_json::from_str::<Vec<String>>(&failures_json).unwrap_or_default();
    Ok(crate::models::ArchiveJob {
        id: row.get(0)?,
        batch_id: row.get(1)?,
        group_id: row.get(2)?,
        name: row.get(3)?,
        format: row.get(4)?,
        state: row.get(5)?,
        progress: row.get(6)?,
        total_bytes: row.get(7)?,
        done_bytes: row.get(8)?,
        entry_count: row.get(9)?,
        path: row.get(10)?,
        error: row.get(11)?,
        failures,
        created_at: row.get(13)?,
        updated_at: row.get(14)?,
    })
}
