//! Loopback HTTP bridge for future browser-extension integrations.
//!
//! Binds to 127.0.0.1 only and requires `Authorization: Bearer <token>`.
//! The token is written to `<app-data>/bridge_token` on first launch.

use std::path::Path;
use std::sync::Arc;

use tauri::AppHandle;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

use crate::models::NewQueueItem;
use crate::router;
use crate::validate;
use crate::AppState;

pub const DEFAULT_PORT: u16 = 47654;

pub fn load_or_create_token(app_data_dir: &Path) -> Result<String, String> {
    let path = app_data_dir.join("bridge_token");
    if let Ok(existing) = std::fs::read_to_string(&path) {
        let trimmed = existing.trim().to_string();
        if trimmed.len() >= 24 {
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                // Older builds might have left the token readable by others.
                let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600));
            }
            return Ok(trimmed);
        }
    }
    // 32 bytes from the OS CSPRNG. PID/timestamp-derived tokens are guessable.
    let mut bytes = [0_u8; 32];
    getrandom::getrandom(&mut bytes)
        .map_err(|error| format!("cannot read OS randomness for bridge token: {error}"))?;
    let mut token = String::with_capacity(70);
    token.push_str("zylra_");
    for byte in bytes {
        token.push_str(&format!("{byte:02x}"));
    }
    write_token_private(&path, &token)?;
    Ok(token)
}

#[cfg(unix)]
fn write_token_private(path: &Path, token: &str) -> Result<(), String> {
    use std::io::Write;
    use std::os::unix::fs::OpenOptionsExt;
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .open(path)
        .map_err(|error| format!("cannot create bridge token: {error}"))?;
    file.write_all(token.as_bytes())
        .map_err(|error| format!("cannot write bridge token: {error}"))?;
    Ok(())
}

#[cfg(not(unix))]
fn write_token_private(path: &Path, token: &str) -> Result<(), String> {
    std::fs::write(path, token).map_err(|error| format!("cannot write bridge token: {error}"))
}

struct Request {
    method: String,
    path: String,
    query: String,
    authorization: String,
    range: Option<String>,
    body: String,
}

fn parse_request(raw: &str) -> Option<Request> {
    let mut lines = raw.split("\r\n");
    let request_line = lines.next()?;
    let mut parts = request_line.split_whitespace();
    let method = parts.next()?.to_string();
    let target = parts.next()?.to_string();
    let (path, query) = match target.split_once('?') {
        Some((path, query)) => (path.to_string(), query.to_string()),
        None => (target, String::new()),
    };
    let mut authorization = String::new();
    let mut range = None;
    for line in lines {
        if line.is_empty() {
            break;
        }
        if let Some((name, value)) = line.split_once(':') {
            if name.trim().eq_ignore_ascii_case("authorization") {
                authorization = value.trim().to_string();
            } else if name.trim().eq_ignore_ascii_case("range") {
                range = Some(value.trim().to_string());
            }
        }
    }
    let body = raw
        .split_once("\r\n\r\n")
        .map(|(_, body)| body.to_string())
        .unwrap_or_default();
    Some(Request {
        method,
        path,
        query,
        authorization,
        range,
        body,
    })
}

fn urls_from_request(request: &Request) -> Vec<String> {
    let mut urls: Vec<String> = url::form_urlencoded::parse(request.query.as_bytes())
        .filter(|(key, _)| key == "url")
        .map(|(_, value)| value.trim().to_string())
        .filter(|value| !value.is_empty())
        .collect();
    if urls.is_empty() && !request.body.trim().is_empty() {
        if let Ok(value) = serde_json::from_str::<serde_json::Value>(&request.body) {
            if let Some(list) = value.get("urls").and_then(|item| item.as_array()) {
                for item in list {
                    if let Some(text) = item.as_str() {
                        let text = text.trim().to_string();
                        if !text.is_empty() {
                            urls.push(text);
                        }
                    }
                }
            } else if let Some(text) = value.get("url").and_then(|item| item.as_str()) {
                urls.push(text.trim().to_string());
            }
        }
    }
    urls
}

fn insert_urls(state: &AppState, urls: &[String]) -> Vec<String> {
    let settings = match state.db.get_settings() {
        Ok(settings) => settings,
        Err(_) => return Vec::new(),
    };
    let template = match crate::validate::template_for_style(&settings.template_style) {
        Some(style_template) => style_template.to_string(),
        None => settings.template.clone(),
    };
    let batch_id = crate::util::new_batch_id();
    let mut added = Vec::new();
    for (sequence, raw) in urls.iter().take(50).enumerate() {
        let Ok(parsed) = validate::validate_url(raw) else {
            continue;
        };
        let url = parsed.to_string();
        if let Ok(Some(_)) = state.db.find_duplicate_url(&url) {
            continue;
        }
        let engine = router::resolve_engine("auto", &url);
        let category = router::category_for(&url, "");
        let item = NewQueueItem {
            url: url.clone(),
            title: String::new(),
            extractor: String::new(),
            video_id: String::new(),
            preset: settings.preset.clone(),
            template: template.clone(),
            download_dir: settings.download_dir.clone(),
            concurrent_fragments: settings.concurrent_fragments,
            sponsorblock_enabled: settings.sponsorblock_enabled,
            sponsorblock_mode: settings.sponsorblock_mode.clone(),
            sponsorblock_categories: settings.sponsorblock_categories.clone(),
            trim_start: String::new(),
            trim_end: String::new(),
            proxy: settings.proxy.clone(),
            rate_limit: settings.rate_limit.clone(),
            engine,
            thumbnail_url: String::new(),
            connections: settings.idm_connections,
            allow_playlist: false,
            download_subtitles: false,
            subtitle_langs: String::new(),
            category,
            video_format_id: String::new(),
            audio_format_id: String::new(),
            batch_id: batch_id.clone(),
            group_id: format!("{batch_id}.{}", sequence + 1),
            playlist_title: String::new(),
            archive_json: String::new(),
            not_before: 0,
            download_mode: "auto".to_string(),
            video_codec: settings.video_codec.clone(),
            video_container: settings.video_container.clone(),
            embed_metadata: settings.embed_metadata,
            embed_thumbnail: settings.embed_thumbnail,
        };
        if state.db.insert_queue(&item).is_ok() {
            added.push(url);
        }
    }
    added
}

fn response(status: &str, body: &str) -> String {
    format!(
        "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )
}

fn find_header_end(raw: &[u8]) -> Option<usize> {
    raw.windows(4).position(|window| window == b"\r\n\r\n")
}

fn header_value_from(raw: &[u8], header_end: usize, name: &str) -> Option<String> {
    let head = std::str::from_utf8(&raw[..header_end]).ok()?;
    for line in head.split("\r\n").skip(1) {
        if let Some((key, value)) = line.split_once(':') {
            if key.trim().eq_ignore_ascii_case(name) {
                return Some(value.trim().to_string());
            }
        }
    }
    None
}

pub fn start(app: AppHandle, state: AppState, token: Arc<String>) {
    tauri::async_runtime::spawn(async move {
        // Prefer the well-known port so bookmarked extension settings keep
        // working; fall back to an ephemeral port when it is already taken.
        let listener = match TcpListener::bind(("127.0.0.1", DEFAULT_PORT)).await {
            Ok(listener) => listener,
            Err(_) => match TcpListener::bind(("127.0.0.1", 0)).await {
                Ok(listener) => listener,
                Err(_) => return,
            },
        };
        if let Ok(address) = listener.local_addr() {
            state
                .bridge_port
                .store(address.port(), std::sync::atomic::Ordering::Relaxed);
        }
        loop {
            let Ok((mut stream, _)) = listener.accept().await else {
                continue;
            };
            let state = state.clone();
            let token = token.clone();
            let app = app.clone();
            tokio::spawn(async move {
                let mut buffer = vec![0_u8; 16 * 1024];
                let mut raw = Vec::new();
                let mut header_end: Option<usize> = None;
                let mut body_length = 0_usize;
                loop {
                    match stream.read(&mut buffer).await {
                        Ok(0) => break,
                        Ok(read) => {
                            raw.extend_from_slice(&buffer[..read]);
                            if header_end.is_none() {
                                if let Some(position) = find_header_end(&raw) {
                                    let end = position + 4;
                                    header_end = Some(end);
                                    body_length =
                                        header_value_from(&raw, position, "content-length")
                                            .and_then(|value| value.parse::<usize>().ok())
                                            .unwrap_or(0)
                                            .min(1024 * 1024);
                                }
                            }
                            if let Some(end) = header_end {
                                if raw.len() >= end + body_length {
                                    break;
                                }
                            }
                            if raw.len() > 2 * 1024 * 1024 {
                                break;
                            }
                        }
                        Err(_) => break,
                    }
                }
                let text = String::from_utf8_lossy(&raw);
                let Some(request) = parse_request(&text) else {
                    let _ = stream
                        .write_all(
                            response("400 Bad Request", "{\"error\":\"bad request\"}").as_bytes(),
                        )
                        .await;
                    return;
                };
                if (request.method == "GET" || request.method == "HEAD") && request.path == "/media"
                {
                    crate::player::serve_media_stream(
                        &mut stream,
                        &state,
                        &request.method,
                        &request.query,
                        request.range.as_deref(),
                        &token,
                    )
                    .await;
                    return;
                }
                let expected = format!("Bearer {}", token);
                let authorized =
                    crate::ext_bridge::token_matches(&expected, &request.authorization);
                let payload = match (request.method.as_str(), request.path.as_str()) {
                    ("GET", "/health") => response("200 OK", "{\"ok\":true,\"app\":\"zylra\"}"),
                    ("OPTIONS", _) => response("204 No Content", ""),
                    ("POST", "/add") if authorized => {
                        let urls = urls_from_request(&request);
                        if urls.is_empty() {
                            response("400 Bad Request", "{\"error\":\"no urls\"}")
                        } else {
                            let added = insert_urls(&state, &urls);
                            if !added.is_empty() {
                                crate::emit::emit_main_empty(&app, "queue-changed");
                            }
                            let body = serde_json::json!({
                                "added": added.len(),
                                "urls": added,
                            })
                            .to_string();
                            response("200 OK", &body)
                        }
                    }
                    ("POST", "/add") => response(
                        "401 Unauthorized",
                        "{\"error\":\"missing or invalid token\"}",
                    ),
                    _ => response("404 Not Found", "{\"error\":\"not found\"}"),
                };
                let _ = stream.write_all(payload.as_bytes()).await;
            });
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn request_parsing_extracts_query_and_auth() {
        let raw = "POST /add?url=https%3A%2F%2Fexample.com%2Fa HTTP/1.1\r\nHost: localhost\r\nAuthorization: Bearer zylra_test\r\n\r\n";
        let request = parse_request(raw).unwrap();
        assert_eq!(request.method, "POST");
        assert_eq!(request.path, "/add");
        assert_eq!(request.authorization, "Bearer zylra_test");
        let urls = urls_from_request(&request);
        assert_eq!(urls, vec!["https://example.com/a".to_string()]);
    }

    #[test]
    fn request_parsing_accepts_json_body() {
        let raw = "POST /add HTTP/1.1\r\nAuthorization: Bearer t\r\n\r\n{\"urls\":[\"https://example.com/b\"]}";
        let request = parse_request(raw).unwrap();
        assert_eq!(
            urls_from_request(&request),
            vec!["https://example.com/b".to_string()]
        );
    }
}
