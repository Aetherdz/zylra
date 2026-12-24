use serde::Deserialize;
use std::env;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use crate::models::QueueRow;
use crate::validate::build_download_section;

/// A probe JSON older than this is not trusted for a download any more; the
/// media URLs inside it start expiring around six hours.
const PROBE_CACHE_TTL: Duration = Duration::from_secs(3 * 60 * 60);
/// Keeps the cache bounded on machines that probe hundreds of links.
const PROBE_CACHE_MAX_FILES: usize = 120;

#[derive(Debug, Clone)]
pub struct ProbeMetadata {
    pub extractor: String,
    pub id: String,
    pub title: String,
    pub thumbnail: String,
    pub duration: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ProgressUpdate {
    pub percent: f64,
    pub speed: Option<String>,
    pub eta: Option<String>,
    pub fragment_index: Option<u32>,
    pub fragment_count: Option<u32>,
    pub speed_bps: u64,
    pub downloaded_bytes: Option<u64>,
    pub total_bytes: Option<u64>,
    pub total_bytes_estimate: Option<u64>,
    pub format_id: Option<String>,
    pub status: Option<String>,
}

/// One stream yt-dlp plans to download for a merged video+audio result.
/// `total_exact` distinguishes a known `filesize` from `filesize_approx`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlanStream {
    pub format_id: String,
    pub total_bytes: Option<u64>,
    pub total_exact: bool,
}

/// The formats yt-dlp selected before the first byte, printed via `before_dl`.
/// Knowing every stream up front keeps the CLI's per-stream progress resets
/// (video 100% -> audio 0%) from making the app's total size jump backwards.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DownloadPlan {
    pub streams: Vec<PlanStream>,
    pub total_bytes: Option<u64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TotalSource {
    None,
    PlanExact,
    PlanApprox,
    EventExact,
    FragmentEstimate,
}

#[derive(Debug, Clone)]
struct StreamState {
    format_id: String,
    downloaded: u64,
    total: Option<u64>,
    total_source: TotalSource,
    finished: bool,
    fragment_count: Option<u32>,
    last_fragment_index: u32,
    fragment_boundary_bytes: u64,
}

impl StreamState {
    fn new(format_id: String, total_bytes: Option<u64>, total_exact: bool) -> Self {
        let (total, total_source) = match total_bytes.filter(|value| *value > 0) {
            Some(bytes) => (
                Some(bytes),
                if total_exact {
                    TotalSource::PlanExact
                } else {
                    TotalSource::PlanApprox
                },
            ),
            None => (None, TotalSource::None),
        };
        Self {
            format_id,
            downloaded: 0,
            total,
            total_source,
            finished: false,
            fragment_count: None,
            last_fragment_index: 0,
            fragment_boundary_bytes: 0,
        }
    }
}

/// Folds yt-dlp's per-stream, per-fragment progress into one stable card:
/// - merged streams are summed so `downloaded` never resets to zero;
/// - fragmented downloads use the average size of completed fragments instead
///   of yt-dlp's noisy running `total_bytes_estimate`;
/// - totals and percentages never move backwards, even across retries.
#[derive(Debug, Default)]
pub struct ProgressAggregator {
    streams: Vec<StreamState>,
    active: Option<usize>,
    planned_total: Option<u64>,
    last_percent: f64,
    saw_bytes: bool,
}

impl ProgressAggregator {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn set_plan(&mut self, plan: DownloadPlan) {
        self.streams = plan
            .streams
            .into_iter()
            .filter(|stream| !stream.format_id.is_empty())
            .map(|stream| {
                StreamState::new(stream.format_id, stream.total_bytes, stream.total_exact)
            })
            .collect();
        self.planned_total = plan.total_bytes.filter(|value| *value > 0);
        self.active = None;
        self.last_percent = 0.0;
        self.saw_bytes = false;
    }

    fn ensure_stream(&mut self, format_id: &str, composite: bool) -> usize {
        if let Some(index) = self
            .streams
            .iter()
            .position(|stream| stream.format_id == format_id)
        {
            return index;
        }
        let untouched = self
            .streams
            .iter()
            .all(|stream| stream.downloaded == 0 && !stream.finished);
        if composite || self.streams.is_empty() || untouched {
            // FFmpeg-driven downloads (trimmed sections, merged live streams)
            // report one combined format id and one output size. If the
            // extractor switched format selection the first progress line is
            // authoritative, not the stale plan.
            self.streams.clear();
            self.streams
                .push(StreamState::new(format_id.to_string(), None, false));
            self.active = Some(0);
            self.planned_total = None;
            self.last_percent = 0.0;
            self.saw_bytes = false;
            return 0;
        }
        self.streams
            .push(StreamState::new(format_id.to_string(), None, false));
        self.streams.len() - 1
    }

    pub fn push(&mut self, update: ProgressUpdate) -> ProgressUpdate {
        let composite = update
            .format_id
            .as_deref()
            .is_some_and(|format_id| format_id.contains('+'));
        let index = match update.format_id.as_deref().filter(|id| !id.is_empty()) {
            Some(format_id) => self.ensure_stream(format_id, composite),
            None => match self.active {
                Some(index) => index,
                None => {
                    if self.streams.is_empty() {
                        self.streams
                            .push(StreamState::new(String::new(), None, false));
                    }
                    0
                }
            },
        };

        if let Some(previous) = self.active {
            if previous != index {
                let stream = &mut self.streams[previous];
                // Sequential downloads only advance to the next stream once
                // the previous one completed, even if its final hook was lost.
                if !stream.finished {
                    stream.finished = true;
                    if let Some(total) = stream.total {
                        stream.downloaded = stream.downloaded.max(total);
                    }
                }
            }
        }
        self.active = Some(index);

        let status = update
            .status
            .as_deref()
            .unwrap_or("")
            .trim()
            .to_ascii_lowercase();
        let finished = status == "finished";
        let event_had_bytes = update.downloaded_bytes.is_some() || update.total_bytes.is_some();

        {
            let stream = &mut self.streams[index];
            if finished {
                let size = update
                    .downloaded_bytes
                    .or(update.total_bytes)
                    .or(stream.total)
                    .unwrap_or(stream.downloaded)
                    .max(stream.downloaded);
                stream.downloaded = size;
                stream.total = Some(size);
                stream.total_source = TotalSource::EventExact;
                stream.finished = true;
            } else {
                if let Some(downloaded) = update.downloaded_bytes {
                    // A retry can rewind yt-dlp's counter; keep the card
                    // monotonic instead of flashing back to zero.
                    stream.downloaded = stream.downloaded.max(downloaded);
                }
                if let Some(fragment_count) = update.fragment_count.filter(|count| *count > 0) {
                    stream.fragment_count = Some(fragment_count);
                }
                if let Some(total) = update.total_bytes.filter(|value| *value > 0) {
                    match stream.total_source {
                        TotalSource::PlanExact | TotalSource::EventExact => {
                            let next = stream.total.unwrap_or(0).max(total).max(stream.downloaded);
                            stream.total = Some(next);
                        }
                        _ => {
                            stream.total = Some(total.max(stream.downloaded));
                            stream.total_source = TotalSource::EventExact;
                        }
                    }
                } else if matches!(
                    stream.total_source,
                    TotalSource::None | TotalSource::FragmentEstimate
                ) {
                    if let (Some(fragment_count), Some(fragment_index)) =
                        (stream.fragment_count, update.fragment_index)
                    {
                        if fragment_index > stream.last_fragment_index {
                            stream.last_fragment_index = fragment_index;
                            stream.fragment_boundary_bytes = stream.downloaded;
                        }
                        if stream.last_fragment_index > 0 && stream.fragment_boundary_bytes > 0 {
                            let estimate = ((stream.fragment_boundary_bytes as u128
                                * fragment_count as u128)
                                / stream.last_fragment_index as u128)
                                as u64;
                            let estimate = estimate.max(stream.downloaded).max(1);
                            let replace = match stream.total {
                                None => true,
                                Some(previous) if stream.downloaded > previous => true,
                                Some(previous) => {
                                    let difference = estimate.abs_diff(previous);
                                    difference.saturating_mul(10) > previous
                                }
                            };
                            if replace {
                                stream.total = Some(estimate);
                                stream.total_source = TotalSource::FragmentEstimate;
                            }
                        }
                    }
                }
                if let Some(total) = stream.total {
                    if total < stream.downloaded {
                        stream.total = Some(stream.downloaded);
                    }
                }
            }
        }

        if event_had_bytes
            || (finished
                && self
                    .streams
                    .iter()
                    .any(|stream| stream.total.is_some() || stream.downloaded > 0))
        {
            self.saw_bytes = true;
        }

        let downloaded_sum: u64 = self.streams.iter().map(|stream| stream.downloaded).sum();
        let all_known =
            !self.streams.is_empty() && self.streams.iter().all(|stream| stream.total.is_some());
        let mut total_sum = if all_known {
            Some(
                self.streams
                    .iter()
                    .filter_map(|stream| stream.total)
                    .sum::<u64>(),
            )
        } else {
            self.planned_total
        };
        if let Some(total) = total_sum {
            total_sum = Some(total.max(downloaded_sum));
        }

        let byte_percent = total_sum
            .filter(|total| *total > 0)
            .map(|total| (downloaded_sum as f64 / total as f64 * 100.0).clamp(0.0, 100.0));
        let fallback_percent = if self.streams.len() > 1 {
            let fraction: f64 = self
                .streams
                .iter()
                .enumerate()
                .map(|(stream_index, stream)| {
                    if stream.finished {
                        1.0
                    } else if Some(stream_index) == self.active {
                        if let Some(total) = stream.total.filter(|total| *total > 0) {
                            (stream.downloaded as f64 / total as f64).clamp(0.0, 1.0)
                        } else {
                            (update.percent / 100.0).clamp(0.0, 1.0)
                        }
                    } else {
                        0.0
                    }
                })
                .sum();
            (fraction / self.streams.len() as f64 * 100.0).clamp(0.0, 100.0)
        } else {
            update.percent.clamp(0.0, 100.0)
        };
        let percent = byte_percent
            .unwrap_or(fallback_percent)
            .max(self.last_percent)
            .clamp(0.0, 100.0);
        self.last_percent = percent;

        let eta = if finished {
            None
        } else if let Some(total) = total_sum.filter(|total| *total > downloaded_sum) {
            if update.speed_bps > 0 {
                let seconds =
                    ((total - downloaded_sum) as f64 / update.speed_bps as f64).ceil() as u64;
                Some(format_eta_seconds(seconds))
            } else {
                update.eta.clone()
            }
        } else if total_sum.is_some() && downloaded_sum >= total_sum.unwrap_or(0) {
            None
        } else {
            update.eta.clone()
        };

        let (downloaded_bytes, total_bytes) = if self.saw_bytes {
            (Some(downloaded_sum), total_sum)
        } else {
            (None, None)
        };

        ProgressUpdate {
            percent,
            speed: update.speed,
            eta,
            fragment_index: update.fragment_index,
            fragment_count: update.fragment_count,
            speed_bps: update.speed_bps,
            downloaded_bytes,
            total_bytes,
            total_bytes_estimate: update.total_bytes_estimate,
            format_id: update.format_id,
            status: update.status,
        }
    }
}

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

pub fn hidden_command(path: &Path) -> Command {
    #[allow(unused_mut)]
    let mut command = Command::new(path);
    command
        .env("PYTHONIOENCODING", "utf-8")
        .env("PYTHONUTF8", "1")
        .env("PYTHONUNBUFFERED", "1");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    command
}

fn candidate_names(name: &str) -> Vec<String> {
    #[cfg(windows)]
    {
        let mut names = vec![format!("{name}.exe"), name.to_string()];
        if let Ok(pathext) = env::var("PATHEXT") {
            for ext in pathext.split(';') {
                let ext = ext.trim();
                if !ext.is_empty() {
                    let candidate = format!("{name}{ext}");
                    if !names.contains(&candidate) {
                        names.push(candidate);
                    }
                }
            }
        }
        names
    }
    #[cfg(not(windows))]
    {
        vec![name.to_string()]
    }
}

#[cfg(unix)]
fn is_executable(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    path.metadata()
        .map(|meta| meta.is_file() && meta.permissions().mode() & 0o111 != 0)
        .unwrap_or(false)
}

#[cfg(not(unix))]
fn is_executable(path: &Path) -> bool {
    path.is_file()
}

pub fn find_in_path(name: &str) -> Option<PathBuf> {
    let path_var = env::var_os("PATH")?;
    let names = candidate_names(name);
    for dir in env::split_paths(&path_var) {
        for candidate_name in &names {
            let candidate = dir.join(candidate_name);
            if is_executable(&candidate) {
                return Some(candidate);
            }
        }
    }
    None
}

pub fn managed_tool_path(app_data_dir: &Path, binary_name: &str) -> PathBuf {
    let filename = if cfg!(windows) {
        format!("{binary_name}.exe")
    } else {
        binary_name.to_string()
    };
    app_data_dir.join("bin").join(filename)
}

pub fn managed_ytdlp_path(app_data_dir: &Path) -> PathBuf {
    managed_tool_path(app_data_dir, "yt-dlp")
}

pub fn managed_ffmpeg_path(app_data_dir: &Path) -> PathBuf {
    managed_tool_path(app_data_dir, "ffmpeg")
}

pub fn managed_deno_path(app_data_dir: &Path) -> PathBuf {
    managed_tool_path(app_data_dir, "deno")
}

pub fn resolve_tool(app_data_dir: &Path, binary_name: &str) -> Option<PathBuf> {
    let managed = managed_tool_path(app_data_dir, binary_name);
    if is_executable(&managed) {
        return Some(managed);
    }
    find_in_path(binary_name)
}

pub fn resolve_ytdlp(app_data_dir: &Path) -> Option<PathBuf> {
    resolve_tool(app_data_dir, "yt-dlp")
}

pub fn resolve_ffmpeg(app_data_dir: &Path) -> Option<PathBuf> {
    resolve_tool(app_data_dir, "ffmpeg")
}

/// Cover embedding is a yt-dlp post-processor that needs both ffmpeg and
/// ffprobe. When only ffmpeg is installed, asking for a cover makes yt-dlp
/// exit with an error *after* the merged media is already complete. Probe the
/// tools first and skip the optional cover instead.
pub fn ffprobe_available(app_data_dir: Option<&Path>) -> bool {
    let Some(dir) = app_data_dir else {
        return true;
    };
    if let Some(ffmpeg) = resolve_ffmpeg(dir) {
        if ffmpeg == managed_ffmpeg_path(dir) {
            let sibling = if cfg!(windows) {
                "ffprobe.exe"
            } else {
                "ffprobe"
            };
            return ffmpeg
                .parent()
                .map(|parent| is_executable(&parent.join(sibling)))
                .unwrap_or(false);
        }
        if ffmpeg
            .parent()
            .map(|parent| {
                is_executable(&parent.join(if cfg!(windows) {
                    "ffprobe.exe"
                } else {
                    "ffprobe"
                }))
            })
            .unwrap_or(false)
        {
            return true;
        }
    }
    find_in_path("ffprobe").is_some()
}

/// Containers ffmpeg can grab a still frame from for a post-download preview.
pub fn is_video_path(path: &Path) -> bool {
    matches!(
        path.extension()
            .and_then(|ext| ext.to_str())
            .map(|ext| ext.to_ascii_lowercase())
            .as_deref(),
        Some("mp4" | "m4v" | "webm" | "mov" | "mkv" | "avi" | "flv" | "ts" | "ogv" | "3gp")
    )
}

/// Shared resize filter for preview thumbnails: 320 px wide, height follows
/// the source aspect ratio, and never upscales past the original size.
pub(crate) const THUMBNAIL_SCALE_FILTER: &str = "scale=320:-2:force_original_aspect_ratio=decrease";

/// Best-effort preview for a finished download: one scaled JPEG frame
/// extracted with ffmpeg and kept at `<app data>/thumbnails/q<queue_id>.jpg`
/// so the database only stores its path instead of base64 bytes. Returns the
/// saved file path, or `None` when ffmpeg is missing or the file does not
/// decode; a rejected frame is removed instead of left on disk.
pub fn extract_video_thumbnail(
    app_data_dir: &Path,
    file_path: &Path,
    queue_id: i64,
) -> Option<PathBuf> {
    if !is_video_path(file_path) || !file_path.is_file() {
        return None;
    }
    let ffmpeg = resolve_ffmpeg(app_data_dir)?;
    let scratch = app_data_dir.join("thumbnails");
    std::fs::create_dir_all(&scratch).ok()?;
    let output_path = scratch.join(format!("q{queue_id}.jpg"));
    let mut saved = false;
    // A frame one second in avoids the black fade-in most videos start with;
    // very short clips fall back to the first frame.
    for seek in ["1", "0"] {
        let _ = std::fs::remove_file(&output_path);
        let args: Vec<String> = vec![
            "-hide_banner".to_string(),
            "-loglevel".to_string(),
            "error".to_string(),
            "-y".to_string(),
            "-ss".to_string(),
            seek.to_string(),
            "-i".to_string(),
            file_path.to_string_lossy().into_owned(),
            "-frames:v".to_string(),
            "1".to_string(),
            "-vf".to_string(),
            THUMBNAIL_SCALE_FILTER.to_string(),
            "-q:v".to_string(),
            "6".to_string(),
            output_path.to_string_lossy().into_owned(),
        ];
        let ok = run_with_timeout(&ffmpeg, &args, Duration::from_secs(12))
            .is_some_and(|output| output.status.success());
        if ok {
            if let Ok(metadata) = std::fs::metadata(&output_path) {
                // Cap the stored preview (a 320px JPEG is normally ~15 KB).
                if metadata.is_file() && metadata.len() > 0 && metadata.len() <= 512 * 1024 {
                    saved = true;
                    break;
                }
            }
        }
    }
    if saved {
        Some(output_path)
    } else {
        let _ = std::fs::remove_file(&output_path);
        None
    }
}

/// Removes every audio stream from a finished media file with ffmpeg stream
/// copy, replacing the file in place. Registers the ffmpeg child under
/// `queue_id` in the app's child table for the duration of the run so
/// pause/remove can kill its process tree instead of leaving it running.
pub fn strip_audio_tracked(
    app_data_dir: &Path,
    file_path: &Path,
    children: Option<&Arc<Mutex<std::collections::HashMap<i64, crate::ChildHandle>>>>,
    queue_id: i64,
) -> Result<(), String> {
    if !file_path.is_file() {
        return Err(crate::errors::raise(
            "download.postprocess_failed",
            "the finished file is missing before removing audio",
        ));
    }
    let ffmpeg = resolve_ffmpeg(app_data_dir).ok_or_else(|| {
        crate::errors::raise(
            "tool.ffmpeg_missing",
            "ffmpeg is required to remove audio from this download",
        )
    })?;
    let extension = file_path
        .extension()
        .and_then(|value| value.to_str())
        .filter(|value| !value.is_empty())
        .ok_or_else(|| {
            crate::errors::raise(
                "download.postprocess_failed",
                "cannot remove audio from a file without an extension",
            )
        })?;
    let stem = file_path
        .file_stem()
        .and_then(|value| value.to_str())
        .unwrap_or("download");
    let temp_path = file_path.with_file_name(format!("{stem}.zylra-mute.{extension}"));
    let _ = std::fs::remove_file(&temp_path);
    let args: Vec<String> = vec![
        "-hide_banner".to_string(),
        "-loglevel".to_string(),
        "error".to_string(),
        "-y".to_string(),
        "-i".to_string(),
        file_path.to_string_lossy().into_owned(),
        "-map".to_string(),
        "0:v?".to_string(),
        "-map".to_string(),
        "0:s?".to_string(),
        "-map".to_string(),
        "0:t?".to_string(),
        "-map_metadata".to_string(),
        "0".to_string(),
        "-c".to_string(),
        "copy".to_string(),
        "-an".to_string(),
        temp_path.to_string_lossy().into_owned(),
    ];
    let mut command = hidden_command(&ffmpeg);
    command
        .args(&args)
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        command.process_group(0);
    }
    let mut child = command.spawn().map_err(|error| {
        crate::errors::raise("tool.spawn_failed", format!("cannot start ffmpeg: {error}"))
    })?;
    // Drain stderr through the capped reader so a noisy ffmpeg cannot block on
    // a full pipe or grow the buffer past MAX_DRAIN_BYTES.
    let stderr_reader = drain_pipe(child.stderr.take());
    let handle = Arc::new(Mutex::new(child));
    if let Some(children) = children {
        if let Ok(mut children) = children.lock() {
            children.insert(queue_id, handle.clone());
        }
    }
    let status = loop {
        let polled = match handle.lock() {
            Ok(mut child) => child.try_wait(),
            Err(_) => break None,
        };
        match polled {
            Ok(Some(status)) => break Some(status),
            Ok(None) => thread::sleep(Duration::from_millis(50)),
            Err(_) => break None,
        }
    };
    if let Some(children) = children {
        if let Ok(mut children) = children.lock() {
            children.remove(&queue_id);
        }
    }
    let stderr_bytes = stderr_reader.join().unwrap_or_default();
    let Some(status) = status else {
        let _ = std::fs::remove_file(&temp_path);
        return Err(crate::errors::raise(
            "download.postprocess_failed",
            "could not wait for ffmpeg to remove audio",
        ));
    };
    if !status.success() {
        let _ = std::fs::remove_file(&temp_path);
        let stderr = String::from_utf8_lossy(&stderr_bytes);
        let tail: String = stderr
            .chars()
            .rev()
            .take(500)
            .collect::<String>()
            .chars()
            .rev()
            .collect();
        let detail = if tail.trim().is_empty() {
            "ffmpeg could not remove the audio track".to_string()
        } else {
            format!("ffmpeg could not remove the audio track: {}", tail.trim())
        };
        return Err(crate::errors::raise("download.postprocess_failed", detail));
    }
    if !temp_path.is_file()
        || std::fs::metadata(&temp_path)
            .map(|meta| meta.len())
            .unwrap_or(0)
            == 0
    {
        let _ = std::fs::remove_file(&temp_path);
        return Err(crate::errors::raise(
            "download.postprocess_failed",
            "ffmpeg produced no file while removing audio",
        ));
    }
    std::fs::rename(&temp_path, file_path).map_err(|error| {
        let _ = std::fs::remove_file(&temp_path);
        crate::errors::raise(
            "download.postprocess_failed",
            format!("cannot replace the muted file: {error}"),
        )
    })
}

pub fn resolve_deno(app_data_dir: &Path) -> Option<PathBuf> {
    resolve_tool(app_data_dir, "deno")
}

/// Probe and version commands print a line or two, but a misbehaving child
/// could emit megabytes before exiting. Keep a bounded prefix in memory while
/// still draining the pipe so the child can never block on a full OS buffer.
const MAX_DRAIN_BYTES: usize = 1024 * 1024;

fn drain_pipe<R: Read + Send + 'static>(pipe: Option<R>) -> thread::JoinHandle<Vec<u8>> {
    thread::spawn(move || {
        let mut buffer = Vec::new();
        if let Some(mut pipe) = pipe {
            let mut chunk = [0u8; 8192];
            loop {
                match pipe.read(&mut chunk) {
                    Ok(0) => break,
                    Ok(read) => {
                        let room = MAX_DRAIN_BYTES.saturating_sub(buffer.len());
                        if room > 0 {
                            let keep = read.min(room);
                            buffer.extend_from_slice(&chunk[..keep]);
                        }
                    }
                    Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
                    Err(_) => break,
                }
            }
        }
        buffer
    })
}

pub(crate) fn run_with_timeout(
    binary: &Path,
    args: &[String],
    timeout: Duration,
) -> Option<Output> {
    let mut child = hidden_command(binary)
        .args(args)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .ok()?;
    // Drain both pipes while the child runs. Waiting first deadlocks when a
    // verbose child fills the OS pipe buffer and blocks before it can exit.
    let stdout = drain_pipe(child.stdout.take());
    let stderr = drain_pipe(child.stderr.take());
    let start = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => {
                if start.elapsed() >= timeout {
                    let _ = child.kill();
                    let _ = child.wait();
                    // Do not join the pipe readers here: a grandchild that
                    // inherited the pipes could keep them open past the kill.
                    return None;
                }
                thread::sleep(Duration::from_millis(50));
            }
            Err(_) => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    };
    let stdout = stdout.join().ok()?;
    let stderr = stderr.join().ok()?;
    Some(Output {
        status,
        stdout,
        stderr,
    })
}

pub fn version_of(binary: &Path, args: &[&str]) -> Option<String> {
    let owned: Vec<String> = args.iter().map(|arg| arg.to_string()).collect();
    let output = run_with_timeout(binary, &owned, Duration::from_secs(5))?;
    let text = String::from_utf8_lossy(&output.stdout);
    let line = text.lines().find(|line| !line.trim().is_empty())?.trim();
    if line.is_empty() {
        return None;
    }
    Some(line.chars().take(180).collect())
}

pub fn build_probe_args(url: &str) -> Vec<String> {
    vec![
        "--ignore-config".to_string(),
        "--no-color".to_string(),
        "--no-warnings".to_string(),
        "--no-playlist".to_string(),
        "--skip-download".to_string(),
        "--print".to_string(),
        "%(extractor)s\t%(id)s\t%(title)s\t%(thumbnail)s\t%(duration_string)s".to_string(),
        "--".to_string(),
        url.to_string(),
    ]
}

pub fn parse_probe_output(stdout: &str) -> Option<ProbeMetadata> {
    for line in stdout.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let mut parts = line.splitn(5, '\t');
        let extractor = parts.next().unwrap_or("").trim().to_string();
        let id = parts.next().unwrap_or("").trim().to_string();
        let title = parts.next().unwrap_or("").trim().to_string();
        let thumbnail = parts.next().unwrap_or("").trim().to_string();
        let duration = parts.next().unwrap_or("").trim().to_string();
        if extractor.is_empty() && id.is_empty() && title.is_empty() {
            continue;
        }
        return Some(ProbeMetadata {
            extractor,
            id,
            title,
            thumbnail,
            duration,
        });
    }
    None
}

pub fn probe_url(binary: &Path, url: &str) -> Option<ProbeMetadata> {
    let args = build_probe_args(url);
    let output = run_with_timeout(binary, &args, Duration::from_secs(15))?;
    parse_probe_output(&String::from_utf8_lossy(&output.stdout))
}

/// One entry of a playlist, resolved with `--flat-playlist` so enumeration is
/// fast and does not download anything.
#[derive(Debug, Clone, PartialEq)]
pub struct PlaylistEntry {
    pub url: String,
    pub title: String,
    pub extractor: String,
    pub video_id: String,
}

pub fn build_flat_playlist_args(url: &str) -> Vec<String> {
    vec![
        "--ignore-config".to_string(),
        "--no-color".to_string(),
        "--no-warnings".to_string(),
        "--flat-playlist".to_string(),
        "--skip-download".to_string(),
        "-J".to_string(),
        "--".to_string(),
        url.to_string(),
    ]
}

/// Enumerates the videos in a playlist URL and returns the playlist title with
/// its entries. Returns empty values when the URL is not a playlist, yt-dlp is
/// missing, or enumeration fails.
///
/// The JSON document is parsed straight from the child's stdout pipe and
/// unknown fields are skipped as they stream past, so a large playlist does not
/// have to fit in the bounded probe buffer (or as a full JSON tree in memory).
pub fn probe_playlist_with_title(binary: &Path, url: &str) -> (String, Vec<PlaylistEntry>) {
    let args = build_flat_playlist_args(url);
    let timeout = Duration::from_secs(45);
    let mut child = match hidden_command(binary)
        .args(&args)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
    {
        Ok(child) => child,
        Err(_) => return (String::new(), Vec::new()),
    };
    let stdout = child.stdout.take();
    let parsed = thread::spawn(move || {
        let Some(stdout) = stdout else {
            return (String::new(), Vec::new());
        };
        let mut reader = std::io::BufReader::new(stdout);
        match parse_flat_playlist_reader(&mut reader) {
            Some(result) => result,
            None => {
                // A malformed document should still let the child finish
                // instead of blocking on a full pipe.
                let mut sink = [0u8; 8192];
                while matches!(reader.read(&mut sink), Ok(read) if read > 0) {}
                (String::new(), Vec::new())
            }
        }
    });
    let stderr = drain_pipe(child.stderr.take());
    let start = Instant::now();
    let status_ok = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status.success(),
            Ok(None) => {
                if start.elapsed() >= timeout {
                    let _ = child.kill();
                    let _ = child.wait();
                    // Do not join the readers: a grandchild that inherited the
                    // pipes could keep them open past the kill.
                    return (String::new(), Vec::new());
                }
                thread::sleep(Duration::from_millis(50));
            }
            Err(_) => {
                let _ = child.kill();
                let _ = child.wait();
                return (String::new(), Vec::new());
            }
        }
    };
    let _ = stderr.join();
    let parsed = parsed.join().unwrap_or_default();
    if status_ok {
        parsed
    } else {
        (String::new(), Vec::new())
    }
}

#[derive(Debug, Default, Deserialize)]
struct RawPlaylistEntry {
    #[serde(rename = "_type", default)]
    kind: Option<String>,
    #[serde(default)]
    webpage_url: Option<String>,
    #[serde(default)]
    url: Option<String>,
    #[serde(default)]
    id: Option<String>,
    #[serde(default)]
    title: Option<String>,
    #[serde(default)]
    extractor_key: Option<String>,
    #[serde(default)]
    extractor: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
struct RawPlaylistDocument {
    #[serde(default)]
    title: Option<String>,
    #[serde(default)]
    entries: Option<Vec<RawPlaylistEntry>>,
}

fn map_flat_playlist(document: RawPlaylistDocument) -> (String, Vec<PlaylistEntry>) {
    let title = document.title.unwrap_or_default().trim().to_string();
    let mut out = Vec::new();
    for entry in document.entries.unwrap_or_default() {
        if entry.kind.as_deref() == Some("playlist") {
            continue;
        }
        let url = entry
            .webpage_url
            .or(entry.url)
            .unwrap_or_default()
            .trim()
            .to_string();
        if !(url.starts_with("http://") || url.starts_with("https://")) {
            continue;
        }
        out.push(PlaylistEntry {
            url,
            title: entry.title.unwrap_or_default(),
            extractor: entry.extractor_key.or(entry.extractor).unwrap_or_default(),
            video_id: entry.id.unwrap_or_default(),
        });
    }
    (title, out)
}

fn parse_flat_playlist_reader<R: Read>(reader: R) -> Option<(String, Vec<PlaylistEntry>)> {
    let document = serde_json::from_reader::<R, RawPlaylistDocument>(reader).ok()?;
    Some(map_flat_playlist(document))
}

#[cfg(test)]
pub fn parse_flat_playlist_document(raw: &str) -> (String, Vec<PlaylistEntry>) {
    match serde_json::from_str::<RawPlaylistDocument>(raw) {
        Ok(document) => map_flat_playlist(document),
        Err(_) => (String::new(), Vec::new()),
    }
}

fn format_duration_secs(seconds: u64) -> String {
    let hours = seconds / 3600;
    let mins = (seconds % 3600) / 60;
    let secs = seconds % 60;
    if hours > 0 {
        format!("{hours}:{mins:02}:{secs:02}")
    } else {
        format!("{mins:02}:{secs:02}")
    }
}

pub fn parse_probe_json_formats(
    raw_json: &str,
) -> Option<(ProbeMetadata, Vec<crate::models::MediaFormatOption>)> {
    let root: serde_json::Value = serde_json::from_str(raw_json).ok()?;
    let extractor = root
        .get("extractor")
        .or_else(|| root.get("extractor_key"))
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    let id = root
        .get("id")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    let title = root
        .get("title")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    let thumbnail = root
        .get("thumbnail")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    let duration = root
        .get("duration_string")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned)
        .or_else(|| {
            root.get("duration")
                .and_then(|v| v.as_f64())
                .map(|secs| format_duration_secs(secs.max(0.0) as u64))
        })
        .unwrap_or_default();

    let mut videos: Vec<crate::models::MediaFormatOption> = Vec::new();
    let mut audios: Vec<crate::models::MediaFormatOption> = Vec::new();

    if let Some(items) = root.get("formats").and_then(|v| v.as_array()) {
        for item in items {
            let Some(format_id) = item.get("format_id").and_then(|v| v.as_str()) else {
                continue;
            };
            if crate::validate::validate_format_id(format_id)
                .map(|v| v.is_empty())
                .unwrap_or(true)
            {
                continue;
            }
            let vcodec = item
                .get("vcodec")
                .and_then(|v| v.as_str())
                .unwrap_or("none")
                .to_string();
            let acodec = item
                .get("acodec")
                .and_then(|v| v.as_str())
                .unwrap_or("none")
                .to_string();
            let ext = item
                .get("ext")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            if ext == "mhtml" || ext == "jpg" || ext == "webp" {
                continue;
            }
            let height = item
                .get("height")
                .and_then(|v| v.as_u64())
                .map(|v| v as u32);
            let tbr_kbps = item
                .get("tbr")
                .or_else(|| item.get("abr"))
                .and_then(|v| v.as_f64())
                .map(|v| v.round() as u32);
            let filesize_bytes = item
                .get("filesize")
                .or_else(|| item.get("filesize_approx"))
                .and_then(|v| v.as_u64());
            let language = item
                .get("language")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .trim()
                .to_string();

            let has_video = vcodec != "none" && !vcodec.is_empty();
            let has_audio = acodec != "none" && !acodec.is_empty();

            if has_video {
                let h = height.unwrap_or(0);
                if h == 0 {
                    continue;
                }
                let kind = if has_audio { "combined" } else { "video" }.to_string();
                let short_codec = vcodec.split('.').next().unwrap_or(&vcodec);
                let label = if let Some(fps) = item.get("fps").and_then(|v| v.as_f64()) {
                    if fps >= 48.0 {
                        format!("{h}p{} · {ext} ({short_codec})", fps.round() as u32)
                    } else {
                        format!("{h}p · {ext} ({short_codec})")
                    }
                } else {
                    format!("{h}p · {ext} ({short_codec})")
                };
                videos.push(crate::models::MediaFormatOption {
                    format_id: format_id.to_string(),
                    label,
                    kind,
                    height: Some(h),
                    ext,
                    vcodec,
                    acodec,
                    tbr_kbps,
                    filesize_bytes,
                    language,
                });
            } else if has_audio {
                let short_codec = acodec.split('.').next().unwrap_or(&acodec);
                let rate = tbr_kbps.map(|k| format!(" {k}kbps")).unwrap_or_default();
                let lang = if language.is_empty() {
                    String::new()
                } else {
                    format!(" [{language}]")
                };
                let label = format!("{ext} ({short_codec}){rate}{lang}");
                audios.push(crate::models::MediaFormatOption {
                    format_id: format_id.to_string(),
                    label,
                    kind: "audio".to_string(),
                    height: None,
                    ext,
                    vcodec,
                    acodec,
                    tbr_kbps,
                    filesize_bytes,
                    language,
                });
            }
        }
    }

    videos.sort_by(|a, b| {
        b.height
            .unwrap_or(0)
            .cmp(&a.height.unwrap_or(0))
            .then_with(|| (b.ext == "mp4").cmp(&(a.ext == "mp4")))
            .then_with(|| b.tbr_kbps.unwrap_or(0).cmp(&a.tbr_kbps.unwrap_or(0)))
    });
    // Keep top 2 codecs/variants per resolution height up to 12 total video choices
    let mut picked_videos = Vec::new();
    let mut height_counts = std::collections::HashMap::<u32, usize>::new();
    for v in videos {
        let h = v.height.unwrap_or(0);
        let count = height_counts.entry(h).or_insert(0);
        if *count < 2 {
            *count += 1;
            picked_videos.push(v);
        }
        if picked_videos.len() >= 12 {
            break;
        }
    }

    audios.sort_by(|a, b| {
        b.tbr_kbps
            .unwrap_or(0)
            .cmp(&a.tbr_kbps.unwrap_or(0))
            .then_with(|| (b.ext == "m4a").cmp(&(a.ext == "m4a")))
    });
    audios.truncate(8);

    picked_videos.extend(audios);

    if extractor.is_empty() && id.is_empty() && title.is_empty() && picked_videos.is_empty() {
        return None;
    }

    Some((
        ProbeMetadata {
            extractor,
            id,
            title,
            thumbnail,
            duration,
        },
        picked_videos,
    ))
}

/// Where the raw info JSON for a URL is kept. The download path reuses it with
/// `--load-info-json`, which skips the extractor round-trip (seconds on sites
/// that run a JavaScript challenge).
pub fn probe_cache_path(app_data_dir: &Path, url: &str) -> PathBuf {
    app_data_dir.join("probe-cache").join(format!(
        "{}.json",
        crate::util::sha256_hex(crate::util::probe_key(url).as_bytes())
    ))
}

pub fn fresh_probe_cache(app_data_dir: &Path, url: &str) -> Option<PathBuf> {
    let path = probe_cache_path(app_data_dir, url);
    let modified = std::fs::metadata(&path).ok()?.modified().ok()?;
    if modified.elapsed().ok()? > PROBE_CACHE_TTL {
        let _ = std::fs::remove_file(&path);
        return None;
    }
    Some(path)
}

fn store_probe_cache(app_data_dir: &Path, url: &str, body: &[u8]) {
    if body.len() < 64 || body.len() > 8 * 1024 * 1024 || !body.starts_with(b"{") {
        return;
    }
    let path = probe_cache_path(app_data_dir, url);
    let Some(dir) = path.parent() else {
        return;
    };
    if std::fs::create_dir_all(dir).is_err() {
        return;
    }
    let temporary = path.with_extension("json.tmp");
    if std::fs::write(&temporary, body).is_err() {
        return;
    }
    let _ = std::fs::rename(&temporary, &path);
    prune_probe_cache(dir);
}

fn prune_probe_cache(dir: &Path) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let now = std::time::SystemTime::now();
    let mut kept: Vec<(std::time::SystemTime, PathBuf)> = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(metadata) = entry.metadata() else {
            continue;
        };
        if !metadata.is_file() {
            continue;
        }
        let modified = metadata.modified().unwrap_or(now);
        if now.duration_since(modified).unwrap_or_default() > PROBE_CACHE_TTL {
            let _ = std::fs::remove_file(&path);
            continue;
        }
        kept.push((modified, path));
    }
    if kept.len() > PROBE_CACHE_MAX_FILES {
        kept.sort_by_key(|(modified, _)| *modified);
        for (_, path) in kept.iter().take(kept.len() - PROBE_CACHE_MAX_FILES) {
            let _ = std::fs::remove_file(path);
        }
    }
}

pub fn probe_url_with_formats(
    binary: &Path,
    app_data_dir: &Path,
    url: &str,
) -> Option<(ProbeMetadata, Vec<crate::models::MediaFormatOption>)> {
    // Reopening the popup on the same page must not pay for another extractor
    // round-trip. The cached JSON is the same data the download will use.
    if let Some(cache) = fresh_probe_cache(app_data_dir, url) {
        if let Ok(bytes) = std::fs::read(&cache) {
            if let Some(parsed) = parse_probe_json_formats(&String::from_utf8_lossy(&bytes)) {
                return Some(parsed);
            }
            let _ = std::fs::remove_file(&cache);
        }
    }
    let mut args = vec![
        "--ignore-config".to_string(),
        "--no-color".to_string(),
        "--no-warnings".to_string(),
        "--no-playlist".to_string(),
        "--dump-single-json".to_string(),
    ];
    if let Some(deno) = resolve_deno(app_data_dir) {
        args.push("--js-runtimes".to_string());
        args.push(format!("deno:{}", deno.to_string_lossy()));
    }
    args.push("--".to_string());
    args.push(url.to_string());

    if let Some(output) = run_with_timeout(binary, &args, Duration::from_secs(20)) {
        if output.status.success() {
            if let Some(parsed) = parse_probe_json_formats(&String::from_utf8_lossy(&output.stdout))
            {
                store_probe_cache(app_data_dir, url, &output.stdout);
                return Some(parsed);
            }
        }
    }
    probe_url(binary, url).map(|meta| (meta, Vec::new()))
}

pub fn parse_metadata_line(line: &str) -> Option<ProbeMetadata> {
    let rest = line.trim().strip_prefix("ZYLRAMETA:")?;
    // The download marker appends `%(thumbnail)s` as a fourth field. Old
    // three-field lines (and titles containing tabs) still parse: the last
    // field is only the thumbnail when it looks like a URL, and yt-dlp's "NA"
    // placeholder for a missing thumbnail is dropped.
    let (head, thumbnail) = if rest.matches('\t').count() >= 3 {
        match rest.rsplit_once('\t') {
            Some((head, tail))
                if tail.trim().starts_with("https://") || tail.trim().starts_with("http://") =>
            {
                (head, tail.trim().to_string())
            }
            Some((head, _)) if !head.is_empty() => (head, String::new()),
            _ => (rest, String::new()),
        }
    } else {
        (rest, String::new())
    };
    let mut parts = head.splitn(3, '\t');
    let extractor = parts.next().unwrap_or("").trim().to_string();
    let id = parts.next().unwrap_or("").trim().to_string();
    let title = parts.next().unwrap_or("").trim().to_string();
    if extractor.is_empty() && id.is_empty() && title.is_empty() {
        return None;
    }
    Some(ProbeMetadata {
        extractor,
        id,
        title,
        thumbnail,
        duration: String::new(),
    })
}

pub fn parse_destination_line(line: &str) -> Option<String> {
    let rest = line.trim().strip_prefix("[download]")?.trim_start();
    if let Some(path) = rest.strip_prefix("Destination:") {
        let path = path.trim();
        if !path.is_empty() {
            return Some(path.to_string());
        }
    }
    if let Some(path) = rest.strip_suffix("has already been downloaded") {
        let path = path.trim();
        if !path.is_empty() {
            return Some(path.to_string());
        }
    }
    None
}

pub fn parse_file_line(line: &str) -> Option<String> {
    let rest = line.trim().strip_prefix("ZYLRAFILE:")?.trim();
    if rest.is_empty() {
        None
    } else {
        Some(rest.to_string())
    }
}

/// Final media path reported by a yt-dlp post-processor. When a later
/// post-processing step fails (for example cover embedding without ffprobe)
/// yt-dlp never prints `after_move:ZYLRAFILE`, but the merged or extracted file
/// is already on disk and must be kept instead of re-downloaded.
pub fn parse_postprocess_file_line(line: &str) -> Option<String> {
    let trimmed = line.trim();
    if let Some(rest) = trimmed.strip_prefix("[Merger] Merging formats into \"") {
        if let Some(path) = rest.strip_suffix('"').map(str::trim) {
            if !path.is_empty() {
                return Some(path.to_string());
            }
        }
    }
    for marker in [
        "[ExtractAudio] Destination: ",
        "[VideoRemuxer] Destination: ",
        "[VideoConvertor] Destination: ",
    ] {
        if let Some(path) = trimmed.strip_prefix(marker).map(str::trim) {
            if !path.is_empty() {
                return Some(path.to_string());
            }
        }
    }
    None
}

pub const PROGRESS_TEMPLATE: &str = "download:ZYLRAPROG:%(progress._percent_str)s|%(progress._speed_str)s|%(progress._eta_str)s|%(progress.fragment_index)s|%(progress.fragment_count)s|%(progress.downloaded_bytes)s|%(progress.total_bytes)s|%(progress.total_bytes_estimate)s|%(progress.status)s|%(info.format_id)s";

/// Printed once per item right before the first byte. Up to four requested
/// streams cover video+audio merges (presets and explicit format picks); the
/// final three fields describe a single-format download.
pub const PLAN_TEMPLATE: &str = "before_dl:ZYLRAPLAN:%(requested_formats.0.format_id)s|%(requested_formats.0.filesize)s|%(requested_formats.0.filesize_approx)s|%(requested_formats.1.format_id)s|%(requested_formats.1.filesize)s|%(requested_formats.1.filesize_approx)s|%(requested_formats.2.format_id)s|%(requested_formats.2.filesize)s|%(requested_formats.2.filesize_approx)s|%(requested_formats.3.format_id)s|%(requested_formats.3.filesize)s|%(requested_formats.3.filesize_approx)s|%(format_id)s|%(filesize)s|%(filesize_approx)s";

pub fn parse_plan_line(line: &str) -> Option<DownloadPlan> {
    let trimmed = line.trim();
    let trimmed = trimmed
        .strip_prefix("[download]")
        .map(str::trim_start)
        .unwrap_or(trimmed);
    let rest = trimmed.strip_prefix("ZYLRAPLAN:")?;
    let parts: Vec<&str> = rest.split('|').collect();
    if parts.len() < 3 {
        return None;
    }
    let mut streams = Vec::new();
    let requested_fields = parts.len() - 3;
    let requested_count = requested_fields / 3;
    for index in 0..requested_count {
        let base = index * 3;
        let Some(format_id) = clean_progress_field(parts[base]) else {
            continue;
        };
        let exact = parse_optional_bytes(parts[base + 1]);
        let approximate = parse_optional_bytes(parts[base + 2]);
        let (total_bytes, total_exact) = match exact {
            Some(bytes) => (Some(bytes), true),
            None => (approximate, false),
        };
        streams.push(PlanStream {
            format_id,
            total_bytes,
            total_exact,
        });
    }
    let top = &parts[parts.len() - 3..];
    let top_format = clean_progress_field(top[0]);
    let top_exact = parse_optional_bytes(top[1]);
    let top_approx = parse_optional_bytes(top[2]);
    let (top_size, top_size_exact) = match top_exact {
        Some(bytes) => (Some(bytes), true),
        None => (top_approx, false),
    };
    if streams.is_empty() {
        if let Some(format_id) = top_format {
            streams.push(PlanStream {
                format_id,
                total_bytes: top_size,
                total_exact: top_size_exact,
            });
        }
    }
    if streams.is_empty() {
        return None;
    }
    let total_bytes = if streams.iter().all(|stream| stream.total_bytes.is_some()) {
        Some(
            streams
                .iter()
                .filter_map(|stream| stream.total_bytes)
                .sum::<u64>(),
        )
    } else {
        top_size
    };
    Some(DownloadPlan {
        streams,
        total_bytes,
    })
}

fn clean_progress_field(raw: &str) -> Option<String> {
    let value = raw.trim();
    if value.is_empty()
        || value.eq_ignore_ascii_case("na")
        || value.eq_ignore_ascii_case("n/a")
        || value.eq_ignore_ascii_case("none")
        || value.to_ascii_lowercase().starts_with("unknown")
    {
        None
    } else {
        Some(value.to_string())
    }
}

pub fn parse_speed_bps(raw: &str) -> u64 {
    let compact: String = raw.chars().filter(|ch| !ch.is_whitespace()).collect();
    if compact.is_empty() {
        return 0;
    }
    let split_at = compact
        .find(|ch: char| ch.is_ascii_alphabetic())
        .unwrap_or(compact.len());
    let (number, unit) = compact.split_at(split_at);
    let Ok(value) = number.trim_end_matches('/').parse::<f64>() else {
        return 0;
    };
    let multiplier: f64 = match unit.trim_end_matches("/s").to_ascii_uppercase().as_str() {
        "B" | "" => 1.0,
        "K" | "KB" => 1_000.0,
        "KIB" => 1024.0,
        "M" | "MB" => 1_000_000.0,
        "MIB" => 1024.0 * 1024.0,
        "G" | "GB" => 1_000_000_000.0,
        "GIB" => 1024.0 * 1024.0 * 1024.0,
        "T" | "TB" => 1_000_000_000_000.0,
        "TIB" => 1024.0 * 1024.0 * 1024.0 * 1024.0,
        _ => 1.0,
    };
    if !value.is_finite() || value <= 0.0 {
        return 0;
    }
    (value * multiplier) as u64
}

pub fn parse_progress_marker(line: &str) -> Option<ProgressUpdate> {
    let trimmed = line.trim();
    let trimmed = trimmed
        .strip_prefix("[download]")
        .map(str::trim_start)
        .unwrap_or(trimmed);
    let rest = trimmed.strip_prefix("ZYLRAPROG:")?;
    let mut parts = rest.split('|');
    let percent = parts
        .next()?
        .trim()
        .trim_end_matches('%')
        .trim()
        .parse::<f64>()
        .ok()?;
    if !percent.is_finite() {
        return None;
    }
    let speed = clean_progress_field(parts.next().unwrap_or(""));
    let eta = clean_progress_field(parts.next().unwrap_or(""));
    let fragment_index = parts
        .next()
        .and_then(|value| value.trim().parse::<u32>().ok());
    let fragment_count = parts
        .next()
        .and_then(|value| value.trim().parse::<u32>().ok());
    let speed_bps = speed.as_deref().map(parse_speed_bps).unwrap_or(0);
    let downloaded_bytes = parse_optional_bytes(parts.next().unwrap_or(""));
    let total_bytes = parse_optional_bytes(parts.next().unwrap_or(""));
    let total_bytes_estimate = parse_optional_bytes(parts.next().unwrap_or(""));
    let status =
        clean_progress_field(parts.next().unwrap_or("")).map(|value| value.to_ascii_lowercase());
    let format_id = clean_progress_field(parts.next().unwrap_or(""));
    Some(ProgressUpdate {
        percent: percent.clamp(0.0, 100.0),
        speed,
        eta,
        fragment_index,
        fragment_count,
        speed_bps,
        downloaded_bytes,
        total_bytes,
        total_bytes_estimate,
        format_id,
        status,
    })
}

fn parse_optional_bytes(raw: &str) -> Option<u64> {
    let value = raw.trim();
    if value.is_empty() {
        return None;
    }
    let parsed = value.parse::<f64>().ok()?;
    if !parsed.is_finite() || parsed <= 0.0 {
        return None;
    }
    Some(parsed as u64)
}

pub fn parse_progress_line(line: &str) -> Option<ProgressUpdate> {
    let rest = line.trim_start().strip_prefix("[download]")?.trim_start();
    let tokens: Vec<&str> = rest.split_whitespace().collect();
    let percent_token = tokens.iter().find(|token| token.ends_with('%'))?;
    let percent: f64 = percent_token.trim_end_matches('%').parse().ok()?;
    if !percent.is_finite() {
        return None;
    }

    let mut speed = None;
    if let Some(position) = tokens.iter().position(|token| *token == "at") {
        if let Some(next) = tokens.get(position + 1) {
            if !next.eq_ignore_ascii_case("unknown")
                && !next.eq_ignore_ascii_case("eta")
                && !next.starts_with('(')
            {
                speed = Some((*next).to_string());
            }
        }
    }

    let mut eta = None;
    if let Some(position) = tokens.iter().position(|token| *token == "ETA") {
        if let Some(next) = tokens.get(position + 1) {
            if !next.eq_ignore_ascii_case("unknown") && !next.starts_with('(') {
                eta = Some((*next).to_string());
            }
        }
    }

    let mut fragment_index = None;
    let mut fragment_count = None;
    if let Some(position) = tokens.iter().position(|token| *token == "(frag") {
        if let Some(pair) = tokens.get(position + 1) {
            let pair = pair.trim_end_matches(')');
            let mut parts = pair.split('/');
            if let (Some(index), Some(count)) = (parts.next(), parts.next()) {
                if let (Ok(index), Ok(count)) = (index.parse::<u32>(), count.parse::<u32>()) {
                    fragment_index = Some(index);
                    fragment_count = Some(count);
                }
            }
        }
    }

    let speed_bps = speed.as_deref().map(parse_speed_bps).unwrap_or(0);
    Some(ProgressUpdate {
        percent: percent.clamp(0.0, 100.0),
        speed,
        eta,
        fragment_index,
        fragment_count,
        speed_bps,
        downloaded_bytes: None,
        total_bytes: None,
        total_bytes_estimate: None,
        format_id: None,
        status: None,
    })
}

#[cfg(test)]
pub fn build_download_args(item: &QueueRow, output_path: &Path) -> Result<Vec<String>, String> {
    build_download_args_with_tools(item, output_path, None)
}

#[cfg(test)]
pub fn build_download_args_with_tools(
    item: &QueueRow,
    output_path: &Path,
    app_data_dir: Option<&Path>,
) -> Result<Vec<String>, String> {
    build_download_args_with_context(item, output_path, app_data_dir, None, None, "")
}

/// Builds yt-dlp download arguments, optionally attaching request context
/// captured from the browser extension. Browser-cookie integration is only
/// allowed for manually pasted links, which have no captured request context.
pub fn build_download_args_with_context(
    item: &QueueRow,
    output_path: &Path,
    app_data_dir: Option<&Path>,
    context: Option<&crate::models::RequestContext>,
    cookies_file: Option<&Path>,
    cookies_from_browser: &str,
) -> Result<Vec<String>, String> {
    let mut args: Vec<String> = vec![
        "--ignore-config".to_string(),
        "--no-color".to_string(),
        "--newline".to_string(),
        "--progress-template".to_string(),
        PROGRESS_TEMPLATE.to_string(),
        "--no-quiet".to_string(),
        "--progress".to_string(),
        "--continue".to_string(),
        "--windows-filenames".to_string(),
        "--trim-filenames".to_string(),
        "180".to_string(),
        "--retries".to_string(),
        "10".to_string(),
        "--fragment-retries".to_string(),
        "10".to_string(),
        // yt-dlp reads in 1 KiB blocks by default, which caps throughput on
        // high-latency links. 1 MiB costs nothing and keeps the pipe full.
        "--buffer-size".to_string(),
        "1M".to_string(),
        "--socket-timeout".to_string(),
        "15".to_string(),
        // Abort and retry a format that the host is throttling instead of
        // crawling along at a few KB/s.
        "--throttled-rate".to_string(),
        "100K".to_string(),
        "--concurrent-fragments".to_string(),
        item.concurrent_fragments.to_string(),
        "--print".to_string(),
        "before_dl:ZYLRAMETA:%(extractor)s\t%(id)s\t%(title)s\t%(thumbnail)s".to_string(),
        "--print".to_string(),
        PLAN_TEMPLATE.to_string(),
        "--print".to_string(),
        "after_move:ZYLRAFILE:%(filepath)s".to_string(),
        "--no-simulate".to_string(),
        // The probe already resolved the formats; skip the extra availability
        // round-trip before the first byte.
        "--no-check-formats".to_string(),
    ];

    if let Some(dir) = app_data_dir {
        if let Some(ffmpeg) = resolve_ffmpeg(dir) {
            args.push("--ffmpeg-location".to_string());
            args.push(ffmpeg.to_string_lossy().into_owned());
        }
        if let Some(deno) = resolve_deno(dir) {
            args.push("--js-runtimes".to_string());
            args.push(format!("deno:{}", deno.to_string_lossy()));
        }
    }

    let video_fmt = item.video_format_id.trim();
    let audio_fmt = item.audio_format_id.trim();
    let is_audio_extract = matches!(
        audio_fmt.to_ascii_lowercase().as_str(),
        "mp3" | "m4a" | "opus" | "flac" | "wav"
    );
    let download_mode = item.download_mode.trim().to_ascii_lowercase();
    let mute = download_mode == "mute";
    let force_audio = download_mode == "audio";
    let explicit_video = !video_fmt.is_empty() && video_fmt != "audio_only";
    let mut audio_target: Option<String> = None;

    if explicit_video && !force_audio {
        args.push("-f".to_string());
        let selector = if mute {
            // A muted download needs no companion audio stream; if the chosen
            // video stream disappears, fall back to the best single format and
            // strip its audio afterwards.
            format!("{video_fmt}/b")
        } else if !audio_fmt.is_empty() && !is_audio_extract {
            // Never fall back to the video-only stream alone: that yields a
            // silent file. The fallback pairs the chosen video with the best
            // audio stream before trying the best combined format.
            format!("{video_fmt}+{audio_fmt}/{video_fmt}+ba/b")
        } else {
            format!("{video_fmt}+ba/b")
        };
        args.push(selector);
    } else if !mute && (force_audio || video_fmt == "audio_only" || is_audio_extract) {
        let target = if is_audio_extract {
            audio_fmt.to_ascii_lowercase()
        } else {
            "mp3".to_string()
        };
        args.push("-f".to_string());
        if !audio_fmt.is_empty() && !is_audio_extract {
            args.push(format!("{audio_fmt}/ba/b"));
        } else {
            args.push("ba/b".to_string());
        }
        args.push("-x".to_string());
        args.push("--audio-format".to_string());
        args.push(target.clone());
        args.push("--audio-quality".to_string());
        args.push("0".to_string());
        audio_target = Some(target);
    } else {
        let preset = if mute && matches!(item.preset.as_str(), "audio" | "audio_mp3" | "audio_flac")
        {
            "best"
        } else {
            item.preset.as_str()
        };
        match preset {
            "best" => {
                let selector = if mute {
                    "bv*/b".to_string()
                } else if !audio_fmt.is_empty() {
                    format!("bv*+{audio_fmt}/bv*+ba/b")
                } else {
                    "bv*+ba/b".to_string()
                };
                args.push("-f".to_string());
                args.push(selector);
            }
            "audio" | "audio_mp3" => {
                let selector = if !audio_fmt.is_empty() {
                    format!("{audio_fmt}/ba/b")
                } else {
                    "ba/b".to_string()
                };
                args.push("-f".to_string());
                args.push(selector);
                args.push("-x".to_string());
                args.push("--audio-format".to_string());
                args.push("mp3".to_string());
                args.push("--audio-quality".to_string());
                args.push("0".to_string());
                audio_target = Some("mp3".to_string());
            }
            "audio_flac" => {
                let selector = if !audio_fmt.is_empty() {
                    format!("{audio_fmt}/ba/b")
                } else {
                    "ba/b".to_string()
                };
                args.push("-f".to_string());
                args.push(selector);
                args.push("-x".to_string());
                args.push("--audio-format".to_string());
                args.push("flac".to_string());
                audio_target = Some("flac".to_string());
            }
            "360p" | "480p" | "720p" | "1080p" | "1440p" | "4k" => {
                let height = match preset {
                    "360p" => "360",
                    "480p" => "480",
                    "720p" => "720",
                    "1080p" => "1080",
                    "1440p" => "1440",
                    _ => "2160",
                };
                let selector = if mute {
                    format!("bv*[height<={height}]/b[height<={height}]/b")
                } else if !audio_fmt.is_empty() {
                    format!("bv*[height<={height}]+{audio_fmt}/bv*[height<={height}]+ba/b[height<={height}]/b")
                } else {
                    format!("bv*[height<={height}]+ba/b[height<={height}]/b")
                };
                args.push("-f".to_string());
                args.push(selector);
            }
            other => return Err(format!("unknown preset: {other}")),
        }
    }

    let audio_output = audio_target.is_some();
    let video_codec = item.video_codec.trim().to_ascii_lowercase();
    let video_container = item.video_container.trim().to_ascii_lowercase();
    let container = if audio_output {
        "auto"
    } else {
        video_container.as_str()
    };
    if !audio_output && !explicit_video {
        let sort = match video_codec.as_str() {
            "h264" | "avc" => Some("vcodec:h264"),
            "av1" | "av01" => Some("vcodec:av01"),
            _ if container == "webm" => Some("vcodec:vp9"),
            _ => None,
        };
        if let Some(sort) = sort {
            args.push("-S".to_string());
            args.push(sort.to_string());
        }
    }
    if !audio_output && container != "auto" {
        args.push("--merge-output-format".to_string());
        args.push(container.to_string());
        args.push("--remux-video".to_string());
        args.push(container.to_string());
    }
    if item.embed_metadata {
        args.push("--embed-metadata".to_string());
    }
    let cover_allowed = if audio_output {
        matches!(audio_target.as_deref(), Some("mp3") | Some("m4a"))
    } else {
        container != "webm"
    };
    if item.embed_thumbnail && cover_allowed && ffprobe_available(app_data_dir) {
        args.push("--embed-thumbnail".to_string());
        args.push("--convert-thumbnails".to_string());
        args.push("jpg".to_string());
    }

    if item.allow_playlist {
        args.push("--yes-playlist".to_string());
    } else {
        args.push("--no-playlist".to_string());
    }

    if item.download_subtitles {
        args.push("--write-subs".to_string());
        args.push("--embed-subs".to_string());
        if !item.subtitle_langs.trim().is_empty() {
            let langs: String = item
                .subtitle_langs
                .split(',')
                .map(str::trim)
                .filter(|value| {
                    !value.is_empty()
                        && value.len() <= 16
                        && value
                            .chars()
                            .all(|ch| ch.is_ascii_alphanumeric() || ch == '-' || ch == '_')
                })
                .collect::<Vec<_>>()
                .join(",");
            if !langs.is_empty() {
                args.push("--sub-langs".to_string());
                args.push(langs);
            }
        }
    }

    if item.sponsorblock_enabled {
        let flag = if item.sponsorblock_mode == "remove" {
            "--sponsorblock-remove"
        } else {
            "--sponsorblock-mark"
        };
        args.push(flag.to_string());
        args.push(item.sponsorblock_categories.clone());
    }

    if let Some(section) = build_download_section(&item.trim_start, &item.trim_end)? {
        args.push("--download-sections".to_string());
        args.push(section);
    }

    if !item.proxy.is_empty() {
        args.push("--proxy".to_string());
        args.push(item.proxy.clone());
    }

    if !item.rate_limit.is_empty() {
        args.push("--limit-rate".to_string());
        args.push(item.rate_limit.clone());
    }

    if let Some(ctx) = context {
        // The Cookie header is never passed on the command line; the caller
        // converts it into a short-lived --cookies jar with write_temp_cookies.
        let _ = &ctx.cookie;
        if has_header_control_chars(&ctx.referrer) {
            return Err("captured referrer contains control characters".to_string());
        }
        if has_header_control_chars(&ctx.user_agent) {
            return Err("captured user agent contains control characters".to_string());
        }
        let referrer = ctx.referrer.trim();
        let user_agent = ctx.user_agent.trim();
        if !referrer.is_empty() {
            args.push("--referer".to_string());
            args.push(referrer.to_string());
        }
        if !user_agent.is_empty() {
            args.push("--user-agent".to_string());
            args.push(user_agent.to_string());
        }
    } else {
        let browser = crate::validate::validate_cookies_from_browser(cookies_from_browser)?;
        if !browser.is_empty() {
            args.push("--cookies-from-browser".to_string());
            args.push(browser);
        }
    }
    if let Some(path) = cookies_file {
        args.push("--cookies".to_string());
        args.push(path.to_string_lossy().into_owned());
    }

    args.push("-o".to_string());
    args.push(output_path.to_string_lossy().into_owned());
    args.push("--".to_string());
    args.push(item.url.clone());
    Ok(args)
}

fn has_header_control_chars(value: &str) -> bool {
    value.chars().any(char::is_control)
}

/// RAII guard for a short-lived Netscape cookie jar. The file is removed on
/// drop so captured credentials never persist on disk.
#[allow(dead_code)]
pub struct TempCookieFile {
    path: PathBuf,
}

#[allow(dead_code)]
impl TempCookieFile {
    pub fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for TempCookieFile {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
    }
}

#[allow(dead_code)]
fn valid_cookie_name(name: &str) -> bool {
    !name.is_empty()
        && name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-' | b'.'))
}

#[allow(dead_code)]
fn valid_cookie_value(value: &str) -> bool {
    value
        .bytes()
        .all(|byte| (0x20..=0x7e).contains(&byte) && byte != b';')
}

/// Converts a `name=value; name2=value2` Cookie header into a Netscape cookie
/// jar for one URL host, writes it 0600 and deletes it on drop.
#[allow(dead_code)]
pub fn write_temp_cookies(
    app_data_dir: &Path,
    url: &str,
    cookie_header: &str,
) -> Result<TempCookieFile, String> {
    let parsed = url::Url::parse(url.trim())
        .map_err(|_| "cannot write cookies for an invalid URL".to_string())?;
    let scheme = parsed.scheme().to_ascii_lowercase();
    if scheme != "http" && scheme != "https" {
        return Err("cookies can only be written for http or https URLs".to_string());
    }
    let host = parsed
        .host_str()
        .filter(|host| !host.is_empty())
        .ok_or_else(|| "cookie URL has no host".to_string())?;
    let is_ip = host.parse::<std::net::IpAddr>().is_ok();
    let domain = if is_ip {
        host.to_string()
    } else {
        format!(".{}", host.trim_start_matches('.'))
    };
    let subdomains = if is_ip { "FALSE" } else { "TRUE" };
    let secure = if scheme == "https" { "TRUE" } else { "FALSE" };

    let header = "# Netscape HTTP Cookie File\n";
    let mut lines = String::from(header);
    for pair in cookie_header.split(';') {
        let Some((name, value)) = pair.split_once('=') else {
            continue;
        };
        let name = name.trim_matches(' ');
        let value = value.trim_matches(' ');
        if !valid_cookie_name(name) || !valid_cookie_value(value) {
            continue;
        }
        lines.push_str(&format!(
            "{domain}\t{subdomains}\t/\t{secure}\t0\t{name}\t{value}\n"
        ));
    }
    if lines.len() == header.len() {
        return Err("cookie header contains no valid cookies".to_string());
    }

    let tmp_dir = app_data_dir.join("tmp");
    std::fs::create_dir_all(&tmp_dir)
        .map_err(|error| format!("cannot create temporary cookie folder: {error}"))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&tmp_dir, std::fs::Permissions::from_mode(0o700));
    }

    let pid = std::process::id();
    let mut nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_nanos())
        .unwrap_or(0);
    loop {
        let path = tmp_dir.join(format!("cookies-{pid}-{nonce}.txt"));
        #[allow(unused_mut)]
        let mut options = std::fs::OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        match options.open(&path) {
            Ok(mut file) => {
                use std::io::Write;
                if let Err(error) = file.write_all(lines.as_bytes()).and_then(|()| file.flush()) {
                    let _ = std::fs::remove_file(&path);
                    return Err(format!("cannot write temporary cookie file: {error}"));
                }
                return Ok(TempCookieFile { path });
            }
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {
                nonce = nonce.wrapping_add(1);
                continue;
            }
            Err(error) => {
                return Err(format!("cannot create temporary cookie file: {error}"));
            }
        }
    }
}

#[cfg(test)]
mod tests {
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
            parse_progress_marker("[download] ZYLRAPROG:  0.0%| Unknown B/s|Unknown|NA|NA")
                .unwrap();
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
        let parsed = parse_progress_line(
            "[download]  45.3% of ~ 10.00MiB at 1.20MiB/s ETA 00:12 (frag 3/20)",
        )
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
            parse_progress_line("[download]   0.0% of 1.23GiB at Unknown speed ETA Unknown")
                .unwrap();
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
        let first = aggregator
            .push(parse_progress_marker("ZYLRAPROG: 42.5%| 3.20MiB/s|00:07|4|30").unwrap());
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
        let worker = thread::spawn(move || {
            strip_audio_tracked(&app_data, &media, Some(&handle_children), 77)
        });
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
        let args = build_download_args_with_tools(&item, Path::new("/tmp/out.%(ext)s"), Some(&dir))
            .unwrap();
        assert!(!args.contains(&"--embed-thumbnail".to_string()));

        let ffprobe = bin.join("ffprobe");
        std::fs::write(&ffprobe, b"#!/bin/sh\n").unwrap();
        std::fs::set_permissions(&ffprobe, std::fs::Permissions::from_mode(0o755)).unwrap();
        assert!(ffprobe_available(Some(&dir)));
        let args = build_download_args_with_tools(&item, Path::new("/tmp/out.%(ext)s"), Some(&dir))
            .unwrap();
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
        let dir =
            std::env::temp_dir().join(format!("zylra-cookie-jar-{}-{nanos}", std::process::id()));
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
}
