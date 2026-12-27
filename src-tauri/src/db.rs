use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};
use std::time::{SystemTime, UNIX_EPOCH};

use rusqlite::{params, Connection, OptionalExtension, Row};

use crate::models::{
    DownloadItem, HistoryCursor, HistoryItem, HistoryPage, NewQueueItem, QueueRow, SegmentRecord,
    Settings, Telemetry, TelemetryItem,
};

/// Segment checkpoints upsert existing rows so quiet intervals keep row
/// identity; `replace_segments` removes rows outside the new plan in the same
/// transaction so stale segments never survive a plan change.
const UPSERT_SEGMENT_SQL: &str = "INSERT INTO download_segments
        (queue_id, segment_index, start_byte, end_byte, downloaded, updated_at)
     VALUES (?1, ?2, ?3, ?4, ?5, ?6)
     ON CONFLICT(queue_id, segment_index) DO UPDATE SET
        start_byte = excluded.start_byte,
        end_byte = excluded.end_byte,
        downloaded = excluded.downloaded,
        updated_at = excluded.updated_at";

/// Replaces the whole segment set for one job inside `transaction`: rows not
/// present in the new plan are deleted and every new segment is upserted.
fn replace_segments(
    transaction: &rusqlite::Transaction<'_>,
    queue_id: i64,
    segments: &[SegmentRecord],
    now: i64,
) -> Result<(), String> {
    let existing: Vec<u32> = {
        let mut statement = transaction
            .prepare("SELECT segment_index FROM download_segments WHERE queue_id = ?1")
            .map_err(|error| format!("cannot prepare segment list: {error}"))?;
        let rows = statement
            .query_map(params![queue_id], |row| row.get::<_, u32>(0))
            .map_err(|error| format!("cannot list segments: {error}"))?;
        rows.collect::<Result<Vec<_>, _>>()
            .map_err(|error| format!("cannot map segments: {error}"))?
    };
    for index in existing {
        if !segments.iter().any(|segment| segment.index == index) {
            transaction
                .execute(
                    "DELETE FROM download_segments WHERE queue_id = ?1 AND segment_index = ?2",
                    params![queue_id, index],
                )
                .map_err(|error| format!("cannot remove stale segment: {error}"))?;
        }
    }
    for segment in segments {
        transaction
            .execute(
                UPSERT_SEGMENT_SQL,
                params![
                    queue_id,
                    segment.index,
                    segment.start,
                    segment.end,
                    segment.downloaded,
                    now,
                ],
            )
            .map_err(|error| format!("cannot upsert segment: {error}"))?;
    }
    Ok(())
}

pub struct Db {
    conn: Mutex<Connection>,
    data_dir: Option<PathBuf>,
}

pub fn now_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs() as i64)
        .unwrap_or(0)
}

/// Completed downloads only count as duplicates while the file is still on
/// disk; a deleted file must be downloadable again.
fn stored_file_exists(file_path: &str) -> bool {
    let trimmed = file_path.trim();
    !trimmed.is_empty() && Path::new(trimmed).is_file()
}

pub fn resume_target(status: &str) -> Option<&'static str> {
    match status {
        "paused" | "error" | "canceled" => Some("queued"),
        _ => None,
    }
}

/// Marker stored in `video_id` (with an empty extractor) for queue rows that
/// are still playlist placeholders waiting to be enumerated. Both process
/// startup recovery and the scheduler use it to route the row back through
/// playlist expansion instead of downloading the whole playlist as one file.
pub const PLAYLIST_PENDING_ID: &str = "__zylra_playlist_pending__";

/// Statuses that can be paused from the UI.
pub fn pausable(status: &str) -> bool {
    matches!(status, "queued" | "downloading" | "expanding" | "scheduled")
}

#[cfg(test)]
pub fn recover_interrupted_status(status: &str) -> &'static str {
    if status == "downloading" {
        "paused"
    } else {
        match status {
            "queued" => "queued",
            "expanding" => "queued",
            "scheduled" => "scheduled",
            "paused" => "paused",
            "completed" => "completed",
            "error" => "error",
            "canceled" => "canceled",
            _ => "paused",
        }
    }
}
mod map;
mod migrations;
mod settings;
mod thumbnails;

use map::*;
use migrations::*;
use settings::{read_settings, write_settings_params, SETTINGS_SELECT, SETTINGS_WRITE};
use thumbnails::*;

pub use settings::{EngineInfo, ProgressWrite};

impl Db {
    pub fn open(path: &Path) -> Result<Self, String> {
        let conn =
            Connection::open(path).map_err(|error| format!("cannot open database: {error}"))?;
        let data_dir = path
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
            .map(Path::to_path_buf);
        Self::from_connection(conn, data_dir)
    }

    pub fn in_memory() -> Result<Self, String> {
        let conn = Connection::open_in_memory()
            .map_err(|error| format!("cannot open in-memory database: {error}"))?;
        Self::from_connection(conn, None)
    }

    fn from_connection(conn: Connection, data_dir: Option<PathBuf>) -> Result<Self, String> {
        conn.execute_batch(
            "PRAGMA journal_mode = WAL;
             PRAGMA foreign_keys = ON;
             PRAGMA busy_timeout = 5000;
             PRAGMA synchronous = NORMAL;",
        )
        .map_err(|error| format!("cannot configure database: {error}"))?;
        Ok(Self {
            conn: Mutex::new(conn),
            data_dir,
        })
    }

    fn lock(&self) -> Result<MutexGuard<'_, Connection>, String> {
        self.conn
            .lock()
            .map_err(|_| "database lock poisoned".to_string())
    }

    pub fn init(&self, default_download_dir: &str) -> Result<(), String> {
        let conn = self.lock()?;
        migrate(&conn)?;
        if let Some(data_dir) = self.data_dir.as_deref() {
            migrate_embedded_thumbnails(&conn, data_dir)?;
        }

        let defaults = Settings::defaults(default_download_dir.to_string());
        conn.execute(
            "INSERT OR IGNORE INTO settings
             (id, download_dir, language, preset, template, concurrent_fragments,
              sponsorblock_enabled, sponsorblock_mode, sponsorblock_categories,
              proxy, rate_limit)
             VALUES (1, ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
            params![
                defaults.download_dir,
                defaults.language,
                defaults.preset,
                defaults.template,
                defaults.concurrent_fragments,
                defaults.sponsorblock_enabled,
                defaults.sponsorblock_mode,
                defaults.sponsorblock_categories,
                defaults.proxy,
                defaults.rate_limit,
            ],
        )
        .map_err(|error| format!("cannot seed settings: {error}"))?;
        Ok(())
    }

    /// Replaces a legacy default download folder with the platform one. Only
    /// an empty value or the exact old default moves, so a folder the user
    /// chose is never touched.
    pub fn adopt_download_dir(&self, legacy: &Path, replacement: &str) -> Result<(), String> {
        let conn = self.lock()?;
        conn.execute(
            "UPDATE settings
             SET download_dir = ?1
             WHERE trim(download_dir) = '' OR download_dir = ?2",
            params![replacement, legacy.to_string_lossy()],
        )
        .map_err(|error| format!("cannot move the default download folder: {error}"))?;
        Ok(())
    }

    pub fn get_settings(&self) -> Result<Settings, String> {
        let conn = self.lock()?;
        conn.query_row(SETTINGS_SELECT, [], read_settings)
            .map_err(|error| format!("cannot read settings: {error}"))
    }

    pub fn update_download_dir(&self, download_dir: &str) -> Result<(), String> {
        let conn = self.lock()?;
        conn.execute(
            "UPDATE settings SET download_dir = ?1 WHERE id = 1",
            params![download_dir],
        )
        .map_err(|error| format!("cannot update download directory: {error}"))?;
        Ok(())
    }

    pub fn save_settings(&self, settings: &Settings) -> Result<(), String> {
        let conn = self.lock()?;
        let params = write_settings_params(settings);
        conn.execute(SETTINGS_WRITE, params.as_slice())
            .map_err(|error| format!("cannot save settings: {error}"))?;
        Ok(())
    }

    pub fn insert_queue(&self, item: &NewQueueItem) -> Result<i64, String> {
        let conn = self.lock()?;
        let now = now_secs();
        conn.execute(
            "INSERT INTO queue
             (url, title, extractor, video_id, status, progress, speed, eta,
              fragment_index, fragment_count, file_path, error, preset, template,
              download_dir, concurrent_fragments, sponsorblock_enabled,
              sponsorblock_mode, sponsorblock_categories, trim_start, trim_end,
              proxy, rate_limit, retry_count, created_at, updated_at,
              engine, thumbnail_url, connections, allow_playlist, download_subtitles,
              subtitle_langs, category, video_format_id, audio_format_id,
              batch_id, group_id, playlist_title, archive_json, not_before,
              download_mode, video_codec, video_container, embed_metadata,
              embed_thumbnail, expected_sha256)
             VALUES (?1, ?2, ?3, ?4, 'queued', 0, '', '', NULL, NULL, '', '',
                     ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, 0, ?16, ?16,
                     ?17, ?18, ?19, ?20, ?21, ?22, ?23, ?24, ?25, ?26, ?27, ?28, ?29,
                     ?30, ?31, ?32, ?33, ?34, ?35, ?36)",
            params![
                item.url,
                item.title,
                item.extractor,
                item.video_id,
                item.preset,
                item.template,
                item.download_dir,
                item.concurrent_fragments,
                item.sponsorblock_enabled,
                item.sponsorblock_mode,
                item.sponsorblock_categories,
                item.trim_start,
                item.trim_end,
                item.proxy,
                item.rate_limit,
                now,
                item.engine,
                item.thumbnail_url,
                item.connections,
                item.allow_playlist,
                item.download_subtitles,
                item.subtitle_langs,
                item.category,
                item.video_format_id,
                item.audio_format_id,
                item.batch_id,
                item.group_id,
                item.playlist_title,
                item.archive_json,
                item.not_before,
                item.download_mode,
                item.video_codec,
                item.video_container,
                item.embed_metadata,
                item.embed_thumbnail,
                item.expected_sha256,
            ],
        )
        .map_err(|error| format!("cannot add queue item: {error}"))?;
        Ok(conn.last_insert_rowid())
    }

    fn query_queue_items<P: rusqlite::Params>(
        &self,
        sql: &str,
        params: P,
    ) -> Result<Vec<DownloadItem>, String> {
        let conn = self.lock()?;
        let mut statement = conn
            .prepare(sql)
            .map_err(|error| format!("cannot prepare queue query: {error}"))?;
        let rows = statement
            .query_map(params, map_download_item)
            .map_err(|error| format!("cannot read queue: {error}"))?;
        rows.collect::<Result<Vec<_>, _>>()
            .map_err(|error| format!("cannot map queue: {error}"))
    }

    pub fn list_queue(&self) -> Result<Vec<DownloadItem>, String> {
        self.query_queue_items(
            "SELECT id, url, title, extractor, video_id,
                    CASE WHEN status IN ('queued', 'scheduled') AND not_before > ?1 THEN 'scheduled' ELSE status END,
                    progress, speed,
                    eta, fragment_index, fragment_count, file_path, error, preset,
                    created_at, updated_at, retry_count, engine, thumbnail_url,
                    total_bytes, downloaded_bytes, connections, speed_bps, category,
                    allow_playlist, download_subtitles, subtitle_langs,
                    video_format_id, audio_format_id,
                    batch_id, group_id, playlist_title, archive_state, archive_path,
                    not_before, mirrors, verified_sha256
             FROM queue ORDER BY id DESC",
            params![now_secs()],
        )
    }

    pub fn get_queue_item(&self, id: i64) -> Result<Option<DownloadItem>, String> {
        let mut items = self.query_queue_items(
            "SELECT id, url, title, extractor, video_id,
                    CASE WHEN status IN ('queued', 'scheduled') AND not_before > ?1 THEN 'scheduled' ELSE status END,
                    progress, speed,
                    eta, fragment_index, fragment_count, file_path, error, preset,
                    created_at, updated_at, retry_count, engine, thumbnail_url,
                    total_bytes, downloaded_bytes, connections, speed_bps, category,
                    allow_playlist, download_subtitles, subtitle_langs,
                    video_format_id, audio_format_id,
                    batch_id, group_id, playlist_title, archive_state, archive_path,
                    not_before, mirrors, verified_sha256
             FROM queue WHERE id = ?2",
            params![now_secs(), id],
        )?;
        Ok(items.pop())
    }

    pub fn get_queue_row(&self, id: i64) -> Result<Option<QueueRow>, String> {
        let conn = self.lock()?;
        conn.query_row(
            "SELECT id, url, title, extractor, video_id, status, progress, speed, eta,
                    fragment_index, fragment_count, file_path, error, preset,
                    created_at, updated_at, retry_count,
                    template, download_dir, concurrent_fragments, sponsorblock_enabled,
                    sponsorblock_mode, sponsorblock_categories, trim_start, trim_end,
                    proxy, rate_limit, engine, thumbnail_url, total_bytes,
                    downloaded_bytes, connections, speed_bps, expected_sha256,
                    verified_sha256, allow_playlist, download_subtitles, subtitle_langs,
                    category, etag, source_url, video_format_id, audio_format_id,
                    batch_id, group_id, playlist_title, archive_json, archive_state,
                    archive_path, not_before, download_mode, video_codec,
                    video_container, embed_metadata, embed_thumbnail, last_modified,
                    mirrors
             FROM queue WHERE id = ?1",
            params![id],
            map_queue_row,
        )
        .optional()
        .map_err(|error| format!("cannot read queue item: {error}"))
    }

    pub fn get_playable_item(
        &self,
        kind: &str,
        id: i64,
    ) -> Result<Option<(String, String, String)>, String> {
        let conn = self.lock()?;
        let sql = match kind {
            "queue" => {
                "SELECT title, file_path, thumbnail_url FROM queue WHERE id = ?1 AND status = 'completed'"
            }
            "history" => "SELECT title, file_path, thumbnail_url FROM history WHERE id = ?1",
            _ => return Err("unknown media source".to_string()),
        };
        conn.query_row(sql, params![id], |row| {
            Ok((row.get(0)?, row.get(1)?, row.get(2)?))
        })
        .optional()
        .map_err(|error| format!("cannot read media item: {error}"))
    }

    pub fn list_queued_ids(&self) -> Result<Vec<i64>, String> {
        let conn = self.lock()?;
        let mut statement = conn
            .prepare(
                "SELECT id FROM queue
             WHERE status IN ('queued', 'scheduled') AND (not_before = 0 OR not_before <= ?1)
                 ORDER BY id ASC",
            )
            .map_err(|error| format!("cannot prepare queue query: {error}"))?;
        let rows = statement
            .query_map(params![now_secs()], |row| row.get::<_, i64>(0))
            .map_err(|error| format!("cannot read queued ids: {error}"))?;
        rows.collect::<Result<Vec<_>, _>>()
            .map_err(|error| format!("cannot map queued ids: {error}"))
    }

    pub fn mark_expanding(&self, id: i64) -> Result<(), String> {
        let conn = self.lock()?;
        conn.execute(
            "UPDATE queue SET status = 'expanding', speed = '', eta = '', speed_bps = 0,
                    error = '', updated_at = ?2
             WHERE id = ?1 AND status IN ('queued', 'scheduled', 'expanding')",
            params![id, now_secs()],
        )
        .map_err(|error| format!("cannot mark item expanding: {error}"))?;
        Ok(())
    }

    /// Clears the placeholder marker once expansion resolves to a single item.
    pub fn clear_playlist_pending(&self, id: i64) -> Result<(), String> {
        let conn = self.lock()?;
        conn.execute(
            "UPDATE queue SET video_id = '' WHERE id = ?1 AND video_id = ?2",
            params![id, PLAYLIST_PENDING_ID],
        )
        .map_err(|error| format!("cannot clear playlist placeholder: {error}"))?;
        Ok(())
    }

    /// Every row that belongs to a packaging scope (`batch_id` or `group_id`),
    /// with the full column set so the packer can compute names and paths.
    pub fn list_scope_rows(&self, column: &str, value: &str) -> Result<Vec<QueueRow>, String> {
        if !matches!(column, "batch_id" | "group_id") {
            return Err("invalid archive group column".to_string());
        }
        let conn = self.lock()?;
        let sql = format!(
            "SELECT id, url, title, extractor, video_id, status, progress, speed, eta,
                    fragment_index, fragment_count, file_path, error, preset,
                    created_at, updated_at, retry_count,
                    template, download_dir, concurrent_fragments, sponsorblock_enabled,
                    sponsorblock_mode, sponsorblock_categories, trim_start, trim_end,
                    proxy, rate_limit, engine, thumbnail_url, total_bytes,
                    downloaded_bytes, connections, speed_bps, expected_sha256,
                    verified_sha256, allow_playlist, download_subtitles, subtitle_langs,
                    category, etag, source_url, video_format_id, audio_format_id,
                    batch_id, group_id, playlist_title, archive_json, archive_state,
                    archive_path, not_before, download_mode, video_codec,
                    video_container, embed_metadata, embed_thumbnail, last_modified,
                    mirrors
             FROM queue WHERE {column} = ?1 ORDER BY id ASC"
        );
        let mut statement = conn
            .prepare(&sql)
            .map_err(|error| format!("cannot prepare archive scope query: {error}"))?;
        let rows = statement
            .query_map(params![value], map_queue_row)
            .map_err(|error| format!("cannot read archive scope: {error}"))?;
        rows.collect::<Result<Vec<_>, _>>()
            .map_err(|error| format!("cannot map archive scope: {error}"))
    }

    /// Interrupted jobs are re-queued on startup instead of being reported as
    /// failures: the temporary archive was already thrown away.
    pub fn reset_interrupted_archives(&self) -> Result<usize, String> {
        let conn = self.lock()?;
        let jobs = conn
            .execute(
                "UPDATE archive_jobs
                 SET state = 'pending', progress = 0, done_bytes = 0, updated_at = ?1
                 WHERE state IN ('running', 'verifying')",
                params![now_secs()],
            )
            .map_err(|error| format!("cannot reset interrupted archive jobs: {error}"))?;
        conn.execute(
            "UPDATE queue SET archive_state = 'queued'
             WHERE archive_state IN ('running', 'verifying')",
            [],
        )
        .map_err(|error| format!("cannot reset interrupted archive states: {error}"))?;
        Ok(jobs)
    }

    pub fn list_batch_ids(&self, batch_id: &str) -> Result<Vec<i64>, String> {
        if batch_id.trim().is_empty() {
            return Ok(Vec::new());
        }
        let conn = self.lock()?;
        let mut statement = conn
            .prepare("SELECT id FROM queue WHERE batch_id = ?1 ORDER BY id ASC")
            .map_err(|error| format!("cannot prepare batch query: {error}"))?;
        let rows = statement
            .query_map(params![batch_id], |row| row.get::<_, i64>(0))
            .map_err(|error| format!("cannot read batch ids: {error}"))?;
        rows.collect::<Result<Vec<_>, _>>()
            .map_err(|error| format!("cannot map batch ids: {error}"))
    }

    pub fn list_group_ids(&self, group_id: &str) -> Result<Vec<i64>, String> {
        if group_id.trim().is_empty() {
            return Ok(Vec::new());
        }
        let conn = self.lock()?;
        let mut statement = conn
            .prepare("SELECT id FROM queue WHERE group_id = ?1 ORDER BY id ASC")
            .map_err(|error| format!("cannot prepare group query: {error}"))?;
        let rows = statement
            .query_map(params![group_id], |row| row.get::<_, i64>(0))
            .map_err(|error| format!("cannot read group ids: {error}"))?;
        rows.collect::<Result<Vec<_>, _>>()
            .map_err(|error| format!("cannot map group ids: {error}"))
    }

    /// Counts items that still block packaging: active, waiting, expanding or
    /// paused. Paused blocks on purpose so a half-finished batch is not packed
    /// behind the user's back; the UI offers an explicit "Pack now" action.
    pub fn pending_in(&self, column: &str, value: &str) -> Result<usize, String> {
        if !matches!(column, "batch_id" | "group_id") {
            return Err("invalid archive group column".to_string());
        }
        let sql = format!(
            "SELECT COUNT(*) FROM queue
             WHERE {column} = ?1
               AND status IN ('queued', 'downloading', 'expanding', 'paused')"
        );
        let conn = self.lock()?;
        conn.query_row(&sql, params![value], |row| row.get::<_, i64>(0))
            .map(|count| count as usize)
            .map_err(|error| format!("cannot count pending items: {error}"))
    }

    pub fn set_archive_state(&self, id: i64, state: &str) -> Result<(), String> {
        let conn = self.lock()?;
        conn.execute(
            "UPDATE queue SET archive_state = ?2, updated_at = ?3 WHERE id = ?1",
            params![id, state, now_secs()],
        )
        .map_err(|error| format!("cannot update archive state: {error}"))?;
        Ok(())
    }

    pub fn set_archive_path(&self, id: i64, path: &str) -> Result<(), String> {
        let conn = self.lock()?;
        conn.execute(
            "UPDATE queue SET archive_path = ?2, updated_at = ?3 WHERE id = ?1",
            params![id, path, now_secs()],
        )
        .map_err(|error| format!("cannot update archive path: {error}"))?;
        Ok(())
    }

    /// Rewrites history rows that still point at an original file which was
    /// removed after packaging, so Open/Reveal keep working.
    pub fn retarget_history_for_queue(&self, queue_id: i64, path: &str) -> Result<(), String> {
        let conn = self.lock()?;
        conn.execute(
            "UPDATE history SET file_path = ?2 WHERE queue_id = ?1",
            params![queue_id, path],
        )
        .map_err(|error| format!("cannot retarget history entry: {error}"))?;
        Ok(())
    }

    pub fn create_archive_job(
        &self,
        batch_id: &str,
        group_id: &str,
        name: &str,
        format: &str,
        total_bytes: u64,
        items: &[i64],
    ) -> Result<i64, String> {
        let conn = self.lock()?;
        let now = now_secs();
        conn.execute(
            "INSERT INTO archive_jobs
             (batch_id, group_id, name, format, state, progress, total_bytes, done_bytes,
              entry_count, path, error, failures_json, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, 'pending', 0, ?5, 0, 0, '', '', '[]', ?6, ?6)",
            params![batch_id, group_id, name, format, total_bytes as i64, now],
        )
        .map_err(|error| format!("cannot create archive job: {error}"))?;
        let job_id = conn.last_insert_rowid();
        for item in items {
            conn.execute(
                "INSERT OR IGNORE INTO archive_job_items (job_id, queue_id) VALUES (?1, ?2)",
                params![job_id, item],
            )
            .map_err(|error| format!("cannot link archive item: {error}"))?;
        }
        Ok(job_id)
    }

    pub fn update_archive_progress(
        &self,
        id: i64,
        done_bytes: u64,
        total_bytes: u64,
        entry_count: u32,
    ) -> Result<(), String> {
        let progress = if total_bytes > 0 {
            (done_bytes as f64 / total_bytes as f64 * 100.0).clamp(0.0, 100.0)
        } else {
            0.0
        };
        let conn = self.lock()?;
        conn.execute(
            "UPDATE archive_jobs SET done_bytes = ?2, total_bytes = ?3, entry_count = ?4,
                    progress = ?5, updated_at = ?6
             WHERE id = ?1",
            params![
                id,
                done_bytes as i64,
                total_bytes as i64,
                entry_count,
                progress,
                now_secs()
            ],
        )
        .map_err(|error| format!("cannot update archive progress: {error}"))?;
        Ok(())
    }

    pub fn set_archive_job_state(
        &self,
        id: i64,
        state: &str,
        path: &str,
        error: &str,
        failures: &[String],
    ) -> Result<(), String> {
        let failures_json = serde_json::to_string(failures).unwrap_or_else(|_| "[]".to_string());
        let conn = self.lock()?;
        conn.execute(
            "UPDATE archive_jobs SET state = ?2, path = ?3, error = ?4, failures_json = ?5,
                    progress = CASE WHEN ?2 = 'done' THEN 100 ELSE progress END,
                    updated_at = ?6
             WHERE id = ?1",
            params![id, state, path, error, failures_json, now_secs()],
        )
        .map_err(|error| format!("cannot update archive job: {error}"))?;
        Ok(())
    }

    pub fn list_archive_jobs(&self) -> Result<Vec<crate::models::ArchiveJob>, String> {
        let conn = self.lock()?;
        let mut statement = conn
            .prepare(
                "SELECT id, batch_id, group_id, name, format, state, progress, total_bytes,
                        done_bytes, entry_count, path, error, failures_json, created_at,
                        updated_at
                 FROM archive_jobs ORDER BY id DESC LIMIT 50",
            )
            .map_err(|error| format!("cannot prepare archive jobs query: {error}"))?;
        let rows = statement
            .query_map([], map_archive_job)
            .map_err(|error| format!("cannot read archive jobs: {error}"))?;
        rows.collect::<Result<Vec<_>, _>>()
            .map_err(|error| format!("cannot map archive jobs: {error}"))
    }

    pub fn get_archive_job(&self, id: i64) -> Result<Option<crate::models::ArchiveJob>, String> {
        let conn = self.lock()?;
        conn.query_row(
            "SELECT id, batch_id, group_id, name, format, state, progress, total_bytes,
                    done_bytes, entry_count, path, error, failures_json, created_at,
                    updated_at
             FROM archive_jobs WHERE id = ?1",
            params![id],
            map_archive_job,
        )
        .optional()
        .map_err(|error| format!("cannot read archive job: {error}"))
    }

    pub fn archive_job_items(&self, job_id: i64) -> Result<Vec<i64>, String> {
        let conn = self.lock()?;
        let mut statement = conn
            .prepare("SELECT queue_id FROM archive_job_items WHERE job_id = ?1 ORDER BY queue_id")
            .map_err(|error| format!("cannot prepare archive items query: {error}"))?;
        let rows = statement
            .query_map(params![job_id], |row| row.get::<_, i64>(0))
            .map_err(|error| format!("cannot read archive items: {error}"))?;
        rows.collect::<Result<Vec<_>, _>>()
            .map_err(|error| format!("cannot map archive items: {error}"))
    }

    pub fn pending_archive_job_ids(&self) -> Result<Vec<i64>, String> {
        let conn = self.lock()?;
        let mut statement = conn
            .prepare(
                "SELECT id FROM archive_jobs WHERE state IN ('pending', 'running') ORDER BY id",
            )
            .map_err(|error| format!("cannot prepare pending archive query: {error}"))?;
        let rows = statement
            .query_map([], |row| row.get::<_, i64>(0))
            .map_err(|error| format!("cannot read pending archive jobs: {error}"))?;
        rows.collect::<Result<Vec<_>, _>>()
            .map_err(|error| format!("cannot map pending archive jobs: {error}"))
    }

    pub fn queue_has_archive_job(&self, queue_id: i64) -> Result<bool, String> {
        let conn = self.lock()?;
        conn.query_row(
            "SELECT 1 FROM archive_job_items
             JOIN archive_jobs ON archive_jobs.id = archive_job_items.job_id
             WHERE archive_job_items.queue_id = ?1
               AND archive_jobs.state IN ('pending', 'running', 'verifying')
             LIMIT 1",
            params![queue_id],
            |_| Ok(true),
        )
        .optional()
        .map(|found| found.is_some())
        .map_err(|error| format!("cannot check archive membership: {error}"))
    }

    pub fn next_queued_id(&self) -> Result<Option<i64>, String> {
        Ok(self.list_queued_ids()?.into_iter().next())
    }

    pub fn find_duplicate_metadata(
        &self,
        extractor: &str,
        video_id: &str,
    ) -> Result<Option<String>, String> {
        if extractor.is_empty() || video_id.is_empty() {
            return Ok(None);
        }
        let conn = self.lock()?;
        let queue = conn
            .query_row(
                "SELECT title FROM queue
                 WHERE lower(extractor) = lower(?1) AND video_id = ?2
                   AND status <> 'canceled'
                 LIMIT 1",
                params![extractor, video_id],
                |row| row.get::<_, String>(0),
            )
            .optional()
            .map_err(|error| format!("cannot check queue duplicates: {error}"))?;
        if queue.is_some() {
            return Ok(queue);
        }
        conn.query_row(
            "SELECT title FROM history
             WHERE lower(extractor) = lower(?1) AND video_id = ?2
             LIMIT 1",
            params![extractor, video_id],
            |row| row.get::<_, String>(0),
        )
        .optional()
        .map_err(|error| format!("cannot check history duplicates: {error}"))
    }

    /// Only active queue work means Zylra already has this URL in hand.
    /// Failed, canceled, completed and history rows do not block a browser
    /// capture from downloading the URL again.
    pub fn find_active_duplicate_url(&self, url: &str) -> Result<Option<String>, String> {
        let conn = self.lock()?;
        conn.query_row(
            "SELECT title FROM queue
             WHERE url = ?1
               AND status IN ('queued', 'scheduled', 'expanding', 'downloading', 'paused')
             ORDER BY id DESC
             LIMIT 1",
            params![url],
            |row| row.get::<_, String>(0),
        )
        .optional()
        .map_err(|error| format!("cannot check active queue duplicates: {error}"))
    }

    /// Whether an active row already owns this yt-dlp identity. Used when a
    /// newer insert collides with the identity index, which still covers
    /// failed and completed rows.
    pub fn find_active_duplicate_identity(
        &self,
        extractor: &str,
        video_id: &str,
    ) -> Result<Option<String>, String> {
        if extractor.is_empty() || video_id.is_empty() {
            return Ok(None);
        }
        let conn = self.lock()?;
        conn.query_row(
            "SELECT title FROM queue
             WHERE lower(extractor) = lower(?1) AND video_id = ?2
               AND status IN ('queued', 'scheduled', 'expanding', 'downloading', 'paused')
             LIMIT 1",
            params![extractor, video_id],
            |row| row.get::<_, String>(0),
        )
        .optional()
        .map_err(|error| format!("cannot check active queue duplicates: {error}"))
    }

    pub fn find_duplicate_url(&self, url: &str) -> Result<Option<String>, String> {
        let conn = self.lock()?;
        let mut statement = conn
            .prepare(
                "SELECT title, status, file_path FROM queue
                 WHERE url = ?1 AND status <> 'canceled'
                 ORDER BY id DESC",
            )
            .map_err(|error| format!("cannot prepare queue duplicate check: {error}"))?;
        let queue_rows = statement
            .query_map(params![url], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                ))
            })
            .map_err(|error| format!("cannot check queue duplicates: {error}"))?;
        let mut completed_match: Option<String> = None;
        for row in queue_rows {
            let (title, status, file_path) =
                row.map_err(|error| format!("cannot check queue duplicates: {error}"))?;
            // An unfinished row always represents work the app already has.
            if status != "completed" {
                return Ok(Some(title));
            }
            // A completed row whose file was deleted is stale: the browser
            // download must not be cancelled for a file that is gone.
            if completed_match.is_none() && stored_file_exists(&file_path) {
                completed_match = Some(title);
            }
        }
        if completed_match.is_some() {
            return Ok(completed_match);
        }
        let mut statement = conn
            .prepare("SELECT title, file_path FROM history WHERE url = ?1 ORDER BY id DESC")
            .map_err(|error| format!("cannot prepare history duplicate check: {error}"))?;
        let history_rows = statement
            .query_map(params![url], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
            })
            .map_err(|error| format!("cannot check history duplicates: {error}"))?;
        for row in history_rows {
            let (title, file_path) =
                row.map_err(|error| format!("cannot check history duplicates: {error}"))?;
            if stored_file_exists(&file_path) {
                return Ok(Some(title));
            }
        }
        Ok(None)
    }

    pub fn mark_downloading(&self, id: i64) -> Result<(), String> {
        let conn = self.lock()?;
        conn.execute(
            "UPDATE queue SET status = 'downloading', speed = '', eta = '', speed_bps = 0,
                    error = '', updated_at = ?2
             WHERE id = ?1 AND status IN ('queued', 'scheduled')",
            params![id, now_secs()],
        )
        .map_err(|error| format!("cannot mark item downloading: {error}"))?;
        Ok(())
    }

    pub fn save_request_context(&self, queue_id: i64, payload: &[u8]) -> Result<(), String> {
        let conn = self.lock()?;
        conn.execute(
            "INSERT INTO request_contexts (queue_id, payload, updated_at)
             VALUES (?1, ?2, ?3)
             ON CONFLICT(queue_id) DO UPDATE SET
                payload = excluded.payload, updated_at = excluded.updated_at",
            params![queue_id, payload, now_secs()],
        )
        .map_err(|error| format!("cannot save request context: {error}"))?;
        Ok(())
    }

    pub fn load_request_context(&self, queue_id: i64) -> Result<Option<Vec<u8>>, String> {
        let conn = self.lock()?;
        conn.query_row(
            "SELECT payload FROM request_contexts WHERE queue_id = ?1",
            params![queue_id],
            |row| row.get::<_, Vec<u8>>(0),
        )
        .optional()
        .map_err(|error| format!("cannot read request context: {error}"))
    }

    pub fn delete_request_context(&self, queue_id: i64) -> Result<(), String> {
        let conn = self.lock()?;
        conn.execute(
            "DELETE FROM request_contexts WHERE queue_id = ?1",
            params![queue_id],
        )
        .map_err(|error| format!("cannot delete request context: {error}"))?;
        Ok(())
    }

    pub fn mark_queued(&self, id: i64) -> Result<(), String> {
        let conn = self.lock()?;
        conn.execute(
            "UPDATE queue SET status = CASE WHEN not_before > ?2 THEN 'scheduled' ELSE 'queued' END,
                    error = '', speed = '', eta = '', speed_bps = 0, updated_at = ?2
             WHERE id = ?1",
            params![id, now_secs()],
        )
        .map_err(|error| format!("cannot queue item: {error}"))?;
        Ok(())
    }

    pub fn mark_retry(&self, id: i64) -> Result<(), String> {
        let conn = self.lock()?;
        conn.execute(
            "UPDATE queue SET status = CASE WHEN not_before > ?2 THEN 'scheduled' ELSE 'queued' END,
                    error = '', speed = '', eta = '', progress = 0, fragment_index = NULL,
                    fragment_count = NULL, downloaded_bytes = 0, total_bytes = 0, speed_bps = 0,
                    retry_count = retry_count + 1, updated_at = ?2
             WHERE id = ?1",
            params![id, now_secs()],
        )
        .map_err(|error| format!("cannot retry item: {error}"))?;
        conn.execute(
            "DELETE FROM download_segments WHERE queue_id = ?1",
            params![id],
        )
        .map_err(|error| format!("cannot clear retry segments: {error}"))?;
        Ok(())
    }

    pub fn mark_paused(&self, id: i64) -> Result<(), String> {
        let conn = self.lock()?;
        conn.execute(
            "UPDATE queue SET status = 'paused', speed = '', eta = '', speed_bps = 0,
                    updated_at = ?2
             WHERE id = ?1 AND status IN ('queued', 'downloading', 'expanding', 'scheduled')",
            params![id, now_secs()],
        )
        .map_err(|error| format!("cannot pause item: {error}"))?;
        Ok(())
    }

    pub fn mark_completed(&self, id: i64, file_path: &str) -> Result<(), String> {
        let conn = self.lock()?;
        conn.execute(
            "UPDATE queue SET status = 'completed', progress = 100, speed = '', eta = '',
                    file_path = ?2, error = '', speed_bps = 0,
                    downloaded_bytes = CASE WHEN total_bytes > 0 THEN total_bytes ELSE downloaded_bytes END,
                    updated_at = ?3
             WHERE id = ?1",
            params![id, file_path, now_secs()],
        )
        .map_err(|error| format!("cannot mark item completed: {error}"))?;
        conn.execute(
            "DELETE FROM download_segments WHERE queue_id = ?1",
            params![id],
        )
        .map_err(|error| format!("cannot clear completed segments: {error}"))?;
        // The completed file no longer needs its captured cookies.
        conn.execute(
            "DELETE FROM request_contexts WHERE queue_id = ?1",
            params![id],
        )
        .map_err(|error| format!("cannot clear completed request context: {error}"))?;
        Ok(())
    }

    pub fn mark_error(&self, id: i64, error: &str) -> Result<(), String> {
        let conn = self.lock()?;
        let tagged = crate::errors::tag(error);
        conn.execute(
            "UPDATE queue SET status = 'error', speed = '', eta = '', error = ?2,
                    speed_bps = 0, updated_at = ?3
             WHERE id = ?1",
            params![id, tagged, now_secs()],
        )
        .map_err(|error| format!("cannot record item error: {error}"))?;
        Ok(())
    }

    pub fn update_metadata(
        &self,
        id: i64,
        extractor: &str,
        video_id: &str,
        title: &str,
    ) -> Result<(), String> {
        let conn = self.lock()?;
        conn.execute(
            "UPDATE queue SET
                extractor = CASE WHEN ?2 = '' THEN extractor ELSE ?2 END,
                video_id = CASE WHEN ?3 = '' THEN video_id ELSE ?3 END,
                title = CASE WHEN ?4 = '' THEN title ELSE ?4 END,
                updated_at = ?5
             WHERE id = ?1",
            params![id, extractor, video_id, title, now_secs()],
        )
        .map_err(|error| format!("cannot update item metadata: {error}"))?;
        Ok(())
    }

    pub fn update_metadata_extended(
        &self,
        id: i64,
        extractor: &str,
        video_id: &str,
        title: &str,
        thumbnail_url: &str,
    ) -> Result<(), String> {
        let conn = self.lock()?;
        let res = conn.execute(
            "UPDATE queue SET
                extractor = CASE WHEN ?2 = '' THEN extractor ELSE ?2 END,
                video_id = CASE WHEN ?3 = '' THEN video_id ELSE ?3 END,
                title = CASE WHEN ?4 = '' THEN title ELSE ?4 END,
                thumbnail_url = CASE WHEN ?5 = '' THEN thumbnail_url ELSE ?5 END,
                updated_at = ?6
             WHERE id = ?1",
            params![id, extractor, video_id, title, thumbnail_url, now_secs()],
        );
        if let Err(err) = res {
            let msg = err.to_string();
            if msg.contains("UNIQUE constraint failed") {
                conn.execute(
                    "UPDATE queue SET
                        title = CASE WHEN ?2 = '' THEN title ELSE ?2 END,
                        thumbnail_url = CASE WHEN ?3 = '' THEN thumbnail_url ELSE ?3 END,
                        updated_at = ?4
                     WHERE id = ?1",
                    params![id, title, thumbnail_url, now_secs()],
                )
                .map_err(|error| format!("cannot update item metadata: {error}"))?;
                return Ok(());
            }
            return Err(format!("cannot update item metadata: {err}"));
        }
        Ok(())
    }

    pub fn set_file_path(&self, id: i64, file_path: &str) -> Result<(), String> {
        let conn = self.lock()?;
        conn.execute(
            "UPDATE queue SET file_path = ?2, updated_at = ?3 WHERE id = ?1",
            params![id, file_path, now_secs()],
        )
        .map_err(|error| format!("cannot set file path: {error}"))?;
        Ok(())
    }

    pub fn set_engine_info(&self, id: i64, info: &EngineInfo<'_>) -> Result<(), String> {
        let conn = self.lock()?;
        conn.execute(
            "UPDATE queue SET engine = ?2, etag = ?3, last_modified = ?4, source_url = ?5,
                    total_bytes = ?6, connections = ?7, updated_at = ?8
             WHERE id = ?1",
            params![
                id,
                info.engine,
                info.etag,
                info.last_modified,
                info.source_url,
                info.total_bytes,
                info.connections,
                now_secs()
            ],
        )
        .map_err(|error| format!("cannot record engine metadata: {error}"))?;
        Ok(())
    }

    /// Replaces the stored mirror list (JSON array) for a queue row.
    pub fn set_queue_mirrors(&self, id: i64, mirrors_json: &str) -> Result<(), String> {
        let conn = self.lock()?;
        conn.execute(
            "UPDATE queue SET mirrors = ?2, updated_at = ?3 WHERE id = ?1",
            params![id, mirrors_json, now_secs()],
        )
        .map_err(|error| format!("cannot store download mirrors: {error}"))?;
        Ok(())
    }

    /// Points a queued, paused, canceled or failed row at a replacement URL
    /// without touching its checkpointed segments. The caller has already
    /// verified that the new source matches the saved file metadata.
    #[allow(clippy::too_many_arguments)]
    pub fn replace_queue_link(
        &self,
        id: i64,
        url: &str,
        source_url: &str,
        etag: &str,
        last_modified: &str,
        total_bytes: u64,
        connections: u32,
    ) -> Result<(), String> {
        let conn = self.lock()?;
        conn.execute(
            "UPDATE queue SET url = ?2, source_url = ?3, etag = ?4, last_modified = ?5,
                    total_bytes = ?6, connections = ?7, error = '', speed = '', eta = '',
                    speed_bps = 0, retry_count = 0,
                    status = CASE WHEN status IN ('error', 'paused', 'canceled')
                                  THEN 'queued' ELSE status END,
                    updated_at = ?8
             WHERE id = ?1
               AND status IN ('error', 'paused', 'canceled', 'queued', 'scheduled')",
            params![
                id,
                url,
                source_url,
                etag,
                last_modified,
                total_bytes,
                connections,
                now_secs()
            ],
        )
        .map_err(|error| format!("cannot replace download link: {error}"))?;
        Ok(())
    }

    /// Returns another queue row that already claimed this destination path.
    /// Every status counts: a completed row still owns its history entry, and a
    /// cancelled row may still have partial files next to the path.
    pub fn path_in_use(&self, file_path: &str, exclude_id: i64) -> Result<Option<i64>, String> {
        if file_path.trim().is_empty() {
            return Ok(None);
        }
        let conn = self.lock()?;
        conn.query_row(
            "SELECT id FROM queue
             WHERE file_path = ?1 AND id <> ?2 AND file_path <> ''
             ORDER BY id ASC LIMIT 1",
            params![file_path, exclude_id],
            |row| row.get::<_, i64>(0),
        )
        .optional()
        .map_err(|error| format!("cannot check destination ownership: {error}"))
    }

    pub fn set_verified_sha256(&self, id: i64, digest: &str) -> Result<(), String> {
        let conn = self.lock()?;
        conn.execute(
            "UPDATE queue SET verified_sha256 = ?2, updated_at = ?3 WHERE id = ?1",
            params![id, digest, now_secs()],
        )
        .map_err(|error| format!("cannot record checksum: {error}"))?;
        Ok(())
    }

    /// Persists one batch of live download progress and its segment
    /// checkpoints in a single transaction. Normal ticks run at most every two
    /// seconds; pause/completion/failure call this once more with
    /// `final_write` before changing the row status.
    pub fn write_progress_batch(&self, updates: &[ProgressWrite]) -> Result<(), String> {
        if updates.is_empty() {
            return Ok(());
        }
        let mut conn = self.lock()?;
        let transaction = conn
            .transaction()
            .map_err(|error| format!("cannot start progress transaction: {error}"))?;
        let now = now_secs();
        for update in updates {
            let sql = if update.final_write {
                "UPDATE queue SET progress = ?2, downloaded_bytes = ?3,
                        total_bytes = ?4, speed_bps = ?5, speed = ?6, eta = ?7,
                        fragment_index = ?8, fragment_count = ?9,
                        connections = COALESCE(?10, connections), updated_at = ?11
                 WHERE id = ?1 AND status IN ('downloading', 'paused')"
            } else {
                "UPDATE queue SET progress = ?2, downloaded_bytes = ?3,
                        total_bytes = ?4, speed_bps = ?5, speed = ?6, eta = ?7,
                        fragment_index = ?8, fragment_count = ?9,
                        connections = COALESCE(?10, connections), updated_at = ?11
                 WHERE id = ?1 AND status = 'downloading'"
            };
            transaction
                .execute(
                    sql,
                    params![
                        update.id,
                        update.percent,
                        update.downloaded_bytes,
                        update.total_bytes,
                        update.speed_bps,
                        update.speed_label,
                        update.eta,
                        update.fragment_index,
                        update.fragment_count,
                        update.connections,
                        now,
                    ],
                )
                .map_err(|error| format!("cannot write download progress: {error}"))?;
            if let Some(segments) = update.segments.as_deref() {
                replace_segments(&transaction, update.id, segments, now)?;
            }
        }
        transaction
            .commit()
            .map_err(|error| format!("cannot commit progress batch: {error}"))
    }

    pub fn update_segments(&self, queue_id: i64, segments: &[SegmentRecord]) -> Result<(), String> {
        let mut conn = self.lock()?;
        let transaction = conn
            .transaction()
            .map_err(|error| format!("cannot start segment transaction: {error}"))?;
        let now = now_secs();
        replace_segments(&transaction, queue_id, segments, now)?;
        transaction
            .commit()
            .map_err(|error| format!("cannot commit segments: {error}"))
    }

    pub fn load_segments(&self, queue_id: i64) -> Result<Vec<SegmentRecord>, String> {
        let conn = self.lock()?;
        let mut statement = conn
            .prepare(
                "SELECT segment_index, start_byte, end_byte, downloaded
                 FROM download_segments WHERE queue_id = ?1 ORDER BY segment_index ASC",
            )
            .map_err(|error| format!("cannot prepare segment query: {error}"))?;
        let rows = statement
            .query_map(params![queue_id], |row| {
                Ok(SegmentRecord {
                    index: row.get(0)?,
                    start: row.get(1)?,
                    end: row.get(2)?,
                    downloaded: row.get(3)?,
                })
            })
            .map_err(|error| format!("cannot read segments: {error}"))?;
        rows.collect::<Result<Vec<_>, _>>()
            .map_err(|error| format!("cannot map segments: {error}"))
    }

    pub fn clear_segments(&self, queue_id: i64) -> Result<(), String> {
        let conn = self.lock()?;
        conn.execute(
            "DELETE FROM download_segments WHERE queue_id = ?1",
            params![queue_id],
        )
        .map_err(|error| format!("cannot clear segments: {error}"))?;
        Ok(())
    }

    pub fn delete_queue(&self, id: i64) -> Result<(), String> {
        let conn = self.lock()?;
        let thumbnail: Option<String> = conn
            .query_row(
                "SELECT thumbnail_url FROM queue WHERE id = ?1",
                params![id],
                |row| row.get(0),
            )
            .optional()
            .map_err(|error| format!("cannot read queue thumbnail: {error}"))?;
        conn.execute("DELETE FROM queue WHERE id = ?1", params![id])
            .map_err(|error| format!("cannot remove queue item: {error}"))?;
        conn.execute(
            "DELETE FROM request_contexts WHERE queue_id = ?1",
            params![id],
        )
        .map_err(|error| format!("cannot remove request context: {error}"))?;
        if let Some(thumbnail) = thumbnail {
            cleanup_thumbnail_file(&conn, self.data_dir.as_deref(), &thumbnail);
        }
        Ok(())
    }

    pub fn clear_finished(&self) -> Result<usize, String> {
        let conn = self.lock()?;
        let thumbnails: Vec<String> = {
            let mut statement = conn
                .prepare(
                    "SELECT DISTINCT thumbnail_url FROM queue
                     WHERE status IN ('completed', 'canceled')
                       AND archive_state NOT IN ('queued', 'running', 'verifying')
                       AND thumbnail_url <> ''",
                )
                .map_err(|error| format!("cannot prepare thumbnail cleanup: {error}"))?;
            let rows = statement
                .query_map([], |row| row.get::<_, String>(0))
                .map_err(|error| format!("cannot list finished thumbnails: {error}"))?;
            rows.collect::<Result<Vec<_>, _>>()
                .map_err(|error| format!("cannot list finished thumbnails: {error}"))?
        };
        let affected = conn
            .execute(
                "DELETE FROM queue WHERE status IN ('completed', 'canceled')
                 AND archive_state NOT IN ('queued', 'running', 'verifying')",
                [],
            )
            .map_err(|error| format!("cannot clear finished items: {error}"))?;
        conn.execute(
            "DELETE FROM request_contexts WHERE queue_id NOT IN (SELECT id FROM queue)",
            [],
        )
        .map_err(|error| format!("cannot clear finished request contexts: {error}"))?;
        for thumbnail in thumbnails {
            cleanup_thumbnail_file(&conn, self.data_dir.as_deref(), &thumbnail);
        }
        Ok(affected)
    }

    pub fn clear_incomplete(&self) -> Result<usize, String> {
        let conn = self.lock()?;
        let thumbnails: Vec<String> = {
            let mut statement = conn
                .prepare(
                    "SELECT DISTINCT thumbnail_url FROM queue
                     WHERE status IN ('queued', 'scheduled')
                       AND archive_state NOT IN ('queued', 'running', 'verifying')
                       AND thumbnail_url <> ''",
                )
                .map_err(|error| format!("cannot prepare thumbnail cleanup: {error}"))?;
            let rows = statement
                .query_map([], |row| row.get::<_, String>(0))
                .map_err(|error| format!("cannot list incomplete thumbnails: {error}"))?;
            rows.collect::<Result<Vec<_>, _>>()
                .map_err(|error| format!("cannot list incomplete thumbnails: {error}"))?
        };
        let affected = conn
            .execute(
                "DELETE FROM queue WHERE status IN ('queued', 'scheduled')
                 AND archive_state NOT IN ('queued', 'running', 'verifying')",
                [],
            )
            .map_err(|error| format!("cannot clear queued items: {error}"))?;
        conn.execute(
            "DELETE FROM request_contexts WHERE queue_id NOT IN (SELECT id FROM queue)",
            [],
        )
        .map_err(|error| format!("cannot clear queued request contexts: {error}"))?;
        for thumbnail in thumbnails {
            cleanup_thumbnail_file(&conn, self.data_dir.as_deref(), &thumbnail);
        }
        Ok(affected)
    }

    pub fn active_download_count(&self) -> Result<u64, String> {
        let conn = self.lock()?;
        conn.query_row(
            "SELECT COUNT(*) FROM queue WHERE status IN ('downloading', 'expanding')",
            [],
            |row| row.get::<_, i64>(0),
        )
        .map(|count| count.max(0) as u64)
        .map_err(|error| format!("cannot count active downloads: {error}"))
    }

    pub fn recover_interrupted(&self) -> Result<usize, String> {
        let conn = self.lock()?;
        let paused = conn
            .execute(
                "UPDATE queue SET status = 'paused', speed = '', eta = '', speed_bps = 0,
                        updated_at = ?1
                 WHERE status = 'downloading'",
                params![now_secs()],
            )
            .map_err(|error| format!("cannot recover interrupted queue items: {error}"))?;
        let requeued = conn
            .execute(
            "UPDATE queue SET status = CASE WHEN not_before > ?1 THEN 'scheduled' ELSE 'queued' END,
                        speed = '', eta = '', speed_bps = 0, updated_at = ?1
                 WHERE status = 'expanding'",
                params![now_secs()],
            )
            .map_err(|error| format!("cannot recover interrupted playlist expansion: {error}"))?;
        Ok(paused + requeued)
    }

    pub fn insert_history(&self, queue_id: i64, row: &QueueRow) -> Result<(), String> {
        let conn = self.lock()?;
        conn.execute(
            "INSERT INTO history
             (queue_id, url, title, extractor, video_id, file_path, thumbnail_url, completed_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![
                queue_id,
                row.url,
                row.title,
                row.extractor,
                row.video_id,
                row.file_path,
                row.thumbnail_url,
                now_secs(),
            ],
        )
        .map_err(|error| format!("cannot write history: {error}"))?;
        Ok(())
    }

    /// Saves a preview path produced after completion (a frame grabbed from the
    /// finished file and kept under the app data thumbnails folder) on both the
    /// queue row and its history entry. Returns how many rows were updated;
    /// zero means the owner disappeared while the preview was being produced.
    pub fn set_completed_thumbnail(
        &self,
        queue_id: i64,
        thumbnail_url: &str,
    ) -> Result<usize, String> {
        let thumbnail_url = thumbnail_url.trim();
        if thumbnail_url.is_empty() {
            return Ok(0);
        }
        let conn = self.lock()?;
        let queue_changed = conn
            .execute(
                "UPDATE queue SET thumbnail_url = ?2 WHERE id = ?1",
                params![queue_id, thumbnail_url],
            )
            .map_err(|error| format!("cannot save queue thumbnail: {error}"))?;
        let history_changed = conn
            .execute(
                "UPDATE history SET thumbnail_url = ?2 WHERE queue_id = ?1",
                params![queue_id, thumbnail_url],
            )
            .map_err(|error| format!("cannot save history thumbnail: {error}"))?;
        Ok(queue_changed + history_changed)
    }

    /// Saves a preview path on one history entry whose queue row is gone.
    pub fn set_history_thumbnail(
        &self,
        history_id: i64,
        thumbnail_url: &str,
    ) -> Result<usize, String> {
        let thumbnail_url = thumbnail_url.trim();
        if thumbnail_url.is_empty() {
            return Ok(0);
        }
        let conn = self.lock()?;
        conn.execute(
            "UPDATE history SET thumbnail_url = ?2 WHERE id = ?1",
            params![history_id, thumbnail_url],
        )
        .map_err(|error| format!("cannot save history thumbnail: {error}"))
    }

    /// Queue owner of a history row, when the history row still links to one.
    pub fn history_queue_id(&self, history_id: i64) -> Result<Option<i64>, String> {
        let conn = self.lock()?;
        let queue_id: Option<Option<i64>> = conn
            .query_row(
                "SELECT queue_id FROM history WHERE id = ?1",
                params![history_id],
                |row| row.get(0),
            )
            .optional()
            .map_err(|error| format!("cannot read history owner: {error}"))?;
        Ok(queue_id.flatten())
    }

    /// One page of history ordered by `(completed_at DESC, id DESC)`. The
    /// optional cursor is the last row of the previous page; `next_cursor` is
    /// `None` once the last page is reached. The search filter matches the
    /// same columns as the old unpaginated search.
    pub fn history_page(
        &self,
        query: &str,
        cursor: Option<(i64, i64)>,
        limit: usize,
    ) -> Result<HistoryPage, String> {
        let limit = limit.clamp(1, 500);
        let needle = query.trim();
        let (cursor_at, cursor_id) = match cursor {
            Some((completed_at, id)) => (Some(completed_at), Some(id)),
            None => (None, None),
        };
        let conn = self.lock()?;
        let mut statement = conn
            .prepare(
                "SELECT id, url, title, extractor, video_id, file_path, completed_at, thumbnail_url
                 FROM history
                 WHERE (?1 = ''
                        OR instr(lower(title), lower(?1)) > 0
                        OR instr(lower(url), lower(?1)) > 0
                        OR instr(lower(extractor), lower(?1)) > 0
                        OR instr(lower(video_id), lower(?1)) > 0
                        OR instr(lower(file_path), lower(?1)) > 0)
                   AND (?2 IS NULL
                        OR completed_at < ?2
                        OR (completed_at = ?2 AND id < ?3))
                 ORDER BY completed_at DESC, id DESC
                 LIMIT ?4",
            )
            .map_err(|error| format!("cannot prepare history page: {error}"))?;
        let fetch = (limit + 1) as i64;
        let rows = statement
            .query_map(params![needle, cursor_at, cursor_id, fetch], map_history)
            .map_err(|error| format!("cannot read history page: {error}"))?;
        let mut items = rows
            .collect::<Result<Vec<_>, _>>()
            .map_err(|error| format!("cannot map history page: {error}"))?;
        let next_cursor = if items.len() > limit {
            items.truncate(limit);
            items.last().map(|last| HistoryCursor {
                completed_at: last.completed_at,
                id: last.id,
            })
        } else {
            None
        };
        Ok(HistoryPage { items, next_cursor })
    }

    pub fn get_history(&self, id: i64) -> Result<Option<HistoryItem>, String> {
        let conn = self.lock()?;
        conn.query_row(
            "SELECT id, url, title, extractor, video_id, file_path, completed_at, thumbnail_url
             FROM history WHERE id = ?1",
            params![id],
            map_history,
        )
        .optional()
        .map_err(|error| format!("cannot read history entry: {error}"))
    }

    pub fn delete_history(&self, id: i64) -> Result<bool, String> {
        let conn = self.lock()?;
        let thumbnail: Option<String> = conn
            .query_row(
                "SELECT thumbnail_url FROM history WHERE id = ?1",
                params![id],
                |row| row.get(0),
            )
            .optional()
            .map_err(|error| format!("cannot read history thumbnail: {error}"))?;
        let affected = conn
            .execute("DELETE FROM history WHERE id = ?1", params![id])
            .map_err(|error| format!("cannot delete history entry: {error}"))?;
        if affected > 0 {
            if let Some(thumbnail) = thumbnail {
                cleanup_thumbnail_file(&conn, self.data_dir.as_deref(), &thumbnail);
            }
        }
        Ok(affected > 0)
    }

    pub fn clear_history(&self) -> Result<usize, String> {
        let conn = self.lock()?;
        let thumbnails: Vec<String> = {
            let mut statement = conn
                .prepare(
                    "SELECT DISTINCT thumbnail_url FROM history
                     WHERE thumbnail_url <> ''",
                )
                .map_err(|error| format!("cannot prepare history thumbnail cleanup: {error}"))?;
            let rows = statement
                .query_map([], |row| row.get::<_, String>(0))
                .map_err(|error| format!("cannot list history thumbnails: {error}"))?;
            rows.collect::<Result<Vec<_>, _>>()
                .map_err(|error| format!("cannot list history thumbnails: {error}"))?
        };
        let removed = conn
            .execute("DELETE FROM history", [])
            .map_err(|error| format!("cannot clear history: {error}"))?;
        for thumbnail in thumbnails {
            cleanup_thumbnail_file(&conn, self.data_dir.as_deref(), &thumbnail);
        }
        Ok(removed)
    }

    pub fn telemetry(&self) -> Result<Telemetry, String> {
        let conn = self.lock()?;
        let mut statement = conn
            .prepare(
                "SELECT id, speed_bps, downloaded_bytes, total_bytes, connections
                 FROM queue WHERE status = 'downloading' ORDER BY id ASC",
            )
            .map_err(|error| format!("cannot prepare telemetry query: {error}"))?;
        let rows = statement
            .query_map([], |row| {
                Ok(TelemetryItem {
                    id: row.get(0)?,
                    speed_bps: row.get(1)?,
                    downloaded_bytes: row.get(2)?,
                    total_bytes: row.get(3)?,
                    connections: row.get(4)?,
                })
            })
            .map_err(|error| format!("cannot read telemetry: {error}"))?;
        let items = rows
            .collect::<Result<Vec<_>, _>>()
            .map_err(|error| format!("cannot map telemetry: {error}"))?;
        let mut telemetry = Telemetry {
            total_speed_bps: 0,
            active_count: items.len() as u32,
            downloaded_bytes: 0,
            total_bytes: 0,
            items,
        };
        for item in &telemetry.items {
            telemetry.total_speed_bps += item.speed_bps;
            telemetry.downloaded_bytes += item.downloaded_bytes;
            telemetry.total_bytes += item.total_bytes;
        }
        Ok(telemetry)
    }
}

#[cfg(test)]
mod tests;
