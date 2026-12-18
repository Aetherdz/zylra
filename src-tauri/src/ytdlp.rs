use std::env;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::thread;
use std::time::{Duration, Instant};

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

/// Best-effort preview for a finished download: one scaled JPEG frame
/// extracted with ffmpeg. Returns the bytes, or `None` when ffmpeg is missing
/// or the file does not decode. The temp frame never remains on disk.
pub fn extract_video_thumbnail(
    app_data_dir: &Path,
    file_path: &Path,
    queue_id: i64,
) -> Option<Vec<u8>> {
    if !is_video_path(file_path) || !file_path.is_file() {
        return None;
    }
    let ffmpeg = resolve_ffmpeg(app_data_dir)?;
    let scratch = app_data_dir.join("thumbnails");
    std::fs::create_dir_all(&scratch).ok()?;
    let output_path = scratch.join(format!("q{queue_id}.jpg"));
    let mut bytes = None;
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
            "scale=320:-2:force_original_aspect_ratio=decrease".to_string(),
            "-q:v".to_string(),
            "6".to_string(),
            output_path.to_string_lossy().into_owned(),
        ];
        let ok = run_with_timeout(&ffmpeg, &args, Duration::from_secs(12))
            .is_some_and(|output| output.status.success());
        if ok {
            if let Ok(data) = std::fs::read(&output_path) {
                // Cap the stored preview (a 320px JPEG is normally ~15 KB).
                if !data.is_empty() && data.len() <= 512 * 1024 {
                    bytes = Some(data);
                    break;
                }
            }
        }
    }
    let _ = std::fs::remove_file(&output_path);
    bytes
}

/// Removes every audio stream from a finished media file with ffmpeg stream
/// copy, replacing the file in place. Used by the Mute download mode for
/// combined-only sources that yt-dlp could not fetch as video-only.
pub fn strip_audio(app_data_dir: &Path, file_path: &Path) -> Result<(), String> {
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
    let output = hidden_command(&ffmpeg)
        .args(&args)
        .output()
        .map_err(|error| {
            crate::errors::raise("tool.spawn_failed", format!("cannot start ffmpeg: {error}"))
        })?;
    if !output.status.success() {
        let _ = std::fs::remove_file(&temp_path);
        let stderr = String::from_utf8_lossy(&output.stderr);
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

fn run_with_timeout(binary: &Path, args: &[String], timeout: Duration) -> Option<Output> {
    let mut child = hidden_command(binary)
        .args(args)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .ok()?;
    let start = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) => {
                if start.elapsed() >= timeout {
                    let _ = child.kill();
                    let _ = child.wait();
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
    }
    child.wait_with_output().ok()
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
pub fn probe_playlist_with_title(binary: &Path, url: &str) -> (String, Vec<PlaylistEntry>) {
    let args = build_flat_playlist_args(url);
    let Some(output) = run_with_timeout(binary, &args, Duration::from_secs(45)) else {
        return (String::new(), Vec::new());
    };
    if !output.status.success() {
        return (String::new(), Vec::new());
    }
    parse_flat_playlist_document(&String::from_utf8_lossy(&output.stdout))
}

pub fn parse_flat_playlist_document(raw: &str) -> (String, Vec<PlaylistEntry>) {
    let Ok(root) = serde_json::from_str::<serde_json::Value>(raw) else {
        return (String::new(), Vec::new());
    };
    let title = root
        .get("title")
        .and_then(|value| value.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    let Some(entries) = root.get("entries").and_then(|value| value.as_array()) else {
        return (title, Vec::new());
    };
    let mut out = Vec::new();
    for entry in entries {
        if entry.get("_type").and_then(|value| value.as_str()) == Some("playlist") {
            continue;
        }
        let url = entry
            .get("webpage_url")
            .or_else(|| entry.get("url"))
            .and_then(|value| value.as_str())
            .unwrap_or("")
            .trim()
            .to_string();
        if !(url.starts_with("http://") || url.starts_with("https://")) {
            continue;
        }
        let video_id = entry
            .get("id")
            .and_then(|value| value.as_str())
            .unwrap_or("")
            .to_string();
        let title = entry
            .get("title")
            .and_then(|value| value.as_str())
            .unwrap_or("")
            .to_string();
        let extractor = entry
            .get("extractor_key")
            .or_else(|| entry.get("extractor"))
            .and_then(|value| value.as_str())
            .unwrap_or("")
            .to_string();
        out.push(PlaylistEntry {
            url,
            title,
            extractor,
            video_id,
        });
    }
    (title, out)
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

pub const PROGRESS_TEMPLATE: &str = "download:ZYLRAPROG:%(progress._percent_str)s|%(progress._speed_str)s|%(progress._eta_str)s|%(progress.fragment_index)s|%(progress.fragment_count)s|%(progress.downloaded_bytes)s|%(progress.total_bytes)s|%(progress.total_bytes_estimate)s";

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
    let total_bytes = parse_optional_bytes(parts.next().unwrap_or(""))
        .or_else(|| parse_optional_bytes(parts.next().unwrap_or("")));
    Some(ProgressUpdate {
        percent: percent.clamp(0.0, 100.0),
        speed,
        eta,
        fragment_index,
        fragment_count,
        speed_bps,
        downloaded_bytes,
        total_bytes,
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
    })
}

#[cfg(test)]
pub fn build_download_args(item: &QueueRow, output_path: &Path) -> Result<Vec<String>, String> {
    build_download_args_with_tools(item, output_path, None)
}

pub fn build_download_args_with_tools(
    item: &QueueRow,
    output_path: &Path,
    app_data_dir: Option<&Path>,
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
        if mute {
            // A muted download needs no companion audio stream; combined-only
            // sources fall back to the file itself and are stripped afterwards.
            args.push(video_fmt.to_string());
        } else if !audio_fmt.is_empty() && !is_audio_extract {
            args.push(format!("{video_fmt}+{audio_fmt}/{video_fmt}"));
        } else {
            args.push(format!("{video_fmt}+ba/{video_fmt}/b"));
        }
    } else if !mute && (force_audio || video_fmt == "audio_only" || is_audio_extract) {
        let target = if is_audio_extract {
            audio_fmt.to_ascii_lowercase()
        } else {
            "mp3".to_string()
        };
        args.push("-f".to_string());
        args.push("ba/b".to_string());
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
    if item.embed_thumbnail && cover_allowed {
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

    args.push("-o".to_string());
    args.push(output_path.to_string_lossy().into_owned());
    args.push("--".to_string());
    args.push(item.url.clone());
    Ok(args)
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
        };
        let args = build_download_args(&item, Path::new("/tmp/out.mp4")).unwrap();
        let idx = args.iter().position(|a| a == "-f").unwrap();
        assert_eq!(args[idx + 1], "137+251/137");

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
        assert_eq!(flag_value(&args, "-f"), Some("137+ba/137/b"));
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
        assert_eq!(flag_value(&args, "-f"), Some("137"));
    }

    #[test]
    fn strip_audio_classifies_missing_file() {
        let error =
            strip_audio(Path::new("/tmp"), Path::new("/tmp/zylra-missing-file.mp4")).unwrap_err();
        let (code, detail) = crate::errors::parse(&error).expect("tagged error");
        assert_eq!(code, "download.postprocess_failed");
        assert!(detail.contains("missing"));
    }
}
