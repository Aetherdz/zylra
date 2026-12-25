use super::*;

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

pub(super) fn candidate_names(name: &str) -> Vec<String> {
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
pub(super) fn is_executable(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    path.metadata()
        .map(|meta| meta.is_file() && meta.permissions().mode() & 0o111 != 0)
        .unwrap_or(false)
}

#[cfg(not(unix))]
pub(super) fn is_executable(path: &Path) -> bool {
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
