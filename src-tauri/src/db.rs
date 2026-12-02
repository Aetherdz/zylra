use std::path::Path;
use std::sync::{Mutex, MutexGuard};
use std::time::{SystemTime, UNIX_EPOCH};

use rusqlite::{params, Connection, OptionalExtension, Row};

use crate::models::{DownloadItem, HistoryItem, NewQueueItem, QueueRow, Settings};
use crate::ytdlp::ProgressUpdate;

pub struct Db {
    conn: Mutex<Connection>,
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

#[cfg(test)]
pub fn recover_interrupted_status(status: &str) -> &'static str {
    if status == "downloading" {
        "paused"
    } else {
        match status {
            "queued" => "queued",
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
        completed_at INTEGER NOT NULL
    );
    CREATE INDEX IF NOT EXISTS history_completed_idx
        ON history(completed_at DESC);";

const MIGRATIONS: &[&str] = &[SCHEMA_V1];

fn migrate(conn: &Connection) -> Result<(), String> {
    let current: i64 = conn
        .pragma_query_value(None, "user_version", |row| row.get(0))
        .map_err(|error| format!("cannot read database schema version: {error}"))?;
    for (index, sql) in MIGRATIONS.iter().enumerate() {
        let version = (index + 1) as i64;
        if current >= version {
            continue;
        }
        conn.execute_batch(sql)
            .map_err(|error| format!("cannot apply database migration {version}: {error}"))?;
        conn.pragma_update(None, "user_version", version)
            .map_err(|error| format!("cannot record database schema version: {error}"))?;
    }
    Ok(())
}

impl Db {
    pub fn open(path: &Path) -> Result<Self, String> {
        let conn =
            Connection::open(path).map_err(|error| format!("cannot open database: {error}"))?;
        Self::from_connection(conn)
    }

    pub fn in_memory() -> Result<Self, String> {
        let conn = Connection::open_in_memory()
            .map_err(|error| format!("cannot open in-memory database: {error}"))?;
        Self::from_connection(conn)
    }

    fn from_connection(conn: Connection) -> Result<Self, String> {
        conn.execute_batch(
            "PRAGMA journal_mode = WAL;
             PRAGMA foreign_keys = ON;
             PRAGMA busy_timeout = 5000;",
        )
        .map_err(|error| format!("cannot configure database: {error}"))?;
        Ok(Self {
            conn: Mutex::new(conn),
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

    pub fn get_settings(&self) -> Result<Settings, String> {
        let conn = self.lock()?;
        conn.query_row(
            "SELECT download_dir, language, preset, template, concurrent_fragments,
                    sponsorblock_enabled, sponsorblock_mode, sponsorblock_categories,
                    proxy, rate_limit
             FROM settings WHERE id = 1",
            [],
            |row| {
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
                })
            },
        )
        .map_err(|error| format!("cannot read settings: {error}"))
    }

    pub fn save_settings(&self, settings: &Settings) -> Result<(), String> {
        let conn = self.lock()?;
        conn.execute(
            "INSERT OR REPLACE INTO settings
             (id, download_dir, language, preset, template, concurrent_fragments,
              sponsorblock_enabled, sponsorblock_mode, sponsorblock_categories,
              proxy, rate_limit)
             VALUES (1, ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
            params![
                settings.download_dir,
                settings.language,
                settings.preset,
                settings.template,
                settings.concurrent_fragments,
                settings.sponsorblock_enabled,
                settings.sponsorblock_mode,
                settings.sponsorblock_categories,
                settings.proxy,
                settings.rate_limit,
            ],
        )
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
              proxy, rate_limit, retry_count, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, 'queued', 0, '', '', NULL, NULL, '', '',
                     ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, 0, ?16, ?16)",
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
            ],
        )
        .map_err(|error| format!("cannot add queue item: {error}"))?;
        Ok(conn.last_insert_rowid())
    }

    pub fn list_queue(&self) -> Result<Vec<DownloadItem>, String> {
        let conn = self.lock()?;
        let mut statement = conn
            .prepare(
                "SELECT id, url, title, extractor, video_id, status, progress, speed,
                        eta, fragment_index, fragment_count, file_path, error, preset,
                        created_at, updated_at, retry_count
                 FROM queue ORDER BY id DESC",
            )
            .map_err(|error| format!("cannot prepare queue query: {error}"))?;
        let rows = statement
            .query_map([], map_download_item)
            .map_err(|error| format!("cannot read queue: {error}"))?;
        rows.collect::<Result<Vec<_>, _>>()
            .map_err(|error| format!("cannot map queue: {error}"))
    }

    pub fn get_queue_row(&self, id: i64) -> Result<Option<QueueRow>, String> {
        let conn = self.lock()?;
        conn.query_row(
            "SELECT id, url, title, extractor, video_id, status, progress, speed, eta,
                    fragment_index, fragment_count, file_path, error, preset, template,
                    download_dir, concurrent_fragments, sponsorblock_enabled,
                    sponsorblock_mode, sponsorblock_categories, trim_start, trim_end,
                    proxy, rate_limit, retry_count, created_at, updated_at
             FROM queue WHERE id = ?1",
            params![id],
            map_queue_row,
        )
        .optional()
        .map_err(|error| format!("cannot read queue item: {error}"))
    }

    pub fn next_queued_id(&self) -> Result<Option<i64>, String> {
        let conn = self.lock()?;
        conn.query_row(
            "SELECT id FROM queue WHERE status = 'queued' ORDER BY id ASC LIMIT 1",
            [],
            |row| row.get(0),
        )
        .optional()
        .map_err(|error| format!("cannot find next queue item: {error}"))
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
            "UPDATE queue SET status = 'downloading', speed = '', eta = '',
                    error = '', updated_at = ?2
             WHERE id = ?1",
            params![id, now_secs()],
        )
        .map_err(|error| format!("cannot mark item downloading: {error}"))?;
        Ok(())
    }

    pub fn mark_queued(&self, id: i64) -> Result<(), String> {
        let conn = self.lock()?;
        conn.execute(
            "UPDATE queue SET status = 'queued', error = '', speed = '', eta = '',
                    updated_at = ?2
             WHERE id = ?1",
            params![id, now_secs()],
        )
        .map_err(|error| format!("cannot queue item: {error}"))?;
        Ok(())
    }

    pub fn mark_retry(&self, id: i64) -> Result<(), String> {
        let conn = self.lock()?;
        conn.execute(
            "UPDATE queue SET status = 'queued', error = '', speed = '', eta = '',
                    progress = 0, fragment_index = NULL, fragment_count = NULL,
                    retry_count = retry_count + 1, updated_at = ?2
             WHERE id = ?1",
            params![id, now_secs()],
        )
        .map_err(|error| format!("cannot retry item: {error}"))?;
        Ok(())
    }

    pub fn mark_paused(&self, id: i64) -> Result<(), String> {
        let conn = self.lock()?;
        conn.execute(
            "UPDATE queue SET status = 'paused', speed = '', eta = '', updated_at = ?2
             WHERE id = ?1 AND status IN ('queued', 'downloading')",
            params![id, now_secs()],
        )
        .map_err(|error| format!("cannot pause item: {error}"))?;
        Ok(())
    }

    pub fn mark_completed(&self, id: i64, file_path: &str) -> Result<(), String> {
        let conn = self.lock()?;
        conn.execute(
            "UPDATE queue SET status = 'completed', progress = 100, speed = '', eta = '',
                    file_path = ?2, error = '', updated_at = ?3
             WHERE id = ?1",
            params![id, file_path, now_secs()],
        )
        .map_err(|error| format!("cannot mark item completed: {error}"))?;
        Ok(())
    }

    pub fn mark_error(&self, id: i64, error: &str) -> Result<(), String> {
        let conn = self.lock()?;
        conn.execute(
            "UPDATE queue SET status = 'error', speed = '', eta = '', error = ?2,
                    updated_at = ?3
             WHERE id = ?1",
            params![id, error, now_secs()],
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

    pub fn set_file_path(&self, id: i64, file_path: &str) -> Result<(), String> {
        let conn = self.lock()?;
        conn.execute(
            "UPDATE queue SET file_path = ?2, updated_at = ?3 WHERE id = ?1",
            params![id, file_path, now_secs()],
        )
        .map_err(|error| format!("cannot set file path: {error}"))?;
        Ok(())
    }

    pub fn update_progress(&self, id: i64, progress: &ProgressUpdate) -> Result<(), String> {
        let conn = self.lock()?;
        conn.execute(
            "UPDATE queue SET progress = ?2, speed = ?3, eta = ?4,
                    fragment_index = ?5, fragment_count = ?6, updated_at = ?7
             WHERE id = ?1 AND status = 'downloading'",
            params![
                id,
                progress.percent,
                progress.speed.clone().unwrap_or_default(),
                progress.eta.clone().unwrap_or_default(),
                progress.fragment_index,
                progress.fragment_count,
                now_secs(),
            ],
        )
        .map_err(|error| format!("cannot update progress: {error}"))?;
        Ok(())
    }

    pub fn delete_queue(&self, id: i64) -> Result<(), String> {
        let conn = self.lock()?;
        conn.execute("DELETE FROM queue WHERE id = ?1", params![id])
            .map_err(|error| format!("cannot remove queue item: {error}"))?;
        Ok(())
    }

    pub fn clear_finished(&self) -> Result<usize, String> {
        let conn = self.lock()?;
        conn.execute(
            "DELETE FROM queue WHERE status IN ('completed', 'canceled')",
            [],
        )
        .map_err(|error| format!("cannot clear finished items: {error}"))
    }

    pub fn recover_interrupted(&self) -> Result<usize, String> {
        let conn = self.lock()?;
        conn.execute(
            "UPDATE queue SET status = 'paused', speed = '', eta = '', updated_at = ?1
             WHERE status = 'downloading'",
            params![now_secs()],
        )
        .map_err(|error| format!("cannot recover interrupted queue items: {error}"))
    }

    pub fn insert_history(&self, queue_id: i64, row: &QueueRow) -> Result<(), String> {
        let conn = self.lock()?;
        conn.execute(
            "INSERT INTO history
             (queue_id, url, title, extractor, video_id, file_path, completed_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![
                queue_id,
                row.url,
                row.title,
                row.extractor,
                row.video_id,
                row.file_path,
                now_secs(),
            ],
        )
        .map_err(|error| format!("cannot write history: {error}"))?;
        Ok(())
    }

    pub fn list_history(&self) -> Result<Vec<HistoryItem>, String> {
        let conn = self.lock()?;
        let mut statement = conn
            .prepare(
                "SELECT id, url, title, extractor, video_id, file_path, completed_at
                 FROM history ORDER BY completed_at DESC, id DESC",
            )
            .map_err(|error| format!("cannot prepare history query: {error}"))?;
        let rows = statement
            .query_map([], map_history)
            .map_err(|error| format!("cannot read history: {error}"))?;
        rows.collect::<Result<Vec<_>, _>>()
            .map_err(|error| format!("cannot map history: {error}"))
    }

    pub fn search_history(&self, query: &str) -> Result<Vec<HistoryItem>, String> {
        let needle = query.trim();
        if needle.is_empty() {
            return self.list_history();
        }
        let conn = self.lock()?;
        let mut statement = conn
            .prepare(
                "SELECT id, url, title, extractor, video_id, file_path, completed_at
                 FROM history
                 WHERE instr(lower(title), lower(?1)) > 0
                    OR instr(lower(url), lower(?1)) > 0
                    OR instr(lower(extractor), lower(?1)) > 0
                    OR instr(lower(video_id), lower(?1)) > 0
                    OR instr(lower(file_path), lower(?1)) > 0
                 ORDER BY completed_at DESC, id DESC",
            )
            .map_err(|error| format!("cannot prepare history search: {error}"))?;
        let rows = statement
            .query_map(params![needle], map_history)
            .map_err(|error| format!("cannot search history: {error}"))?;
        rows.collect::<Result<Vec<_>, _>>()
            .map_err(|error| format!("cannot map history search: {error}"))
    }

    pub fn clear_history(&self) -> Result<usize, String> {
        let conn = self.lock()?;
        conn.execute("DELETE FROM history", [])
            .map_err(|error| format!("cannot clear history: {error}"))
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
    })
}

fn map_download_item(row: &Row<'_>) -> rusqlite::Result<DownloadItem> {
    Ok(DownloadItem {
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
        template: row.get(14)?,
        download_dir: row.get(15)?,
        concurrent_fragments: row.get(16)?,
        sponsorblock_enabled: row.get(17)?,
        sponsorblock_mode: row.get(18)?,
        sponsorblock_categories: row.get(19)?,
        trim_start: row.get(20)?,
        trim_end: row.get(21)?,
        proxy: row.get(22)?,
        rate_limit: row.get(23)?,
        retry_count: row.get(24)?,
        created_at: row.get(25)?,
        updated_at: row.get(26)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::Settings;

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
    fn interrupted_downloads_become_paused() {
        assert_eq!(recover_interrupted_status("downloading"), "paused");
        assert_eq!(recover_interrupted_status("queued"), "queued");
        assert_eq!(recover_interrupted_status("completed"), "completed");
        assert_eq!(recover_interrupted_status("error"), "error");
    }

    #[test]
    fn settings_round_trip() {
        let db = Db::in_memory().unwrap();
        db.init("/tmp/zylra-downloads").unwrap();
        let mut settings = db.get_settings().unwrap();
        assert_eq!(settings.download_dir, "/tmp/zylra-downloads");
        settings.language = "ar".to_string();
        settings.concurrent_fragments = 8;
        db.save_settings(&settings).unwrap();
        let loaded = db.get_settings().unwrap();
        assert_eq!(loaded.language, "ar");
        assert_eq!(loaded.concurrent_fragments, 8);
    }

    #[test]
    fn duplicate_metadata_is_detected_in_queue_and_history() {
        let db = Db::in_memory().unwrap();
        db.init("/tmp/zylra-downloads").unwrap();
        let item = NewQueueItem {
            url: "https://example.com/v".to_string(),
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
        };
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
        assert_eq!(db.search_history("EXAMPLE").unwrap().len(), 1);
        assert_eq!(db.search_history("example.com").unwrap().len(), 1);
        assert!(db.search_history("no-such-title").unwrap().is_empty());
        let version: i64 = db
            .conn
            .lock()
            .unwrap()
            .pragma_query_value(None, "user_version", |row| row.get(0))
            .unwrap();
        assert_eq!(version, MIGRATIONS.len() as i64);
    }

    #[test]
    fn default_settings_template_is_safe() {
        let settings = Settings::defaults("/tmp".to_string());
        assert_eq!(settings.preset, "best");
        assert!(settings.template.contains("%(title)s"));
    }
}
