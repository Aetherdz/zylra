use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};
use std::time::{SystemTime, UNIX_EPOCH};

use rusqlite::{params, Connection, OptionalExtension, Row};

use crate::models::{
    DownloadItem, HistoryCursor, HistoryItem, HistoryPage, NewQueueItem, QueueRow, SegmentRecord,
    Settings, Telemetry, TelemetryItem,
};

/// Segment checkpoints use an upsert instead of delete-and-reinsert so quiet
/// intervals never churn the table or lose the row identity.
const UPSERT_SEGMENT_SQL: &str = "INSERT INTO download_segments
        (queue_id, segment_index, start_byte, end_byte, downloaded, updated_at)
     VALUES (?1, ?2, ?3, ?4, ?5, ?6)
     ON CONFLICT(queue_id, segment_index) DO UPDATE SET
        start_byte = excluded.start_byte,
        end_byte = excluded.end_byte,
        downloaded = excluded.downloaded,
        updated_at = excluded.updated_at";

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

const SCHEMA_V1: &str = "CREATE TABLE IF NOT EXISTS settings (
        id INTEGER PRIMARY KEY CHECK (id = 1),
        download_dir TEXT NOT NULL,
        language TEXT NOT NULL,
        preset TEXT NOT NULL,
        template TEXT NOT NULL,
        concurrent_fragments INTEGER NOT NULL,
        sponsorblock_enabled INTEGER NOT NULL,
        sponsorblock_mode TEXT NOT NULL,
        sponsorblock_categories TEXT NOT NULL,
        proxy TEXT NOT NULL,
        rate_limit TEXT NOT NULL
    );
    CREATE TABLE IF NOT EXISTS queue (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        url TEXT NOT NULL,
        title TEXT NOT NULL DEFAULT '',
        extractor TEXT NOT NULL DEFAULT '',
        video_id TEXT NOT NULL DEFAULT '',
        status TEXT NOT NULL DEFAULT 'queued',
        progress REAL NOT NULL DEFAULT 0,
        speed TEXT NOT NULL DEFAULT '',
        eta TEXT NOT NULL DEFAULT '',
        fragment_index INTEGER,
        fragment_count INTEGER,
        file_path TEXT NOT NULL DEFAULT '',
        error TEXT NOT NULL DEFAULT '',
        preset TEXT NOT NULL,
        template TEXT NOT NULL,
        download_dir TEXT NOT NULL,
        concurrent_fragments INTEGER NOT NULL,
        sponsorblock_enabled INTEGER NOT NULL,
        sponsorblock_mode TEXT NOT NULL,
        sponsorblock_categories TEXT NOT NULL,
        trim_start TEXT NOT NULL DEFAULT '',
        trim_end TEXT NOT NULL DEFAULT '',
        proxy TEXT NOT NULL DEFAULT '',
        rate_limit TEXT NOT NULL DEFAULT '',
        retry_count INTEGER NOT NULL DEFAULT 0,
        created_at INTEGER NOT NULL,
        updated_at INTEGER NOT NULL
    );
    CREATE INDEX IF NOT EXISTS queue_status_idx ON queue(status, id);
    CREATE UNIQUE INDEX IF NOT EXISTS queue_identity_idx
        ON queue(extractor, video_id)
        WHERE extractor <> '' AND video_id <> '' AND status <> 'canceled';
    CREATE TABLE IF NOT EXISTS history (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        queue_id INTEGER,
        url TEXT NOT NULL,
        title TEXT NOT NULL DEFAULT '',
        extractor TEXT NOT NULL DEFAULT '',
        video_id TEXT NOT NULL DEFAULT '',
        file_path TEXT NOT NULL DEFAULT '',
        thumbnail_url TEXT NOT NULL DEFAULT '',
        completed_at INTEGER NOT NULL
    );
    CREATE INDEX IF NOT EXISTS history_completed_idx
        ON history(completed_at DESC);";

const SCHEMA_V2_SEGMENTS: &str = "CREATE TABLE IF NOT EXISTS download_segments (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        queue_id INTEGER NOT NULL,
        segment_index INTEGER NOT NULL,
        start_byte INTEGER NOT NULL,
        end_byte INTEGER NOT NULL,
        downloaded INTEGER NOT NULL DEFAULT 0,
        updated_at INTEGER NOT NULL,
        UNIQUE(queue_id, segment_index),
        FOREIGN KEY(queue_id) REFERENCES queue(id) ON DELETE CASCADE
    );
    CREATE INDEX IF NOT EXISTS download_segments_queue_idx
        ON download_segments(queue_id, segment_index);";

const QUEUE_COLUMNS_V2: &[(&str, &str)] = &[
    ("engine", "TEXT NOT NULL DEFAULT 'auto'"),
    ("thumbnail_url", "TEXT NOT NULL DEFAULT ''"),
    ("total_bytes", "INTEGER NOT NULL DEFAULT 0"),
    ("downloaded_bytes", "INTEGER NOT NULL DEFAULT 0"),
    ("connections", "INTEGER NOT NULL DEFAULT 8"),
    ("expected_sha256", "TEXT NOT NULL DEFAULT ''"),
    ("verified_sha256", "TEXT NOT NULL DEFAULT ''"),
    ("allow_playlist", "INTEGER NOT NULL DEFAULT 0"),
    ("download_subtitles", "INTEGER NOT NULL DEFAULT 0"),
    ("subtitle_langs", "TEXT NOT NULL DEFAULT ''"),
    ("category", "TEXT NOT NULL DEFAULT ''"),
    ("speed_bps", "INTEGER NOT NULL DEFAULT 0"),
    ("etag", "TEXT NOT NULL DEFAULT ''"),
    ("source_url", "TEXT NOT NULL DEFAULT ''"),
];

const SETTINGS_COLUMNS_V2: &[(&str, &str)] = &[
    ("theme", "TEXT NOT NULL DEFAULT 'light'"),
    ("accent", "TEXT NOT NULL DEFAULT 'amber'"),
    ("max_concurrent_downloads", "INTEGER NOT NULL DEFAULT 3"),
    ("idm_connections", "INTEGER NOT NULL DEFAULT 8"),
    ("smart_categories", "INTEGER NOT NULL DEFAULT 1"),
    ("turtle_mode", "INTEGER NOT NULL DEFAULT 0"),
    ("turtle_rate_limit", "TEXT NOT NULL DEFAULT '256K'"),
    ("minimize_to_tray", "INTEGER NOT NULL DEFAULT 0"),
    ("notify_on_complete", "INTEGER NOT NULL DEFAULT 1"),
    ("auto_check_app_updates", "INTEGER NOT NULL DEFAULT 1"),
    ("clipboard_watch", "INTEGER NOT NULL DEFAULT 0"),
];

const QUEUE_COLUMNS_V3: &[(&str, &str)] = &[
    ("video_format_id", "TEXT NOT NULL DEFAULT ''"),
    ("audio_format_id", "TEXT NOT NULL DEFAULT ''"),
];

const SETTINGS_COLUMNS_V3: &[(&str, &str)] = &[
    ("auto_install_tools", "INTEGER NOT NULL DEFAULT 1"),
    ("auto_update_tools", "INTEGER NOT NULL DEFAULT 1"),
];

const QUEUE_COLUMNS_V4: &[(&str, &str)] = &[
    ("batch_id", "TEXT NOT NULL DEFAULT ''"),
    ("group_id", "TEXT NOT NULL DEFAULT ''"),
    ("playlist_title", "TEXT NOT NULL DEFAULT ''"),
    ("archive_json", "TEXT NOT NULL DEFAULT ''"),
    ("archive_state", "TEXT NOT NULL DEFAULT ''"),
    ("archive_path", "TEXT NOT NULL DEFAULT ''"),
    ("not_before", "INTEGER NOT NULL DEFAULT 0"),
];

const SETTINGS_COLUMNS_V4: &[(&str, &str)] = &[
    ("archive_default_format", "TEXT NOT NULL DEFAULT 'zip'"),
    ("archive_default_mode", "TEXT NOT NULL DEFAULT 'batch'"),
    ("archive_default_level", "TEXT NOT NULL DEFAULT 'fast'"),
    ("archive_delete_originals", "INTEGER NOT NULL DEFAULT 0"),
    (
        "archive_name_template",
        "TEXT NOT NULL DEFAULT 'batch_%(date)s'",
    ),
    ("archive_split_size", "TEXT NOT NULL DEFAULT ''"),
    ("archive_verify", "INTEGER NOT NULL DEFAULT 1"),
    ("site_profiles", "TEXT NOT NULL DEFAULT '[]'"),
];

const SETTINGS_COLUMNS_V5: &[(&str, &str)] = &[("run_in_background", "INTEGER NOT NULL DEFAULT 1")];

const SETTINGS_COLUMNS_V6: &[(&str, &str)] = &[("density", "TEXT NOT NULL DEFAULT 'comfortable'")];

const SETTINGS_COLUMNS_V9: &[(&str, &str)] = &[
    ("video_codec", "TEXT NOT NULL DEFAULT 'auto'"),
    ("video_container", "TEXT NOT NULL DEFAULT 'auto'"),
    ("template_style", "TEXT NOT NULL DEFAULT 'classic'"),
    ("embed_metadata", "INTEGER NOT NULL DEFAULT 0"),
    ("embed_thumbnail", "INTEGER NOT NULL DEFAULT 0"),
    ("paste_starts_download", "INTEGER NOT NULL DEFAULT 0"),
];

const QUEUE_COLUMNS_V9: &[(&str, &str)] = &[
    ("download_mode", "TEXT NOT NULL DEFAULT 'auto'"),
    ("video_codec", "TEXT NOT NULL DEFAULT 'auto'"),
    ("video_container", "TEXT NOT NULL DEFAULT 'auto'"),
    ("embed_metadata", "INTEGER NOT NULL DEFAULT 0"),
    ("embed_thumbnail", "INTEGER NOT NULL DEFAULT 0"),
];

/// Keeps the HTTP validator the server sent for a resumable transfer. ETag
/// alone is not enough: many hosts only send Last-Modified, and comparing both
/// is what stops a changed file from being stitched onto stale partial bytes.
const QUEUE_COLUMNS_V11: &[(&str, &str)] = &[("last_modified", "TEXT NOT NULL DEFAULT ''")];

const QUEUE_COLUMNS_V13: &[(&str, &str)] = &[("mirrors", "TEXT NOT NULL DEFAULT '[]'")];

const SETTINGS_COLUMNS_V14: &[(&str, &str)] =
    &[("cookies_from_browser", "TEXT NOT NULL DEFAULT ''")];

const SCHEMA_V4_ARCHIVES: &str = "CREATE TABLE IF NOT EXISTS archive_jobs (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        batch_id TEXT NOT NULL,
        group_id TEXT NOT NULL DEFAULT '',
        name TEXT NOT NULL,
        format TEXT NOT NULL,
        state TEXT NOT NULL DEFAULT 'pending',
        progress REAL NOT NULL DEFAULT 0,
        total_bytes INTEGER NOT NULL DEFAULT 0,
        done_bytes INTEGER NOT NULL DEFAULT 0,
        entry_count INTEGER NOT NULL DEFAULT 0,
        path TEXT NOT NULL DEFAULT '',
        error TEXT NOT NULL DEFAULT '',
        failures_json TEXT NOT NULL DEFAULT '[]',
        created_at INTEGER NOT NULL,
        updated_at INTEGER NOT NULL
    );
    CREATE INDEX IF NOT EXISTS archive_jobs_state_idx ON archive_jobs(state, id);
    CREATE TABLE IF NOT EXISTS archive_job_items (
        job_id INTEGER NOT NULL,
        queue_id INTEGER NOT NULL,
        PRIMARY KEY (job_id, queue_id)
    );
    CREATE INDEX IF NOT EXISTS archive_job_items_queue_idx ON archive_job_items(queue_id);";

fn column_exists(conn: &Connection, table: &str, column: &str) -> Result<bool, String> {
    let mut statement = conn
        .prepare(&format!("PRAGMA table_info({table})"))
        .map_err(|error| format!("cannot inspect table {table}: {error}"))?;
    let mut rows = statement
        .query([])
        .map_err(|error| format!("cannot inspect table {table}: {error}"))?;
    while let Some(row) = rows
        .next()
        .map_err(|error| format!("cannot read table info for {table}: {error}"))?
    {
        let name: String = row
            .get(1)
            .map_err(|error| format!("cannot read column name: {error}"))?;
        if name.eq_ignore_ascii_case(column) {
            return Ok(true);
        }
    }
    Ok(false)
}

fn ensure_column(
    conn: &Connection,
    table: &str,
    column: &str,
    declaration: &str,
) -> Result<(), String> {
    if column_exists(conn, table, column)? {
        return Ok(());
    }
    conn.execute_batch(&format!(
        "ALTER TABLE {table} ADD COLUMN {column} {declaration};"
    ))
    .map_err(|error| format!("cannot add column {table}.{column}: {error}"))
}

#[cfg(test)]
fn table_exists(conn: &Connection, table: &str) -> bool {
    conn.query_row(
        "SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = ?1",
        [table],
        |_| Ok(true),
    )
    .optional()
    .ok()
    .flatten()
    .unwrap_or(false)
}

fn migrate(conn: &Connection) -> Result<(), String> {
    let current: i64 = conn
        .pragma_query_value(None, "user_version", |row| row.get(0))
        .map_err(|error| format!("cannot read database schema version: {error}"))?;

    if current < 1 {
        conn.execute_batch(SCHEMA_V1)
            .map_err(|error| format!("cannot apply database migration 1: {error}"))?;
        conn.pragma_update(None, "user_version", 1_i64)
            .map_err(|error| format!("cannot record database schema version: {error}"))?;
    }

    if current < 2 {
        for (column, declaration) in QUEUE_COLUMNS_V2 {
            ensure_column(conn, "queue", column, declaration)?;
        }
        for (column, declaration) in SETTINGS_COLUMNS_V2 {
            ensure_column(conn, "settings", column, declaration)?;
        }
        conn.execute_batch(SCHEMA_V2_SEGMENTS)
            .map_err(|error| format!("cannot create download segments table: {error}"))?;
        conn.pragma_update(None, "user_version", 2_i64)
            .map_err(|error| format!("cannot record database schema version: {error}"))?;
    }

    if current < 3 {
        for (column, declaration) in QUEUE_COLUMNS_V3 {
            ensure_column(conn, "queue", column, declaration)?;
        }
        for (column, declaration) in SETTINGS_COLUMNS_V3 {
            ensure_column(conn, "settings", column, declaration)?;
        }
        conn.pragma_update(None, "user_version", 3_i64)
            .map_err(|error| format!("cannot record database schema version: {error}"))?;
    }

    if current < 4 {
        for (column, declaration) in QUEUE_COLUMNS_V4 {
            ensure_column(conn, "queue", column, declaration)?;
        }
        for (column, declaration) in SETTINGS_COLUMNS_V4 {
            ensure_column(conn, "settings", column, declaration)?;
        }
        conn.execute_batch(SCHEMA_V4_ARCHIVES)
            .map_err(|error| format!("cannot create archive tables: {error}"))?;
        conn.pragma_update(None, "user_version", 4_i64)
            .map_err(|error| format!("cannot record database schema version: {error}"))?;
    }

    if current < 5 {
        for (column, declaration) in SETTINGS_COLUMNS_V5 {
            ensure_column(conn, "settings", column, declaration)?;
        }
        conn.pragma_update(None, "user_version", 5_i64)
            .map_err(|error| format!("cannot record database schema version: {error}"))?;
    }

    if current < 6 {
        for (column, declaration) in SETTINGS_COLUMNS_V6 {
            ensure_column(conn, "settings", column, declaration)?;
        }
        conn.pragma_update(None, "user_version", 6_i64)
            .map_err(|error| format!("cannot record database schema version: {error}"))?;
    }

    if current < 7 {
        // Palette v1: the light plane is the new default and the five old
        // accent names map to the four palettes. Runs once, so a theme the
        // user picks afterwards stays chosen.
        conn.execute_batch(
            "UPDATE settings SET theme = 'light' WHERE id = 1;
             UPDATE settings SET accent = CASE lower(accent)
                 WHEN 'folio' THEN 'folio'
                 WHEN 'emerald' THEN 'folio'
                 WHEN 'tenth' THEN 'tenth'
                 WHEN 'vermilion' THEN 'tenth'
                 WHEN 'argot' THEN 'argot'
                 WHEN 'sky' THEN 'argot'
                 ELSE 'hum' END
             WHERE id = 1;",
        )
        .map_err(|error| format!("cannot apply palette migration: {error}"))?;
        conn.pragma_update(None, "user_version", 7_i64)
            .map_err(|error| format!("cannot record database schema version: {error}"))?;
    }

    if current < 8 {
        ensure_column(conn, "history", "thumbnail_url", "TEXT NOT NULL DEFAULT ''")?;
        conn.pragma_update(None, "user_version", 8_i64)
            .map_err(|error| format!("cannot record database schema version: {error}"))?;
    }

    if current < 9 {
        for (column, declaration) in QUEUE_COLUMNS_V9 {
            ensure_column(conn, "queue", column, declaration)?;
        }
        for (column, declaration) in SETTINGS_COLUMNS_V9 {
            ensure_column(conn, "settings", column, declaration)?;
        }
        // Older installs always used the classic template; leave their
        // template string alone but keep the picker pointing at "custom" when
        // they had already typed a different one.
        conn.execute(
            "UPDATE settings SET template_style = 'custom'
             WHERE id = 1 AND template <> '%(title)s [%(id)s].%(ext)s'",
            [],
        )
        .map_err(|error| format!("cannot adopt filename style: {error}"))?;
        conn.pragma_update(None, "user_version", 9_i64)
            .map_err(|error| format!("cannot record database schema version: {error}"))?;
    }

    if current < 10 {
        // Palette v2: Amber replaces Hum as the default. Installations still
        // on the old default move once; other chosen palettes stay put.
        conn.execute(
            "UPDATE settings SET accent = 'amber' WHERE id = 1 AND accent = 'hum'",
            [],
        )
        .map_err(|error| format!("cannot apply amber palette migration: {error}"))?;
        conn.pragma_update(None, "user_version", 10_i64)
            .map_err(|error| format!("cannot record database schema version: {error}"))?;
    }

    if current < 11 {
        for (column, declaration) in QUEUE_COLUMNS_V11 {
            ensure_column(conn, "queue", column, declaration)?;
        }
        conn.pragma_update(None, "user_version", 11_i64)
            .map_err(|error| format!("cannot record database schema version: {error}"))?;
    }

    if current < 12 {
        // Keyset pagination walks (completed_at DESC, id DESC); the single
        // column index cannot resolve the id tie-breaker.
        conn.execute_batch(
            "DROP INDEX IF EXISTS history_completed_idx;
             CREATE INDEX IF NOT EXISTS history_completed_id_idx
                 ON history(completed_at DESC, id DESC);",
        )
        .map_err(|error| format!("cannot create history pagination index: {error}"))?;
        conn.pragma_update(None, "user_version", 12_i64)
            .map_err(|error| format!("cannot record database schema version: {error}"))?;
    }

    if current < 13 {
        for (column, declaration) in QUEUE_COLUMNS_V13 {
            ensure_column(conn, "queue", column, declaration)?;
        }
        conn.pragma_update(None, "user_version", 13_i64)
            .map_err(|error| format!("cannot record database schema version: {error}"))?;
    }

    if current < 14 {
        for (column, declaration) in SETTINGS_COLUMNS_V14 {
            ensure_column(conn, "settings", column, declaration)?;
        }
        conn.pragma_update(None, "user_version", 14_i64)
            .map_err(|error| format!("cannot record database schema version: {error}"))?;
    }

    if current < 15 {
        // Clipboard watching is opt-in. The column existed since v2 with a
        // default of 1 but was never read; reset existing rows explicitly.
        conn.execute("UPDATE settings SET clipboard_watch = 0 WHERE id = 1", [])
            .map_err(|error| format!("cannot reset clipboard watch setting: {error}"))?;
        conn.pragma_update(None, "user_version", 15_i64)
            .map_err(|error| format!("cannot record database schema version: {error}"))?;
    }

    Ok(())
}

/// Decodes a legacy `data:image/...;base64,` thumbnail into its raw bytes.
/// Anything that is not a base64-encoded image data URL is ignored.
fn decode_embedded_thumbnail(value: &str) -> Option<Vec<u8>> {
    use base64::Engine as _;

    let rest = value.trim().strip_prefix("data:")?;
    let (header, payload) = rest.split_once(',')?;
    let (mime, options) = header.split_once(';')?;
    let is_base64 = options
        .split(';')
        .any(|part| part.trim().eq_ignore_ascii_case("base64"));
    if !mime.trim().to_ascii_lowercase().starts_with("image/") || !is_base64 {
        return None;
    }
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(payload.trim())
        .ok()?;
    if bytes.is_empty() {
        return None;
    }
    Some(bytes)
}

fn write_thumbnail_file(dir: &Path, file_name: &str, bytes: &[u8]) -> Option<PathBuf> {
    std::fs::create_dir_all(dir).ok()?;
    let path = dir.join(file_name);
    std::fs::write(&path, bytes).ok()?;
    Some(path)
}

fn save_thumbnail(thumbnails_dir: &Path, file_name: &str, thumbnail_url: &str) -> Option<String> {
    let bytes = decode_embedded_thumbnail(thumbnail_url)?;
    let path = write_thumbnail_file(thumbnails_dir, file_name, &bytes)?;
    Some(path.to_string_lossy().into_owned())
}

/// Path of a stored preview file inside `<data dir>/thumbnails/`. Anything
/// else (remote URLs, data URLs, user files) is never deleted by cleanup.
fn thumbnail_file_in_data_dir(data_dir: &Path, thumbnail_url: &str) -> Option<PathBuf> {
    let trimmed = thumbnail_url.trim();
    if trimmed.is_empty() {
        return None;
    }
    let path = PathBuf::from(trimmed);
    let thumbnails_dir = data_dir.join("thumbnails");
    if path.parent() != Some(thumbnails_dir.as_path()) {
        return None;
    }
    let name = path.file_name()?.to_str()?;
    let stem = name.strip_prefix('q').or_else(|| name.strip_prefix('h'))?;
    let digits = stem.strip_suffix(".jpg")?;
    if digits.is_empty() || !digits.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    Some(path)
}

/// Removes a preview file once no queue row or history row points at it.
fn cleanup_thumbnail_file(conn: &Connection, data_dir: Option<&Path>, thumbnail_url: &str) {
    let Some(data_dir) = data_dir else {
        return;
    };
    let Some(path) = thumbnail_file_in_data_dir(data_dir, thumbnail_url) else {
        return;
    };
    let still_used: i64 = conn
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM queue WHERE thumbnail_url = ?1)
                 OR EXISTS(SELECT 1 FROM history WHERE thumbnail_url = ?1)",
            params![thumbnail_url],
            |row| row.get(0),
        )
        .unwrap_or(1);
    if still_used == 0 {
        let _ = std::fs::remove_file(path);
    }
}

/// Moves legacy base64 thumbnails out of SQLite. Older builds stored frame
/// captures as `data:image/...;base64,` strings on the queue and history rows;
/// writing them to `<data dir>/thumbnails/` and keeping only the file path
/// keeps the database small. Runs on every init, but only selects rows that
/// still hold a `data:` value, so it is idempotent. Rows that cannot be decoded
/// or written are left untouched.
fn migrate_embedded_thumbnails(conn: &Connection, data_dir: &Path) -> Result<(), String> {
    let queue_rows: Vec<(i64, String)> = {
        let mut statement = conn
            .prepare(
                "SELECT id, thumbnail_url FROM queue
                 WHERE substr(thumbnail_url, 1, 5) = 'data:'
                 ORDER BY id ASC",
            )
            .map_err(|error| format!("cannot prepare thumbnail migration query: {error}"))?;
        let rows = statement
            .query_map([], |row| {
                Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?))
            })
            .map_err(|error| format!("cannot read queue thumbnails: {error}"))?;
        rows.collect::<Result<Vec<_>, _>>()
            .map_err(|error| format!("cannot read queue thumbnails: {error}"))?
    };
    let history_rows: Vec<(i64, Option<i64>, String)> = {
        let mut statement = conn
            .prepare(
                "SELECT id, queue_id, thumbnail_url FROM history
                 WHERE substr(thumbnail_url, 1, 5) = 'data:'
                 ORDER BY id ASC",
            )
            .map_err(|error| format!("cannot prepare history thumbnail query: {error}"))?;
        let rows = statement
            .query_map([], |row| {
                Ok((
                    row.get::<_, i64>(0)?,
                    row.get::<_, Option<i64>>(1)?,
                    row.get::<_, String>(2)?,
                ))
            })
            .map_err(|error| format!("cannot read history thumbnails: {error}"))?;
        rows.collect::<Result<Vec<_>, _>>()
            .map_err(|error| format!("cannot read history thumbnails: {error}"))?
    };
    if queue_rows.is_empty() && history_rows.is_empty() {
        return Ok(());
    }
    let thumbnails_dir = data_dir.join("thumbnails");
    let mut queue_paths: HashMap<i64, String> = HashMap::new();
    for (queue_id, thumbnail_url) in queue_rows {
        let file_name = format!("q{queue_id}.jpg");
        let Some(path) = save_thumbnail(&thumbnails_dir, &file_name, &thumbnail_url) else {
            continue;
        };
        conn.execute(
            "UPDATE queue SET thumbnail_url = ?2 WHERE id = ?1",
            params![queue_id, path],
        )
        .map_err(|error| format!("cannot migrate queue thumbnail: {error}"))?;
        queue_paths.insert(queue_id, path);
    }
    for (history_id, queue_id, thumbnail_url) in history_rows {
        let mut path = queue_id.and_then(|queue_id| queue_paths.get(&queue_id).cloned());
        if path.is_none() {
            let file_name = format!("h{history_id}.jpg");
            path = save_thumbnail(&thumbnails_dir, &file_name, &thumbnail_url);
        }
        let Some(path) = path else {
            continue;
        };
        conn.execute(
            "UPDATE history SET thumbnail_url = ?2 WHERE id = ?1",
            params![history_id, path],
        )
        .map_err(|error| format!("cannot migrate history thumbnail: {error}"))?;
    }
    Ok(())
}

const SETTINGS_SELECT: &str =
    "SELECT download_dir, language, preset, template, concurrent_fragments,
            sponsorblock_enabled, sponsorblock_mode, sponsorblock_categories,
            proxy, rate_limit, theme, accent, max_concurrent_downloads, idm_connections,
            smart_categories, turtle_mode, turtle_rate_limit, minimize_to_tray,
            notify_on_complete, auto_check_app_updates, auto_install_tools, auto_update_tools,
            archive_default_format, archive_default_mode, archive_default_level,
            archive_delete_originals, archive_name_template, archive_split_size,
            archive_verify, site_profiles, run_in_background, density,
            video_codec, video_container, template_style, embed_metadata,
            embed_thumbnail, paste_starts_download, cookies_from_browser, clipboard_watch
     FROM settings WHERE id = 1";

const SETTINGS_WRITE: &str = "INSERT OR REPLACE INTO settings
     (id, download_dir, language, preset, template, concurrent_fragments,
      sponsorblock_enabled, sponsorblock_mode, sponsorblock_categories,
      proxy, rate_limit, theme, accent, max_concurrent_downloads, idm_connections,
      smart_categories, turtle_mode, turtle_rate_limit, minimize_to_tray,
      notify_on_complete, auto_check_app_updates, auto_install_tools, auto_update_tools,
      archive_default_format, archive_default_mode, archive_default_level,
      archive_delete_originals, archive_name_template, archive_split_size,
      archive_verify, site_profiles, run_in_background, density,
      video_codec, video_container, template_style, embed_metadata,
      embed_thumbnail, paste_starts_download, cookies_from_browser, clipboard_watch)
     VALUES (1, ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14,
             ?15, ?16, ?17, ?18, ?19, ?20, ?21, ?22, ?23, ?24, ?25, ?26, ?27,
             ?28, ?29, ?30, ?31, ?32, ?33, ?34, ?35, ?36, ?37, ?38, ?39, ?40)";

fn read_settings(row: &Row<'_>) -> rusqlite::Result<Settings> {
    Ok(Settings {
        download_dir: row.get(0)?,
        language: row.get(1)?,
        preset: row.get(2)?,
        template: row.get(3)?,
        concurrent_fragments: row.get(4)?,
        sponsorblock_enabled: row.get(5)?,
        sponsorblock_mode: row.get(6)?,
        sponsorblock_categories: row.get(7)?,
        proxy: row.get(8)?,
        rate_limit: row.get(9)?,
        theme: row.get(10)?,
        accent: row.get(11)?,
        max_concurrent_downloads: row.get(12)?,
        idm_connections: row.get(13)?,
        smart_categories: row.get(14)?,
        turtle_mode: row.get(15)?,
        turtle_rate_limit: row.get(16)?,
        minimize_to_tray: row.get(17)?,
        notify_on_complete: row.get(18)?,
        auto_check_app_updates: row.get(19)?,
        auto_install_tools: row.get(20)?,
        auto_update_tools: row.get(21)?,
        archive_default_format: row.get(22)?,
        archive_default_mode: row.get(23)?,
        archive_default_level: row.get(24)?,
        archive_delete_originals: row.get(25)?,
        archive_name_template: row.get(26)?,
        archive_split_size: row.get(27)?,
        archive_verify: row.get(28)?,
        site_profiles: row.get(29)?,
        run_in_background: row.get(30)?,
        density: row.get(31)?,
        video_codec: row.get(32)?,
        video_container: row.get(33)?,
        template_style: row.get(34)?,
        embed_metadata: row.get(35)?,
        embed_thumbnail: row.get(36)?,
        paste_starts_download: row.get(37)?,
        cookies_from_browser: row.get(38)?,
        clipboard_watch: row.get(39)?,
    })
}

fn write_settings_params(settings: &Settings) -> [&dyn rusqlite::ToSql; 40] {
    [
        &settings.download_dir,
        &settings.language,
        &settings.preset,
        &settings.template,
        &settings.concurrent_fragments,
        &settings.sponsorblock_enabled,
        &settings.sponsorblock_mode,
        &settings.sponsorblock_categories,
        &settings.proxy,
        &settings.rate_limit,
        &settings.theme,
        &settings.accent,
        &settings.max_concurrent_downloads,
        &settings.idm_connections,
        &settings.smart_categories,
        &settings.turtle_mode,
        &settings.turtle_rate_limit,
        &settings.minimize_to_tray,
        &settings.notify_on_complete,
        &settings.auto_check_app_updates,
        &settings.auto_install_tools,
        &settings.auto_update_tools,
        &settings.archive_default_format,
        &settings.archive_default_mode,
        &settings.archive_default_level,
        &settings.archive_delete_originals,
        &settings.archive_name_template,
        &settings.archive_split_size,
        &settings.archive_verify,
        &settings.site_profiles,
        &settings.run_in_background,
        &settings.density,
        &settings.video_codec,
        &settings.video_container,
        &settings.template_style,
        &settings.embed_metadata,
        &settings.embed_thumbnail,
        &settings.paste_starts_download,
        &settings.cookies_from_browser,
        &settings.clipboard_watch,
    ]
}

/// Metadata written back after a probe: the validator pair, final source URL
/// and the transfer shape the engine should reuse on resume.
pub struct EngineInfo<'a> {
    pub engine: &'a str,
    pub etag: &'a str,
    pub last_modified: &'a str,
    pub source_url: &'a str,
    pub total_bytes: u64,
    pub connections: u32,
}

/// One row of the batched progress flush. `final_write` relaxes the status
/// guard so a pause that already updated the row still persists its last
/// pending progress.
pub struct ProgressWrite {
    pub id: i64,
    pub downloaded_bytes: u64,
    pub total_bytes: u64,
    pub percent: f64,
    pub speed_bps: u64,
    pub speed_label: String,
    pub eta: String,
    pub fragment_index: Option<u32>,
    pub fragment_count: Option<u32>,
    pub connections: Option<u32>,
    pub segments: Option<Vec<SegmentRecord>>,
    pub final_write: bool,
}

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

    pub fn find_duplicate_url(&self, url: &str) -> Result<Option<String>, String> {
        let conn = self.lock()?;
        let queue = conn
            .query_row(
                "SELECT title FROM queue
                 WHERE url = ?1 AND status <> 'canceled'
                 LIMIT 1",
                params![url],
                |row| row.get::<_, String>(0),
            )
            .optional()
            .map_err(|error| format!("cannot check queue duplicates: {error}"))?;
        if queue.is_some() {
            return Ok(queue);
        }
        conn.query_row(
            "SELECT title FROM history WHERE url = ?1 LIMIT 1",
            params![url],
            |row| row.get::<_, String>(0),
        )
        .optional()
        .map_err(|error| format!("cannot check history duplicates: {error}"))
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
                for segment in segments {
                    transaction
                        .execute(
                            UPSERT_SEGMENT_SQL,
                            params![
                                update.id,
                                segment.index,
                                segment.start,
                                segment.end,
                                segment.downloaded,
                                now,
                            ],
                        )
                        .map_err(|error| format!("cannot upsert segment: {error}"))?;
                }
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

fn map_history(row: &Row<'_>) -> rusqlite::Result<HistoryItem> {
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

fn map_download_item(row: &Row<'_>) -> rusqlite::Result<DownloadItem> {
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

fn map_queue_row(row: &Row<'_>) -> rusqlite::Result<QueueRow> {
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

fn map_archive_job(row: &Row<'_>) -> rusqlite::Result<crate::models::ArchiveJob> {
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

#[cfg(test)]
mod tests {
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
        let dir =
            std::env::temp_dir().join(format!("zylra-db-{name}-{}-{nanos}", std::process::id()));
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
        assert_eq!(settings.accent, "amber");
        settings.language = "ar".to_string();
        settings.concurrent_fragments = 8;
        settings.accent = "tenth".to_string();
        settings.max_concurrent_downloads = 5;
        settings.turtle_mode = true;
        db.save_settings(&settings).unwrap();
        let loaded = db.get_settings().unwrap();
        assert_eq!(loaded.language, "ar");
        assert_eq!(loaded.concurrent_fragments, 8);
        assert_eq!(loaded.accent, "tenth");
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
        assert_eq!(version, 15);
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
            assert_eq!(version, 15);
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
            assert_eq!(version, 15);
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
        assert_eq!(version, 15);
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
                    "UPDATE settings SET theme = 'dark', accent = 'emerald' WHERE id = 1",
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
            assert_eq!(theme, "light");
            assert_eq!(accent, "folio");
            let version: i64 = guard
                .pragma_query_value(None, "user_version", |row| row.get(0))
                .unwrap();
            assert_eq!(version, 15);
            guard
                .execute("UPDATE settings SET theme = 'dark' WHERE id = 1", [])
                .unwrap();
            migrate(&guard).unwrap();
        }
        assert_eq!(db.get_settings().unwrap().theme, "dark");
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
        assert_eq!(settings.idm_connections, 12);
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
}
