//! Authenticated loopback HTTP range streaming + optional FFmpeg remux helper
//! for Zylra's built-in Rust media player.

use std::path::{Path, PathBuf};

use tokio::fs::File;
use tokio::io::{AsyncReadExt, AsyncSeekExt, AsyncWriteExt};
use tokio::net::TcpStream;

use crate::ytdlp;
use crate::AppState;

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
        "mp3" => ("audio/mpeg", true),
        "m4a" | "aac" => ("audio/mp4", true),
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

pub fn prepare_remux_if_needed(
    app_data_dir: &Path,
    kind: &str,
    id: i64,
    source: &Path,
) -> (PathBuf, bool) {
    if !needs_remux(source) {
        return (source.to_path_buf(), false);
    }
    let cached = remux_cache_path(app_data_dir, kind, id);
    if cached.is_file() {
        return (cached, true);
    }
    let Some(ffmpeg) = ytdlp::resolve_ffmpeg(app_data_dir) else {
        return (source.to_path_buf(), false);
    };
    if let Some(parent) = cached.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let temp = cached.with_extension("mp4.part");
    let status = ytdlp::hidden_command(&ffmpeg)
        .args([
            "-y",
            "-loglevel",
            "error",
            "-i",
            &source.to_string_lossy(),
            "-c:v",
            "copy",
            "-c:a",
            "aac",
            "-movflags",
            "+faststart",
            &temp.to_string_lossy(),
        ])
        .status();
    match status {
        Ok(exit) if exit.success() && temp.is_file() => {
            if std::fs::rename(&temp, &cached).is_ok() {
                enforce_cache_limit(app_data_dir, 2 * 1024 * 1024 * 1024);
                return (cached, true);
            }
        }
        _ => {
            let _ = std::fs::remove_file(&temp);
        }
    }
    (source.to_path_buf(), false)
}

/// Removes the remuxed playback copies that belong to one queue/history item.
pub fn clear_cached_item(app_data_dir: &Path, id: i64) {
    let dir = app_data_dir.join("playback-cache");
    for kind in ["queue", "history"] {
        let _ = std::fs::remove_file(dir.join(format!("{kind}-{id}.mp4")));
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

/// Keeps the playback cache under `limit_bytes`, evicting the oldest files
/// first. Remuxed copies are reproducible, so eviction is always safe.
pub fn enforce_cache_limit(app_data_dir: &Path, limit_bytes: u64) {
    let dir = app_data_dir.join("playback-cache");
    let Ok(entries) = std::fs::read_dir(&dir) else {
        return;
    };
    let mut files: Vec<(std::time::SystemTime, u64, PathBuf)> = entries
        .flatten()
        .filter_map(|entry| {
            let path = entry.path();
            let metadata = entry.metadata().ok()?;
            if !metadata.is_file()
                || path.extension().and_then(|value| value.to_str()) != Some("mp4")
            {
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
        if std::fs::remove_file(&path).is_ok() {
            total = total.saturating_sub(size);
        }
    }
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

    if token != expected_token {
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

    let Ok(Some((_, raw_path))) = state.db.get_playable_item(&kind, id) else {
        let _ = stream
            .write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
            .await;
        return;
    };

    let mut path = PathBuf::from(&raw_path);
    if remux {
        let cached = remux_cache_path(&state.app_data_dir, &kind, id);
        if cached.is_file() {
            path = cached;
        }
    }

    if !path.is_file() {
        let _ = stream
            .write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
            .await;
        return;
    }

    let Ok(mut file) = File::open(&path).await else {
        let _ = stream
            .write_all(b"HTTP/1.1 500 Internal Server Error\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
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
            "HTTP/1.1 206 Partial Content\r\nContent-Type: {mime}\r\nAccept-Ranges: bytes\r\nContent-Range: bytes {start}-{end}/{total}\r\nContent-Length: {len}\r\nAccess-Control-Allow-Origin: *\r\nConnection: close\r\n\r\n"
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
        "HTTP/1.1 200 OK\r\nContent-Type: {mime}\r\nAccept-Ranges: bytes\r\nContent-Length: {total}\r\nAccess-Control-Allow-Origin: *\r\nConnection: close\r\n\r\n"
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
    let mut buf = vec![0_u8; 64 * 1024];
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
        assert!(needs_remux(Path::new("movie.mkv")));
        assert!(!needs_remux(Path::new("movie.mp4")));
    }
}
