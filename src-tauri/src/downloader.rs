use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use futures_util::StreamExt;
use reqwest::header::{CONTENT_RANGE, RANGE};
use reqwest::redirect::Policy;
use reqwest::StatusCode;
use tokio::io::AsyncWriteExt;
use url::Url;

#[allow(dead_code)]
#[derive(Debug, Clone)]
pub struct DownloadOutcome {
    pub bytes: u64,
    pub resumed: bool,
    pub final_path: PathBuf,
}

pub fn part_path(dest: &Path) -> PathBuf {
    let mut raw = dest.as_os_str().to_os_string();
    raw.push(".part");
    PathBuf::from(raw)
}

pub use crate::util::{is_sha256_hex, sha256_file, sha256_hex};

pub fn build_client(require_https: bool) -> Result<reqwest::Client, String> {
    let builder = reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(30))
        .user_agent("Zylra/0.1.0");
    let builder = if require_https {
        builder.redirect(Policy::custom(|attempt| {
            if attempt.url().scheme() == "https" {
                attempt.follow()
            } else {
                attempt.error(std::io::Error::new(
                    std::io::ErrorKind::PermissionDenied,
                    "non-HTTPS redirect blocked",
                ))
            }
        }))
    } else {
        builder.redirect(Policy::limited(10))
    };
    builder
        .build()
        .map_err(|error| format!("cannot build HTTP client: {error}"))
}

pub async fn download(
    url: &str,
    dest: &Path,
    expected_sha256: Option<&str>,
    require_https: bool,
) -> Result<DownloadOutcome, String> {
    let parsed = Url::parse(url).map_err(|_| "download URL is not valid".to_string())?;
    match parsed.scheme() {
        "http" => {
            if require_https {
                return Err("download requires HTTPS".to_string());
            }
        }
        "https" => {}
        _ => return Err("download URL must use HTTP or HTTPS".to_string()),
    }
    let expected = match expected_sha256 {
        Some(value) => {
            let cleaned = value.trim().to_ascii_lowercase();
            if !is_sha256_hex(&cleaned) {
                return Err("expected SHA-256 is not a 64 character hex string".to_string());
            }
            Some(cleaned)
        }
        None => None,
    };

    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent)
            .map_err(|error| format!("cannot create download directory: {error}"))?;
    }

    let part = part_path(dest);
    let existing = if part.exists() {
        fs::metadata(&part)
            .map_err(|error| format!("cannot read partial file: {error}"))?
            .len()
    } else {
        0
    };

    let client = build_client(require_https)?;
    let mut request = client.get(url);
    if existing > 0 {
        request = request.header(RANGE, format!("bytes={existing}-"));
    }
    let response = request
        .send()
        .await
        .map_err(|error| format!("download request failed: {error}"))?;

    if require_https && response.url().scheme() != "https" {
        return Err("download response is not HTTPS".to_string());
    }

    let status = response.status();
    if status == StatusCode::RANGE_NOT_SATISFIABLE {
        return Err("server rejected the resume range; partial file kept".to_string());
    }
    if !status.is_success() {
        return Err(format!("download failed with HTTP status {status}"));
    }

    let resumed = existing > 0 && status == StatusCode::PARTIAL_CONTENT;
    if resumed {
        if let Some(content_range) = response
            .headers()
            .get(CONTENT_RANGE)
            .and_then(|value| value.to_str().ok())
        {
            let start = content_range
                .strip_prefix("bytes ")
                .and_then(|value| value.split('-').next())
                .and_then(|value| value.trim().parse::<u64>().ok());
            if start != Some(existing) {
                return Err("server returned an unexpected resume range".to_string());
            }
        }
    }

    let mut file = if resumed {
        tokio::fs::OpenOptions::new()
            .append(true)
            .open(&part)
            .await
            .map_err(|error| format!("cannot open partial file: {error}"))?
    } else {
        tokio::fs::File::create(&part)
            .await
            .map_err(|error| format!("cannot create partial file: {error}"))?
    };

    let mut stream = response.bytes_stream();
    while let Some(chunk) = stream.next().await {
        let chunk =
            chunk.map_err(|error| format!("download interrupted, partial file kept: {error}"))?;
        file.write_all(&chunk)
            .await
            .map_err(|error| format!("download interrupted, partial file kept: {error}"))?;
    }
    file.flush()
        .await
        .map_err(|error| format!("cannot flush partial file: {error}"))?;
    drop(file);

    let size = fs::metadata(&part)
        .map_err(|error| format!("cannot read downloaded size: {error}"))?
        .len();

    if let Some(expected) = expected {
        let hash_path = part.clone();
        let actual = tokio::task::spawn_blocking(move || sha256_file(&hash_path))
            .await
            .map_err(|error| format!("cannot verify downloaded file: {error}"))??;
        if actual != expected {
            let _ = fs::remove_file(&part);
            return Err(format!(
                "SHA-256 mismatch: expected {expected}, got {actual}"
            ));
        }
    }

    if dest.exists() {
        fs::remove_file(dest)
            .map_err(|error| format!("cannot replace existing destination: {error}"))?;
    }
    fs::rename(&part, dest)
        .map_err(|error| format!("cannot move partial file into place: {error}"))?;

    Ok(DownloadOutcome {
        bytes: size,
        resumed,
        final_path: dest.to_path_buf(),
    })
}

/// Runs [`download`] on Tauri's shared async runtime. Only call this from
/// synchronous code running on a blocking or plain OS thread (tool updates);
/// it must never be called from inside an async task.
pub fn download_blocking(
    url: &str,
    dest: &Path,
    expected_sha256: Option<&str>,
    require_https: bool,
) -> Result<DownloadOutcome, String> {
    tauri::async_runtime::block_on(download(url, dest, expected_sha256, require_https))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::thread;
    use std::time::Duration;

    static COUNTER: AtomicU64 = AtomicU64::new(0);

    #[derive(Clone, Copy, PartialEq)]
    enum RangeMode {
        Honor,
        Ignore,
    }

    fn test_dir() -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "zylra-downloader-{}-{}",
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn serve(body: Vec<u8>, mode: RangeMode) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        thread::spawn(move || {
            if let Ok((mut stream, _)) = listener.accept() {
                let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
                let mut request = Vec::new();
                let mut buffer = [0_u8; 1024];
                loop {
                    match stream.read(&mut buffer) {
                        Ok(0) => break,
                        Ok(read) => {
                            request.extend_from_slice(&buffer[..read]);
                            if request.windows(4).any(|window| window == b"\r\n\r\n") {
                                break;
                            }
                        }
                        Err(_) => break,
                    }
                }
                let text = String::from_utf8_lossy(&request);
                let start = if mode == RangeMode::Honor {
                    text.lines()
                        .find_map(|line| {
                            line.trim()
                                .to_ascii_lowercase()
                                .strip_prefix("range:")
                                .map(|value| value.to_string())
                        })
                        .and_then(|value| {
                            value
                                .trim()
                                .strip_prefix("bytes=")
                                .and_then(|value| value.split('-').next())
                                .and_then(|value| value.trim().parse::<usize>().ok())
                        })
                        .unwrap_or(0)
                } else {
                    0
                };

                if start > 0 && start < body.len() {
                    let remaining = &body[start..];
                    let header = format!(
                        "HTTP/1.1 206 Partial Content\r\nContent-Length: {}\r\nContent-Range: bytes {}-{}/{}\r\nAccept-Ranges: bytes\r\nConnection: close\r\n\r\n",
                        remaining.len(),
                        start,
                        body.len() - 1,
                        body.len()
                    );
                    let _ = stream.write_all(header.as_bytes());
                    let _ = stream.write_all(remaining);
                } else {
                    let header = format!(
                        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nAccept-Ranges: bytes\r\nConnection: close\r\n\r\n",
                        body.len()
                    );
                    let _ = stream.write_all(header.as_bytes());
                    let _ = stream.write_all(&body);
                }
            }
        });
        format!("http://{address}/file")
    }

    #[tokio::test]
    async fn downloads_fresh_file() {
        let dir = test_dir();
        let dest = dir.join("file.bin");
        let body = b"hello zylra".to_vec();
        let url = serve(body.clone(), RangeMode::Honor);
        let outcome = download(&url, &dest, None, false).await.unwrap();
        assert_eq!(fs::read(&dest).unwrap(), body);
        assert_eq!(outcome.bytes, body.len() as u64);
        assert!(!outcome.resumed);
        assert!(!part_path(&dest).exists());
        let _ = fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn resumes_from_part_file_with_range() {
        let dir = test_dir();
        let dest = dir.join("file.bin");
        let body = b"0123456789abcdefghij".to_vec();
        let part = part_path(&dest);
        fs::write(&part, &body[..7]).unwrap();
        let url = serve(body.clone(), RangeMode::Honor);
        let outcome = download(&url, &dest, None, false).await.unwrap();
        assert!(outcome.resumed);
        assert_eq!(fs::read(&dest).unwrap(), body);
        assert!(!part.exists());
        let _ = fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn restarts_when_server_ignores_range() {
        let dir = test_dir();
        let dest = dir.join("file.bin");
        let body = b"abcdefghij".to_vec();
        let part = part_path(&dest);
        fs::write(&part, b"abc").unwrap();
        let url = serve(body.clone(), RangeMode::Ignore);
        let outcome = download(&url, &dest, None, false).await.unwrap();
        assert!(!outcome.resumed);
        assert_eq!(fs::read(&dest).unwrap(), body);
        let _ = fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn verifies_sha256() {
        let dir = test_dir();
        let dest = dir.join("file.bin");
        let body = b"checksum me".to_vec();
        let digest = sha256_hex(&body);
        let url = serve(body.clone(), RangeMode::Honor);
        download(&url, &dest, Some(&digest), false).await.unwrap();
        assert_eq!(fs::read(&dest).unwrap(), body);
        let _ = fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn rejects_bad_sha256_and_keeps_destination_absent() {
        let dir = test_dir();
        let dest = dir.join("file.bin");
        let body = b"checksum me".to_vec();
        let url = serve(body, RangeMode::Honor);
        let wrong = "0".repeat(64);
        assert!(download(&url, &dest, Some(&wrong), false).await.is_err());
        assert!(!dest.exists());
        assert!(!part_path(&dest).exists());
        let _ = fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn https_requirement_is_enforced() {
        let dir = test_dir();
        let dest = dir.join("file.bin");
        let url = serve(b"nope".to_vec(), RangeMode::Honor);
        let error = download(&url, &dest, None, true).await.unwrap_err();
        assert!(error.contains("HTTPS"));
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn download_blocking_runs_on_the_shared_runtime() {
        let dir = test_dir();
        let dest = dir.join("file.bin");
        let body = b"blocking bridge".to_vec();
        let url = serve(body.clone(), RangeMode::Honor);
        let outcome = download_blocking(&url, &dest, None, false).unwrap();
        assert_eq!(fs::read(&dest).unwrap(), body);
        assert_eq!(outcome.bytes, body.len() as u64);
        let _ = fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn download_blocking_works_from_spawn_blocking() {
        let dir = test_dir();
        let dest = dir.join("file.bin");
        let body = b"tool update worker".to_vec();
        let url = serve(body.clone(), RangeMode::Honor);
        let worker_dest = dest.clone();
        let outcome = tauri::async_runtime::spawn_blocking(move || {
            download_blocking(&url, &worker_dest, None, false)
        })
        .await
        .unwrap()
        .unwrap();
        assert_eq!(fs::read(&dest).unwrap(), body);
        assert_eq!(outcome.bytes, body.len() as u64);
        let _ = fs::remove_dir_all(dir);
    }
}
