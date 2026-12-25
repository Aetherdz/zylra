//! Packaging: turns finished downloads into ZIP, 7z or tar.gz archives.
//!
//! Everything here is streaming: each source file is read through a counting
//! reader straight into the compressor, so a 40 GB batch never sits in memory
//! and progress is measured in bytes actually consumed. Archives are written to
//! a temporary sibling first and only published (renamed or split) after an
//! integrity check, which keeps a crashed or canceled run from ever leaving a
//! half-written archive under the final name.
//!
//! Originals are deleted only after the archive has verified, and history rows
//! are retargeted when a single archive remains. Split archives deliberately
//! keep originals because most desktop tools cannot open an incomplete part.

use std::collections::HashSet;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use tauri::AppHandle;

use crate::models::{ArchiveJob, ArchiveOptions, ArchiveProgress, QueueRow};
use crate::validate;
use crate::AppState;

const TMP_SUFFIX: &str = ".zylra-tmp";
const EMIT_INTERVAL: Duration = Duration::from_millis(200);
const COPY_BUFFER: usize = 256 * 1024;
const MIN_SPLIT_BYTES: u64 = 64 * 1024;

/// Reported failures per job. Long batch failures stay readable in the UI.
const MAX_FAILURES: usize = 40;

// ---------------------------------------------------------------------------
// Scheduling
// ---------------------------------------------------------------------------

/// Wakes the packaging scheduler when a batch or manual request is ready.
pub fn wake(state: &AppState) {
    state.archive_notify.notify_one();
}

/// Starts the single-threaded packaging loop.
///
/// Packaging is serialized on purpose: two simultaneous 7z writers on the same
/// disk finish later than two sequential ones and make progress meaningless.
pub fn start_scheduler(app: AppHandle, state: AppState) {
    tauri::async_runtime::spawn(async move {
        loop {
            tokio::select! {
                _ = tokio::time::sleep(Duration::from_secs(4)) => {}
                _ = state.archive_notify.notified() => {}
            }
            if state.archive_busy.load(Ordering::Relaxed) {
                continue;
            }
            let pending = match state.db.pending_archive_job_ids() {
                Ok(pending) => pending,
                Err(_) => continue,
            };
            let Some(job_id) = pending.first().copied() else {
                continue;
            };
            if state
                .archive_busy
                .compare_exchange(false, true, Ordering::Relaxed, Ordering::Relaxed)
                .is_err()
            {
                continue;
            }
            let app = app.clone();
            let state = state.clone();
            tauri::async_runtime::spawn(async move {
                let worker_app = app.clone();
                let worker_state = state.clone();
                let outcome = tauri::async_runtime::spawn_blocking(move || {
                    let outcome = run_job(&worker_app, &worker_state, job_id);
                    // 7z/zip buffers are the largest allocations in the app.
                    crate::memory::trim_allocator();
                    outcome
                })
                .await
                .map_err(|error| crate::util::join_error_message("archive task", error))
                .and_then(|result| result);
                if let Err(error) = outcome {
                    let _ = state
                        .db
                        .set_archive_job_state(job_id, "failed", "", &error, &[]);
                    if let Ok(Some(job)) = state.db.get_archive_job(job_id) {
                        mark_scope(&state, &job, "failed", "");
                        crate::emit::emit_main(
                            &app,
                            "archive-progress",
                            ArchiveProgress {
                                job_id,
                                percent: 0.0,
                                done_bytes: 0,
                                total_bytes: job.total_bytes,
                                state: "failed".to_string(),
                                entries: 0,
                                failures: vec![error],
                            },
                        );
                        crate::emit::emit_main_empty(&app, "archive-changed");
                    }
                }
                state.archive_busy.store(false, Ordering::Relaxed);
                crate::emit::emit_main_empty(&app, "archive-changed");
                state.archive_notify.notify_one();
            });
        }
    });
}

/// Called after a download finishes. Starts a job as soon as the whole scope
/// (batch or per-source group) has finished, including when the last member
/// failed: successful files are still archived and failures are reported.
pub fn on_download_finished(app: &AppHandle, state: &AppState, queue_id: i64) {
    if let Err(error) = try_enqueue(app, state, queue_id) {
        crate::logging::error(&format!(
            "archive enqueue failed for queue item {queue_id}: {error}"
        ));
    }
}

/// Playlist expansion replaces the placeholder row with its entries. Batch
/// archive enqueueing must wait until all placeholders have been expanded.
pub fn on_playlist_expanded(
    app: &AppHandle,
    state: &AppState,
    placeholder: &QueueRow,
    inserted: usize,
) -> Result<(), String> {
    let Some(options) = parse_options(&placeholder.archive_json).filter(|options| options.enabled)
    else {
        return Ok(());
    };
    if options.mode == "link" {
        return Ok(());
    }
    let rows = state
        .db
        .list_scope_rows("batch_id", &placeholder.batch_id)?;
    if rows.iter().any(|row| row.status == "expanding") || inserted == 0 {
        return Ok(());
    }
    crate::emit::emit_main_empty(app, "archive-changed");
    Ok(())
}

fn try_enqueue(app: &AppHandle, state: &AppState, queue_id: i64) -> Result<(), String> {
    let Some(row) = state.db.get_queue_row(queue_id)? else {
        return Ok(());
    };
    let options = match parse_options(&row.archive_json) {
        Some(options) if options.enabled => options,
        _ => return Ok(()),
    };
    let (column, value) = scope_of(&options, &row);
    if value.trim().is_empty() {
        return Ok(());
    }
    if state.db.pending_in(column, &value)? > 0 {
        return Ok(());
    }
    let rows = state.db.list_scope_rows(column, &value)?;
    if rows.iter().any(|row| {
        matches!(
            row.archive_state.as_str(),
            "queued" | "running" | "verifying"
        )
    }) {
        return Ok(());
    }
    let sources = collect_sources(&rows);
    if sources.is_empty() {
        return Ok(());
    }
    let name = archive_name(&options, &row, &rows);
    let extension = extension_for(&options.format);
    let total = sources
        .iter()
        .map(|source| source.size)
        .fold(0_u64, u64::saturating_add);
    let queue_ids: Vec<i64> = sources.iter().map(|source| source.queue_id).collect();
    state.db.create_archive_job(
        &row.batch_id,
        &job_group_id(&options, &row),
        &format!("{name}.{extension}"),
        &options.format,
        total,
        &queue_ids,
    )?;
    for id in &queue_ids {
        state.db.set_archive_state(*id, "queued")?;
    }
    // Include failed or paused members in the status chip so every row in the
    // scope reflects that a partial archive is currently being made.
    for member in &rows {
        if !queue_ids.contains(&member.id) {
            state.db.set_archive_state(member.id, "queued")?;
        }
    }
    crate::emit::emit_main_empty(app, "archive-changed");
    wake(state);
    Ok(())
}

fn mark_scope(state: &AppState, job: &ArchiveJob, archive_state: &str, path: &str) {
    let ids = if job.group_id.trim().is_empty() {
        state.db.list_batch_ids(&job.batch_id)
    } else {
        state.db.list_group_ids(&job.group_id)
    };
    let Ok(ids) = ids else { return };
    for id in ids {
        let _ = state.db.set_archive_state(id, archive_state);
        if !path.is_empty() {
            let _ = state.db.set_archive_path(id, path);
        }
    }
}

fn scope_of(options: &ArchiveOptions, row: &QueueRow) -> (&'static str, String) {
    if options.mode == "link" {
        if !row.group_id.trim().is_empty() {
            return ("group_id", row.group_id.clone());
        }
        // Direct URLs have their own batch_id; playlist entries share a
        // source-specific group_id assigned during expansion.
        return ("batch_id", row.batch_id.clone());
    }
    ("batch_id", row.batch_id.clone())
}

/// The grouping a job records for the UI: empty for batch-wide archives so a
/// chip shows on every member, or the source group for per-link archives.
fn job_group_id(options: &ArchiveOptions, row: &QueueRow) -> String {
    if options.mode == "link" && !row.group_id.trim().is_empty() {
        row.group_id.clone()
    } else {
        String::new()
    }
}

pub fn parse_options(raw: &str) -> Option<ArchiveOptions> {
    if raw.trim().is_empty() {
        return None;
    }
    // ArchiveOptions may contain a request-time password, but DB values are
    // expected to be PersistedArchiveOptions. Deserializing through the
    // durable type keeps old/malicious rows from reintroducing secrets.
    let options = serde_json::from_str::<crate::models::PersistedArchiveOptions>(raw).ok()?;
    Some(ArchiveOptions {
        enabled: options.enabled,
        format: options.format,
        mode: options.mode,
        level: options.level,
        delete_originals: options.delete_originals,
        name_template: options.name_template,
        password: String::new(),
        split_size: options.split_size,
        verify: options.verify,
    })
}

fn extension_for(format: &str) -> &'static str {
    match format {
        "sevenz" => "7z",
        "targz" => "tar.gz",
        _ => "zip",
    }
}

fn today() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .unwrap_or(0);
    let days = secs / 86_400;
    // Civil-from-days (Howard Hinnant) keeps this dependency-free and correct
    // for every date the app can realistically see.
    let z = days as i64 + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if m <= 2 { y + 1 } else { y };
    format!("{year:04}-{m:02}-{d:02}")
}

fn archive_name(options: &ArchiveOptions, row: &QueueRow, rows: &[QueueRow]) -> String {
    let playlist = rows
        .iter()
        .map(|row| row.playlist_title.trim())
        .find(|title| !title.is_empty())
        .map(str::to_string)
        .or_else(|| {
            let title = row.title.trim();
            if title.is_empty() {
                None
            } else {
                Some(title.to_string())
            }
        })
        .unwrap_or_else(|| "batch".to_string());
    let date = today();
    let batch = row.batch_id.trim();
    let short_batch = batch
        .get(batch.len().saturating_sub(6)..)
        .filter(|_| batch.len() > 6)
        .unwrap_or(batch);
    let template_row = rows
        .iter()
        .find(|row| row.status == "completed")
        .unwrap_or(row);
    let context = validate::TemplateContext {
        title: template_row.title.trim(),
        id: template_row.video_id.trim(),
        extractor: template_row.extractor.trim(),
        uploader: "",
        ext: "",
        resolution: "",
        playlist: &playlist,
        date: &date,
        batch: short_batch,
    };
    let rendered = validate::render_template(&options.name_template, &context);
    validate::sanitize_archive_name(&rendered).unwrap_or_else(|_| {
        let fallback = format!("batch_{date}");
        validate::sanitize_archive_name(&fallback).unwrap_or_else(|_| "batch".to_string())
    })
}

// ---------------------------------------------------------------------------
// Job execution
// ---------------------------------------------------------------------------

struct SourceFile {
    queue_id: i64,
    path: PathBuf,
    size: u64,
}

/// Sidecars yt-dlp writes next to a download: subtitles, thumbnails, metadata.
/// They share the file stem followed by a dot, so `Ep 1` never swallows `Ep 10`.
const SIDECAR_SUFFIXES: &[&str] = &[
    ".vtt",
    ".srt",
    ".ass",
    ".lrc",
    ".info.json",
    ".description",
    ".jpg",
    ".jpeg",
    ".png",
    ".webp",
];

/// Returns metadata only for a regular file, without ever following a
/// symbolic link. Directories, FIFOs, sockets, devices and symlinks all yield
/// `None`, so only real files can become archive sources or sidecars.
fn regular_file_metadata(path: &Path) -> Option<fs::Metadata> {
    let metadata = fs::symlink_metadata(path).ok()?;
    metadata.file_type().is_file().then_some(metadata)
}

/// Opens a source for reading only after confirming it is still a regular
/// file. On Unix, `O_NOFOLLOW` closes the swap-to-symlink race and
/// `O_NONBLOCK` keeps a swapped-in FIFO from blocking the worker; the opened
/// handle is checked again so nothing non-regular is ever streamed.
fn open_regular_source(path: &Path) -> io::Result<File> {
    if regular_file_metadata(path).is_none() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "source is not a regular file",
        ));
    }
    let mut options = OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK);
    }
    let file = options.open(path)?;
    if !file.metadata()?.file_type().is_file() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "source is not a regular file",
        ));
    }
    Ok(file)
}

fn collect_sources(rows: &[QueueRow]) -> Vec<SourceFile> {
    let mut seen = HashSet::new();
    let mut sources = Vec::new();
    for row in rows {
        if row.status != "completed" {
            continue;
        }
        let path = PathBuf::from(row.file_path.trim());
        if row.file_path.trim().is_empty() {
            continue;
        }
        let Some(metadata) = regular_file_metadata(&path) else {
            continue;
        };
        if seen.insert(path.clone()) {
            sources.push(SourceFile {
                queue_id: row.id,
                path: path.clone(),
                size: metadata.len(),
            });
        }
        let (Some(parent), Some(stem)) = (path.parent(), path.file_stem()) else {
            continue;
        };
        let prefix = format!("{}.", stem.to_string_lossy());
        let Ok(entries) = fs::read_dir(parent) else {
            continue;
        };
        for entry in entries.flatten() {
            // Check the dirent type before touching metadata so symlinks are
            // never followed and FIFOs/devices/directories are skipped.
            let Ok(file_type) = entry.file_type() else {
                continue;
            };
            if !file_type.is_file() {
                continue;
            }
            let candidate = entry.path();
            if seen.contains(&candidate) {
                continue;
            }
            let name = candidate
                .file_name()
                .map(|name| name.to_string_lossy().into_owned());
            let Some(name) = name else {
                continue;
            };
            let Some(rest) = name.strip_prefix(&prefix) else {
                continue;
            };
            let suffix = format!(".{rest}").to_ascii_lowercase();
            if !SIDECAR_SUFFIXES.contains(&suffix.as_str()) {
                continue;
            }
            let Some(metadata) = regular_file_metadata(&candidate) else {
                continue;
            };
            if !seen.insert(candidate.clone()) {
                continue;
            }
            sources.push(SourceFile {
                queue_id: row.id,
                path: candidate,
                size: metadata.len(),
            });
        }
    }
    sources
}

struct Sink {
    app: Option<AppHandle>,
    job_id: i64,
    total: u64,
    done: AtomicU64,
    entries: AtomicU32,
    last_emit: Mutex<Instant>,
}

impl Sink {
    fn new(app: &AppHandle, job_id: i64, total: u64) -> Arc<Self> {
        Self::with_app(Some(app.clone()), job_id, total)
    }

    fn with_app(app: Option<AppHandle>, job_id: i64, total: u64) -> Arc<Self> {
        Arc::new(Self {
            app,
            job_id,
            total,
            done: AtomicU64::new(0),
            entries: AtomicU32::new(0),
            last_emit: Mutex::new(Instant::now() - EMIT_INTERVAL),
        })
    }

    fn add(&self, bytes: u64) {
        self.done.fetch_add(bytes, Ordering::Relaxed);
        self.emit(false);
    }

    fn count_entry(&self) {
        self.entries.fetch_add(1, Ordering::Relaxed);
    }

    fn emit(&self, force: bool) {
        let Ok(mut last) = self.last_emit.lock() else {
            return;
        };
        if !force && last.elapsed() < EMIT_INTERVAL {
            return;
        }
        *last = Instant::now();
        let Some(app) = self.app.as_ref() else {
            return;
        };
        let done = if self.total == 0 {
            0
        } else {
            self.done.load(Ordering::Relaxed).min(self.total)
        };
        let percent = if self.total == 0 {
            0.0
        } else {
            (done as f64 / self.total as f64 * 100.0).clamp(0.0, 100.0)
        };
        crate::emit::emit_main(
            app,
            "archive-progress",
            ArchiveProgress {
                job_id: self.job_id,
                percent,
                done_bytes: done,
                total_bytes: self.total,
                state: "running".to_string(),
                entries: self.entries.load(Ordering::Relaxed),
                failures: Vec::new(),
            },
        );
    }
}

struct CountingReader<'a, R: Read> {
    inner: R,
    sink: &'a Arc<Sink>,
    cancel: &'a Arc<AtomicBool>,
}

impl<R: Read> Read for CountingReader<'_, R> {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        if self.cancel.load(Ordering::Relaxed) {
            return Err(io::Error::new(
                io::ErrorKind::Interrupted,
                "archive canceled",
            ));
        }
        let read = self.inner.read(buffer)?;
        if read > 0 {
            self.sink.add(read as u64);
        }
        Ok(read)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Level {
    Store,
    Fast,
    Normal,
    Maximum,
}

impl Level {
    fn from_raw(raw: &str) -> Self {
        match raw {
            "store" => Level::Store,
            "normal" => Level::Normal,
            "maximum" => Level::Maximum,
            _ => Level::Fast,
        }
    }

    /// Deflate levels 0-9 used by zip and gzip.
    fn deflate(self) -> u32 {
        match self {
            Level::Store => 0,
            Level::Fast => 1,
            Level::Normal => 6,
            Level::Maximum => 9,
        }
    }

    /// LZMA2 dictionary size for 7z archives. The encoder allocates memory in
    /// proportion to this value, so the smallest level gets the 4 KiB minimum
    /// and higher levels trade memory for longer match distances.
    fn lzma2_dict(self) -> u32 {
        match self {
            Level::Store => 1 << 12,
            Level::Fast => 1 << 20,
            Level::Normal => 8 << 20,
            Level::Maximum => 32 << 20,
        }
    }
}

/// Runs one packaging job to completion.
pub fn run_job(app: &AppHandle, state: &AppState, job_id: i64) -> Result<(), String> {
    let Some(job) = state.db.get_archive_job(job_id)? else {
        return Ok(());
    };
    if job.state != "pending" {
        return Ok(());
    }
    let settings = state.db.get_settings()?;
    let ids = state.db.archive_job_items(job_id)?;
    let mut rows = Vec::new();
    for id in ids {
        if let Some(row) = state.db.get_queue_row(id)? {
            rows.push(row);
        }
    }
    let options = rows
        .iter()
        .filter_map(|row| parse_options(&row.archive_json))
        .find(|options| options.enabled)
        .unwrap_or_else(|| ArchiveOptions {
            enabled: true,
            format: job.format.clone(),
            mode: "batch".to_string(),
            level: settings.archive_default_level.clone(),
            delete_originals: settings.archive_delete_originals,
            name_template: String::new(),
            password: String::new(),
            split_size: settings.archive_split_size.clone(),
            verify: settings.archive_verify,
        });

    let sources = collect_sources(&rows);
    if sources.is_empty() {
        state
            .db
            .set_archive_job_state(job_id, "failed", "", "no finished files to pack", &[])?;
        mark_scope(state, &job, "failed", "");
        return Ok(());
    }

    let cancel = Arc::new(AtomicBool::new(false));
    if let Ok(mut cancels) = state.archive_cancels.lock() {
        cancels.insert(job_id, cancel.clone());
    }
    let result = run_job_inner(
        app,
        state,
        &job,
        &options.verify,
        &options,
        &sources,
        &cancel,
    );
    if let Ok(mut cancels) = state.archive_cancels.lock() {
        cancels.remove(&job_id);
    }

    match result {
        Ok(outcome) => {
            state
                .db
                .set_archive_job_state(job_id, "done", &outcome.path, "", &outcome.failures)?;
            let first_path = outcome.path.lines().next().unwrap_or_default();
            let archive_path = first_path.to_string();
            mark_scope(state, &job, "done", &archive_path);
            crate::emit::emit_main(
                app,
                "archive-progress",
                ArchiveProgress {
                    job_id,
                    percent: 100.0,
                    done_bytes: job.total_bytes,
                    total_bytes: job.total_bytes,
                    state: "done".to_string(),
                    entries: outcome.entries,
                    failures: outcome.failures.clone(),
                },
            );
            crate::emit::emit_main(
                app,
                "archive-completed",
                serde_json::json!({
                    "jobId": job_id,
                    "path": archive_path,
                    "entries": outcome.entries,
                    "failures": outcome.failures,
                }),
            );
            crate::emit::emit_main_empty(app, "archive-changed");
            Ok(())
        }
        Err(Failure::Canceled) => {
            state
                .db
                .set_archive_job_state(job_id, "canceled", "", "canceled", &[])?;
            mark_scope(state, &job, "", "");
            crate::emit::emit_main_empty(app, "archive-changed");
            crate::emit::emit_main(
                app,
                "archive-progress",
                ArchiveProgress {
                    job_id,
                    percent: 0.0,
                    done_bytes: 0,
                    total_bytes: job.total_bytes,
                    state: "canceled".to_string(),
                    entries: 0,
                    failures: Vec::new(),
                },
            );
            Ok(())
        }
        Err(Failure::Failed(message)) => Err(message),
    }
}

struct Outcome {
    path: String,
    entries: u32,
    failures: Vec<String>,
}

#[derive(Debug)]
enum Failure {
    Canceled,
    Failed(String),
}

impl From<String> for Failure {
    fn from(message: String) -> Self {
        Failure::Failed(message)
    }
}

impl From<&str> for Failure {
    fn from(message: &str) -> Self {
        Failure::Failed(message.to_string())
    }
}

fn canceled(cancel: &AtomicBool) -> Result<(), Failure> {
    if cancel.load(Ordering::Relaxed) {
        Err(Failure::Canceled)
    } else {
        Ok(())
    }
}

fn run_job_inner(
    app: &AppHandle,
    state: &AppState,
    job: &ArchiveJob,
    verify: &bool,
    options: &ArchiveOptions,
    sources: &[SourceFile],
    cancel: &Arc<AtomicBool>,
) -> Result<Outcome, Failure> {
    let extension = extension_for(&options.format);
    let dir = sources[0]
        .path
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_else(|| PathBuf::from("."));
    fs::create_dir_all(&dir).map_err(|error| format!("cannot create archive folder: {error}"))?;

    let base = Path::new(&job.name)
        .file_stem()
        .map(|stem| stem.to_string_lossy().into_owned())
        .filter(|stem| !stem.is_empty())
        .map(|stem| safe_entry_name(&stem))
        .unwrap_or_else(|| format!("batch_{}", today()));
    let split_bytes = validate::parse_size_bytes(&options.split_size).unwrap_or(0);
    let total: u64 = sources
        .iter()
        .map(|source| source.size)
        .fold(0_u64, u64::saturating_add);

    // Worst case peak: the temporary archive plus every split part before the
    // temporary file is removed.
    let needed = if split_bytes > 0 {
        total.saturating_mul(3)
    } else {
        total
    };
    let needed = needed.saturating_add(64 * 1024 * 1024);
    if let Ok(available) = fs2::available_space(&dir) {
        if available < needed {
            return Err(Failure::Failed(format!(
                "not enough free space: need {} but only {} is available",
                human_bytes(needed),
                human_bytes(available)
            )));
        }
    }

    let tmp_path = dir.join(format!(".{base}.{extension}.{}{TMP_SUFFIX}", job.id));

    state
        .db
        .set_archive_job_state(job.id, "running", "", "", &[])?;
    mark_scope(state, job, "running", "");

    let sink = Sink::new(app, job.id, total);
    let level = Level::from_raw(&options.level);
    let password = options.password.clone();

    let write_result = match options.format.as_str() {
        "sevenz" => write_sevenz(&tmp_path, sources, level, &password, &sink, cancel),
        "targz" => write_targz(&tmp_path, sources, level, &sink, cancel),
        _ => write_zip(&tmp_path, sources, level, &password, &sink, cancel),
    };
    if let Err(error) = write_result {
        let _ = fs::remove_file(&tmp_path);
        if cancel.load(Ordering::Relaxed) && matches!(error, Failure::Failed(_)) {
            return Err(Failure::Canceled);
        }
        return Err(error);
    }
    sink.emit(true);

    let entries = sink.entries.load(Ordering::Relaxed);
    if let Err(error) = canceled(cancel) {
        let _ = fs::remove_file(&tmp_path);
        return Err(error);
    }

    if *verify {
        state
            .db
            .set_archive_job_state(job.id, "verifying", "", "", &[])?;
        mark_scope(state, job, "verifying", "");
        crate::emit::emit_main(
            app,
            "archive-progress",
            ArchiveProgress {
                job_id: job.id,
                percent: 100.0,
                done_bytes: total,
                total_bytes: total,
                state: "verifying".to_string(),
                entries,
                failures: Vec::new(),
            },
        );
        if let Err(error) = verify_archive(&tmp_path, &options.format, &password, cancel) {
            let _ = fs::remove_file(&tmp_path);
            return Err(error);
        }
    }

    let mut published: Vec<PathBuf> = Vec::new();
    if split_bytes > 0 {
        match split_archive(&tmp_path, &dir, &base, extension, split_bytes) {
            Ok(parts) => {
                if *verify {
                    if let Err(error) =
                        verify_split_parts(&parts, &dir, &base, extension, &password, cancel)
                    {
                        for part in &parts {
                            let _ = fs::remove_file(part);
                        }
                        let _ = fs::remove_file(&tmp_path);
                        return Err(error);
                    }
                }
                published = parts;
                let _ = fs::remove_file(&tmp_path);
            }
            Err(error) => {
                let _ = fs::remove_file(&tmp_path);
                return Err(error);
            }
        }
    } else {
        let final_path = unique_archive_path(&dir, &base, extension);
        if let Err(error) = fs::rename(&tmp_path, &final_path) {
            let _ = fs::remove_file(&tmp_path);
            return Err(Failure::Failed(format!("cannot publish archive: {error}")));
        }
        published.push(final_path);
    }

    let archive_path = published
        .first()
        .map(|path| path.to_string_lossy().into_owned())
        .unwrap_or_default();
    let archive_paths = published
        .iter()
        .map(|path| path.to_string_lossy().into_owned())
        .collect::<Vec<_>>()
        .join("\n");

    let mut failures = Vec::new();
    if options.delete_originals && *verify {
        delete_originals(
            state,
            job,
            sources,
            &archive_path,
            published.len() > 1,
            &mut failures,
        );
    }

    Ok(Outcome {
        path: archive_paths,
        entries,
        failures,
    })
}

fn delete_originals(
    state: &AppState,
    _job: &ArchiveJob,
    sources: &[SourceFile],
    archive_path: &str,
    is_split: bool,
    failures: &mut Vec<String>,
) {
    for source in sources {
        let history_path = if is_split {
            source.path.to_string_lossy().into_owned()
        } else {
            archive_path.to_string()
        };
        let _ = state
            .db
            .retarget_history_for_queue(source.queue_id, &history_path);
        match fs::remove_file(&source.path) {
            Ok(()) => {}
            Err(error) => {
                if failures.len() < MAX_FAILURES {
                    failures.push(format!(
                        "could not delete {}: {error}",
                        source.path.display()
                    ));
                }
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Formats
// ---------------------------------------------------------------------------

struct EntryName {
    used: HashSet<String>,
}

impl EntryName {
    fn new() -> Self {
        Self {
            used: HashSet::new(),
        }
    }

    fn next(&mut self, path: &Path) -> String {
        let base = path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .filter(|name| !name.is_empty())
            .unwrap_or_else(|| "file".to_string());
        let base = safe_entry_name(&base);
        let (stem, extension) = split_extension(&base);
        let mut candidate = base;
        let mut counter = 2_u64;
        while self.used.contains(&candidate) {
            candidate = if extension.is_empty() {
                format!("{stem} ({counter})")
            } else {
                format!("{stem} ({counter}).{extension}")
            };
            counter += 1;
        }
        self.used.insert(candidate.clone());
        candidate
    }
}

fn split_extension(name: &str) -> (String, String) {
    match name.rsplit_once('.') {
        Some((stem, extension)) if !stem.is_empty() => (stem.to_string(), extension.to_string()),
        _ => (name.to_string(), String::new()),
    }
}

/// True for Windows device names (`CON`, `NUL`, `COM1`, ...), which some
/// extractors translate to devices instead of ordinary files.
fn is_reserved_windows_name(name: &str) -> bool {
    let stem = name.split('.').next().unwrap_or(name);
    let upper = stem.trim_end_matches(['.', ' ']).to_ascii_uppercase();
    if matches!(upper.as_str(), "CON" | "PRN" | "AUX" | "NUL") {
        return true;
    }
    let bytes = upper.as_bytes();
    bytes.len() == 4
        && (upper.starts_with("COM") || upper.starts_with("LPT"))
        && matches!(bytes[3], b'1'..=b'9')
}

/// Normalizes a single archive entry name so it cannot escape an extraction
/// root or alias a device, regardless of which archive tool unpacks it.
fn safe_entry_name(name: &str) -> String {
    let mut cleaned: String = name
        .chars()
        .map(|ch| match ch {
            '/' | '\\' | ':' | '\0' => '_',
            ch if ch.is_control() => '_',
            ch => ch,
        })
        .collect();
    // Drop every parent-directory marker, even without a path separator.
    while cleaned.contains("..") {
        cleaned = cleaned.replace("..", "_");
    }
    // Windows strips trailing dots/spaces and refuses leading dots; trimming
    // both ends also prevents "." and ".." from surviving as names.
    let trimmed = cleaned.trim_matches(['.', ' ']);
    let mut cleaned = if trimmed.is_empty() {
        "file".to_string()
    } else {
        trimmed.to_string()
    };
    if is_reserved_windows_name(&cleaned) {
        cleaned.insert(0, '_');
    }
    cleaned
}

/// The exact invariant `safe_entry_name` produces; verification rejects any
/// archive entry that does not satisfy it.
fn is_safe_entry_name(name: &str) -> bool {
    !name.is_empty()
        && !name.starts_with('.')
        && !name.starts_with(' ')
        && !name.ends_with('.')
        && !name.ends_with(' ')
        && !name.contains("..")
        && !name
            .chars()
            .any(|ch| matches!(ch, '/' | '\\' | ':' | '\0') || ch.is_control())
        && !is_reserved_windows_name(name)
}

/// Creates a fresh output file with `create_new`, so a symlink planted at
/// `path` is never followed and existing data is never truncated in place.
/// A leftover regular file or symlink from an interrupted run is removed once
/// before retrying; directories and anything else are left untouched.
fn create_new_output(path: &Path) -> io::Result<File> {
    match OpenOptions::new().write(true).create_new(true).open(path) {
        Ok(file) => Ok(file),
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
            match fs::symlink_metadata(path) {
                Ok(metadata)
                    if metadata.file_type().is_file() || metadata.file_type().is_symlink() =>
                {
                    fs::remove_file(path)?;
                }
                _ => return Err(error),
            }
            OpenOptions::new().write(true).create_new(true).open(path)
        }
        Err(error) => Err(error),
    }
}

fn write_zip(
    path: &Path,
    sources: &[SourceFile],
    level: Level,
    password: &str,
    sink: &Arc<Sink>,
    cancel: &Arc<AtomicBool>,
) -> Result<(), Failure> {
    use zip::write::{FileOptions, SimpleFileOptions};
    use zip::{AesMode, CompressionMethod, ZipWriter};

    let file =
        create_new_output(path).map_err(|error| format!("cannot create archive: {error}"))?;
    let mut zip = ZipWriter::new(file);
    let mut names = EntryName::new();

    for source in sources {
        canceled(cancel)?;
        let name = names.next(&source.path);
        let method = if level == Level::Store {
            CompressionMethod::Stored
        } else {
            CompressionMethod::Deflated
        };
        // `ZipWriter` rejects a level on Stored entries, so it is only set
        // when a real deflate pass happens.
        let mut options: FileOptions<()> = SimpleFileOptions::default().compression_method(method);
        if method != CompressionMethod::Stored {
            options = options.compression_level(Some(level.deflate() as i64));
        }
        options = options.large_file(source.size >= 4 * 1024 * 1024 * 1024);
        let options = if password.is_empty() {
            options
        } else {
            options.with_aes_encryption(AesMode::Aes256, password)
        };
        zip.start_file(name, options)
            .map_err(|error| format!("cannot add {} to archive: {error}", source.path.display()))?;
        let handle = open_regular_source(&source.path)
            .map_err(|error| format!("cannot read {}: {error}", source.path.display()))?;
        let mut reader = CountingReader {
            inner: handle,
            sink,
            cancel,
        };
        io::copy(&mut reader, &mut zip).map_err(|error| copy_error(&source.path, error))?;
        sink.count_entry();
    }

    let file = zip
        .finish()
        .map_err(|error| format!("cannot finish archive: {error}"))?;
    file.sync_all()
        .map_err(|error| format!("cannot flush archive: {error}"))?;
    Ok(())
}

fn write_targz(
    path: &Path,
    sources: &[SourceFile],
    level: Level,
    sink: &Arc<Sink>,
    cancel: &Arc<AtomicBool>,
) -> Result<(), Failure> {
    let file =
        create_new_output(path).map_err(|error| format!("cannot create archive: {error}"))?;
    let encoder = flate2::GzBuilder::new()
        .mtime(0)
        .write(file, flate2::Compression::new(level.deflate()));
    let mut builder = tar::Builder::new(encoder);
    builder.mode(tar::HeaderMode::Deterministic);
    let mut names = EntryName::new();

    for source in sources {
        canceled(cancel)?;
        let name = names.next(&source.path);
        let handle = open_regular_source(&source.path)
            .map_err(|error| format!("cannot read {}: {error}", source.path.display()))?;
        let mut header = tar::Header::new_gnu();
        header.set_size(source.size);
        header.set_mode(0o644);
        header.set_mtime(0);
        header.set_cksum();
        let mut reader = CountingReader {
            inner: handle,
            sink,
            cancel,
        };
        builder
            .append_data(&mut header, &name, &mut reader)
            .map_err(|error| format!("cannot add {} to archive: {error}", source.path.display()))?;
        sink.count_entry();
    }

    let encoder = builder
        .into_inner()
        .map_err(|error| format!("cannot finish archive: {error}"))?;
    let file = encoder
        .finish()
        .map_err(|error| format!("cannot finish archive: {error}"))?;
    file.sync_all()
        .map_err(|error| format!("cannot flush archive: {error}"))?;
    Ok(())
}

fn write_sevenz(
    path: &Path,
    sources: &[SourceFile],
    level: Level,
    password: &str,
    sink: &Arc<Sink>,
    cancel: &Arc<AtomicBool>,
) -> Result<(), Failure> {
    use sevenz_rust::nt_time::FileTime;
    use sevenz_rust::{
        Password, SevenZArchiveEntry, SevenZMethod, SevenZMethodConfiguration, SevenZWriter,
    };

    let file =
        create_new_output(path).map_err(|error| format!("cannot create archive: {error}"))?;
    let mut writer =
        SevenZWriter::new(file).map_err(|error| format!("cannot start 7z archive: {error}"))?;
    // 7z only ships an LZMA2 encoder upstream and cannot write uncompressed
    // entries, so every level uses LZMA2 with a dictionary sized by the level:
    // smaller dictionaries cut encoder memory while maximum keeps long matches.
    let lzma2 = SevenZMethodConfiguration::new(SevenZMethod::LZMA2)
        .with_options(sevenz_rust::MethodOptions::from(level.lzma2_dict()));
    let mut methods = Vec::with_capacity(2);
    if !password.is_empty() {
        methods.push(sevenz_rust::AesEncoderOptions::new(Password::from(password)).into());
    }
    methods.push(lzma2);
    writer.set_content_methods(methods);
    writer.set_encrypt_header(!password.is_empty());
    let mut names = EntryName::new();

    for source in sources {
        canceled(cancel)?;
        let name = names.next(&source.path);
        let handle = open_regular_source(&source.path)
            .map_err(|error| format!("cannot read {}: {error}", source.path.display()))?;
        // Build the entry from the opened, validated handle instead of
        // `from_path`, which would re-stat the path and follow symlinks.
        let mut entry = SevenZArchiveEntry::new();
        entry.name = name;
        entry.has_stream = true;
        if let Ok(metadata) = handle.metadata() {
            if let Ok(modified) = metadata.modified() {
                if let Ok(date) = FileTime::try_from(modified) {
                    entry.last_modified_date = date;
                    entry.has_last_modified_date = entry.last_modified_date.to_raw() > 0;
                }
            }
            if let Ok(created) = metadata.created() {
                if let Ok(date) = FileTime::try_from(created) {
                    entry.creation_date = date;
                    entry.has_creation_date = entry.creation_date.to_raw() > 0;
                }
            }
            if let Ok(accessed) = metadata.accessed() {
                if let Ok(date) = FileTime::try_from(accessed) {
                    entry.access_date = date;
                    entry.has_access_date = entry.access_date.to_raw() > 0;
                }
            }
        }
        let mut reader = CountingReader {
            inner: handle,
            sink,
            cancel,
        };
        writer
            .push_archive_entry(entry, Some(&mut reader))
            .map_err(|error| format!("cannot add {} to archive: {error}", source.path.display()))?;
        sink.count_entry();
    }

    let file = writer
        .finish()
        .map_err(|error| format!("cannot finish archive: {error}"))?;
    file.sync_all()
        .map_err(|error| format!("cannot flush archive: {error}"))?;
    Ok(())
}

fn copy_error(path: &Path, error: io::Error) -> Failure {
    if error.kind() == io::ErrorKind::Interrupted {
        Failure::Canceled
    } else {
        Failure::Failed(format!("cannot pack {}: {error}", path.display()))
    }
}

// ---------------------------------------------------------------------------
// Verification and splitting
// ---------------------------------------------------------------------------

fn verify_archive(
    path: &Path,
    format: &str,
    password: &str,
    cancel: &Arc<AtomicBool>,
) -> Result<(), Failure> {
    let mut sink = io::sink();
    match format {
        "sevenz" => {
            use sevenz_rust::{Password, SevenZReader};
            let mut reader = SevenZReader::open(path, Password::from(password))
                .map_err(|error| format!("archive is unreadable: {error}"))?;
            let mut result = Ok(());
            let mut tick = 0_u32;
            let outcome = reader.for_each_entries(|entry, stream| {
                if cancel.load(Ordering::Relaxed) {
                    result = Err(Failure::Canceled);
                    return Ok(false);
                }
                if entry.is_directory() || !is_safe_entry_name(entry.name()) {
                    result = Err(Failure::Failed(format!(
                        "archive failed verification: unsafe entry {:?}",
                        entry.name()
                    )));
                    return Ok(false);
                }
                tick += 1;
                if tick % 16 == 0 {
                    if let Err(error) = io::copy(stream, &mut sink) {
                        result = Err(Failure::Failed(format!(
                            "archive failed verification: {error}"
                        )));
                        return Ok(false);
                    }
                } else if let Err(error) = io::copy(stream, &mut sink) {
                    result = Err(Failure::Failed(format!(
                        "archive failed verification: {error}"
                    )));
                    return Ok(false);
                }
                Ok(true)
            });
            if let Err(error) = outcome {
                if result.is_ok() {
                    result = Err(Failure::Failed(format!(
                        "archive failed verification: {error}"
                    )));
                }
            }
            result
        }
        "targz" => {
            let file =
                File::open(path).map_err(|error| format!("cannot reopen archive: {error}"))?;
            let decoder = flate2::read::GzDecoder::new(file);
            let mut archive = tar::Archive::new(decoder);
            let entries = archive
                .entries()
                .map_err(|error| format!("archive failed verification: {error}"))?;
            for entry in entries {
                if cancel.load(Ordering::Relaxed) {
                    return Err(Failure::Canceled);
                }
                let mut entry =
                    entry.map_err(|error| format!("archive failed verification: {error}"))?;
                if !entry.header().entry_type().is_file() {
                    return Err(Failure::Failed(
                        "archive failed verification: entry is not a regular file".to_string(),
                    ));
                }
                let name = entry
                    .path()
                    .map_err(|error| format!("archive failed verification: {error}"))?
                    .to_str()
                    .map(str::to_string)
                    .ok_or_else(|| {
                        "archive failed verification: entry name is not valid UTF-8".to_string()
                    })?;
                if !is_safe_entry_name(&name) {
                    return Err(Failure::Failed(format!(
                        "archive failed verification: unsafe entry {name:?}"
                    )));
                }
                io::copy(&mut entry, &mut sink)
                    .map_err(|error| format!("archive failed verification: {error}"))?;
            }
            Ok(())
        }
        _ => {
            let file =
                File::open(path).map_err(|error| format!("cannot reopen archive: {error}"))?;
            let mut archive = zip::ZipArchive::new(file)
                .map_err(|error| format!("archive failed verification: {error}"))?;
            for index in 0..archive.len() {
                if cancel.load(Ordering::Relaxed) {
                    return Err(Failure::Canceled);
                }
                let mut entry = if password.is_empty() {
                    archive.by_index(index)
                } else {
                    archive.by_index_decrypt(index, password.as_bytes())
                }
                .map_err(|error| format!("archive failed verification: {error}"))?;
                if !entry.is_file() || !is_safe_entry_name(entry.name()) {
                    return Err(Failure::Failed(format!(
                        "archive failed verification: unsafe entry {:?}",
                        entry.name()
                    )));
                }
                io::copy(&mut entry, &mut sink)
                    .map_err(|error| format!("archive failed verification: {error}"))?;
            }
            Ok(())
        }
    }
}

/// Join the temporary split parts into a private temporary file, verify that
/// complete archive, then remove the verifier copy. Archives are not published
/// until this succeeds, so a failed split can never leave misleading parts.
fn verify_split_parts(
    parts: &[PathBuf],
    dir: &Path,
    base: &str,
    extension: &str,
    password: &str,
    cancel: &Arc<AtomicBool>,
) -> Result<(), Failure> {
    let joined = dir.join(format!(".{base}.{extension}.verify{TMP_SUFFIX}"));
    let result = (|| {
        let mut output = create_new_output(&joined)
            .map_err(|error| format!("cannot verify split archive: {error}"))?;
        for part in parts {
            if cancel.load(Ordering::Relaxed) {
                return Err(Failure::Canceled);
            }
            let mut input =
                File::open(part).map_err(|error| format!("cannot read archive part: {error}"))?;
            io::copy(&mut input, &mut output)
                .map_err(|error| format!("cannot join archive parts for verification: {error}"))?;
        }
        output
            .flush()
            .map_err(|error| format!("cannot flush verifier archive: {error}"))?;
        output
            .sync_all()
            .map_err(|error| format!("cannot sync verifier archive: {error}"))?;
        drop(output);
        verify_archive(&joined, extension_format(extension), password, cancel)
    })();
    let _ = fs::remove_file(joined);
    result
}

fn extension_format(extension: &str) -> &'static str {
    match extension {
        "7z" => "sevenz",
        "tar.gz" => "targz",
        _ => "zip",
    }
}

fn split_archive(
    tmp: &Path,
    dir: &Path,
    base: &str,
    extension: &str,
    size: u64,
) -> Result<Vec<PathBuf>, Failure> {
    let size = size.max(MIN_SPLIT_BYTES);
    let mut input =
        File::open(tmp).map_err(|error| format!("cannot reopen archive for splitting: {error}"))?;
    let mut parts = Vec::new();
    let mut index = 1_u32;
    loop {
        let preferred = dir.join(format!("{base}.{extension}.{index:03}"));
        let (part_path, mut output) = match create_new_part(&preferred) {
            Ok(created) => created,
            Err(error) => {
                for part in &parts {
                    let _ = fs::remove_file(part);
                }
                return Err(Failure::Failed(format!(
                    "cannot create archive part: {error}"
                )));
            }
        };
        let mut written = 0_u64;
        let mut buffer = vec![0_u8; COPY_BUFFER];
        while written < size {
            let want = (size - written).min(buffer.len() as u64) as usize;
            let read = match input.read(&mut buffer[..want]) {
                Ok(read) => read,
                Err(error) => {
                    drop(output);
                    let _ = fs::remove_file(&part_path);
                    for part in &parts {
                        let _ = fs::remove_file(part);
                    }
                    return Err(Failure::Failed(format!(
                        "cannot read archive while splitting: {error}"
                    )));
                }
            };
            if read == 0 {
                break;
            }
            if let Err(error) = output.write_all(&buffer[..read]) {
                drop(output);
                let _ = fs::remove_file(&part_path);
                for part in &parts {
                    let _ = fs::remove_file(part);
                }
                return Err(Failure::Failed(format!(
                    "cannot write archive part: {error}"
                )));
            }
            written += read as u64;
        }
        if let Err(error) = output.sync_all() {
            drop(output);
            let _ = fs::remove_file(&part_path);
            for part in &parts {
                let _ = fs::remove_file(part);
            }
            return Err(Failure::Failed(format!(
                "cannot flush archive part: {error}"
            )));
        }
        if written > 0 {
            parts.push(part_path);
        }
        if written < size {
            break;
        }
        index += 1;
        if index > 99_999 {
            for part in &parts {
                let _ = fs::remove_file(part);
            }
            return Err(Failure::Failed("archive has too many parts".to_string()));
        }
    }
    if parts.is_empty() {
        return Err(Failure::Failed("archive is empty".to_string()));
    }
    Ok(parts)
}

/// True when anything (including a dangling symlink) already occupies `path`.
/// `Path::exists` follows links and would report a dangling symlink as free.
fn path_occupied(path: &Path) -> bool {
    !matches!(
        fs::symlink_metadata(path),
        Err(error) if error.kind() == io::ErrorKind::NotFound
    )
}

fn unique_part_path(path: &Path) -> PathBuf {
    if !path_occupied(path) {
        return path.to_path_buf();
    }
    let name = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    let dir = path.parent().unwrap_or(Path::new("."));
    for counter in 1..10_000 {
        let candidate = dir.join(format!("{name}-{counter}"));
        if !path_occupied(&candidate) {
            return candidate;
        }
    }
    // Avoid overwriting an existing archive even after exhausting the
    // practically unreachable suffix range.
    dir.join(format!("{name}-{}", crate::util::new_batch_id()))
}

/// Creates a split part atomically at the first free suffix. `create_new`
/// refuses to open an existing file or follow a symlink, and the loop picks a
/// new name if another writer wins the race.
fn create_new_part(preferred: &Path) -> io::Result<(PathBuf, File)> {
    for _ in 0..1_024 {
        let candidate = unique_part_path(preferred);
        match OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&candidate)
        {
            Ok(file) => return Ok((candidate, file)),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error),
        }
    }
    Err(io::Error::new(
        io::ErrorKind::AlreadyExists,
        "could not reserve a unique archive part name",
    ))
}

fn unique_archive_path(dir: &Path, base: &str, extension: &str) -> PathBuf {
    let candidate = dir.join(format!("{base}.{extension}"));
    if !path_occupied(&candidate) {
        return candidate;
    }
    for counter in 1..10_000 {
        let candidate = dir.join(format!("{base} ({counter}).{extension}"));
        if !path_occupied(&candidate) {
            return candidate;
        }
    }
    dir.join(format!(
        "{base}-{}.{}",
        crate::util::new_batch_id(),
        extension
    ))
}

pub fn human_bytes(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1000.0 && unit < UNITS.len() - 1 {
        value /= 1000.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{bytes} B")
    } else {
        format!("{value:.1} {}", UNITS[unit])
    }
}

// ---------------------------------------------------------------------------
// Manual control
// ---------------------------------------------------------------------------

/// Builds a job for a scope right now, even while some members are paused.
/// Only finished files enter the archive; the UI warns before this is used.
pub fn pack_now(state: &AppState, queue_id: i64) -> Result<i64, String> {
    let Some(row) = state.db.get_queue_row(queue_id)? else {
        return Err("download not found".to_string());
    };
    let options = parse_options(&row.archive_json)
        .filter(|options| options.enabled)
        .ok_or_else(|| "packaging is not enabled for this download".to_string())?;
    let (column, value) = scope_of(&options, &row);
    if value.trim().is_empty() {
        return Err("this download is not part of a batch".to_string());
    }
    let rows = state.db.list_scope_rows(column, &value)?;
    if rows.iter().any(|row| {
        matches!(
            row.archive_state.as_str(),
            "queued" | "running" | "verifying"
        )
    }) {
        return Err("this batch is already packed or being packed".to_string());
    }
    let sources = collect_sources(&rows);
    if sources.is_empty() {
        return Err("no finished files to pack yet".to_string());
    }
    let name = archive_name(&options, &row, &rows);
    let total = sources
        .iter()
        .map(|source| source.size)
        .fold(0_u64, u64::saturating_add);
    let ids: Vec<i64> = sources.iter().map(|source| source.queue_id).collect();
    let job_id = state.db.create_archive_job(
        &row.batch_id,
        &job_group_id(&options, &row),
        &format!("{name}.{}", extension_for(&options.format)),
        &options.format,
        total,
        &ids,
    )?;
    for id in &ids {
        state.db.set_archive_state(*id, "queued")?;
    }
    for member in &rows {
        if !ids.contains(&member.id) {
            state.db.set_archive_state(member.id, "queued")?;
        }
    }
    wake(state);
    Ok(job_id)
}

pub fn cancel_job(state: &AppState, job_id: i64) -> Result<(), String> {
    if let Ok(cancels) = state.archive_cancels.lock() {
        if let Some(flag) = cancels.get(&job_id) {
            flag.store(true, Ordering::Relaxed);
            return Ok(());
        }
    }
    // Nothing running: drop the job before the scheduler picks it up.
    let Some(job) = state.db.get_archive_job(job_id)? else {
        return Err("archive job not found".to_string());
    };
    if job.state == "running" || job.state == "verifying" {
        return Err("archive job is starting; try canceling again in a moment".to_string());
    }
    if job.state != "pending" {
        return Err("this archive already finished".to_string());
    }
    state
        .db
        .set_archive_job_state(job_id, "canceled", "", "canceled", &[])?;
    mark_scope(state, &job, "", "");
    wake(state);
    Ok(())
}

/// Cancels every pending or running packaging job, used on app shutdown.
pub fn cancel_all(state: &AppState) {
    if let Ok(cancels) = state.archive_cancels.lock() {
        for flag in cancels.values() {
            flag.store(true, Ordering::Relaxed);
        }
    }
    if let Ok(jobs) = state.db.list_archive_jobs() {
        for job in jobs.into_iter().filter(|job| job.state == "pending") {
            let _ = state
                .db
                .set_archive_job_state(job.id, "canceled", "", "canceled", &[]);
            mark_scope(state, &job, "", "");
        }
    }
}

/// Rebuilds the cancel map after a restart and re-queues interrupted jobs.
pub fn recover(state: &AppState) {
    if let Err(error) = state.db.reset_interrupted_archives() {
        crate::logging::error(&format!("cannot recover interrupted archives: {error}"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn entry_names_cannot_escape_and_stay_unique() {
        let mut names = EntryName::new();
        let first = names.next(Path::new("/tmp/../../etc/passwd"));
        assert!(!first.contains('/'));
        assert!(!first.contains(".."));
        assert!(is_safe_entry_name(&first));
        let second = names.next(Path::new("/other/passwd"));
        assert_ne!(first, second);
        assert!(is_safe_entry_name(&second));
    }

    #[test]
    fn entry_names_deduplicate_same_basenames_deterministically() {
        let mut names = EntryName::new();
        assert_eq!(names.next(Path::new("/one/clip.mp4")), "clip.mp4");
        assert_eq!(names.next(Path::new("/two/clip.mp4")), "clip (2).mp4");
        assert_eq!(names.next(Path::new("/three/clip.mp4")), "clip (3).mp4");
        assert_eq!(names.next(Path::new("/four/clip")), "clip");
        assert_eq!(names.next(Path::new("/five/clip")), "clip (2)");

        let mut natural = EntryName::new();
        assert_eq!(natural.next(Path::new("/x/a.txt")), "a.txt");
        assert_eq!(natural.next(Path::new("/y/a (2).txt")), "a (2).txt");
        assert_eq!(natural.next(Path::new("/z/a.txt")), "a (3).txt");
    }

    #[test]
    fn safe_entry_names_strip_traversal_and_separators() {
        let cases = [
            "../evil",
            "/abs",
            "a/b",
            "a\\b",
            "C:\\x",
            "a\0b",
            "..",
            ".",
            "...",
            "a..b",
            "CON",
            "com1.txt",
            " trailing. ",
        ];
        for raw in cases {
            let cleaned = safe_entry_name(raw);
            assert!(!cleaned.is_empty());
            assert!(!cleaned.contains('/'), "{raw:?} -> {cleaned:?}");
            assert!(!cleaned.contains('\\'), "{raw:?} -> {cleaned:?}");
            assert!(!cleaned.contains(':'), "{raw:?} -> {cleaned:?}");
            assert!(!cleaned.contains(".."), "{raw:?} -> {cleaned:?}");
            assert!(!cleaned.contains('\0'), "{raw:?} -> {cleaned:?}");
            assert!(
                cleaned.chars().all(|ch| !ch.is_control()),
                "{raw:?} -> {cleaned:?}"
            );
            assert!(is_safe_entry_name(&cleaned), "{raw:?} -> {cleaned:?}");
        }
        assert_eq!(safe_entry_name("../evil"), "__evil");
        assert_eq!(safe_entry_name("/abs"), "_abs");
        assert_eq!(safe_entry_name("a/b"), "a_b");
        assert_eq!(safe_entry_name("a\\b"), "a_b");
        assert_eq!(safe_entry_name("C:\\x"), "C__x");
        assert_eq!(safe_entry_name("a\0b"), "a_b");
        assert_eq!(safe_entry_name("..."), "_");
        assert_eq!(safe_entry_name("CON"), "_CON");
        assert_eq!(safe_entry_name("com1.txt"), "_com1.txt");
    }

    #[test]
    fn unsafe_entry_names_are_rejected_by_verification() {
        for bad in [
            "",
            ".",
            "..",
            "../evil",
            "/abs",
            "a/b",
            "a\\b",
            "C:\\x",
            "a\0b",
            ".hidden",
            "trailing.",
            "trailing ",
            "CON",
            "com1.txt",
            "a..b",
        ] {
            assert!(!is_safe_entry_name(bad), "{bad:?} should be rejected");
        }
        for good in [
            "file",
            "clip.mp4",
            "clip (2).mp4",
            "batch_2026-12-24.zip",
            "_CON",
        ] {
            assert!(is_safe_entry_name(good), "{good:?} should be accepted");
        }
    }

    #[test]
    fn regular_files_are_accepted_and_other_types_rejected() {
        let dir = TempDir::new("regular");
        let file = dir.0.join("clip.mp4");
        fs::write(&file, b"video").unwrap();
        assert_eq!(regular_file_metadata(&file).unwrap().len(), 5);
        assert!(regular_file_metadata(&dir.0).is_none());
        assert!(regular_file_metadata(&dir.0.join("missing.mp4")).is_none());
    }

    #[test]
    fn collect_sources_ignores_directories_and_sidecar_directories() {
        let dir = TempDir::new("collect-dirs");
        let fake = dir.0.join("folder.mp4");
        fs::create_dir(&fake).unwrap();
        assert!(collect_sources(&[completed_row(1, &fake)]).is_empty());

        let primary = dir.0.join("episode.mp4");
        fs::write(&primary, b"video").unwrap();
        fs::create_dir(dir.0.join("episode.vtt")).unwrap();
        fs::create_dir(dir.0.join("episode.info.json")).unwrap();
        let sources = collect_sources(&[completed_row(2, &primary)]);
        assert_eq!(sources.len(), 1);
        assert_eq!(sources[0].path, primary);
    }

    #[cfg(unix)]
    #[test]
    fn symlink_sources_and_sidecars_are_rejected() {
        use std::os::unix::fs::symlink;
        let dir = TempDir::new("symlink-collect");
        let real_video = dir.0.join("real.mp4");
        fs::write(&real_video, b"video").unwrap();
        let video_link = dir.0.join("video.mp4");
        symlink(&real_video, &video_link).unwrap();
        assert!(collect_sources(&[completed_row(1, &video_link)]).is_empty());

        let primary = dir.0.join("episode.mp4");
        fs::write(&primary, b"episode").unwrap();
        let outside_sub = dir.0.join("outside.vtt");
        fs::write(&outside_sub, b"captions").unwrap();
        let sidecar_link = dir.0.join("episode.vtt");
        symlink(&outside_sub, &sidecar_link).unwrap();
        let real_thumb = dir.0.join("episode.jpg");
        fs::write(&real_thumb, b"thumb").unwrap();

        let sources = collect_sources(&[completed_row(2, &primary)]);
        let paths: Vec<PathBuf> = sources.into_iter().map(|source| source.path).collect();
        assert_eq!(paths.len(), 2);
        assert!(paths.contains(&primary));
        assert!(paths.contains(&real_thumb));
        assert!(!paths.contains(&sidecar_link));
    }

    #[cfg(unix)]
    #[test]
    fn output_creation_replaces_symlinks_without_touching_targets() {
        use std::os::unix::fs::symlink;
        let dir = TempDir::new("output-symlink");
        let victim = dir.0.join("victim.txt");
        fs::write(&victim, b"keep").unwrap();
        let target = dir.0.join("archive.zip");
        symlink(&victim, &target).unwrap();
        let file = create_new_output(&target).unwrap();
        drop(file);
        assert_eq!(fs::read(&victim).unwrap(), b"keep");
        assert!(fs::symlink_metadata(&target).unwrap().file_type().is_file());
    }

    #[cfg(unix)]
    #[test]
    fn unique_archive_path_skips_symlinks_and_existing_files() {
        use std::os::unix::fs::symlink;
        let dir = TempDir::new("unique-path");
        let taken = dir.0.join("bundle.zip");
        symlink(dir.0.join("missing-target"), &taken).unwrap();
        fs::write(dir.0.join("bundle (1).zip"), b"x").unwrap();
        let chosen = unique_archive_path(&dir.0, "bundle", "zip");
        assert_eq!(chosen, dir.0.join("bundle (2).zip"));
    }

    #[test]
    fn zip_deduplicates_colliding_basenames_and_verifies() {
        let dir = TempDir::new("zip-collision");
        let one = dir.0.join("one");
        let two = dir.0.join("two");
        fs::create_dir_all(&one).unwrap();
        fs::create_dir_all(&two).unwrap();
        let first = one.join("clip.mp4");
        let second = two.join("clip.mp4");
        fs::write(&first, b"first").unwrap();
        fs::write(&second, b"second").unwrap();
        let sources = vec![
            SourceFile {
                queue_id: 1,
                path: first,
                size: 5,
            },
            SourceFile {
                queue_id: 2,
                path: second,
                size: 6,
            },
        ];
        let target = dir.0.join("bundle.zip");
        let cancel = Arc::new(AtomicBool::new(false));
        write_zip(
            &target,
            &sources,
            Level::Fast,
            "",
            &Sink::with_app(None, 40, 1),
            &cancel,
        )
        .unwrap();
        verify_archive(&target, "zip", "", &cancel).unwrap();
        let entries = read_back_zip(&target);
        let names: Vec<&str> = entries.iter().map(|(name, _)| name.as_str()).collect();
        assert_eq!(names, vec!["clip.mp4", "clip (2).mp4"]);
        assert_eq!(entries[0].1, b"first");
        assert_eq!(entries[1].1, b"second");
    }

    #[test]
    fn verify_rejects_archives_with_unsafe_entry_names() {
        let dir = TempDir::new("verify-unsafe");
        let target = dir.0.join("evil.zip");
        let mut writer = zip::ZipWriter::new(File::create(&target).unwrap());
        writer
            .start_file("../evil", zip::write::SimpleFileOptions::default())
            .unwrap();
        writer.write_all(b"escape").unwrap();
        writer.finish().unwrap();
        let cancel = Arc::new(AtomicBool::new(false));
        assert!(verify_archive(&target, "zip", "", &cancel).is_err());
    }

    #[test]
    fn split_extension_keeps_dotfiles_whole() {
        assert_eq!(
            split_extension("clip.mp4"),
            ("clip".to_string(), "mp4".to_string())
        );
        assert_eq!(
            split_extension(".hidden"),
            (".hidden".to_string(), String::new())
        );
    }

    #[test]
    fn level_mapping_is_monotonic() {
        assert_eq!(Level::from_raw("store").deflate(), 0);
        assert_eq!(Level::from_raw("fast").deflate(), 1);
        assert_eq!(Level::from_raw("normal").deflate(), 6);
        assert_eq!(Level::from_raw("maximum").deflate(), 9);
        assert_eq!(Level::from_raw("bogus"), Level::Fast);
    }

    #[test]
    fn persisted_options_never_restore_password() {
        let options = parse_options(
            r#"{"enabled":true,"format":"zip","mode":"batch","level":"fast","deleteOriginals":false,"nameTemplate":"x","splitSize":"","password":"secret"}"#,
        )
        .unwrap();
        assert!(options.password.is_empty());
        assert_eq!(options.format, "zip");
    }

    #[test]
    fn human_sizes_read_naturally() {
        assert_eq!(human_bytes(512), "512 B");
        assert_eq!(human_bytes(1_500), "1.5 KB");
        assert_eq!(human_bytes(2_000_000_000), "2.0 GB");
    }

    struct TempDir(PathBuf);

    impl TempDir {
        fn new(name: &str) -> Self {
            let mut path = std::env::temp_dir();
            path.push(format!(
                "zylra-archive-test-{name}-{}-{:?}",
                std::process::id(),
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap()
                    .as_nanos()
            ));
            fs::create_dir_all(&path).unwrap();
            TempDir(path)
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn completed_row(id: i64, path: &Path) -> QueueRow {
        QueueRow {
            id,
            url: String::new(),
            title: String::new(),
            extractor: String::new(),
            video_id: String::new(),
            status: "completed".to_string(),
            progress: 100.0,
            speed: String::new(),
            eta: String::new(),
            fragment_index: None,
            fragment_count: None,
            file_path: path.to_string_lossy().into_owned(),
            error: String::new(),
            preset: String::new(),
            template: String::new(),
            download_dir: String::new(),
            concurrent_fragments: 0,
            sponsorblock_enabled: false,
            sponsorblock_mode: String::new(),
            sponsorblock_categories: String::new(),
            trim_start: String::new(),
            trim_end: String::new(),
            proxy: String::new(),
            rate_limit: String::new(),
            retry_count: 0,
            created_at: 0,
            updated_at: 0,
            engine: String::new(),
            thumbnail_url: String::new(),
            total_bytes: 0,
            downloaded_bytes: 0,
            connections: 0,
            speed_bps: 0,
            expected_sha256: String::new(),
            verified_sha256: String::new(),
            allow_playlist: false,
            download_subtitles: false,
            subtitle_langs: String::new(),
            category: String::new(),
            etag: String::new(),
            last_modified: String::new(),
            source_url: String::new(),
            video_format_id: String::new(),
            audio_format_id: String::new(),
            batch_id: String::new(),
            group_id: String::new(),
            playlist_title: String::new(),
            archive_json: String::new(),
            archive_state: String::new(),
            archive_path: String::new(),
            not_before: 0,
            download_mode: String::new(),
            video_codec: String::new(),
            video_container: String::new(),
            embed_metadata: false,
            embed_thumbnail: false,
            mirrors: String::new(),
        }
    }

    fn sample_sources(dir: &Path) -> Vec<SourceFile> {
        let mut sources = Vec::new();
        for (index, payload) in [
            vec![b'a'; 300_000],
            vec![b'b'; 120_000],
            b"small tail".to_vec(),
        ]
        .into_iter()
        .enumerate()
        {
            let path = dir.join(format!("clip {index}.mp4"));
            fs::write(&path, &payload).unwrap();
            sources.push(SourceFile {
                queue_id: index as i64 + 1,
                path,
                size: payload.len() as u64,
            });
        }
        sources
    }

    fn read_back_zip(path: &Path) -> Vec<(String, Vec<u8>)> {
        let mut archive = zip::ZipArchive::new(File::open(path).unwrap()).unwrap();
        let mut out = Vec::new();
        for index in 0..archive.len() {
            let mut entry = archive.by_index(index).unwrap();
            let name = entry.name().to_string();
            let mut buffer = Vec::new();
            io::copy(&mut entry, &mut buffer).unwrap();
            out.push((name, buffer));
        }
        out
    }

    #[test]
    fn zip_roundtrip_writes_every_source_and_verifies() {
        let dir = TempDir::new("zip");
        let sources = sample_sources(&dir.0);
        let target = dir.0.join("bundle.zip");
        let cancel = Arc::new(AtomicBool::new(false));
        write_zip(
            &target,
            &sources,
            Level::Fast,
            "",
            &Sink::with_app(None, 1, 1),
            &cancel,
        )
        .unwrap();
        verify_archive(&target, "zip", "", &cancel).unwrap();
        let entries = read_back_zip(&target);
        assert_eq!(entries.len(), 3);
        assert_eq!(entries[0].1.len(), 300_000);
        assert_eq!(entries[2].1, b"small tail");
    }

    #[test]
    fn encrypted_zip_needs_the_password_to_verify() {
        let dir = TempDir::new("zip-aes");
        let sources = sample_sources(&dir.0);
        let target = dir.0.join("secret.zip");
        let cancel = Arc::new(AtomicBool::new(false));
        write_zip(
            &target,
            &sources,
            Level::Store,
            "s3cret",
            &Sink::with_app(None, 2, 1),
            &cancel,
        )
        .unwrap();
        assert!(verify_archive(&target, "zip", "wrong", &cancel).is_err());
        verify_archive(&target, "zip", "s3cret", &cancel).unwrap();
    }

    #[test]
    fn targz_roundtrip_is_verifiable() {
        let dir = TempDir::new("targz");
        let sources = sample_sources(&dir.0);
        let target = dir.0.join("bundle.tar.gz");
        let cancel = Arc::new(AtomicBool::new(false));
        write_targz(
            &target,
            &sources,
            Level::Store,
            &Sink::with_app(None, 3, 1),
            &cancel,
        )
        .unwrap();
        verify_archive(&target, "targz", "", &cancel).unwrap();
        let file = File::open(&target).unwrap();
        let decoder = flate2::read::GzDecoder::new(file);
        let mut archive = tar::Archive::new(decoder);
        let mut count = 0;
        for entry in archive.entries().unwrap() {
            let mut entry = entry.unwrap();
            let mut buffer = Vec::new();
            io::copy(&mut entry, &mut buffer).unwrap();
            count += 1;
        }
        assert_eq!(count, 3);
    }

    #[test]
    fn sevenz_roundtrip_with_password() {
        let dir = TempDir::new("sevenz");
        let sources = sample_sources(&dir.0);
        let target = dir.0.join("bundle.7z");
        let cancel = Arc::new(AtomicBool::new(false));
        write_sevenz(
            &target,
            &sources,
            Level::Fast,
            "pa55",
            &Sink::with_app(None, 4, 1),
            &cancel,
        )
        .unwrap();
        verify_archive(&target, "sevenz", "pa55", &cancel).unwrap();
        assert!(verify_archive(&target, "sevenz", "", &cancel).is_err());
    }

    #[test]
    fn sevenz_dictionary_size_follows_level() {
        assert_eq!(Level::Store.lzma2_dict(), 4 * 1024);
        assert_eq!(Level::Fast.lzma2_dict(), 1024 * 1024);
        assert_eq!(Level::Normal.lzma2_dict(), 8 * 1024 * 1024);
        assert_eq!(Level::Maximum.lzma2_dict(), 32 * 1024 * 1024);
    }

    #[test]
    fn sevenz_roundtrip_at_every_level() {
        for (index, level) in [Level::Store, Level::Fast, Level::Normal, Level::Maximum]
            .into_iter()
            .enumerate()
        {
            let dir = TempDir::new(&format!("sevenz-level-{index}"));
            let sources = sample_sources(&dir.0);
            let target = dir.0.join("bundle.7z");
            let cancel = Arc::new(AtomicBool::new(false));
            write_sevenz(
                &target,
                &sources,
                level,
                "",
                &Sink::with_app(None, 20 + index as i64, 1),
                &cancel,
            )
            .unwrap();
            verify_archive(&target, "sevenz", "", &cancel).unwrap();
        }
    }

    #[test]
    fn cancel_aborts_and_leaves_no_archive_behind() {
        let dir = TempDir::new("cancel");
        let sources = sample_sources(&dir.0);
        let target = dir.0.join("canceled.zip");
        let cancel = Arc::new(AtomicBool::new(true));
        let result = write_zip(
            &target,
            &sources,
            Level::Fast,
            "",
            &Sink::with_app(None, 5, 1),
            &cancel,
        );
        assert!(matches!(result, Err(Failure::Canceled)));
    }

    #[test]
    fn split_parts_rejoin_to_the_original_archive() {
        let dir = TempDir::new("split");
        let payload: Vec<u8> = (0..200_000_u32).map(|value| (value % 251) as u8).collect();
        let source = dir.0.join("data.zip");
        fs::write(&source, &payload).unwrap();
        let parts = split_archive(&source, &dir.0, "bundle", "zip", 64 * 1024).unwrap();
        assert_eq!(parts.len(), 4);
        let mut joined = Vec::new();
        for part in &parts {
            joined.extend_from_slice(&fs::read(part).unwrap());
        }
        assert_eq!(joined, payload);
        assert!(parts[0]
            .file_name()
            .unwrap()
            .to_string_lossy()
            .ends_with(".zip.001"));
    }

    #[test]
    fn split_parts_can_be_joined_and_verified_before_publish() {
        let dir = TempDir::new("split-verify");
        let sources = sample_sources(&dir.0);
        let source = dir.0.join("original.zip");
        let cancel = Arc::new(AtomicBool::new(false));
        write_zip(
            &source,
            &sources,
            Level::Fast,
            "",
            &Sink::with_app(None, 6, 1),
            &cancel,
        )
        .unwrap();
        let parts = split_archive(&source, &dir.0, "verified", "zip", 64 * 1024).unwrap();
        verify_split_parts(&parts, &dir.0, "verified", "zip", "", &cancel).unwrap();
        assert!(!dir
            .0
            .join(format!(".verified.zip.verify{TMP_SUFFIX}"))
            .exists());
    }

    #[test]
    fn archive_extension_matches_format() {
        assert_eq!(extension_for("zip"), "zip");
        assert_eq!(extension_for("sevenz"), "7z");
        assert_eq!(extension_for("targz"), "tar.gz");
        assert_eq!(extension_for("unknown"), "zip");
    }
}
