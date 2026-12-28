//! Authenticated loopback HTTP range streaming + optional FFmpeg remux helper
//! for Zylra's built-in Rust media player.

use std::collections::{BTreeMap, HashMap};
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, Instant};

use tokio::fs::File;
use tokio::io::{AsyncReadExt, AsyncSeekExt, AsyncWriteExt};
use tokio::net::TcpStream;

use crate::ext_bridge::token_matches;
use crate::models::SubtitleTrack;
use crate::ytdlp;
use crate::{AppState, ChildHandle};

/// Remuxed copies are reproducible, so the cache is capped and evicted oldest-first.
pub const PLAYBACK_CACHE_LIMIT_BYTES: u64 = 512 * 1024 * 1024;
/// A conversion can be long, but a process that stops reporting progress for this
/// long is treated as stuck and killed.
const REMUX_STALL_TIMEOUT: Duration = Duration::from_secs(120);
/// ffprobe only reads local headers; a probe that runs longer is treated as stuck.
const PROBE_TIMEOUT: Duration = Duration::from_secs(15);
/// Working files older than this were left behind by a crash and are swept.
const STALE_REMUX_TEMP_AGE: Duration = Duration::from_secs(60 * 60);
const STREAM_BUFFER_BYTES: usize = 256 * 1024;
const MAX_SUBTITLE_BYTES: u64 = 1024 * 1024;
const MAX_SUBTITLE_TRACKS: usize = 8;

pub fn mime_for_path(path: &Path) -> (&'static str, bool) {
    let ext = path
        .extension()
        .and_then(|value| value.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    match ext.as_str() {
        "mp4" | "m4v" => ("video/mp4", false),
        "webm" => ("video/webm", false),
        "mov" => ("video/quicktime", false),
        "mkv" => ("video/x-matroska", false),
        "avi" => ("video/x-msvideo", false),
        "flv" => ("video/x-flv", false),
        "ts" => ("video/mp2t", false),
        "wmv" => ("video/x-ms-wmv", false),
        "mp3" => ("audio/mpeg", true),
        "m4a" | "m4b" => ("audio/mp4", true),
        "aac" => ("audio/aac", true),
        "ogg" | "oga" => ("audio/ogg", true),
        "opus" => ("audio/opus", true),
        "flac" => ("audio/flac", true),
        "wav" => ("audio/wav", true),
        _ => ("application/octet-stream", false),
    }
}

pub fn is_playable_extension(path: &Path) -> bool {
    let ext = path
        .extension()
        .and_then(|value| value.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    matches!(
        ext.as_str(),
        "mp4"
            | "m4v"
            | "webm"
            | "mov"
            | "mkv"
            | "avi"
            | "flv"
            | "wmv"
            | "ts"
            | "mp3"
            | "m4a"
            | "m4b"
            | "aac"
            | "ogg"
            | "opus"
            | "flac"
            | "wav"
    )
}

pub fn needs_remux(path: &Path) -> bool {
    let ext = path
        .extension()
        .and_then(|value| value.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    matches!(ext.as_str(), "mkv" | "avi" | "flv" | "ts" | "wmv")
}

pub fn remux_cache_path(app_data_dir: &Path, kind: &str, id: i64) -> PathBuf {
    app_data_dir
        .join("playback-cache")
        .join(format!("{kind}-{id}.mp4"))
}

/// Per-attempt working file. It keeps the `.mp4` suffix so ffmpeg selects the
/// MP4 muxer, and the unique suffix keeps a cancelled run from deleting the
/// temp file of an immediate retry for the same item.
fn temp_cache_path(cached: &Path) -> PathBuf {
    static ATTEMPT: AtomicU64 = AtomicU64::new(0);
    let attempt = ATTEMPT.fetch_add(1, Ordering::Relaxed);
    let name = cached
        .file_name()
        .and_then(|value| value.to_str())
        .unwrap_or("media.mp4");
    cached.with_file_name(format!("{name}.part-{}-{attempt}.mp4", std::process::id()))
}

/// Final cache files are named `queue-<id>.mp4` or `history-<id>.mp4`; anything
/// with `.part-` is an in-progress conversion and is never evicted.
fn is_final_cache_file(path: &Path) -> bool {
    let Some(name) = path.file_name().and_then(|value| value.to_str()) else {
        return false;
    };
    if !name.ends_with(".mp4") || name.contains(".part-") {
        return false;
    }
    ["queue-", "history-"].iter().any(|prefix| {
        name.strip_prefix(prefix)
            .map(|rest| {
                let stem = rest.trim_end_matches(".mp4");
                !stem.is_empty() && stem.chars().all(|ch| ch.is_ascii_digit())
            })
            .unwrap_or(false)
    })
}

/// Native playback ceiling for high-resolution sources (1080p, or 720p on
/// low-core machines).
const MAX_PLAYBACK_HEIGHT: u32 = 1080;
const LOW_CORE_PLAYBACK_HEIGHT: u32 = 720;
const LOW_CORE_THRESHOLD: usize = 4;

/// Codec and dimensions of the first video stream, read in one ffprobe call.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct VideoProbe {
    codec: Option<String>,
    #[allow(dead_code)]
    width: Option<u32>,
    height: Option<u32>,
}

#[derive(Debug, Clone, PartialEq)]
struct RemuxPlan {
    has_video: bool,
    copy_video: bool,
    has_audio: bool,
    copy_audio: bool,
    aac_adtstoasc: bool,
    /// Height cap applied by the scale filter when video is transcoded.
    height_cap: u32,
}

impl RemuxPlan {
    /// Fallback when ffprobe is not available: keep the previous behaviour of
    /// copying the video and re-encoding audio to AAC.
    fn legacy() -> Self {
        Self {
            has_video: true,
            copy_video: true,
            has_audio: true,
            copy_audio: false,
            aac_adtstoasc: false,
            height_cap: MAX_PLAYBACK_HEIGHT,
        }
    }
}

/// Height the webview should decode at. Sources at or below 1080p keep their
/// native height; taller sources are capped at 1080p, or 720p on low-core
/// machines (four or fewer logical cores).
fn playback_cap(height: u32, cores: usize) -> u32 {
    let ceiling = if cores <= LOW_CORE_THRESHOLD {
        LOW_CORE_PLAYBACK_HEIGHT
    } else {
        MAX_PLAYBACK_HEIGHT
    };
    if height == 0 || height > MAX_PLAYBACK_HEIGHT {
        ceiling
    } else {
        height
    }
}

fn available_cores() -> usize {
    std::thread::available_parallelism()
        .map(|value| value.get())
        .unwrap_or(1)
}

fn exceeds_playback_cap(video: &VideoProbe, cores: usize) -> bool {
    video.codec.is_some()
        && video
            .height
            .is_some_and(|height| height > playback_cap(height, cores))
}

/// True when a video already in a web container still needs an adaptive copy:
/// its codec is not H.264, or its height is above the playback cap (for
/// example 4K H.264 in an `.mp4`).
fn needs_adaptive_prepare(video: &VideoProbe, cores: usize) -> bool {
    match video.codec.as_deref() {
        None => false,
        Some("h264") => exceeds_playback_cap(video, cores),
        Some(_) => true,
    }
}

fn plan_remux(video_codec: Option<&str>, audio_codec: Option<&str>, extension: &str) -> RemuxPlan {
    let has_video = video_codec.is_some();
    let has_audio = audio_codec.is_some();
    // H.264 plays everywhere the webview goes; other codecs (HEVC, VP9, AV1,
    // MPEG-4, WMV) are not decodable in every WebView, so transcode them once
    // into H.264 instead of handing the webview an unplayable file.
    let copy_video = matches!(video_codec, Some("h264"));
    let copy_audio = matches!(audio_codec, Some("aac"));
    RemuxPlan {
        has_video,
        copy_video,
        has_audio,
        copy_audio,
        aac_adtstoasc: copy_audio && extension == "ts",
        height_cap: MAX_PLAYBACK_HEIGHT,
    }
}

/// Full preparation plan: like [`plan_remux`] for codecs, plus adaptive video
/// transcoding when the source is taller than the playback cap. A 4K H.264
/// file is re-encoded (and downscaled) once instead of being copied and
/// decoded at full resolution by the webview.
fn plan_remux_for(
    video_codec: Option<&str>,
    audio_codec: Option<&str>,
    extension: &str,
    height: Option<u32>,
    cores: usize,
) -> RemuxPlan {
    let cap = playback_cap(height.unwrap_or(0), cores);
    let over_cap = video_codec.is_some() && height.is_some_and(|value| value > cap);
    let mut plan = plan_remux(video_codec, audio_codec, extension);
    plan.height_cap = cap;
    if over_cap {
        plan.copy_video = false;
    }
    plan
}

fn remux_args(source: &Path, output: &Path, plan: &RemuxPlan) -> Vec<String> {
    let mut args: Vec<String> = vec![
        "-y".into(),
        "-hide_banner".into(),
        "-nostats".into(),
        "-loglevel".into(),
        "error".into(),
        "-progress".into(),
        "pipe:1".into(),
        "-i".into(),
        source.to_string_lossy().into_owned(),
        "-map".into(),
        "0:v:0?".into(),
        "-map".into(),
        "0:a:0?".into(),
        "-sn".into(),
    ];
    if !plan.has_video {
        args.push("-vn".into());
    } else if plan.copy_video {
        args.extend(["-c:v".into(), "copy".into()]);
    } else {
        // Downscale into a 1920 x cap box (never upscaling) so a 4K source is
        // decoded at a resolution weak machines can handle. `superfast`/CRF 24
        // keeps the one-time conversion quick while staying visually clean.
        let scale = format!(
            "scale='min(1920,iw)':'min({},ih)':force_original_aspect_ratio=decrease:force_divisible_by=2",
            plan.height_cap
        );
        args.extend([
            "-c:v".into(),
            "libx264".into(),
            "-preset".into(),
            "superfast".into(),
            "-crf".into(),
            "24".into(),
            "-pix_fmt".into(),
            "yuv420p".into(),
            "-vf".into(),
            scale,
        ]);
    }
    if !plan.has_audio {
        args.push("-an".into());
    } else if plan.copy_audio {
        args.extend(["-c:a".into(), "copy".into()]);
        if plan.aac_adtstoasc {
            args.extend(["-bsf:a".into(), "aac_adtstoasc".into()]);
        }
    } else {
        args.extend(["-c:a".into(), "aac".into(), "-b:a".into(), "160k".into()]);
    }
    args.extend([
        "-movflags".into(),
        "+faststart".into(),
        output.to_string_lossy().into_owned(),
    ]);
    args
}

fn ffprobe_for(ffmpeg: &Path) -> PathBuf {
    let name = if cfg!(windows) {
        "ffprobe.exe"
    } else {
        "ffprobe"
    };
    let sibling = ffmpeg.with_file_name(name);
    if sibling.is_file() {
        sibling
    } else {
        PathBuf::from(name)
    }
}

fn probe_stream_codec(ffprobe: &Path, source: &Path, selector: &str) -> Option<Option<String>> {
    let args = vec![
        "-v".to_string(),
        "error".to_string(),
        "-select_streams".to_string(),
        selector.to_string(),
        "-show_entries".to_string(),
        "stream=codec_name".to_string(),
        "-of".to_string(),
        "default=noprint_wrappers=1:nokey=1".to_string(),
        source.to_string_lossy().into_owned(),
    ];
    let output = ytdlp::run_with_timeout(ffprobe, &args, PROBE_TIMEOUT)?;
    if !output.status.success() {
        return None;
    }
    let codec = String::from_utf8_lossy(&output.stdout)
        .lines()
        .map(|line| line.trim().to_ascii_lowercase())
        .find(|line| !line.is_empty());
    Some(codec)
}

fn parse_dimension(value: &str) -> Option<u32> {
    value.parse::<u32>().ok().filter(|dimension| *dimension > 0)
}

/// Parses `key=value` lines from a single `ffprobe -show_entries
/// stream=codec_name,width,height` call.
fn parse_video_probe(stdout: &str) -> VideoProbe {
    let mut probe = VideoProbe::default();
    for line in stdout.lines() {
        let Some((key, value)) = line.trim().split_once('=') else {
            continue;
        };
        let value = value.trim();
        match key.trim() {
            "codec_name" => {
                if !value.is_empty() && !value.eq_ignore_ascii_case("n/a") {
                    probe.codec = Some(value.to_ascii_lowercase());
                }
            }
            "width" => probe.width = parse_dimension(value),
            "height" => probe.height = parse_dimension(value),
            _ => {}
        }
    }
    probe
}

fn probe_video_stream(ffprobe: &Path, source: &Path) -> Option<VideoProbe> {
    let args = vec![
        "-v".to_string(),
        "error".to_string(),
        "-select_streams".to_string(),
        "v:0".to_string(),
        "-show_entries".to_string(),
        "stream=codec_name,width,height".to_string(),
        "-of".to_string(),
        "default=noprint_wrappers=1".to_string(),
        source.to_string_lossy().into_owned(),
    ];
    let output = ytdlp::run_with_timeout(ffprobe, &args, PROBE_TIMEOUT)?;
    if !output.status.success() {
        return None;
    }
    Some(parse_video_probe(&String::from_utf8_lossy(&output.stdout)))
}

fn probe_streams(ffprobe: &Path, source: &Path) -> Option<(VideoProbe, Option<String>)> {
    let video = probe_video_stream(ffprobe, source);
    let audio = probe_stream_codec(ffprobe, source, "a:0");
    if video.is_none() && audio.is_none() {
        return None;
    }
    Some((video.unwrap_or_default(), audio.flatten()))
}

fn probe_duration(ffprobe: &Path, source: &Path) -> Option<f64> {
    let args = vec![
        "-v".to_string(),
        "error".to_string(),
        "-show_entries".to_string(),
        "format=duration".to_string(),
        "-of".to_string(),
        "default=noprint_wrappers=1:nokey=1".to_string(),
        source.to_string_lossy().into_owned(),
    ];
    let output = ytdlp::run_with_timeout(ffprobe, &args, PROBE_TIMEOUT)?;
    if !output.status.success() {
        return None;
    }
    let value: f64 = String::from_utf8_lossy(&output.stdout)
        .trim()
        .parse()
        .ok()?;
    if value.is_finite() && value > 0.0 {
        Some(value)
    } else {
        None
    }
}

fn parse_progress_us(line: &str) -> Option<u64> {
    let (key, value) = line.trim().split_once('=')?;
    // ffmpeg reports both keys in microseconds, including the legacy out_time_ms.
    if key == "out_time_us" || key == "out_time_ms" {
        value.trim().parse::<u64>().ok()
    } else {
        None
    }
}

fn progress_percent(out_time_us: u64, duration_secs: Option<f64>) -> Option<u8> {
    let duration = duration_secs?;
    if duration <= 0.0 || !duration.is_finite() {
        return None;
    }
    let percent = ((out_time_us as f64 / 1_000_000.0) / duration * 100.0).floor();
    Some(percent.clamp(0.0, 99.0) as u8)
}

fn cache_is_current(cached: &Path, source: &Path) -> bool {
    let Ok(metadata) = std::fs::metadata(cached) else {
        return false;
    };
    if !metadata.is_file() || metadata.len() == 0 {
        return false;
    }
    let (Ok(cached_modified), Ok(source_modified)) = (
        metadata.modified(),
        std::fs::metadata(source).and_then(|entry| entry.modified()),
    ) else {
        return true;
    };
    cached_modified + Duration::from_secs(1) >= source_modified
}

fn cancellation_requested(cancel: Option<&AtomicBool>) -> bool {
    cancel
        .map(|flag| flag.load(Ordering::Relaxed))
        .unwrap_or(false)
}

pub fn prepare_remux_if_needed<F: FnMut(Option<u8>)>(
    app_data_dir: &Path,
    kind: &str,
    id: i64,
    source: &Path,
    cancel: Option<&AtomicBool>,
    children: Option<&Arc<Mutex<HashMap<String, ChildHandle>>>>,
    mut on_progress: F,
) -> (PathBuf, bool) {
    // Audio files stream straight from disk; never probe or cache them.
    if mime_for_path(source).1 || !is_playable_extension(source) {
        return (source.to_path_buf(), false);
    }
    let non_web_container = needs_remux(source);
    let cached = remux_cache_path(app_data_dir, kind, id);
    if cache_is_current(&cached, source) {
        return (cached, true);
    }
    let Some(ffmpeg) = ytdlp::resolve_ffmpeg(app_data_dir) else {
        return (source.to_path_buf(), false);
    };
    if cancellation_requested(cancel) {
        return (source.to_path_buf(), false);
    }
    let extension = source
        .extension()
        .and_then(|value| value.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    let ffprobe = ffprobe_for(&ffmpeg);
    let cores = available_cores();
    let plan = match probe_streams(&ffprobe, source) {
        Some((video, audio)) => {
            if !non_web_container && !needs_adaptive_prepare(&video, cores) {
                // Already H.264 in a web container and within the playback
                // cap: stream the original directly.
                return (source.to_path_buf(), false);
            }
            plan_remux_for(
                video.codec.as_deref(),
                audio.as_deref(),
                &extension,
                video.height,
                cores,
            )
        }
        // Legacy container path when ffprobe is unavailable or fails.
        None if non_web_container => RemuxPlan::legacy(),
        // Outside a known container, unknown streams keep playing directly.
        None => return (source.to_path_buf(), false),
    };
    if cached.is_file() {
        let _ = std::fs::remove_file(&cached);
    }
    if cancellation_requested(cancel) {
        return (source.to_path_buf(), false);
    }
    if !plan.has_video && !plan.has_audio {
        return (source.to_path_buf(), false);
    }
    if let Some(parent) = cached.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    cleanup_stale_remux_parts(&app_data_dir.join("playback-cache"));
    let duration = probe_duration(&ffprobe, source);
    if cancellation_requested(cancel) {
        return (source.to_path_buf(), false);
    }
    let temp = temp_cache_path(&cached);
    let args = remux_args(source, &temp, &plan);
    on_progress(None);

    let child = match ytdlp::hidden_command(&ffmpeg)
        .args(&args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
    {
        Ok(child) => child,
        Err(_) => return (source.to_path_buf(), false),
    };
    let handle: ChildHandle = Arc::new(Mutex::new(child));
    let tracker_key = format!("{kind}:{id}");
    if let Some(registry) = children {
        if let Ok(mut map) = registry.lock() {
            map.insert(tracker_key.clone(), handle.clone());
        }
    }
    let (tx, rx) = mpsc::channel::<String>();
    let stdout = handle.lock().ok().and_then(|mut child| child.stdout.take());
    if let Some(stdout) = stdout {
        std::thread::spawn(move || {
            let reader = BufReader::new(stdout);
            for line in reader.lines().map_while(Result::ok) {
                if tx.send(line).is_err() {
                    break;
                }
            }
        });
    }

    let mut last_activity = Instant::now();
    let mut last_percent: Option<u8> = None;
    let mut succeeded = false;
    let mut cancelled = false;
    loop {
        if cancellation_requested(cancel) {
            cancelled = true;
            break;
        }
        while let Ok(line) = rx.try_recv() {
            last_activity = Instant::now();
            if let Some(percent) =
                parse_progress_us(&line).and_then(|us| progress_percent(us, duration))
            {
                if last_percent != Some(percent) {
                    last_percent = Some(percent);
                    on_progress(Some(percent));
                }
            }
        }
        let waited = match handle.lock() {
            Ok(mut child) => child.try_wait(),
            Err(_) => break,
        };
        match waited {
            Ok(Some(status)) => {
                succeeded = status.success();
                break;
            }
            Ok(None) => {}
            Err(_) => break,
        }
        if last_activity.elapsed() >= REMUX_STALL_TIMEOUT {
            break;
        }
        std::thread::sleep(Duration::from_millis(80));
    }
    if let Some(registry) = children {
        if let Ok(mut map) = registry.lock() {
            map.remove(&tracker_key);
        }
    }
    if !succeeded {
        stop_remux_child(&handle);
    }

    let ready = !cancelled
        && succeeded
        && std::fs::metadata(&temp)
            .map(|entry| entry.is_file() && entry.len() > 0)
            .unwrap_or(false);
    if ready && std::fs::rename(&temp, &cached).is_ok() {
        enforce_cache_limit(app_data_dir, PLAYBACK_CACHE_LIMIT_BYTES, Some(&cached));
        on_progress(Some(100));
        return (cached, true);
    }
    let _ = std::fs::remove_file(&temp);
    (source.to_path_buf(), false)
}

fn stop_remux_child(handle: &ChildHandle) {
    if let Ok(mut child) = handle.lock() {
        let _ = child.kill();
        let _ = child.wait();
    }
}

/// Kills every in-flight remux child when the app quits.
pub fn kill_all_children(children: &Arc<Mutex<HashMap<String, ChildHandle>>>) {
    let handles: Vec<ChildHandle> = children
        .lock()
        .map(|map| map.values().cloned().collect())
        .unwrap_or_default();
    for handle in handles {
        stop_remux_child(&handle);
    }
}

/// Removes `.part-*` working files left behind by a killed process.
fn cleanup_stale_remux_parts(dir: &Path) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if !name.contains(".part-") {
            continue;
        }
        let Ok(metadata) = entry.metadata() else {
            continue;
        };
        let stale = metadata
            .modified()
            .ok()
            .and_then(|modified| modified.elapsed().ok())
            .is_some_and(|age| age >= STALE_REMUX_TEMP_AGE);
        if stale && metadata.is_file() {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}

/// Removes the remuxed playback copies that belong to one queue/history item.
pub fn clear_cached_item(app_data_dir: &Path, id: i64) {
    let dir = app_data_dir.join("playback-cache");
    let Ok(entries) = std::fs::read_dir(&dir) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        for kind in ["queue", "history"] {
            if name.starts_with(&format!("{kind}-{id}.mp4")) {
                let _ = std::fs::remove_file(entry.path());
            }
        }
    }
}

/// Removes every cached remux copy for a source kind (queue or history).
pub fn clear_cached_kind(app_data_dir: &Path, kind: &str) {
    let dir = app_data_dir.join("playback-cache");
    let Ok(entries) = std::fs::read_dir(&dir) else {
        return;
    };
    let prefix = format!("{kind}-");
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with(&prefix) && name.ends_with(".mp4") {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}

/// Removes every cached playback file and returns how many bytes were freed.
pub fn clear_cache(app_data_dir: &Path) -> u64 {
    let dir = app_data_dir.join("playback-cache");
    let Ok(entries) = std::fs::read_dir(&dir) else {
        return 0;
    };
    let mut freed = 0_u64;
    for entry in entries.flatten() {
        let Ok(metadata) = entry.metadata() else {
            continue;
        };
        if metadata.is_file() && std::fs::remove_file(entry.path()).is_ok() {
            freed = freed.saturating_add(metadata.len());
        }
    }
    freed
}

/// Keeps the playback cache under `limit_bytes`, evicting the oldest files
/// first. Remuxed copies are reproducible, so eviction is always safe; the
/// copy that was just produced is never evicted by its own run.
pub fn enforce_cache_limit(app_data_dir: &Path, limit_bytes: u64, protect: Option<&Path>) {
    let dir = app_data_dir.join("playback-cache");
    let Ok(entries) = std::fs::read_dir(&dir) else {
        return;
    };
    let mut files: Vec<(std::time::SystemTime, u64, PathBuf)> = entries
        .flatten()
        .filter_map(|entry| {
            let path = entry.path();
            if !is_final_cache_file(&path) {
                return None;
            }
            let metadata = entry.metadata().ok()?;
            if !metadata.is_file() {
                return None;
            }
            Some((metadata.modified().ok()?, metadata.len(), path))
        })
        .collect();
    let mut total: u64 = files.iter().map(|(_, size, _)| *size).sum();
    if total <= limit_bytes {
        return;
    }
    files.sort_by_key(|(modified, _, _)| *modified);
    for (_, size, path) in files {
        if total <= limit_bytes {
            break;
        }
        if protect.is_some_and(|keep| keep == path) {
            continue;
        }
        if std::fs::remove_file(&path).is_ok() {
            total = total.saturating_sub(size);
        }
    }
}

/// Finds sidecar subtitle files next to a video (`movie.en.vtt`, `movie.ar.srt`)
/// and converts them to WebVTT so the player can attach them as text tracks.
pub fn discover_subtitles(source: &Path) -> Vec<SubtitleTrack> {
    let mut tracks = Vec::new();
    for (label, language, path) in scan_subtitle_sidecars(source) {
        let Ok(bytes) = std::fs::read(&path) else {
            continue;
        };
        let text = decode_subtitle_bytes(&bytes);
        let text = text.trim_start_matches('\u{feff}');
        let extension = path
            .extension()
            .and_then(|value| value.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        let vtt = if extension == "srt" {
            srt_to_vtt(text)
        } else if text.trim_start().starts_with("WEBVTT") {
            text.to_string()
        } else {
            format!("WEBVTT\n\n{text}")
        };
        tracks.push(SubtitleTrack {
            label,
            language,
            vtt,
        });
    }
    tracks
}

fn scan_subtitle_sidecars(source: &Path) -> Vec<(String, String, PathBuf)> {
    let Some(parent) = source.parent() else {
        return Vec::new();
    };
    let Some(stem) = source.file_stem().and_then(|value| value.to_str()) else {
        return Vec::new();
    };
    let Ok(entries) = std::fs::read_dir(parent) else {
        return Vec::new();
    };
    let prefix = format!("{stem}.");
    let mut found: BTreeMap<String, (u8, String, String, PathBuf)> = BTreeMap::new();
    for entry in entries.flatten() {
        let path = entry.path();
        // Do not follow symlinks: a sidecar must be a regular file in the
        // download folder, not a link to an arbitrary readable file.
        let Ok(meta) = std::fs::symlink_metadata(&path) else {
            continue;
        };
        if !meta.file_type().is_file() {
            continue;
        }
        if meta.len() == 0 || meta.len() > MAX_SUBTITLE_BYTES {
            continue;
        }
        let Some(name) = path.file_name().and_then(|value| value.to_str()) else {
            continue;
        };
        if !name.starts_with(&prefix) {
            continue;
        }
        let extension = path
            .extension()
            .and_then(|value| value.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        let rank = match extension.as_str() {
            "vtt" => 0_u8,
            "srt" => 1_u8,
            _ => continue,
        };
        let file_stem = path
            .file_stem()
            .and_then(|value| value.to_str())
            .unwrap_or("");
        let raw_label = if file_stem == stem {
            String::new()
        } else if let Some(rest) = file_stem.strip_prefix(&prefix) {
            rest.trim().to_string()
        } else {
            continue;
        };
        let label = if raw_label.is_empty() {
            "Default".to_string()
        } else {
            raw_label.clone()
        };
        let language = if raw_label.is_empty() {
            "und".to_string()
        } else {
            let base = raw_label
                .split('.')
                .next()
                .unwrap_or("")
                .chars()
                .filter(|value| value.is_ascii_alphanumeric() || *value == '-')
                .collect::<String>();
            if base.is_empty() {
                "und".to_string()
            } else {
                base
            }
        };
        let key = label.to_ascii_lowercase();
        let replace = match found.get(&key) {
            Some((existing, ..)) => rank < *existing,
            None => true,
        };
        if replace {
            found.insert(key, (rank, label, language, path));
        }
    }
    let mut sidecars = Vec::new();
    for (_, (_, label, language, path)) in found.into_iter().take(MAX_SUBTITLE_TRACKS) {
        let Ok(metadata) = std::fs::symlink_metadata(&path) else {
            continue;
        };
        if !metadata.file_type().is_file()
            || metadata.len() == 0
            || metadata.len() > MAX_SUBTITLE_BYTES
        {
            continue;
        }
        sidecars.push((label, language, path));
    }
    sidecars
}

/// Decodes UTF-8 (with optional BOM) and BOM-marked UTF-16 subtitle files.
fn decode_subtitle_bytes(bytes: &[u8]) -> String {
    if bytes.len() >= 2 && bytes[0] == 0xFF && bytes[1] == 0xFE {
        let units: Vec<u16> = bytes[2..]
            .chunks_exact(2)
            .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
            .collect();
        return String::from_utf16_lossy(&units);
    }
    if bytes.len() >= 2 && bytes[0] == 0xFE && bytes[1] == 0xFF {
        let units: Vec<u16> = bytes[2..]
            .chunks_exact(2)
            .map(|pair| u16::from_be_bytes([pair[0], pair[1]]))
            .collect();
        return String::from_utf16_lossy(&units);
    }
    String::from_utf8_lossy(bytes).into_owned()
}

/// Converts SubRip (.srt) cues to a WebVTT track: drops cue numbers and
/// replaces the comma decimal separator in timing lines.
pub fn srt_to_vtt(input: &str) -> String {
    let normalized = input
        .strip_prefix('\u{feff}')
        .unwrap_or(input)
        .replace("\r\n", "\n")
        .replace('\r', "\n");
    if normalized.trim_start().starts_with("WEBVTT") {
        return normalized;
    }
    let mut blocks: Vec<Vec<&str>> = Vec::new();
    let mut current: Vec<&str> = Vec::new();
    for line in normalized.lines() {
        if line.trim().is_empty() {
            if !current.is_empty() {
                blocks.push(std::mem::take(&mut current));
            }
        } else {
            current.push(line.trim_end());
        }
    }
    if !current.is_empty() {
        blocks.push(current);
    }
    let mut output = String::from("WEBVTT\n\n");
    for lines in blocks {
        let Some(timing_index) = lines.iter().position(|line| line.contains("-->")) else {
            continue;
        };
        output.push_str(lines[timing_index].replace(',', ".").trim());
        output.push('\n');
        for line in &lines[timing_index + 1..] {
            output.push_str(line);
            output.push('\n');
        }
        output.push('\n');
    }
    output
}

pub fn parse_byte_range(header: &str, total: u64) -> Option<(u64, u64)> {
    if total == 0 {
        return None;
    }
    let spec = header.trim().strip_prefix("bytes=")?;
    let (start_str, end_str) = spec.split_once('-')?;
    if start_str.is_empty() {
        let suffix: u64 = end_str.trim().parse().ok()?;
        if suffix == 0 {
            return None;
        }
        let start = total.saturating_sub(suffix);
        return Some((start, total - 1));
    }
    let start: u64 = start_str.trim().parse().ok()?;
    if start >= total {
        return None;
    }
    let end = if end_str.trim().is_empty() {
        total - 1
    } else {
        end_str.trim().parse::<u64>().ok()?.min(total - 1)
    };
    if end < start {
        return None;
    }
    Some((start, end))
}

pub async fn serve_media_stream(
    stream: &mut TcpStream,
    state: &AppState,
    method: &str,
    query: &str,
    range_header: Option<&str>,
    expected_token: &str,
) {
    let mut token = String::new();
    let mut kind = String::new();
    let mut id: i64 = 0;
    let mut remux = false;

    for (key, value) in url::form_urlencoded::parse(query.as_bytes()) {
        match key.as_ref() {
            "token" => token = value.into_owned(),
            "kind" => kind = value.into_owned(),
            "id" => id = value.parse().unwrap_or(0),
            "remux" => remux = value == "1" || value == "true",
            _ => {}
        }
    }

    if !token_matches(expected_token, &token) {
        let _ = stream
            .write_all(
                b"HTTP/1.1 401 Unauthorized\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
            )
            .await;
        return;
    }

    if id <= 0 || (kind != "queue" && kind != "history") {
        let _ = stream
            .write_all(
                b"HTTP/1.1 400 Bad Request\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
            )
            .await;
        return;
    }

    let Ok(Some((_, raw_path, _))) = state.db.get_playable_item(&kind, id) else {
        let _ = stream
            .write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
            .await;
        return;
    };

    let raw = PathBuf::from(&raw_path);
    let mut path = raw.clone();
    if remux {
        let cached = remux_cache_path(&state.app_data_dir, &kind, id);
        if cache_is_current(&cached, &raw) {
            path = cached;
        } else {
            // The prepared copy is gone or stale (evicted or cache cleared
            // mid-playback). Serving the original container here would
            // mislabel the stream, so report it missing and let the UI
            // prepare the item again.
            let _ = stream
                .write_all(
                    b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                )
                .await;
            return;
        }
    }

    if !path.is_file() || !is_playable_extension(&path) {
        let _ = stream
            .write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
            .await;
        return;
    }

    let Ok(mut file) = File::open(&path).await else {
        let _ = stream
            .write_all(
                b"HTTP/1.1 500 Internal Server Error\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
            )
            .await;
        return;
    };
    let Ok(meta) = file.metadata().await else {
        return;
    };
    let total = meta.len();
    let (mime, _) = mime_for_path(&path);

    if let Some(range) = range_header {
        let Some((start, end)) = parse_byte_range(range, total) else {
            let header = format!(
                "HTTP/1.1 416 Range Not Satisfiable\r\nContent-Range: bytes */{total}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
            );
            let _ = stream.write_all(header.as_bytes()).await;
            return;
        };
        let len = end - start + 1;
        let header = format!(
            "HTTP/1.1 206 Partial Content\r\nContent-Type: {mime}\r\nX-Content-Type-Options: nosniff\r\nCache-Control: no-store\r\nAccept-Ranges: bytes\r\nContent-Range: bytes {start}-{end}/{total}\r\nContent-Length: {len}\r\nConnection: close\r\n\r\n"
        );
        if stream.write_all(header.as_bytes()).await.is_err() {
            return;
        }
        if method == "HEAD" {
            return;
        }
        if file.seek(std::io::SeekFrom::Start(start)).await.is_err() {
            return;
        }
        stream_range(&mut file, stream, len).await;
        return;
    }

    let header = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: {mime}\r\nX-Content-Type-Options: nosniff\r\nCache-Control: no-store\r\nAccept-Ranges: bytes\r\nContent-Length: {total}\r\nConnection: close\r\n\r\n"
    );
    if stream.write_all(header.as_bytes()).await.is_err() {
        return;
    }
    if method == "HEAD" {
        return;
    }
    stream_range(&mut file, stream, total).await;
}

async fn stream_range(file: &mut File, stream: &mut TcpStream, mut remaining: u64) {
    let mut buf = vec![0_u8; STREAM_BUFFER_BYTES];
    while remaining > 0 {
        let want = (remaining as usize).min(buf.len());
        match file.read(&mut buf[..want]).await {
            Ok(0) => break,
            Ok(read) => {
                if stream.write_all(&buf[..read]).await.is_err() {
                    break;
                }
                remaining -= read as u64;
            }
            Err(_) => break,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_http_byte_ranges() {
        assert_eq!(parse_byte_range("bytes=0-99", 1000), Some((0, 99)));
        assert_eq!(parse_byte_range("bytes=500-", 1000), Some((500, 999)));
        assert_eq!(parse_byte_range("bytes=-100", 1000), Some((900, 999)));
        assert_eq!(parse_byte_range("bytes=1000-1200", 1000), None);
        assert_eq!(parse_byte_range("bytes=50-10", 1000), None);
    }

    #[test]
    fn detects_mime_and_remux_need() {
        assert_eq!(mime_for_path(Path::new("a.mp4")), ("video/mp4", false));
        assert_eq!(mime_for_path(Path::new("a.mp3")), ("audio/mpeg", true));
        assert_eq!(mime_for_path(Path::new("a.m4b")), ("audio/mp4", true));
        assert_eq!(mime_for_path(Path::new("a.aac")), ("audio/aac", true));
        assert_eq!(
            mime_for_path(Path::new("a.avi")),
            ("video/x-msvideo", false)
        );
        assert_eq!(mime_for_path(Path::new("a.ts")), ("video/mp2t", false));
        assert!(needs_remux(Path::new("movie.mkv")));
        assert!(!needs_remux(Path::new("movie.mp4")));
        assert!(is_playable_extension(Path::new("book.m4b")));
    }

    #[test]
    fn remux_plan_copies_compatible_codecs_only() {
        let compatible = plan_remux(Some("h264"), Some("aac"), "mkv");
        assert!(compatible.copy_video);
        assert!(compatible.copy_audio);
        assert!(!compatible.aac_adtstoasc);

        let mixed = plan_remux(Some("h264"), Some("opus"), "mkv");
        assert!(mixed.copy_video);
        assert!(!mixed.copy_audio);

        let hevc = plan_remux(Some("hevc"), Some("ac3"), "mkv");
        assert!(!hevc.copy_video);
        assert!(!hevc.copy_audio);

        let transport_stream = plan_remux(Some("h264"), Some("aac"), "ts");
        assert!(transport_stream.copy_audio);
        assert!(transport_stream.aac_adtstoasc);

        let temp = temp_cache_path(&remux_cache_path(Path::new("/data"), "queue", 7));
        assert_eq!(
            temp.extension().and_then(|value| value.to_str()),
            Some("mp4")
        );
        assert!(!temp.is_file());
        assert!(is_final_cache_file(Path::new("queue-7.mp4")));
        assert!(is_final_cache_file(Path::new("history-12.mp4")));
        assert!(!is_final_cache_file(&temp));
        assert!(!is_final_cache_file(Path::new("queue-abc.mp4")));

        let audio_only = plan_remux(None, Some("aac"), "mkv");
        assert!(!audio_only.has_video);
        assert!(audio_only.has_audio);
    }

    #[test]
    fn remux_args_transcode_unsupported_video() {
        let plan = plan_remux(Some("hevc"), Some("aac"), "mkv");
        let args = remux_args(Path::new("in.mkv"), Path::new("out.mp4"), &plan);
        assert!(args.windows(2).any(|pair| pair == ["-c:v", "libx264"]));
        assert!(args.windows(2).any(|pair| pair == ["-c:a", "copy"]));
        assert!(args.contains(&"+faststart".to_string()));
        assert!(args.contains(&"-sn".to_string()));

        let audio_only = plan_remux(None, None, "mkv");
        let args = remux_args(Path::new("in.mkv"), Path::new("out.mp4"), &audio_only);
        assert!(args.contains(&"-vn".to_string()));
        assert!(args.contains(&"-an".to_string()));
    }

    #[test]
    fn playback_cap_keeps_native_height_up_to_1080p() {
        assert_eq!(playback_cap(480, 2), 480);
        assert_eq!(playback_cap(720, 2), 720);
        assert_eq!(playback_cap(1080, 2), 1080);
        assert_eq!(playback_cap(1080, 8), 1080);
        // Above 1080p: 1080p normally, 720p on low-core machines.
        assert_eq!(playback_cap(1440, 8), 1080);
        assert_eq!(playback_cap(2160, 8), 1080);
        assert_eq!(playback_cap(2160, 5), 1080);
        assert_eq!(playback_cap(2160, 4), 720);
        assert_eq!(playback_cap(2160, 1), 720);
        // Unknown height falls back to the ceiling.
        assert_eq!(playback_cap(0, 8), 1080);
        assert_eq!(playback_cap(0, 2), 720);
    }

    #[test]
    fn parses_video_probe_entries() {
        let probe = parse_video_probe("codec_name=HEVC\nwidth=3840\nheight=2160\n");
        assert_eq!(probe.codec.as_deref(), Some("hevc"));
        assert_eq!(probe.width, Some(3840));
        assert_eq!(probe.height, Some(2160));
        assert_eq!(parse_video_probe(""), VideoProbe::default());
        let unknown = parse_video_probe("codec_name=N/A\nwidth=N/A\nheight=0\n");
        assert_eq!(unknown, VideoProbe::default());
    }

    #[test]
    fn adaptive_prepare_targets_unsupported_or_oversized_video_only() {
        let h264_1080 = VideoProbe {
            codec: Some("h264".into()),
            width: Some(1920),
            height: Some(1080),
        };
        assert!(!needs_adaptive_prepare(&h264_1080, 2));
        assert!(!needs_adaptive_prepare(&h264_1080, 8));

        let h264_4k = VideoProbe {
            codec: Some("h264".into()),
            width: Some(3840),
            height: Some(2160),
        };
        assert!(needs_adaptive_prepare(&h264_4k, 8));
        assert!(needs_adaptive_prepare(&h264_4k, 2));

        let hevc_720 = VideoProbe {
            codec: Some("hevc".into()),
            width: Some(1280),
            height: Some(720),
        };
        assert!(needs_adaptive_prepare(&hevc_720, 8));

        // No video stream (audio-only file or failed probe).
        assert!(!needs_adaptive_prepare(&VideoProbe::default(), 8));
    }

    #[test]
    fn adaptive_plan_downscales_and_transcodes_over_cap_h264() {
        let plan = plan_remux_for(Some("h264"), Some("aac"), "mp4", Some(2160), 8);
        assert!(plan.has_video);
        assert!(!plan.copy_video);
        assert!(plan.copy_audio);
        assert_eq!(plan.height_cap, 1080);
        let args = remux_args(Path::new("in.mp4"), Path::new("out.mp4"), &plan);
        assert!(args.windows(2).any(|pair| pair == ["-c:v", "libx264"]));
        assert!(args.windows(2).any(|pair| pair == ["-preset", "superfast"]));
        assert!(args.windows(2).any(|pair| pair == ["-crf", "24"]));
        assert!(args.windows(2).any(|pair| pair == ["-pix_fmt", "yuv420p"]));
        assert!(args.windows(2).any(|pair| pair == ["-c:a", "copy"]));
        assert!(args.contains(&"+faststart".to_string()));
        assert!(args.iter().any(|arg| {
            arg
                == "scale='min(1920,iw)':'min(1080,ih)':force_original_aspect_ratio=decrease:force_divisible_by=2"
        }));

        let weak = plan_remux_for(Some("h264"), Some("opus"), "mp4", Some(2160), 2);
        assert!(!weak.copy_video);
        assert!(!weak.copy_audio);
        assert_eq!(weak.height_cap, 720);
        let args = remux_args(Path::new("in.mp4"), Path::new("out.mp4"), &weak);
        assert!(args.iter().any(|arg| {
            arg
                == "scale='min(1920,iw)':'min(720,ih)':force_original_aspect_ratio=decrease:force_divisible_by=2"
        }));
        assert!(args.windows(2).any(|pair| pair == ["-c:a", "aac"]));
        assert!(args.windows(2).any(|pair| pair == ["-b:a", "160k"]));
    }

    #[test]
    fn adaptive_plan_keeps_stream_copy_within_cap() {
        let plan = plan_remux_for(Some("h264"), Some("aac"), "mkv", Some(1080), 2);
        assert!(plan.copy_video);
        assert!(plan.copy_audio);
        assert_eq!(plan.height_cap, 1080);
        let args = remux_args(Path::new("in.mkv"), Path::new("out.mp4"), &plan);
        assert!(args.windows(2).any(|pair| pair == ["-c:v", "copy"]));
        assert!(!args.contains(&"-vf".to_string()));
    }

    #[test]
    fn parses_ffmpeg_progress_lines() {
        assert_eq!(parse_progress_us("out_time_us=5000000"), Some(5_000_000));
        assert_eq!(parse_progress_us("out_time_ms=5000000"), Some(5_000_000));
        assert_eq!(parse_progress_us("progress=continue"), None);
        assert_eq!(progress_percent(5_000_000, Some(100.0)), Some(5));
        assert_eq!(progress_percent(200_000_000, Some(100.0)), Some(99));
        assert_eq!(progress_percent(5_000_000, None), None);
    }

    #[test]
    fn converts_srt_to_webvtt() {
        let srt = "1\r\n00:00:01,000 --> 00:00:03,500\r\nHello <i>world</i>\r\n\r\n2\r\n00:00:04,000 --> 00:00:05,000\r\nSecond line\r\nsecond row\r\n";
        let vtt = srt_to_vtt(srt);
        assert!(vtt.starts_with("WEBVTT\n\n"));
        assert!(vtt.contains("00:00:01.000 --> 00:00:03.500"));
        assert!(vtt.contains("Hello <i>world</i>"));
        assert!(!vtt.contains("\n1\n"));
        assert!(vtt.contains("Second line\nsecond row"));
        assert_eq!(
            srt_to_vtt("WEBVTT\n\n00:00.000 --> 00:01.000\nHi\n"),
            "WEBVTT\n\n00:00.000 --> 00:01.000\nHi\n"
        );
    }

    #[test]
    fn subtitle_decoding_handles_bom_utf16_and_whitespace_gaps() {
        let mut utf16 = vec![0xFF, 0xFE];
        for unit in "1\r\n00:00:01,000 --> 00:00:02,000\r\nHi\r\n".encode_utf16() {
            utf16.extend_from_slice(&unit.to_le_bytes());
        }
        let decoded = decode_subtitle_bytes(&utf16);
        let vtt = srt_to_vtt(decoded.trim_start_matches('\u{feff}'));
        assert!(vtt.starts_with("WEBVTT\n\n"));
        assert!(vtt.contains("00:00:01.000 --> 00:00:02.000"));
        assert!(vtt.contains("Hi"));

        let spaced = "1\r\n00:00:01,000 --> 00:00:02,000\r\nFirst\r\n \t \r\n2\r\n00:00:03,000 --> 00:00:04,000\r\nSecond\r\n";
        let converted = srt_to_vtt(spaced);
        assert!(converted.contains("First\n\n00:00:03.000 --> 00:00:04.000\nSecond"));
        assert_eq!(
            srt_to_vtt("\u{feff}WEBVTT\n\n00:00.000 --> 00:01.000\nHi\n"),
            "WEBVTT\n\n00:00.000 --> 00:01.000\nHi\n"
        );
    }

    #[test]
    fn cache_eviction_spares_the_protected_remux() {
        let dir = std::env::temp_dir().join(format!("zylra-cache-evict-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let cache = dir.join("playback-cache");
        std::fs::create_dir_all(&cache).unwrap();
        let old = cache.join("queue-1.mp4");
        let keep = cache.join("queue-2.mp4");
        std::fs::write(&old, vec![1_u8; 40]).unwrap();
        std::fs::write(&keep, vec![2_u8; 70]).unwrap();
        enforce_cache_limit(&dir, 80, Some(&keep));
        assert!(!old.exists());
        assert!(keep.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn sidecar_scan_ignores_empty_and_oversized_files_before_dedup() {
        let dir = std::env::temp_dir().join(format!("zylra-sidecars-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let video = dir.join("movie.mkv");
        std::fs::write(&video, b"x").unwrap();
        let valid = dir.join("movie.en.srt");
        std::fs::write(&valid, "1\n00:00:01,000 --> 00:00:02,000\nHi\n").unwrap();
        // A higher-ranked VTT with an invalid size must not shadow the SRT.
        std::fs::write(
            dir.join("movie.en.vtt"),
            vec![b'x'; (MAX_SUBTITLE_BYTES + 1) as usize],
        )
        .unwrap();
        std::fs::write(dir.join("movie.fr.srt"), b"").unwrap();

        let tracks = discover_subtitles(&video);
        assert_eq!(tracks.len(), 1);
        assert_eq!(tracks[0].label, "en");
        assert_eq!(tracks[0].language, "en");
        assert!(tracks[0].vtt.contains("Hi"));
        assert_eq!(
            tracks[0].vtt,
            srt_to_vtt("1\n00:00:01,000 --> 00:00:02,000\nHi\n")
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
