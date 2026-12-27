use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{sync_channel, SyncSender, TrySendError};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant};

use tauri::{AppHandle, Manager};

use crate::db::{Db, ProgressWrite};
use crate::idm_engine::IdmProgress;
use crate::models::{DownloadTelemetry, SegmentRecord};
use crate::ytdlp::ProgressUpdate;
use crate::AppState;

/// One app-wide batch event every 500 ms while the window is focused, and at
/// most one per second otherwise: at most two progress events per second no
/// matter how many downloads or engine callbacks are active.
pub const BATCH_INTERVAL: Duration = Duration::from_millis(500);

/// Batches slow to one per second when the window is not focused and are
/// suppressed entirely when it is hidden or missing.
pub fn batch_interval(focused: bool) -> Duration {
    if focused {
        BATCH_INTERVAL
    } else {
        Duration::from_secs(1)
    }
}

/// While downloads are active, their latest state is persisted in a single
/// SQLite transaction at this cadence. Pause/completion/failure flush
/// immediately before the status changes.
pub const DB_FLUSH_INTERVAL: Duration = Duration::from_secs(2);

enum WriterMsg {
    Batch(Vec<ProgressWrite>),
    Finalize(Vec<ProgressWrite>, SyncSender<()>),
}

/// Dedicated writer thread so SQLite progress flushes never run on a Tokio
/// worker or the UI timer task. Messages are handled in FIFO order, which
/// keeps a final pause/complete/error flush after any queued periodic batch.
struct ProgressWriter {
    tx: SyncSender<WriterMsg>,
}

impl ProgressWriter {
    fn start(db: Arc<Db>) -> std::io::Result<Self> {
        let (tx, rx) = sync_channel::<WriterMsg>(4);
        std::thread::Builder::new()
            .name("zylra-progress-writer".to_string())
            .spawn(move || {
                while let Ok(message) = rx.recv() {
                    match message {
                        WriterMsg::Batch(writes) => {
                            if let Err(error) = db.write_progress_batch(&writes) {
                                crate::logging::error(&format!(
                                    "could not persist download progress batch: {error}"
                                ));
                            }
                        }
                        WriterMsg::Finalize(writes, ack) => {
                            if let Err(error) = db.write_progress_batch(&writes) {
                                crate::logging::error(&format!(
                                    "could not persist final progress: {error}"
                                ));
                            }
                            crate::memory::trim_allocator();
                            let _ = ack.send(());
                        }
                    }
                }
            })?;
        Ok(Self { tx })
    }
}

/// Keeps the latest progress for each active download and coalesces engine
/// callbacks into one batch event on a fixed schedule.
///
/// Engines only call `record_*` here; they never emit progress events or write
/// progress rows themselves. A single timer in `start_timer` drives `tick`,
/// and the timer parks on the `active` notification with no pending timer at
/// all when no download is active.
pub struct ProgressHub {
    entries: Mutex<BTreeMap<i64, Entry>>,
    /// Serialises database flushes so a periodic tick can never write stale
    /// progress after a final pause/complete/error flush for the same item.
    write_lock: Mutex<()>,
    last_db_flush: Mutex<Instant>,
    /// Writer thread attached to the app state. Unit tests that do not attach
    /// one fall back to writing synchronously from `tick`/`finish`.
    writer: OnceLock<ProgressWriter>,
    /// Hidden state reported by the page through `visibilitychange`. Tauri
    /// reports minimisation separately from the window itself; on Wayland the
    /// minimise event may never arrive, so the page signal remains the
    /// fallback and is a known limitation documented in the report.
    hidden: AtomicBool,
    /// True once events were suppressed because the window was missing,
    /// minimised or hidden. The first eligible tick sends a full snapshot.
    suppressed: AtomicBool,
    active: tokio::sync::Notify,
}

struct Entry {
    telemetry: DownloadTelemetry,
    /// `Some` for the IDM engine, which owns the `connections` column. yt-dlp
    /// rows keep their configured connection count in the database.
    connections: Option<u32>,
    speed_label: String,
    segments: Vec<SegmentRecord>,
    segments_dirty: bool,
    event_dirty: bool,
    db_dirty: bool,
}

impl Entry {
    fn new(telemetry: DownloadTelemetry, connections: Option<u32>) -> Self {
        Self {
            telemetry,
            connections,
            speed_label: String::new(),
            segments: Vec::new(),
            segments_dirty: false,
            event_dirty: false,
            db_dirty: false,
        }
    }

    fn write(&self, final_write: bool) -> ProgressWrite {
        let include_segments = (self.segments_dirty || final_write) && !self.segments.is_empty();
        ProgressWrite {
            id: self.telemetry.id,
            downloaded_bytes: self.telemetry.downloaded_bytes,
            total_bytes: self.telemetry.total_bytes,
            percent: self.telemetry.percent,
            speed_bps: self.telemetry.speed_bps,
            speed_label: self.speed_label.clone(),
            eta: self.telemetry.eta.clone(),
            fragment_index: self.telemetry.fragment_index,
            fragment_count: self.telemetry.fragment_count,
            connections: self.connections,
            segments: include_segments.then(|| self.segments.clone()),
            final_write,
        }
    }
}

impl Default for ProgressHub {
    fn default() -> Self {
        Self::new()
    }
}

/// Formats an ETA in seconds the same way the yt-dlp path reports it.
fn format_eta_seconds(seconds: u64) -> String {
    let hours = seconds / 3600;
    let minutes = (seconds % 3600) / 60;
    let secs = seconds % 60;
    if hours > 0 {
        format!("{hours:02}:{minutes:02}:{secs:02}")
    } else {
        format!("{minutes:02}:{secs:02}")
    }
}

impl ProgressHub {
    pub fn new() -> Self {
        Self {
            entries: Mutex::new(BTreeMap::new()),
            write_lock: Mutex::new(()),
            last_db_flush: Mutex::new(Instant::now()),
            writer: OnceLock::new(),
            hidden: AtomicBool::new(false),
            suppressed: AtomicBool::new(false),
            active: tokio::sync::Notify::new(),
        }
    }

    /// Starts the dedicated progress writer thread. Called once from
    /// `AppState::new`; a second call is a no-op.
    pub fn attach_writer(&self, db: Arc<Db>) {
        if self.writer.get().is_some() {
            return;
        }
        match ProgressWriter::start(db) {
            Ok(writer) => {
                let _ = self.writer.set(writer);
            }
            Err(error) => {
                crate::logging::error(&format!("could not start progress writer thread: {error}"))
            }
        }
    }

    fn lock_entries(&self) -> MutexGuard<'_, BTreeMap<i64, Entry>> {
        self.entries
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
    }

    pub fn set_hidden(&self, hidden: bool) {
        self.hidden.store(hidden, Ordering::Release);
    }

    pub fn is_hidden(&self) -> bool {
        self.hidden.load(Ordering::Acquire)
    }

    pub fn has_active(&self) -> bool {
        !self.lock_entries().is_empty()
    }

    fn note_first_entry(&self, was_empty: bool) {
        if was_empty {
            if let Ok(mut last) = self.last_db_flush.lock() {
                *last = Instant::now();
            }
            // A parked timer wakes immediately; one already sleeping will
            // pick the entry up on its next tick.
            self.active.notify_one();
        }
    }

    pub fn record_idm(&self, id: i64, progress: &IdmProgress) {
        let total = progress.total_bytes;
        let percent = if total > 0 {
            (progress.downloaded_bytes as f64 / total as f64 * 100.0).clamp(0.0, 100.0)
        } else {
            0.0
        };
        let eta = if total > progress.downloaded_bytes && progress.speed_bps > 0 {
            let remaining = total.saturating_sub(progress.downloaded_bytes);
            let seconds = (remaining as f64 / progress.speed_bps as f64).ceil() as u64;
            format_eta_seconds(seconds)
        } else {
            String::new()
        };
        let telemetry = DownloadTelemetry {
            id,
            downloaded_bytes: progress.downloaded_bytes,
            total_bytes: total,
            percent,
            speed_bps: progress.speed_bps,
            eta,
            connections_active: progress.connections_active,
            fragment_index: None,
            fragment_count: None,
        };
        let segments: Vec<SegmentRecord> = progress
            .segments
            .iter()
            .map(|segment| SegmentRecord {
                index: segment.index,
                start: segment.start,
                end: segment.end,
                downloaded: segment.downloaded,
            })
            .collect();
        let was_empty;
        {
            let mut entries = self.lock_entries();
            was_empty = entries.is_empty();
            let is_new = !entries.contains_key(&id);
            let entry = entries.entry(id).or_insert_with(|| {
                Entry::new(telemetry.clone(), Some(progress.connections_active))
            });
            let changed = is_new || entry.telemetry != telemetry;
            let segments_changed = !segments_equal(&entry.segments, &segments);
            entry.telemetry = telemetry;
            entry.connections = Some(progress.connections_active);
            entry.speed_label.clear();
            if segments_changed {
                entry.segments = segments;
                entry.segments_dirty = true;
                entry.db_dirty = true;
            }
            if changed {
                entry.event_dirty = true;
                entry.db_dirty = true;
            }
        }
        self.note_first_entry(was_empty);
    }

    pub fn record_ytdlp(&self, id: i64, update: &ProgressUpdate, connections: u32) {
        let was_empty;
        {
            let mut entries = self.lock_entries();
            was_empty = entries.is_empty();
            let is_new = !entries.contains_key(&id);
            let entry = entries.entry(id).or_insert_with(|| {
                Entry::new(
                    DownloadTelemetry {
                        id,
                        downloaded_bytes: 0,
                        total_bytes: 0,
                        percent: 0.0,
                        speed_bps: 0,
                        eta: String::new(),
                        connections_active: connections,
                        fragment_index: None,
                        fragment_count: None,
                    },
                    None,
                )
            });
            let previous = entry.telemetry.clone();
            let percent = if update.percent.is_finite() {
                update.percent.clamp(0.0, 100.0)
            } else {
                previous.percent
            };
            let telemetry = DownloadTelemetry {
                id,
                downloaded_bytes: update.downloaded_bytes.unwrap_or(previous.downloaded_bytes),
                total_bytes: update.total_bytes.unwrap_or(previous.total_bytes),
                percent,
                speed_bps: update.speed_bps,
                eta: update.eta.clone().unwrap_or_default(),
                connections_active: connections,
                fragment_index: update.fragment_index,
                fragment_count: update.fragment_count,
            };
            let speed_label = update.speed.clone().unwrap_or_default();
            let changed =
                is_new || entry.telemetry != telemetry || entry.speed_label != speed_label;
            entry.telemetry = telemetry;
            entry.speed_label = speed_label;
            if changed {
                entry.event_dirty = true;
                entry.db_dirty = true;
            }
        }
        self.note_first_entry(was_empty);
    }

    /// Flushes one item's final state and forgets it. Used on pause,
    /// completion, failure and removal before the queue status changes.
    pub fn finish(&self, db: &Db, id: i64) {
        let _write_guard = self
            .write_lock
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        let entry = self.lock_entries().remove(&id);
        let Some(entry) = entry else {
            return;
        };
        if let Some(writer) = self.writer.get() {
            let (ack_tx, ack_rx) = sync_channel(0);
            match writer
                .tx
                .send(WriterMsg::Finalize(vec![entry.write(true)], ack_tx))
            {
                Ok(()) => {
                    let _ = ack_rx.recv();
                    return;
                }
                Err(error) => {
                    // Writer thread stopped: persist directly so the final
                    // progress is not lost.
                    if let WriterMsg::Finalize(writes, _) = error.0 {
                        if let Err(error) = db.write_progress_batch(&writes) {
                            crate::logging::error(&format!(
                                "could not persist final progress for download {id}: {error}"
                            ));
                        }
                    }
                    return;
                }
            }
        }
        if let Err(error) = db.write_progress_batch(&[entry.write(true)]) {
            crate::logging::error(&format!(
                "could not persist final progress for download {id}: {error}"
            ));
        }
    }

    /// Sends pending changed items when the window can receive them, or a
    /// complete snapshot after a suppressed period. Also performs the 2-second
    /// batched SQLite flush for all dirty items in one transaction.
    pub fn tick(&self, db: &Db, eligible: bool) -> Option<Vec<DownloadTelemetry>> {
        let _write_guard = self
            .write_lock
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        let now = Instant::now();
        let flush_due = self
            .last_db_flush
            .lock()
            .map(|last| now.duration_since(*last) >= DB_FLUSH_INTERVAL)
            .unwrap_or(false);
        let mut batch = None;
        let mut writes = Vec::new();
        let mut dirty_ids = Vec::new();
        {
            let mut entries = self.lock_entries();
            if entries.is_empty() {
                self.suppressed.store(false, Ordering::Release);
                return None;
            }
            if eligible {
                let was_suppressed = self.suppressed.swap(false, Ordering::AcqRel);
                let mut items = Vec::new();
                for entry in entries.values_mut() {
                    if was_suppressed || entry.event_dirty {
                        items.push(entry.telemetry.clone());
                        entry.event_dirty = false;
                    }
                }
                if !items.is_empty() {
                    batch = Some(items);
                }
            } else {
                self.suppressed.store(true, Ordering::Release);
            }
            if flush_due {
                for (id, entry) in entries.iter_mut() {
                    if entry.db_dirty || entry.segments_dirty {
                        writes.push(entry.write(false));
                        dirty_ids.push(*id);
                    }
                }
            }
            if !writes.is_empty() {
                let mut direct: Option<Vec<ProgressWrite>> = None;
                let mut accepted = false;
                match self.writer.get() {
                    Some(writer) => match writer.tx.try_send(WriterMsg::Batch(writes)) {
                        Ok(()) => accepted = true,
                        // Writer is busy: keep dirty flags and retry next tick.
                        Err(TrySendError::Full(_)) => {}
                        Err(TrySendError::Disconnected(WriterMsg::Batch(writes))) => {
                            direct = Some(writes);
                            accepted = true;
                        }
                        Err(TrySendError::Disconnected(_)) => {}
                    },
                    None => {
                        direct = Some(writes);
                        accepted = true;
                    }
                }
                if accepted {
                    for id in dirty_ids {
                        if let Some(entry) = entries.get_mut(&id) {
                            entry.db_dirty = false;
                            entry.segments_dirty = false;
                        }
                    }
                    if let Ok(mut last) = self.last_db_flush.lock() {
                        *last = now;
                    }
                    if let Some(writes) = direct {
                        if let Err(error) = db.write_progress_batch(&writes) {
                            crate::logging::error(&format!(
                                "could not persist download progress batch: {error}"
                            ));
                        }
                    }
                }
            }
        }
        batch
    }
}

fn segments_equal(left: &[SegmentRecord], right: &[SegmentRecord]) -> bool {
    left.len() == right.len()
        && left.iter().zip(right.iter()).all(|(a, b)| {
            a.index == b.index
                && a.start == b.start
                && a.end == b.end
                && a.downloaded == b.downloaded
        })
}

fn window_can_receive(app: &AppHandle) -> bool {
    let Some(window) = app.get_webview_window("main") else {
        return false;
    };
    if window.is_minimized().unwrap_or(false) {
        return false;
    }
    window.is_visible().unwrap_or(true)
}

fn window_focused(app: &AppHandle) -> bool {
    app.get_webview_window("main")
        .and_then(|window| window.is_focused().ok())
        .unwrap_or(false)
}

/// Starts the single progress timer. It sends at most one `progress-batch`
/// event every `BATCH_INTERVAL` and parks with no timer armed while the hub is
/// empty (no active download), so an idle app schedules nothing.
pub fn start_timer(app: AppHandle, state: AppState) {
    // Debug builds can trace emitted batches to stderr for the acceptance
    // harness; release builds compile the branch out and never read the env.
    #[cfg(debug_assertions)]
    let trace = std::env::var_os("ZYLRA_PROGRESS_TRACE").is_some();
    tauri::async_runtime::spawn(async move {
        let hub = state.progress.clone();
        let db = state.db.clone();
        loop {
            let notified = hub.active.notified();
            tokio::pin!(notified);
            notified.as_mut().enable();
            if !hub.has_active() {
                notified.await;
                continue;
            }
            tokio::time::sleep(batch_interval(window_focused(&app))).await;
            let eligible = !hub.is_hidden() && window_can_receive(&app);
            if let Some(batch) = hub.tick(&db, eligible) {
                #[cfg(debug_assertions)]
                if trace {
                    let now = std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .map(|elapsed| elapsed.as_millis())
                        .unwrap_or(0);
                    eprintln!("zylra-progress-batch {now} {}", batch.len());
                }
                crate::emit::emit_main(&app, "progress-batch", &batch);
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::idm_engine::IdmProgress;
    use crate::models::{NewQueueItem, SegmentTelemetry};

    fn queue_item(url: &str) -> NewQueueItem {
        NewQueueItem {
            url: url.to_string(),
            title: String::new(),
            extractor: String::new(),
            video_id: String::new(),
            preset: "best".to_string(),
            template: "%(title)s.%(ext)s".to_string(),
            download_dir: "/tmp/zylra-progress-test".to_string(),
            concurrent_fragments: 8,
            sponsorblock_enabled: false,
            sponsorblock_mode: String::new(),
            sponsorblock_categories: String::new(),
            trim_start: String::new(),
            trim_end: String::new(),
            proxy: String::new(),
            rate_limit: String::new(),
            engine: "idm".to_string(),
            thumbnail_url: String::new(),
            connections: 8,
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
            download_mode: String::new(),
            video_codec: String::new(),
            video_container: String::new(),
            embed_metadata: false,
            embed_thumbnail: false,
            expected_sha256: String::new(),
        }
    }

    fn idm_progress(downloaded: u64, total: u64, speed: u64) -> IdmProgress {
        IdmProgress {
            downloaded_bytes: downloaded,
            total_bytes: total,
            speed_bps: speed,
            connections_active: 4,
            segments: vec![SegmentTelemetry {
                index: 0,
                start: 0,
                end: total.saturating_sub(1),
                downloaded,
                active: true,
            }],
        }
    }

    fn task_db() -> (Db, i64) {
        let db = Db::in_memory().unwrap();
        db.init("/tmp/zylra-progress-test").unwrap();
        let id = db
            .insert_queue(&queue_item("https://example.com/progress"))
            .unwrap();
        db.mark_downloading(id).unwrap();
        (db, id)
    }

    fn make_flush_due(hub: &ProgressHub) {
        if let Ok(mut last) = hub.last_db_flush.lock() {
            *last = Instant::now() - DB_FLUSH_INTERVAL - Duration::from_millis(1);
        }
    }

    #[test]
    fn batch_sends_only_changes_and_a_full_snapshot_after_suppression() {
        let db = Db::in_memory().unwrap();
        let hub = ProgressHub::new();
        hub.record_idm(1, &idm_progress(100, 1000, 10));
        hub.record_idm(2, &idm_progress(200, 1000, 20));
        hub.record_idm(3, &idm_progress(300, 1000, 30));

        let first = hub.tick(&db, true).expect("first tick sends all items");
        assert_eq!(first.len(), 3);
        assert_eq!(first[0].percent, 10.0);
        assert_eq!(first[0].eta, "01:30");
        assert_eq!(first[0].connections_active, 4);
        // Unchanged items are not sent again.
        assert!(hub.tick(&db, true).is_none());

        hub.record_idm(2, &idm_progress(400, 1000, 40));
        let changed = hub.tick(&db, true).expect("changed item is sent");
        assert_eq!(changed.len(), 1);
        assert_eq!(changed[0].id, 2);
        assert_eq!(changed[0].downloaded_bytes, 400);

        // Hidden/minimised window: no events while changes keep arriving.
        hub.record_idm(1, &idm_progress(500, 1000, 50));
        assert!(hub.tick(&db, false).is_none());
        hub.record_idm(3, &idm_progress(600, 1000, 60));
        assert!(hub.tick(&db, false).is_none());

        // Coming back sends one full snapshot with the latest values.
        let snapshot = hub
            .tick(&db, true)
            .expect("returning from hidden sends a full snapshot");
        assert_eq!(snapshot.len(), 3);
        let by_id: BTreeMap<i64, u64> = snapshot
            .iter()
            .map(|item| (item.id, item.downloaded_bytes))
            .collect();
        assert_eq!(by_id.get(&1), Some(&500));
        assert_eq!(by_id.get(&2), Some(&400));
        assert_eq!(by_id.get(&3), Some(&600));
        assert!(hub.tick(&db, true).is_none());
    }

    #[test]
    fn timer_cadence_is_at_most_two_batches_per_second() {
        assert_eq!(BATCH_INTERVAL, Duration::from_millis(500));
        assert_eq!(batch_interval(true), Duration::from_millis(500));
        assert_eq!(batch_interval(false), Duration::from_secs(1));
        assert!(Duration::from_secs(1).as_millis() / batch_interval(true).as_millis() <= 2);
    }

    #[test]
    fn periodic_batch_writes_progress_and_upserts_segments() {
        let (db, id) = task_db();
        let hub = ProgressHub::new();
        hub.record_idm(id, &idm_progress(250, 1000, 512));
        make_flush_due(&hub);
        // Eligible flag only controls events; persistence still happens when
        // the window is hidden.
        assert!(hub.tick(&db, false).is_none());
        let row = db.get_queue_row(id).unwrap().unwrap();
        assert_eq!(row.downloaded_bytes, 250);
        assert_eq!(row.total_bytes, 1000);
        assert_eq!(row.speed_bps, 512);
        assert!((row.progress - 25.0).abs() < f64::EPSILON);
        let segments = db.load_segments(id).unwrap();
        assert_eq!(segments.len(), 1);
        assert_eq!(segments[0].downloaded, 250);

        hub.record_idm(id, &idm_progress(750, 1000, 768));
        make_flush_due(&hub);
        assert!(hub.tick(&db, false).is_none());
        let segments = db.load_segments(id).unwrap();
        assert_eq!(segments.len(), 1, "upsert must not duplicate rows");
        assert_eq!(segments[0].downloaded, 750);
        assert_eq!(db.get_queue_row(id).unwrap().unwrap().downloaded_bytes, 750);
    }

    #[test]
    fn final_writes_leave_correct_db_values_on_pause_complete_and_error() {
        let db = Db::in_memory().unwrap();
        db.init("/tmp/zylra-progress-test").unwrap();

        // Pause: pause_download marks the row paused before the worker stops;
        // the final flush still has to persist the pending bytes.
        let paused_id = db
            .insert_queue(&queue_item("https://example.com/paused"))
            .unwrap();
        db.mark_downloading(paused_id).unwrap();
        let hub = ProgressHub::new();
        hub.record_idm(paused_id, &idm_progress(400, 1000, 100));
        db.mark_paused(paused_id).unwrap();
        hub.finish(&db, paused_id);
        let row = db.get_queue_row(paused_id).unwrap().unwrap();
        assert_eq!(row.status, "paused");
        assert_eq!(row.downloaded_bytes, 400);
        assert_eq!(row.total_bytes, 1000);
        assert!((row.progress - 40.0).abs() < f64::EPSILON);
        assert_eq!(db.load_segments(paused_id).unwrap()[0].downloaded, 400);
        assert!(!hub.has_active());

        // Completion: the final progress flush precedes mark_completed, which
        // then settles 100%.
        let done_id = db
            .insert_queue(&queue_item("https://example.com/done"))
            .unwrap();
        db.mark_downloading(done_id).unwrap();
        hub.record_idm(done_id, &idm_progress(990, 1000, 100));
        hub.finish(&db, done_id);
        db.mark_completed(done_id, "/tmp/zylra-progress-test/done.bin")
            .unwrap();
        let row = db.get_queue_row(done_id).unwrap().unwrap();
        assert_eq!(row.status, "completed");
        assert_eq!(row.downloaded_bytes, 1000);
        assert_eq!(row.progress, 100.0);

        // Error: the last durable progress is kept, speed is cleared.
        let error_id = db
            .insert_queue(&queue_item("https://example.com/error"))
            .unwrap();
        db.mark_downloading(error_id).unwrap();
        hub.record_idm(error_id, &idm_progress(300, 1000, 90));
        hub.finish(&db, error_id);
        db.mark_error(error_id, "network dropped").unwrap();
        let row = db.get_queue_row(error_id).unwrap().unwrap();
        assert_eq!(row.status, "error");
        assert_eq!(row.downloaded_bytes, 300);
        assert_eq!(row.total_bytes, 1000);
        assert!((row.progress - 30.0).abs() < f64::EPSILON);
        assert_eq!(row.speed_bps, 0);
    }

    #[test]
    fn idm_progress_reports_eta_when_size_and_speed_are_known() {
        let (db, id) = task_db();
        let hub = ProgressHub::new();
        // 250 of 1000 bytes at 500 B/s leaves 750 bytes = 1.5 s, rounded up.
        hub.record_idm(id, &idm_progress(250, 1000, 500));
        make_flush_due(&hub);
        let batch = hub.tick(&db, true).expect("idm progress is emitted");
        assert_eq!(batch[0].eta, "00:02");
        assert_eq!(db.get_queue_row(id).unwrap().unwrap().eta, "00:02");

        // Unknown total, unknown speed and complete transfers have no ETA.
        hub.record_idm(id, &idm_progress(250, 0, 500));
        assert_eq!(hub.tick(&db, true).unwrap()[0].eta, "");
        hub.record_idm(id, &idm_progress(250, 1000, 0));
        assert_eq!(hub.tick(&db, true).unwrap()[0].eta, "");
        hub.record_idm(id, &idm_progress(1000, 1000, 500));
        assert_eq!(hub.tick(&db, true).unwrap()[0].eta, "");

        // Long transfers include hours.
        hub.record_idm(id, &idm_progress(0, 3600, 1));
        assert_eq!(hub.tick(&db, true).unwrap()[0].eta, "01:00:00");
    }

    #[test]
    fn ytdlp_progress_keeps_fragment_and_eta_fields() {
        let (db, id) = task_db();
        let hub = ProgressHub::new();
        hub.record_ytdlp(
            id,
            &ProgressUpdate {
                percent: 12.5,
                speed: Some("1.2MiB/s".to_string()),
                eta: Some("00:42".to_string()),
                fragment_index: Some(3),
                fragment_count: Some(24),
                speed_bps: 1_258_291,
                downloaded_bytes: Some(128),
                total_bytes: Some(1024),
                total_bytes_estimate: Some(1024),
                format_id: Some("137".to_string()),
                status: None,
            },
            8,
        );
        make_flush_due(&hub);
        let batch = hub.tick(&db, true).expect("yt-dlp progress is emitted");
        assert_eq!(batch.len(), 1);
        assert_eq!(batch[0].percent, 12.5);
        assert_eq!(batch[0].eta, "00:42");
        assert_eq!(batch[0].fragment_index, Some(3));
        assert_eq!(batch[0].fragment_count, Some(24));
        assert_eq!(batch[0].connections_active, 8);
        let row = db.get_queue_row(id).unwrap().unwrap();
        assert_eq!(row.downloaded_bytes, 128);
        assert_eq!(row.total_bytes, 1024);
        assert_eq!(row.speed_bps, 1_258_291);
        assert_eq!(row.speed, "1.2MiB/s");
        assert_eq!(row.eta, "00:42");
    }

    #[test]
    fn periodic_flush_runs_on_writer_thread() {
        let db = Db::in_memory().unwrap();
        db.init("/tmp/zylra-progress-test").unwrap();
        let id = db
            .insert_queue(&queue_item("https://example.com/writer"))
            .unwrap();
        db.mark_downloading(id).unwrap();
        let shared = std::sync::Arc::new(db);
        let hub = ProgressHub::new();
        hub.attach_writer(shared.clone());
        hub.record_idm(id, &idm_progress(250, 1000, 512));
        make_flush_due(&hub);
        assert!(hub.tick(&shared, false).is_none());
        let deadline = Instant::now() + Duration::from_secs(2);
        loop {
            let row = shared.get_queue_row(id).unwrap().unwrap();
            if row.downloaded_bytes == 250 {
                break;
            }
            assert!(Instant::now() < deadline, "writer thread did not flush");
            std::thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(shared.load_segments(id).unwrap()[0].downloaded, 250);
    }

    #[test]
    fn finish_waits_for_pending_periodic_batch_in_order() {
        let db = Db::in_memory().unwrap();
        db.init("/tmp/zylra-progress-test").unwrap();
        let id = db
            .insert_queue(&queue_item("https://example.com/order"))
            .unwrap();
        db.mark_downloading(id).unwrap();
        let shared = std::sync::Arc::new(db);
        let hub = ProgressHub::new();
        hub.attach_writer(shared.clone());
        hub.record_idm(id, &idm_progress(100, 1000, 10));
        make_flush_due(&hub);
        assert!(hub.tick(&shared, false).is_none());
        hub.record_idm(id, &idm_progress(900, 1000, 20));
        hub.finish(&shared, id);
        assert_eq!(
            shared.get_queue_row(id).unwrap().unwrap().downloaded_bytes,
            900
        );
        std::thread::sleep(Duration::from_millis(50));
        assert_eq!(
            shared.get_queue_row(id).unwrap().unwrap().downloaded_bytes,
            900
        );
    }

    #[test]
    fn finish_is_a_noop_for_unknown_items() {
        let db = Db::in_memory().unwrap();
        let hub = ProgressHub::new();
        hub.finish(&db, 999);
        assert!(!hub.has_active());
    }
}
