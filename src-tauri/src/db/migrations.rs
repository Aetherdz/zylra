use super::*;

pub(super) const SCHEMA_V1: &str = "CREATE TABLE IF NOT EXISTS settings (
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

pub(super) const SCHEMA_V2_SEGMENTS: &str = "CREATE TABLE IF NOT EXISTS download_segments (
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

pub(super) const QUEUE_COLUMNS_V2: &[(&str, &str)] = &[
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

pub(super) const SETTINGS_COLUMNS_V2: &[(&str, &str)] = &[
    ("theme", "TEXT NOT NULL DEFAULT 'dark'"),
    ("accent", "TEXT NOT NULL DEFAULT 'coral'"),
    ("max_concurrent_downloads", "INTEGER NOT NULL DEFAULT 3"),
    // 0 = automatic (up to 32 range connections, ramped and backed off per
    // host). Must match Settings::defaults: fresh installs seed the row from
    // the v1 INSERT and inherit this column default.
    ("idm_connections", "INTEGER NOT NULL DEFAULT 0"),
    ("smart_categories", "INTEGER NOT NULL DEFAULT 1"),
    ("turtle_mode", "INTEGER NOT NULL DEFAULT 0"),
    ("turtle_rate_limit", "TEXT NOT NULL DEFAULT '256K'"),
    ("minimize_to_tray", "INTEGER NOT NULL DEFAULT 0"),
    ("notify_on_complete", "INTEGER NOT NULL DEFAULT 1"),
    ("auto_check_app_updates", "INTEGER NOT NULL DEFAULT 1"),
    ("clipboard_watch", "INTEGER NOT NULL DEFAULT 0"),
];

pub(super) const QUEUE_COLUMNS_V3: &[(&str, &str)] = &[
    ("video_format_id", "TEXT NOT NULL DEFAULT ''"),
    ("audio_format_id", "TEXT NOT NULL DEFAULT ''"),
];

pub(super) const SETTINGS_COLUMNS_V3: &[(&str, &str)] = &[
    ("auto_install_tools", "INTEGER NOT NULL DEFAULT 1"),
    ("auto_update_tools", "INTEGER NOT NULL DEFAULT 1"),
];

pub(super) const QUEUE_COLUMNS_V4: &[(&str, &str)] = &[
    ("batch_id", "TEXT NOT NULL DEFAULT ''"),
    ("group_id", "TEXT NOT NULL DEFAULT ''"),
    ("playlist_title", "TEXT NOT NULL DEFAULT ''"),
    ("archive_json", "TEXT NOT NULL DEFAULT ''"),
    ("archive_state", "TEXT NOT NULL DEFAULT ''"),
    ("archive_path", "TEXT NOT NULL DEFAULT ''"),
    ("not_before", "INTEGER NOT NULL DEFAULT 0"),
];

pub(super) const SETTINGS_COLUMNS_V4: &[(&str, &str)] = &[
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

pub(super) const SETTINGS_COLUMNS_V5: &[(&str, &str)] =
    &[("run_in_background", "INTEGER NOT NULL DEFAULT 1")];

pub(super) const SETTINGS_COLUMNS_V6: &[(&str, &str)] =
    &[("density", "TEXT NOT NULL DEFAULT 'comfortable'")];

pub(super) const SETTINGS_COLUMNS_V9: &[(&str, &str)] = &[
    ("video_codec", "TEXT NOT NULL DEFAULT 'auto'"),
    ("video_container", "TEXT NOT NULL DEFAULT 'auto'"),
    ("template_style", "TEXT NOT NULL DEFAULT 'classic'"),
    ("embed_metadata", "INTEGER NOT NULL DEFAULT 0"),
    ("embed_thumbnail", "INTEGER NOT NULL DEFAULT 0"),
    ("paste_starts_download", "INTEGER NOT NULL DEFAULT 0"),
];

pub(super) const QUEUE_COLUMNS_V9: &[(&str, &str)] = &[
    ("download_mode", "TEXT NOT NULL DEFAULT 'auto'"),
    ("video_codec", "TEXT NOT NULL DEFAULT 'auto'"),
    ("video_container", "TEXT NOT NULL DEFAULT 'auto'"),
    ("embed_metadata", "INTEGER NOT NULL DEFAULT 0"),
    ("embed_thumbnail", "INTEGER NOT NULL DEFAULT 0"),
];

/// Keeps the HTTP validator the server sent for a resumable transfer. ETag
/// alone is not enough: many hosts only send Last-Modified, and comparing both
/// is what stops a changed file from being stitched onto stale partial bytes.
pub(super) const QUEUE_COLUMNS_V11: &[(&str, &str)] =
    &[("last_modified", "TEXT NOT NULL DEFAULT ''")];

pub(super) const QUEUE_COLUMNS_V13: &[(&str, &str)] = &[("mirrors", "TEXT NOT NULL DEFAULT '[]'")];

pub(super) const SETTINGS_COLUMNS_V14: &[(&str, &str)] =
    &[("cookies_from_browser", "TEXT NOT NULL DEFAULT ''")];

pub(super) const SCHEMA_V4_ARCHIVES: &str = "CREATE TABLE IF NOT EXISTS archive_jobs (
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

pub(super) const SCHEMA_V18_REQUEST_CONTEXTS: &str = "CREATE TABLE IF NOT EXISTS request_contexts (
        queue_id INTEGER PRIMARY KEY,
        payload BLOB NOT NULL,
        updated_at INTEGER NOT NULL
    );";

pub(super) fn column_exists(conn: &Connection, table: &str, column: &str) -> Result<bool, String> {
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

pub(super) fn ensure_column(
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
pub(super) fn table_exists(conn: &Connection, table: &str) -> bool {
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

pub(super) fn migrate(conn: &Connection) -> Result<(), String> {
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

    if current < 16 {
        // Linux memory saving mode (disable WebKitGTK's DMA-BUF renderer).
        // Existing 0.6.3 installs already ran with DMA-BUF disabled by default,
        // so upgrading keeps that behavior until the user turns the switch off.
        ensure_column(
            conn,
            "settings",
            "memory_saving_mode",
            "INTEGER NOT NULL DEFAULT 1",
        )?;
        conn.pragma_update(None, "user_version", 16_i64)
            .map_err(|error| format!("cannot record database schema version: {error}"))?;
    }

    if current < 17 {
        // Palette v3: the navy studio identity replaces the old palette
        // picker. Every stored accent maps to coral and the one-time theme
        // reset moves existing installs onto the dark navy plane; both stay
        // user-changeable afterwards.
        conn.execute(
            "UPDATE settings SET accent = 'coral', theme = 'dark' WHERE id = 1",
            [],
        )
        .map_err(|error| format!("cannot apply coral palette migration: {error}"))?;
        conn.pragma_update(None, "user_version", 17_i64)
            .map_err(|error| format!("cannot record database schema version: {error}"))?;
    }

    if current < 18 {
        // Browser-captured cookies survive restarts and failed attempts in
        // encrypted form; removed on completion or removal of the queue row.
        conn.execute_batch(SCHEMA_V18_REQUEST_CONTEXTS)
            .map_err(|error| format!("cannot create request contexts table: {error}"))?;
        conn.pragma_update(None, "user_version", 18_i64)
            .map_err(|error| format!("cannot record database schema version: {error}"))?;
    }

    if current < 19 {
        // v2 added idm_connections with DEFAULT 8 while Settings::defaults and
        // the UI seed always used 12. New databases now inherit 12 directly;
        // rows still on the accidental 8 move once to the intended default.
        conn.execute(
            "UPDATE settings SET idm_connections = 12 WHERE id = 1 AND idm_connections = 8",
            [],
        )
        .map_err(|error| format!("cannot align default idm_connections: {error}"))?;
        conn.pragma_update(None, "user_version", 19_i64)
            .map_err(|error| format!("cannot record database schema version: {error}"))?;
    }

    if current < 20 {
        // Connections became automatic: 0 means auto (up to 32 range
        // connections, ramped and backed off per host). Existing installs on
        // the previous default of 12 move to automatic once; explicit custom
        // values are kept.
        conn.execute(
            "UPDATE settings SET idm_connections = 0 WHERE id = 1 AND idm_connections = 12",
            [],
        )
        .map_err(|error| format!("cannot move default idm_connections to auto: {error}"))?;
        conn.pragma_update(None, "user_version", 20_i64)
            .map_err(|error| format!("cannot record database schema version: {error}"))?;
    }

    Ok(())
}
