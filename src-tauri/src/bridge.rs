//! Loopback HTTP bridge for browser-extension integrations.
//!
//! Binds to 127.0.0.1 only and requires `Authorization: Bearer <token>` for
//! `POST /add`. The token is written to `<app-data>/bridge_token` on first
//! launch (0600 on Unix). Everything else is fixed in this module; there is
//! no user configuration.
//!
//! # Policy
//!
//! * **Host** (all requests, including `/health`, `/media` and `OPTIONS`):
//!   the `Host` header must be exactly `127.0.0.1:<bound-port>` or
//!   `localhost:<bound-port>` (host compared ASCII-case-insensitively, OWS
//!   trimmed, exact port). This blocks DNS-rebinding pages that resolve their
//!   own hostname to 127.0.0.1. A missing or blank `Host` gets
//!   `400 Bad Request`; any other value (wrong port, another name, IPv6,
//!   duplicate `Host`) gets `403 Forbidden`. Both carry a JSON error body.
//! * **Origin** (all requests): missing or blank `Origin` is allowed — native
//!   clients, curl, media elements and Tauri WebView media requests send no
//!   `Origin`. The only allowed origins are the two pinned browser-extension
//!   origins from `ext_install.rs`:
//!   `chrome-extension://<CHROME_EXTENSION_ID>` and
//!   `chrome-extension://<EDGE_ADDONS_EXTENSION_ID>` (scheme/id compared
//!   ASCII-case-insensitively, surrounding OWS trimmed, canonical lower-case
//!   form reflected). Every web origin — including `http://localhost:*`,
//!   `http://127.0.0.1:*`, Tauri webview origins and arbitrary `http(s)://`
//!   sites — as well as `Origin: null`, unknown extensions and duplicate
//!   `Origin` headers gets `403 Forbidden`. There is no debug-only web-origin
//!   exception. Responses to an allowed origin carry CORS headers
//!   (`Access-Control-Allow-Origin` echoing only the canonical pinned value,
//!   `Vary: Origin`, `Access-Control-Allow-Headers`,
//!   `Access-Control-Allow-Methods`), including errors and `204` preflight
//!   replies. Requests without an `Origin` get no CORS headers. `OPTIONS`
//!   needs no Bearer token. `GET /media` is handled by
//!   `player::serve_media_stream`, which writes its own headers and streams
//!   to media elements without CORS; its auth and Range behavior are
//!   unchanged.
//! * **Limits**: the request head (request line + headers + `CRLFCRLF`) is
//!   capped at 16 KiB while reading -> `431 Request Header Fields Too Large`.
//!   Request bodies are capped at 1 MiB: a declared `Content-Length` over the
//!   cap gets `413 Payload Too Large` without reading the body, and an
//!   oversized body read is also refused with `413`. Malformed or duplicate
//!   `Content-Length` gets `400 Bad Request`. Authorized `POST /add` and
//!   `POST /rpc` require `Content-Type: application/json` (parameters after
//!   `;` are ignored and the media type is compared ASCII-case-insensitively);
//!   a missing, duplicate or other `Content-Type` gets
//!   `415 Unsupported Media Type` (`/rpc` uses the `{"ok":false,...}`
//!   envelope). Every response uses `Connection: close`.

use std::path::Path;
use std::sync::Arc;

use serde_json::{json, Value};
use tauri::AppHandle;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

use crate::models::{DownloadOptions, NewQueueItem};
use crate::router;
use crate::validate;
use crate::AppState;

pub const DEFAULT_PORT: u16 = 47654;

/// Maximum size of the request line, headers and their terminating `CRLFCRLF`.
const MAX_HEADER_BYTES: usize = 16 * 1024;
/// Maximum request body accepted for `POST /add` and `POST /rpc`.
const MAX_BODY_BYTES: usize = 1024 * 1024;

const CORS_ALLOW_HEADERS: &str = "Authorization, Content-Type";
const CORS_ALLOW_METHODS: &str = "GET, POST, OPTIONS";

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

/// Writes the bound loopback port as plain decimal digits (0600 on Unix),
/// matching the `bridge_token` permissions. Returns `Err` without affecting
/// the running bridge when the file cannot be written.
pub fn write_bridge_port_file(app_data_dir: &Path, port: u16) -> Result<(), String> {
    write_port_private(&app_data_dir.join("bridge_port"), port)
}

#[cfg(unix)]
fn write_port_private(path: &Path, port: u16) -> Result<(), String> {
    use std::io::Write;
    use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .open(path)
        .map_err(|error| format!("cannot create bridge port file: {error}"))?;
    file.write_all(port.to_string().as_bytes())
        .map_err(|error| format!("cannot write bridge port file: {error}"))?;
    // An older file may already exist with wider permissions; tighten it.
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))
        .map_err(|error| format!("cannot restrict bridge port file: {error}"))?;
    Ok(())
}

#[cfg(not(unix))]
fn write_port_private(path: &Path, port: u16) -> Result<(), String> {
    std::fs::write(path, port.to_string())
        .map_err(|error| format!("cannot write bridge port file: {error}"))
}

struct Request {
    method: String,
    path: String,
    query: String,
    /// Header names lower-cased, values trimmed of optional whitespace.
    headers: Vec<(String, String)>,
    authorization: String,
    range: Option<String>,
    body: String,
}

fn is_token_char(byte: u8) -> bool {
    byte.is_ascii_alphanumeric()
        || matches!(
            byte,
            b'!' | b'#'
                | b'$'
                | b'%'
                | b'&'
                | b'\''
                | b'*'
                | b'+'
                | b'-'
                | b'.'
                | b'^'
                | b'_'
                | b'`'
                | b'|'
                | b'~'
        )
}

#[cfg(test)]
fn parse_request(raw: &str) -> Option<Request> {
    let (head, body) = raw.split_once("\r\n\r\n").unwrap_or((raw, ""));
    parse_request_parts(head, body)
}

fn parse_request_parts(head: &str, body: &str) -> Option<Request> {
    let mut lines = head.split("\r\n");
    let request_line = lines.next()?;
    let mut parts = request_line.split_whitespace();
    let method = parts.next()?;
    let target = parts.next()?;
    let (path, query) = match target.split_once('?') {
        Some((path, query)) => (path.to_string(), query.to_string()),
        None => (target.to_string(), String::new()),
    };
    let mut headers: Vec<(String, String)> = Vec::new();
    let mut authorization = String::new();
    let mut range = None;
    for line in lines {
        if line.is_empty() {
            continue;
        }
        // Obsolete line folding is rejected instead of guessed at.
        if line.starts_with([' ', '\t']) {
            return None;
        }
        let (name, value) = line.split_once(':')?;
        if name.is_empty() || !name.bytes().all(is_token_char) {
            return None;
        }
        let name = name.to_ascii_lowercase();
        let value = value.trim_matches([' ', '\t']);
        match name.as_str() {
            "authorization" => authorization = value.to_string(),
            "range" => range = Some(value.to_string()),
            _ => {}
        }
        headers.push((name, value.to_string()));
    }
    Some(Request {
        method: method.to_string(),
        path,
        query,
        headers,
        authorization,
        range,
        body: body.to_string(),
    })
}

/// Returns the single value of `name`, `Ok(None)` when absent, or `Err(())`
/// when the header appears more than once (never resolved silently for
/// security-sensitive fields).
fn single_header<'a>(headers: &'a [(String, String)], name: &str) -> Result<Option<&'a str>, ()> {
    let mut values = headers
        .iter()
        .filter(|(key, _)| key == name)
        .map(|(_, value)| value.as_str());
    let first = values.next();
    if values.next().is_some() {
        Err(())
    } else {
        Ok(first)
    }
}

/// Returns whether a `Content-Type` value names `application/json`, ignoring
/// parameters after `;` and ASCII case. The caller detects missing or
/// duplicate headers through `single_header`.
fn is_json_content_type(value: &str) -> bool {
    let media_type = value
        .split_once(';')
        .map_or(value, |(media_type, _)| media_type)
        .trim();
    media_type.eq_ignore_ascii_case("application/json")
}

fn has_json_content_type(headers: &[(String, String)]) -> bool {
    match single_header(headers, "content-type") {
        Ok(Some(value)) => is_json_content_type(value),
        Ok(None) | Err(()) => false,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum HostPolicy {
    Allowed,
    Missing,
    Forbidden,
}

fn host_policy(host: Option<&str>, port: u16) -> HostPolicy {
    let Some(raw) = host else {
        return HostPolicy::Missing;
    };
    let value = raw.trim();
    if value.is_empty() {
        return HostPolicy::Missing;
    }
    if value.eq_ignore_ascii_case(&format!("127.0.0.1:{port}"))
        || value.eq_ignore_ascii_case(&format!("localhost:{port}"))
    {
        HostPolicy::Allowed
    } else {
        HostPolicy::Forbidden
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum OriginPolicy {
    Absent,
    /// Canonical pinned origin, safe to reflect in CORS headers.
    Allowed(String),
    Forbidden,
}

/// Returns the canonical pinned origin when `value` names one of the browser
/// extensions from `ext_install.rs`; never returns raw request text.
fn pinned_origin(value: &str) -> Option<String> {
    let value = value.trim();
    for id in [
        crate::ext_install::CHROME_EXTENSION_ID,
        crate::ext_install::EDGE_ADDONS_EXTENSION_ID,
    ] {
        let canonical = format!("chrome-extension://{id}");
        if value.eq_ignore_ascii_case(&canonical) {
            return Some(canonical);
        }
    }
    None
}

fn origin_policy(origin: Option<&str>) -> OriginPolicy {
    let Some(raw) = origin else {
        return OriginPolicy::Absent;
    };
    let value = raw.trim();
    if value.is_empty() {
        return OriginPolicy::Absent;
    }
    match pinned_origin(value) {
        Some(canonical) => OriginPolicy::Allowed(canonical),
        None => OriginPolicy::Forbidden,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ContentLengthVerdict {
    Absent,
    Length(usize),
    Invalid,
    TooLarge,
}

fn parse_content_length(raw: &str) -> ContentLengthVerdict {
    let value = raw.trim();
    if value.is_empty() || !value.bytes().all(|byte| byte.is_ascii_digit()) {
        return ContentLengthVerdict::Invalid;
    }
    match value.parse::<usize>() {
        Ok(length) if length > MAX_BODY_BYTES => ContentLengthVerdict::TooLarge,
        Ok(length) => ContentLengthVerdict::Length(length),
        // All ASCII digits but too big for usize: certainly over the cap.
        Err(_) => ContentLengthVerdict::TooLarge,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum HeaderScan {
    NeedMore,
    /// Offset of the first byte after the terminating `CRLFCRLF`.
    Complete(usize),
    TooLarge,
}

/// Streaming decision for the request head. The read loop never buffers more
/// than `MAX_HEADER_BYTES`, so an overlong request line or header is rejected
/// without waiting for a terminator that could never fit.
fn scan_headers(buffered: &[u8]) -> HeaderScan {
    if let Some(position) = buffered.windows(4).position(|window| window == b"\r\n\r\n") {
        let end = position + 4;
        if end > MAX_HEADER_BYTES {
            HeaderScan::TooLarge
        } else {
            HeaderScan::Complete(end)
        }
    } else if buffered.len() >= MAX_HEADER_BYTES {
        HeaderScan::TooLarge
    } else {
        HeaderScan::NeedMore
    }
}

/// Serializes one well-formed JSON response (`204` carries no body headers).
/// `allowed_origin` is reflected only when it still names a pinned extension
/// origin in canonical form, so a hostile value can never reach a header.
fn response_with_headers(status: &str, body: &str, allowed_origin: Option<&str>) -> String {
    let mut out = format!("HTTP/1.1 {status}\r\nConnection: close\r\n");
    if !status.starts_with("204") {
        out.push_str("Content-Type: application/json\r\n");
        out.push_str(&format!("Content-Length: {}\r\n", body.len()));
    }
    if let Some(origin) = allowed_origin.and_then(pinned_origin) {
        out.push_str(&format!("Access-Control-Allow-Origin: {origin}\r\n"));
        out.push_str("Vary: Origin\r\n");
        out.push_str(&format!(
            "Access-Control-Allow-Headers: {CORS_ALLOW_HEADERS}\r\n"
        ));
        out.push_str(&format!(
            "Access-Control-Allow-Methods: {CORS_ALLOW_METHODS}\r\n"
        ));
    }
    out.push_str("\r\n");
    out.push_str(body);
    out
}

async fn write_response(
    stream: &mut TcpStream,
    status: &str,
    body: &str,
    allowed_origin: Option<&str>,
) {
    let payload = response_with_headers(status, body, allowed_origin);
    let _ = stream.write_all(payload.as_bytes()).await;
    let _ = stream.flush().await;
    let _ = stream.shutdown().await;
}

enum BodyRead {
    Complete(String),
    Incomplete,
    TooLarge,
}

/// Reads exactly `declared` body bytes (already capped by the caller). Bytes
/// that arrived alongside the headers are reused; nothing past `declared` is
/// read, so a lying client cannot make the bridge buffer extra data.
async fn read_body(
    stream: &mut TcpStream,
    raw: &mut Vec<u8>,
    header_end: usize,
    declared: usize,
) -> BodyRead {
    if declared > MAX_BODY_BYTES {
        return BodyRead::TooLarge;
    }
    let mut have = raw.len().saturating_sub(header_end).min(declared);
    raw.truncate(header_end + have);
    let mut scratch = vec![0_u8; 8 * 1024];
    while have < declared {
        let want = (declared - have).min(scratch.len());
        match stream.read(&mut scratch[..want]).await {
            Ok(0) => return BodyRead::Incomplete,
            Ok(read) => {
                raw.extend_from_slice(&scratch[..read]);
                have += read;
                if have > MAX_BODY_BYTES {
                    return BodyRead::TooLarge;
                }
            }
            Err(_) => return BodyRead::Incomplete,
        }
    }
    BodyRead::Complete(
        String::from_utf8_lossy(&raw[header_end..header_end + declared]).into_owned(),
    )
}

async fn serve_connection(
    mut stream: TcpStream,
    app: AppHandle,
    state: AppState,
    token: Arc<String>,
    bound_port: u16,
) {
    let mut scratch = vec![0_u8; 8 * 1024];
    let mut raw: Vec<u8> = Vec::new();
    let header_end = loop {
        match scan_headers(&raw) {
            HeaderScan::Complete(end) => break end,
            HeaderScan::TooLarge => {
                write_response(
                    &mut stream,
                    "431 Request Header Fields Too Large",
                    "{\"error\":\"request header fields too large\"}",
                    None,
                )
                .await;
                return;
            }
            HeaderScan::NeedMore => {}
        }
        let want = (MAX_HEADER_BYTES - raw.len()).min(scratch.len());
        if want == 0 {
            write_response(
                &mut stream,
                "431 Request Header Fields Too Large",
                "{\"error\":\"request header fields too large\"}",
                None,
            )
            .await;
            return;
        }
        match stream.read(&mut scratch[..want]).await {
            Ok(0) => {
                if raw.is_empty() {
                    return;
                }
                write_response(
                    &mut stream,
                    "400 Bad Request",
                    "{\"error\":\"bad request\"}",
                    None,
                )
                .await;
                return;
            }
            Ok(read) => raw.extend_from_slice(&scratch[..read]),
            Err(_) => return,
        }
    };

    let head_text = String::from_utf8_lossy(&raw[..header_end - 4]).into_owned();
    let Some(mut request) = parse_request_parts(&head_text, "") else {
        write_response(
            &mut stream,
            "400 Bad Request",
            "{\"error\":\"bad request\"}",
            None,
        )
        .await;
        return;
    };

    let origin = match single_header(&request.headers, "origin") {
        Ok(value) => origin_policy(value),
        Err(()) => OriginPolicy::Forbidden,
    };
    let allowed_origin = match &origin {
        OriginPolicy::Allowed(canonical) => Some(canonical.as_str()),
        OriginPolicy::Absent | OriginPolicy::Forbidden => None,
    };
    let host = match single_header(&request.headers, "host") {
        Ok(value) => host_policy(value, bound_port),
        Err(()) => HostPolicy::Forbidden,
    };
    match host {
        HostPolicy::Allowed => {}
        HostPolicy::Missing => {
            write_response(
                &mut stream,
                "400 Bad Request",
                "{\"error\":\"missing host\"}",
                allowed_origin,
            )
            .await;
            return;
        }
        HostPolicy::Forbidden => {
            write_response(
                &mut stream,
                "403 Forbidden",
                "{\"error\":\"forbidden host\"}",
                allowed_origin,
            )
            .await;
            return;
        }
    }
    if origin == OriginPolicy::Forbidden {
        write_response(
            &mut stream,
            "403 Forbidden",
            "{\"error\":\"forbidden origin\"}",
            None,
        )
        .await;
        return;
    }

    let declared_body = match single_header(&request.headers, "content-length") {
        Ok(value) => value
            .map(parse_content_length)
            .unwrap_or(ContentLengthVerdict::Absent),
        Err(()) => ContentLengthVerdict::Invalid,
    };
    let declared_body = match declared_body {
        ContentLengthVerdict::Absent => 0,
        ContentLengthVerdict::Length(length) => length,
        ContentLengthVerdict::Invalid => {
            write_response(
                &mut stream,
                "400 Bad Request",
                &bridge_error_body(&request.path, "invalid content-length"),
                allowed_origin,
            )
            .await;
            return;
        }
        ContentLengthVerdict::TooLarge => {
            write_response(
                &mut stream,
                "413 Payload Too Large",
                &bridge_error_body(&request.path, "payload too large"),
                allowed_origin,
            )
            .await;
            return;
        }
    };

    if (request.method == "GET" || request.method == "HEAD") && request.path == "/media" {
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
    let authorized = crate::ext_bridge::token_matches(&expected, &request.authorization);
    let (status, body) = match (request.method.as_str(), request.path.as_str()) {
        ("GET", "/health") => ("200 OK", "{\"ok\":true,\"app\":\"zylra\"}".to_string()),
        ("OPTIONS", _) => ("204 No Content", String::new()),
        ("POST", "/add") if authorized => {
            if !has_json_content_type(&request.headers) {
                write_response(
                    &mut stream,
                    "415 Unsupported Media Type",
                    &bridge_error_body(&request.path, "unsupported content-type"),
                    allowed_origin,
                )
                .await;
                return;
            }
            let body = match read_body(&mut stream, &mut raw, header_end, declared_body).await {
                BodyRead::Complete(body) => body,
                BodyRead::Incomplete => {
                    write_response(
                        &mut stream,
                        "400 Bad Request",
                        &bridge_error_body(&request.path, "incomplete body"),
                        allowed_origin,
                    )
                    .await;
                    return;
                }
                BodyRead::TooLarge => {
                    write_response(
                        &mut stream,
                        "413 Payload Too Large",
                        &bridge_error_body(&request.path, "payload too large"),
                        allowed_origin,
                    )
                    .await;
                    return;
                }
            };
            request.body = body;
            let urls = urls_from_request(&request);
            if urls.is_empty() {
                ("400 Bad Request", "{\"error\":\"no urls\"}".to_string())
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
                ("200 OK", body)
            }
        }
        ("POST", "/add") => (
            "401 Unauthorized",
            "{\"error\":\"missing or invalid token\"}".to_string(),
        ),
        ("POST", "/rpc") if authorized => {
            if !has_json_content_type(&request.headers) {
                write_response(
                    &mut stream,
                    "415 Unsupported Media Type",
                    &bridge_error_body(&request.path, "unsupported content-type"),
                    allowed_origin,
                )
                .await;
                return;
            }
            let body = match read_body(&mut stream, &mut raw, header_end, declared_body).await {
                BodyRead::Complete(body) => body,
                BodyRead::Incomplete => {
                    write_response(
                        &mut stream,
                        "400 Bad Request",
                        &rpc_error_body("incomplete body"),
                        allowed_origin,
                    )
                    .await;
                    return;
                }
                BodyRead::TooLarge => {
                    write_response(
                        &mut stream,
                        "413 Payload Too Large",
                        &rpc_error_body("payload too large"),
                        allowed_origin,
                    )
                    .await;
                    return;
                }
            };
            request.body = body;
            let host = AppRpcHost {
                app: &app,
                state: &state,
                version: app.package_info().version.to_string(),
            };
            let (code, body) = dispatch_rpc(&host, true, &request.body);
            (rpc_status_line(code), body)
        }
        ("POST", "/rpc") => {
            let (code, body) = rpc_unauthorized();
            (rpc_status_line(code), body)
        }
        _ => ("404 Not Found", "{\"error\":\"not found\"}".to_string()),
    };
    write_response(&mut stream, status, &body, allowed_origin).await;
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
        // The bound port is part of the Host allowlist, so without it no
        // request could be validated; leave bridge_port at zero and stop.
        let Ok(address) = listener.local_addr() else {
            return;
        };
        let bound_port = address.port();
        state
            .bridge_port
            .store(bound_port, std::sync::atomic::Ordering::Relaxed);
        if let Err(error) = write_bridge_port_file(&state.app_data_dir, bound_port) {
            crate::logging::warn(&error);
        }
        loop {
            let Ok((stream, _)) = listener.accept().await else {
                continue;
            };
            let state = state.clone();
            let token = token.clone();
            let app = app.clone();
            tokio::spawn(async move {
                serve_connection(stream, app, state, token, bound_port).await;
            });
        }
    });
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
            connections: crate::validate::resolve_connections(settings.idm_connections),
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
            expected_sha256: String::new(),
        };
        if state.db.insert_queue(&item).is_ok() {
            added.push(url);
        }
    }
    added
}

fn rpc_status_line(status: u16) -> &'static str {
    match status {
        200 => "200 OK",
        400 => "400 Bad Request",
        401 => "401 Unauthorized",
        _ => "500 Internal Server Error",
    }
}

fn rpc_ok_body(result: Value) -> String {
    json!({ "ok": true, "result": result }).to_string()
}

fn rpc_error_body(error: &str) -> String {
    json!({ "ok": false, "error": error }).to_string()
}

/// Error body for bridge-level failures: `/rpc` uses the RPC envelope while
/// other endpoints keep the plain `{"error":"..."}` shape.
fn bridge_error_body(path: &str, error: &str) -> String {
    if path == "/rpc" {
        rpc_error_body(error)
    } else {
        json!({ "error": error }).to_string()
    }
}

fn rpc_unauthorized() -> (u16, String) {
    (401, rpc_error_body("missing or invalid token"))
}

/// Operations the JSON RPC dispatcher needs. Implemented by the real app
/// handle/state pair and by a recording fake in unit tests.
trait RpcHost {
    fn version(&self) -> &str;
    fn base_options(&self) -> Result<DownloadOptions, String>;
    fn add(&self, urls: Vec<String>, options: DownloadOptions) -> Result<Value, String>;
    fn list(&self) -> Result<Value, String>;
    fn status(&self, id: i64) -> Result<Value, String>;
    fn pause(&self, id: i64) -> Result<(), String>;
    fn resume(&self, id: i64) -> Result<(), String>;
    fn retry(&self, id: i64) -> Result<(), String>;
    fn remove(&self, id: i64) -> Result<(), String>;
    fn ext_status(&self) -> Result<Value, String>;
    fn ext_setup(&self, browser: Option<String>, force_policy: bool) -> Result<Value, String>;
}

/// Runs blocking extension work off the async worker thread.
///
/// `dispatch_rpc` is synchronous and called from the per-connection async task
/// on Tauri's multi-threaded runtime, so `block_in_place` first hands this
/// worker's queued tasks to another thread, then waits on the blocking pool
/// through a plain channel (no nested `block_on`). Without a multi-threaded
/// runtime (unit tests, or a caller outside Tokio) the closure runs inline.
fn run_blocking<T, F>(work: F) -> Result<T, String>
where
    T: Send + 'static,
    F: FnOnce() -> Result<T, String> + Send + 'static,
{
    let multi_thread = tokio::runtime::Handle::try_current()
        .map(|handle| handle.runtime_flavor() == tokio::runtime::RuntimeFlavor::MultiThread)
        .unwrap_or(false);
    if !multi_thread {
        return work();
    }
    tokio::task::block_in_place(|| {
        let (sender, receiver) = std::sync::mpsc::sync_channel(1);
        tokio::task::spawn_blocking(move || {
            let _ = sender.send(work());
        });
        receiver
            .recv()
            .map_err(|_| "extension task failed".to_string())?
    })
}

struct AppRpcHost<'a> {
    app: &'a AppHandle,
    state: &'a AppState,
    version: String,
}

impl RpcHost for AppRpcHost<'_> {
    fn version(&self) -> &str {
        &self.version
    }

    fn base_options(&self) -> Result<DownloadOptions, String> {
        let settings = self.state.db.get_settings()?;
        Ok(crate::commands::download_options_from_settings(&settings))
    }

    fn add(&self, urls: Vec<String>, options: DownloadOptions) -> Result<Value, String> {
        let summary = crate::commands::add_urls(self.app, self.state, urls, options)?;
        serde_json::to_value(summary)
            .map_err(|error| format!("cannot serialize add result: {error}"))
    }

    fn list(&self) -> Result<Value, String> {
        let items = self.state.db.list_queue()?;
        Ok(json!({ "items": items }))
    }

    fn status(&self, id: i64) -> Result<Value, String> {
        let item = self.state.db.get_queue_item(id)?;
        Ok(json!({ "item": item }))
    }

    fn pause(&self, id: i64) -> Result<(), String> {
        crate::commands::pause_download_internal(self.app, self.state, id)
    }

    fn resume(&self, id: i64) -> Result<(), String> {
        crate::commands::resume_download_internal(self.app, self.state, id)
    }

    fn retry(&self, id: i64) -> Result<(), String> {
        crate::commands::retry_download_internal(self.app, self.state, id)
    }

    fn remove(&self, id: i64) -> Result<(), String> {
        crate::commands::remove_download_internal(self.app, self.state, id)
    }

    fn ext_status(&self) -> Result<Value, String> {
        let app_data_dir = self.state.app_data_dir.clone();
        // `force=false`: the CLI polls `ext_status` about every 1-2 s while it
        // waits for a connection. Forcing a rescan would spawn processes
        // (tasklist on Windows, ps on macOS) on every poll, and the installed
        // scan already answers from a 15 s cache while the connection count is
        // live; a manual "Check again" in the UI keeps the forcing path.
        run_blocking(move || {
            Ok(crate::commands::extension_status_value(
                &app_data_dir,
                false,
            ))
        })
    }

    fn ext_setup(&self, browser: Option<String>, force_policy: bool) -> Result<Value, String> {
        let app_data_dir = self.state.app_data_dir.clone();
        // The RPC layer always passes `force_policy = false`; running the whole
        // setup (host install, process launch, file writes) on a blocking
        // thread keeps the async workers free.
        run_blocking(move || {
            let report =
                crate::commands::browser_setup_report(&app_data_dir, browser, force_policy);
            serde_json::to_value(report)
                .map_err(|error| format!("cannot serialize browser setup report: {error}"))
        })
    }
}

/// Overlay for the documented `POST /rpc` `add` options keys. Missing keys
/// keep the app's current settings defaults.
#[derive(Debug, Default, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct RpcAddOptions {
    #[serde(default)]
    download_dir: Option<String>,
    #[serde(default)]
    rate_limit: Option<String>,
    #[serde(default)]
    expected_checksum: Option<String>,
    #[serde(default)]
    checksum_algorithm: Option<String>,
    #[serde(default)]
    engine: Option<String>,
}

fn merge_add_options(
    mut base: DownloadOptions,
    options: Option<&Value>,
) -> Result<DownloadOptions, String> {
    let overlay = match options {
        None | Some(Value::Null) => RpcAddOptions::default(),
        Some(value) => serde_json::from_value::<RpcAddOptions>(value.clone())
            .map_err(|_| "invalid options".to_string())?,
    };
    if let Some(download_dir) = overlay.download_dir {
        base.download_dir = download_dir;
    }
    if let Some(rate_limit) = overlay.rate_limit {
        base.rate_limit = rate_limit;
    }
    if let Some(expected_checksum) = overlay.expected_checksum {
        base.expected_checksum = expected_checksum;
    }
    if let Some(checksum_algorithm) = overlay.checksum_algorithm {
        base.checksum_algorithm = checksum_algorithm;
    }
    if let Some(engine) = overlay.engine {
        base.engine = engine;
    }
    Ok(base)
}

fn rpc_urls(params: Option<&serde_json::Map<String, Value>>) -> Result<Vec<String>, String> {
    let array = params
        .and_then(|map| map.get("urls"))
        .and_then(Value::as_array)
        .ok_or_else(|| "urls must be an array of strings".to_string())?;
    if array.is_empty() {
        return Err("urls must not be empty".to_string());
    }
    let mut urls = Vec::with_capacity(array.len());
    for item in array {
        let Some(text) = item.as_str() else {
            return Err("urls must be an array of strings".to_string());
        };
        urls.push(text.to_string());
    }
    Ok(urls)
}

fn rpc_id(params: Option<&serde_json::Map<String, Value>>) -> Result<i64, String> {
    let value = params
        .and_then(|map| map.get("id"))
        .ok_or_else(|| "id must be a positive integer".to_string())?;
    match value.as_i64() {
        Some(id) if id > 0 => Ok(id),
        _ => Err("id must be a positive integer".to_string()),
    }
}

/// Optional `browser` parameter for `ext_setup`: absent -> `None`, a string is
/// trimmed (empty becomes `None`), anything else is a bad request. A
/// `force_policy` key is deliberately never read here.
fn rpc_browser(params: Option<&serde_json::Map<String, Value>>) -> Result<Option<String>, String> {
    match params.and_then(|map| map.get("browser")) {
        None => Ok(None),
        Some(Value::String(text)) => {
            let trimmed = text.trim();
            Ok((!trimmed.is_empty()).then(|| trimmed.to_string()))
        }
        Some(_) => Err("browser must be a string".to_string()),
    }
}

fn rpc_result(result: Result<Value, String>) -> (u16, String) {
    match result {
        Ok(value) => (200, rpc_ok_body(value)),
        Err(error) => (400, rpc_error_body(&error)),
    }
}

fn rpc_mutation<F>(params: Option<&serde_json::Map<String, Value>>, call: F) -> (u16, String)
where
    F: FnOnce(i64) -> Result<(), String>,
{
    let id = match rpc_id(params) {
        Ok(id) => id,
        Err(error) => return (400, rpc_error_body(&error)),
    };
    match call(id) {
        Ok(()) => (200, rpc_ok_body(json!({}))),
        Err(error) => (400, rpc_error_body(&error)),
    }
}

fn rpc_add<H: RpcHost>(host: &H, params: Option<&serde_json::Map<String, Value>>) -> (u16, String) {
    let urls = match rpc_urls(params) {
        Ok(urls) => urls,
        Err(error) => return (400, rpc_error_body(&error)),
    };
    let base = match host.base_options() {
        Ok(base) => base,
        Err(error) => return (400, rpc_error_body(&error)),
    };
    let options = match merge_add_options(base, params.and_then(|map| map.get("options"))) {
        Ok(options) => options,
        Err(error) => return (400, rpc_error_body(&error)),
    };
    match host.add(urls, options) {
        Ok(result) => (200, rpc_ok_body(result)),
        Err(error) => (400, rpc_error_body(&error)),
    }
}

/// Handles one `POST /rpc` JSON request and returns the HTTP status code and
/// response body. Pure apart from the host callbacks so every branch is unit
/// testable without a network listener or Tauri runtime.
fn dispatch_rpc<H: RpcHost>(host: &H, authorized: bool, body: &str) -> (u16, String) {
    if !authorized {
        return rpc_unauthorized();
    }
    let parsed: Value = match serde_json::from_str(body) {
        Ok(value) => value,
        Err(_) => return (400, rpc_error_body("invalid JSON body")),
    };
    let Some(object) = parsed.as_object() else {
        return (400, rpc_error_body("request must be a JSON object"));
    };
    let Some(method) = object.get("method").and_then(Value::as_str) else {
        return (400, rpc_error_body("missing method"));
    };
    let params = match object.get("params") {
        None | Some(Value::Null) => None,
        Some(Value::Object(map)) => Some(map),
        Some(_) => return (400, rpc_error_body("params must be an object")),
    };
    match method {
        "health" => (
            200,
            rpc_ok_body(json!({ "version": host.version(), "status": "ok" })),
        ),
        "version" => (200, rpc_ok_body(json!({ "version": host.version() }))),
        "add" => rpc_add(host, params),
        "list" => rpc_result(host.list()),
        "status" => {
            let id = match rpc_id(params) {
                Ok(id) => id,
                Err(error) => return (400, rpc_error_body(&error)),
            };
            rpc_result(host.status(id))
        }
        "pause" => rpc_mutation(params, |id| host.pause(id)),
        "resume" => rpc_mutation(params, |id| host.resume(id)),
        "retry" => rpc_mutation(params, |id| host.retry(id)),
        "remove" => rpc_mutation(params, |id| host.remove(id)),
        "ext_status" => rpc_result(host.ext_status()),
        "ext_setup" => {
            let browser = match rpc_browser(params) {
                Ok(browser) => browser,
                Err(error) => return (400, rpc_error_body(&error)),
            };
            // `force_policy` is never accepted over RPC, whatever the params say.
            rpc_result(host.ext_setup(browser, false))
        }
        other => (400, rpc_error_body(&format!("unknown method: {other}"))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    fn chrome_origin() -> String {
        format!(
            "chrome-extension://{}",
            crate::ext_install::CHROME_EXTENSION_ID
        )
    }

    #[test]
    fn request_parsing_extracts_query_and_auth() {
        let raw = "POST /add?url=https%3A%2F%2Fexample.com%2Fa HTTP/1.1\r\nHost: localhost\r\nAuthorization: Bearer zylra_test\r\n\r\n";
        let request = parse_request(raw).unwrap();
        assert_eq!(request.method, "POST");
        assert_eq!(request.path, "/add");
        assert_eq!(request.authorization, "Bearer zylra_test");
        assert_eq!(
            single_header(&request.headers, "host"),
            Ok(Some("localhost"))
        );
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

    #[test]
    fn request_parsing_is_case_insensitive_and_flags_malformed_headers() {
        let raw = "POST /add HTTP/1.1\r\nhOsT:  127.0.0.1:47654 \r\ncontent-length: 4\r\nRange: bytes=0-10\r\n\r\nbody";
        let request = parse_request(raw).unwrap();
        assert_eq!(
            single_header(&request.headers, "host"),
            Ok(Some("127.0.0.1:47654"))
        );
        assert_eq!(
            single_header(&request.headers, "content-length"),
            Ok(Some("4"))
        );
        assert_eq!(request.range.as_deref(), Some("bytes=0-10"));
        assert_eq!(request.body, "body");

        let duplicate =
            parse_request("GET /health HTTP/1.1\r\nHost: a\r\nHost: b\r\n\r\n").unwrap();
        assert_eq!(single_header(&duplicate.headers, "host"), Err(()));
        // Whitespace before the colon, obsolete folding and colonless lines
        // are rejected as bad requests.
        assert!(parse_request("GET /health HTTP/1.1\r\nHost : 127.0.0.1:47654\r\n\r\n").is_none());
        assert!(
            parse_request("GET /health HTTP/1.1\r\nHost: 127.0.0.1:47654\r\n X: y\r\n\r\n")
                .is_none()
        );
        assert!(parse_request("GET /health HTTP/1.1\r\nNoColonHere\r\n\r\n").is_none());
    }

    #[test]
    fn host_policy_allows_only_the_bound_loopback_authority() {
        for allowed in [
            "127.0.0.1:47654",
            "localhost:47654",
            "LOCALHOST:47654",
            "  localhost:47654 \t",
        ] {
            assert_eq!(
                host_policy(Some(allowed), DEFAULT_PORT),
                HostPolicy::Allowed,
                "{allowed:?}"
            );
        }
        // A fallback ephemeral port binds the allowlist to that exact port.
        assert_eq!(
            host_policy(Some("127.0.0.1:50000"), 50000),
            HostPolicy::Allowed
        );
        for forbidden in [
            "127.0.0.1:47655",
            "localhost:47655",
            "127.0.0.1:50000",
            "evil.com:47654",
            "evil.com",
            "127.0.0.1.evil.com:47654",
            "[::1]:47654",
            "::1",
            "null",
        ] {
            assert_eq!(
                host_policy(Some(forbidden), DEFAULT_PORT),
                HostPolicy::Forbidden,
                "{forbidden:?}"
            );
        }
        for missing in [None, Some(""), Some("   \t ")] {
            assert_eq!(host_policy(missing, DEFAULT_PORT), HostPolicy::Missing);
        }
    }

    #[test]
    fn origin_policy_allows_absent_and_pinned_extensions_only() {
        let chrome = chrome_origin();
        let edge = format!(
            "chrome-extension://{}",
            crate::ext_install::EDGE_ADDONS_EXTENSION_ID
        );
        assert_eq!(origin_policy(None), OriginPolicy::Absent);
        assert_eq!(origin_policy(Some("")), OriginPolicy::Absent);
        assert_eq!(origin_policy(Some(" \t ")), OriginPolicy::Absent);
        assert_eq!(
            origin_policy(Some(&chrome)),
            OriginPolicy::Allowed(chrome.clone())
        );
        assert_eq!(
            origin_policy(Some(&edge)),
            OriginPolicy::Allowed(edge.clone())
        );
        // Surrounding OWS is trimmed and ASCII case folds to the canonical
        // pinned origin.
        assert_eq!(
            origin_policy(Some(&format!("  {chrome} \t"))),
            OriginPolicy::Allowed(chrome.clone())
        );
        let upper = format!(
            "CHROME-EXTENSION://{}",
            crate::ext_install::CHROME_EXTENSION_ID.to_uppercase()
        );
        assert_eq!(
            origin_policy(Some(&upper)),
            OriginPolicy::Allowed(chrome.clone())
        );

        for forbidden in [
            "https://evil.test".to_string(),
            "http://localhost:3000".to_string(),
            "http://127.0.0.1:47654".to_string(),
            "http://localhost:47654".to_string(),
            "tauri://localhost".to_string(),
            "null".to_string(),
            format!("{chrome}/"),
            format!("chrome-extension://{}", "a".repeat(32)),
            format!("{chrome} https://evil.test"),
        ] {
            assert_eq!(
                origin_policy(Some(&forbidden)),
                OriginPolicy::Forbidden,
                "{forbidden:?}"
            );
        }
    }

    #[test]
    fn content_length_enforces_the_body_cap() {
        assert_eq!(parse_content_length("0"), ContentLengthVerdict::Length(0));
        assert_eq!(
            parse_content_length(" 1024 \t"),
            ContentLengthVerdict::Length(1024)
        );
        assert_eq!(
            parse_content_length(&MAX_BODY_BYTES.to_string()),
            ContentLengthVerdict::Length(MAX_BODY_BYTES)
        );
        assert_eq!(
            parse_content_length(&(MAX_BODY_BYTES + 1).to_string()),
            ContentLengthVerdict::TooLarge
        );
        assert_eq!(
            parse_content_length("999999999999999999999999999999999999999999999"),
            ContentLengthVerdict::TooLarge
        );
        for invalid in ["", "  ", "-1", "+5", "0x10", "12 34", "1.5", "abc"] {
            assert_eq!(
                parse_content_length(invalid),
                ContentLengthVerdict::Invalid,
                "{invalid:?}"
            );
        }
    }

    #[test]
    fn body_cap_is_one_mebibyte_at_the_boundary() {
        assert_eq!(MAX_BODY_BYTES, 1024 * 1024);
        assert_eq!(
            parse_content_length("1048576"),
            ContentLengthVerdict::Length(MAX_BODY_BYTES)
        );
        assert_eq!(
            parse_content_length("1048577"),
            ContentLengthVerdict::TooLarge
        );
    }

    #[test]
    fn json_content_type_matches_media_type_ignoring_case_and_parameters() {
        for valid in [
            "application/json",
            "Application/JSON",
            "APPLICATION/JSON; charset=utf-8",
            "application/json;charset=utf-8",
            " application/json ; charset=utf-8 ",
        ] {
            assert!(is_json_content_type(valid), "{valid:?}");
        }
        for invalid in [
            "",
            "   ",
            "application/jsonp",
            "text/json",
            "application/x-www-form-urlencoded",
            "application/",
            "/json",
            "json",
            "application/json/extra",
            "application/json, text/plain",
        ] {
            assert!(!is_json_content_type(invalid), "{invalid:?}");
        }
    }

    #[test]
    fn json_content_type_header_requires_exactly_one_json_value() {
        let headers = |pairs: &[(&str, &str)]| -> Vec<(String, String)> {
            pairs
                .iter()
                .map(|(name, value)| (name.to_string(), value.to_string()))
                .collect()
        };
        assert!(has_json_content_type(&headers(&[(
            "content-type",
            "application/json; charset=utf-8"
        )])));
        assert!(!has_json_content_type(&headers(&[])));
        assert!(!has_json_content_type(&headers(&[(
            "content-type",
            "text/plain"
        )])));
        assert!(!has_json_content_type(&headers(&[
            ("content-type", "application/json"),
            ("content-type", "application/json"),
        ])));
    }

    #[test]
    fn bridge_error_body_uses_rpc_envelope_only_for_rpc_path() {
        let rpc_body = bridge_error_body("/rpc", "payload too large");
        assert_eq!(
            serde_json::from_str::<Value>(&rpc_body).unwrap(),
            json!({ "ok": false, "error": "payload too large" })
        );
        for path in ["/add", "/health", "/", "/rpc/"] {
            let body = bridge_error_body(path, "payload too large");
            let value: Value = serde_json::from_str(&body).unwrap();
            assert_eq!(value, json!({ "error": "payload too large" }), "{path}");
            assert!(value.get("ok").is_none(), "{path}");
        }
    }

    #[test]
    fn header_scan_enforces_the_header_cap_while_reading() {
        let small = b"GET /health HTTP/1.1\r\nHost: 127.0.0.1:47654\r\n\r\n";
        assert_eq!(scan_headers(small), HeaderScan::Complete(small.len()));
        let partial = b"GET /health HTTP/1.1\r\nHost: 127.0.0.1:47654\r\n";
        assert_eq!(scan_headers(partial), HeaderScan::NeedMore);
        assert_eq!(scan_headers(b""), HeaderScan::NeedMore);

        // Exactly 16 KiB including the terminating CRLFCRLF is accepted.
        let mut at_limit = Vec::new();
        at_limit.extend_from_slice(b"GET /health HTTP/1.1\r\nX: ");
        at_limit.resize(MAX_HEADER_BYTES - 4, b'a');
        at_limit.extend_from_slice(b"\r\n\r\n");
        assert_eq!(at_limit.len(), MAX_HEADER_BYTES);
        assert_eq!(
            scan_headers(&at_limit),
            HeaderScan::Complete(MAX_HEADER_BYTES)
        );

        // One byte more is too large; so is an unterminated 16 KiB head.
        let mut over_limit = Vec::new();
        over_limit.extend_from_slice(b"GET /health HTTP/1.1\r\nX: ");
        over_limit.resize(MAX_HEADER_BYTES - 3, b'a');
        over_limit.extend_from_slice(b"\r\n\r\n");
        assert!(over_limit.len() > MAX_HEADER_BYTES);
        assert_eq!(scan_headers(&over_limit), HeaderScan::TooLarge);
        assert_eq!(
            scan_headers(&vec![b'a'; MAX_HEADER_BYTES]),
            HeaderScan::TooLarge
        );
        assert_eq!(
            scan_headers(&vec![b'a'; MAX_HEADER_BYTES - 1]),
            HeaderScan::NeedMore
        );
    }

    #[test]
    fn responses_carry_cors_headers_only_for_pinned_origins() {
        let chrome = chrome_origin();
        let body = "{\"ok\":true}";
        let allowed = response_with_headers("200 OK", body, Some(&chrome));
        assert!(allowed.starts_with("HTTP/1.1 200 OK\r\n"));
        assert!(allowed.contains("Content-Type: application/json\r\n"));
        assert!(allowed.contains(&format!("Content-Length: {}\r\n", body.len())));
        assert!(allowed.contains("Connection: close\r\n"));
        assert!(allowed.contains(&format!("Access-Control-Allow-Origin: {chrome}\r\n")));
        assert!(allowed.contains("Vary: Origin\r\n"));
        assert!(allowed.contains("Access-Control-Allow-Headers: Authorization, Content-Type\r\n"));
        assert!(allowed.contains("Access-Control-Allow-Methods: GET, POST, OPTIONS\r\n"));
        assert!(allowed.ends_with(&format!("\r\n\r\n{body}")));

        // Missing origin: no CORS headers.
        let plain = response_with_headers("404 Not Found", "{\"error\":\"not found\"}", None);
        assert!(!plain.contains("Access-Control-"));
        assert!(!plain.contains("Vary:"));

        // Raw casing is canonicalized before being reflected; hostile values
        // are never reflected, even if passed straight to the serializer.
        let raw = format!(
            "  CHROME-EXTENSION://{} \t",
            crate::ext_install::CHROME_EXTENSION_ID.to_uppercase()
        );
        assert!(response_with_headers("200 OK", body, Some(&raw))
            .contains(&format!("Access-Control-Allow-Origin: {chrome}\r\n")));
        for hostile in [
            "https://evil.test",
            "http://localhost:3000",
            "null",
            "https://evil.test\r\nX-Injected: 1",
        ] {
            let denied =
                response_with_headers("403 Forbidden", "{\"error\":\"forbidden\"}", Some(hostile));
            assert!(
                !denied.contains("Access-Control-Allow-Origin"),
                "{hostile:?}"
            );
            assert!(!denied.contains("X-Injected"), "{hostile:?}");
        }
    }

    #[test]
    fn preflight_is_204_with_optional_cors_headers() {
        let chrome = chrome_origin();
        let with_origin = response_with_headers("204 No Content", "", Some(&chrome));
        assert!(with_origin.starts_with("HTTP/1.1 204 No Content\r\n"));
        assert!(with_origin.contains(&format!("Access-Control-Allow-Origin: {chrome}\r\n")));
        assert!(with_origin.contains("Vary: Origin\r\n"));
        assert!(
            with_origin.contains("Access-Control-Allow-Headers: Authorization, Content-Type\r\n")
        );
        assert!(with_origin.contains("Access-Control-Allow-Methods: GET, POST, OPTIONS\r\n"));
        assert!(with_origin.contains("Connection: close\r\n"));
        assert!(!with_origin.contains("Content-Length"));
        assert!(with_origin.ends_with("\r\n\r\n"));

        let without_origin = response_with_headers("204 No Content", "", None);
        assert!(without_origin.starts_with("HTTP/1.1 204 No Content\r\n"));
        assert!(!without_origin.contains("Access-Control-"));
        assert!(!without_origin.contains("Content-Length"));
        assert!(without_origin.ends_with("\r\n\r\n"));
    }

    struct FakeHost {
        version: String,
        base: DownloadOptions,
        add_calls: RefCell<Vec<(Vec<String>, DownloadOptions)>>,
        method_calls: RefCell<Vec<(&'static str, i64)>>,
        add_result: RefCell<Result<Value, String>>,
        list_result: RefCell<Result<Value, String>>,
        status_result: RefCell<Result<Value, String>>,
        mutation_result: RefCell<Result<(), String>>,
        ext_status_calls: RefCell<usize>,
        ext_setup_calls: RefCell<Vec<(Option<String>, bool)>>,
        ext_status_result: RefCell<Result<Value, String>>,
        ext_setup_result: RefCell<Result<Value, String>>,
    }

    impl FakeHost {
        fn new() -> Self {
            let settings = crate::models::Settings::defaults("/tmp/zylra-rpc-test".to_string());
            Self {
                version: "9.8.7".to_string(),
                base: crate::commands::download_options_from_settings(&settings),
                add_calls: RefCell::new(Vec::new()),
                method_calls: RefCell::new(Vec::new()),
                add_result: RefCell::new(Ok(json!({
                    "added": 1,
                    "duplicates": 0,
                    "invalid": 0,
                    "results": []
                }))),
                list_result: RefCell::new(Ok(json!({ "items": [] }))),
                status_result: RefCell::new(Ok(json!({ "item": null }))),
                mutation_result: RefCell::new(Ok(())),
                ext_status_calls: RefCell::new(0),
                ext_setup_calls: RefCell::new(Vec::new()),
                ext_status_result: RefCell::new(Ok(json!({
                    "connected": true,
                    "clients": 1,
                    "installed": [{ "label": "Brave", "version": "1.2.3", "running": true }],
                    "availableBrowsers": ["Brave"],
                    "defaultBrowser": "Brave",
                    "hostInstalled": true,
                    "latestExtensionVersion": "1.2.3"
                }))),
                ext_setup_result: RefCell::new(Ok(json!({
                    "host": null,
                    "hostError": null,
                    "policy": {
                        "browsers": [],
                        "elevated": false,
                        "launched": null,
                        "updated": [],
                        "pageOpened": "Brave",
                        "unpackedPath": "/tmp/extension-unpacked",
                        "warnings": []
                    }
                }))),
            }
        }
    }

    impl RpcHost for FakeHost {
        fn version(&self) -> &str {
            &self.version
        }

        fn base_options(&self) -> Result<DownloadOptions, String> {
            Ok(self.base.clone())
        }

        fn add(&self, urls: Vec<String>, options: DownloadOptions) -> Result<Value, String> {
            self.add_calls.borrow_mut().push((urls, options));
            self.add_result.borrow().clone()
        }

        fn list(&self) -> Result<Value, String> {
            self.list_result.borrow().clone()
        }

        fn status(&self, id: i64) -> Result<Value, String> {
            self.method_calls.borrow_mut().push(("status", id));
            self.status_result.borrow().clone()
        }

        fn pause(&self, id: i64) -> Result<(), String> {
            self.method_calls.borrow_mut().push(("pause", id));
            self.mutation_result.borrow().clone()
        }

        fn resume(&self, id: i64) -> Result<(), String> {
            self.method_calls.borrow_mut().push(("resume", id));
            self.mutation_result.borrow().clone()
        }

        fn retry(&self, id: i64) -> Result<(), String> {
            self.method_calls.borrow_mut().push(("retry", id));
            self.mutation_result.borrow().clone()
        }

        fn remove(&self, id: i64) -> Result<(), String> {
            self.method_calls.borrow_mut().push(("remove", id));
            self.mutation_result.borrow().clone()
        }

        fn ext_status(&self) -> Result<Value, String> {
            *self.ext_status_calls.borrow_mut() += 1;
            self.ext_status_result.borrow().clone()
        }

        fn ext_setup(&self, browser: Option<String>, force_policy: bool) -> Result<Value, String> {
            self.ext_setup_calls
                .borrow_mut()
                .push((browser, force_policy));
            self.ext_setup_result.borrow().clone()
        }
    }

    #[test]
    fn rpc_requires_authorization_before_parsing() {
        let host = FakeHost::new();
        let (status, body) = dispatch_rpc(&host, false, "not-json");
        assert_eq!(status, 401);
        let value: Value = serde_json::from_str(&body).unwrap();
        assert_eq!(value["ok"], json!(false));
        assert!(value["error"].as_str().unwrap().contains("token"));
        assert!(host.add_calls.borrow().is_empty());
        assert!(host.method_calls.borrow().is_empty());
        assert_eq!(*host.ext_status_calls.borrow(), 0);
        assert!(host.ext_setup_calls.borrow().is_empty());
    }

    #[test]
    fn rpc_health_and_version_report_app_version() {
        let host = FakeHost::new();
        for (method, expected) in [
            (
                "health",
                json!({ "ok": true, "result": { "version": "9.8.7", "status": "ok" } }),
            ),
            (
                "version",
                json!({ "ok": true, "result": { "version": "9.8.7" } }),
            ),
        ] {
            let request = json!({ "method": method, "params": {} }).to_string();
            let (status, body) = dispatch_rpc(&host, true, &request);
            assert_eq!(status, 200);
            assert_eq!(serde_json::from_str::<Value>(&body).unwrap(), expected);
        }
    }

    #[test]
    fn rpc_rejects_bad_requests_and_unknown_methods() {
        let host = FakeHost::new();
        for (input, needle) in [
            ("not json", "JSON"),
            ("[]", "object"),
            (r#"{"params":{}}"#, "method"),
            (r#"{"method":"nope","params":{}}"#, "unknown method"),
            (r#"{"method":"list","params":[]}"#, "params"),
        ] {
            let (status, body) = dispatch_rpc(&host, true, input);
            assert_eq!(status, 400, "{input}");
            let value: Value = serde_json::from_str(&body).unwrap();
            assert_eq!(value["ok"], json!(false), "{input}");
            let error = value["error"].as_str().unwrap();
            assert!(error.contains(needle), "{input}: {error}");
        }
        assert!(host.add_calls.borrow().is_empty());
    }

    #[test]
    fn rpc_add_forwards_urls_and_overrides_only_given_options() {
        let host = FakeHost::new();
        let base = host.base.clone();
        let request = json!({
            "method": "add",
            "params": {
                "urls": ["https://example.com/a.bin", "https://example.com/b[1-2].bin"],
                "options": {
                    "downloadDir": "/tmp/override",
                    "rateLimit": "2M",
                    "expectedChecksum": "da39a3ee5e6b4b0d3255bfef95601890afd80709",
                    "checksumAlgorithm": "sha1",
                    "engine": "idm"
                }
            }
        })
        .to_string();
        let (status, body) = dispatch_rpc(&host, true, &request);
        assert_eq!(status, 200);
        assert_eq!(
            serde_json::from_str::<Value>(&body).unwrap()["ok"],
            json!(true)
        );
        let calls = host.add_calls.borrow();
        assert_eq!(calls.len(), 1);
        let (urls, options) = &calls[0];
        assert_eq!(
            urls,
            &vec![
                "https://example.com/a.bin".to_string(),
                "https://example.com/b[1-2].bin".to_string()
            ]
        );
        assert_eq!(options.download_dir, "/tmp/override");
        assert_eq!(options.rate_limit, "2M");
        assert_eq!(
            options.expected_checksum,
            "da39a3ee5e6b4b0d3255bfef95601890afd80709"
        );
        assert_eq!(options.checksum_algorithm, "sha1");
        assert_eq!(options.engine, "idm");
        assert_eq!(options.preset, base.preset);
        assert_eq!(options.connections, base.connections);
        drop(calls);

        let minimal = json!({
            "method": "add",
            "params": { "urls": ["https://example.com/c.bin"] }
        })
        .to_string();
        let (status, _) = dispatch_rpc(&host, true, &minimal);
        assert_eq!(status, 200);
        let calls = host.add_calls.borrow();
        let (_, options) = &calls[1];
        assert_eq!(options.download_dir, base.download_dir);
        assert_eq!(options.rate_limit, base.rate_limit);
        assert_eq!(options.expected_checksum, "");
        assert_eq!(options.checksum_algorithm, "auto");
        assert_eq!(options.engine, "auto");
        drop(calls);

        for bad in [
            json!({ "method": "add", "params": {} }),
            json!({ "method": "add", "params": { "urls": "https://example.com" } }),
            json!({ "method": "add", "params": { "urls": ["https://example.com", 5] } }),
            json!({ "method": "add", "params": { "urls": [] } }),
            json!({
                "method": "add",
                "params": { "urls": ["https://example.com"], "options": "nope" }
            }),
            json!({
                "method": "add",
                "params": {
                    "urls": ["https://example.com"],
                    "options": { "downloadDir": 5 }
                }
            }),
        ] {
            let (status, body) = dispatch_rpc(&host, true, &bad.to_string());
            assert_eq!(status, 400, "{bad}");
            let value: Value = serde_json::from_str(&body).unwrap();
            assert_eq!(value["ok"], json!(false), "{bad}");
        }
        assert_eq!(host.add_calls.borrow().len(), 2);
    }

    #[test]
    fn rpc_add_passes_command_errors_through() {
        let host = FakeHost::new();
        *host.add_result.borrow_mut() = Err("checksum.invalid: bad digest".to_string());
        let request = json!({
            "method": "add",
            "params": { "urls": ["https://example.com/a.bin"] }
        })
        .to_string();
        let (status, body) = dispatch_rpc(&host, true, &request);
        assert_eq!(status, 400);
        assert_eq!(
            serde_json::from_str::<Value>(&body).unwrap(),
            json!({ "ok": false, "error": "checksum.invalid: bad digest" })
        );
    }

    #[test]
    fn rpc_list_and_status_return_queue_shapes() {
        let host = FakeHost::new();
        *host.list_result.borrow_mut() = Ok(json!({
            "items": [{ "id": 7, "url": "https://example.com/a" }]
        }));
        let (status, body) = dispatch_rpc(&host, true, r#"{"method":"list","params":{}}"#);
        assert_eq!(status, 200);
        assert_eq!(
            serde_json::from_str::<Value>(&body).unwrap(),
            json!({
                "ok": true,
                "result": { "items": [{ "id": 7, "url": "https://example.com/a" }] }
            })
        );

        *host.status_result.borrow_mut() = Ok(json!({ "item": { "id": 7 } }));
        let (status, body) = dispatch_rpc(&host, true, r#"{"method":"status","params":{"id":7}}"#);
        assert_eq!(status, 200);
        assert_eq!(
            serde_json::from_str::<Value>(&body).unwrap(),
            json!({ "ok": true, "result": { "item": { "id": 7 } } })
        );
        assert_eq!(&host.method_calls.borrow()[..], &[("status", 7)]);

        *host.status_result.borrow_mut() = Ok(json!({ "item": null }));
        let (status, body) = dispatch_rpc(&host, true, r#"{"method":"status","params":{"id":8}}"#);
        assert_eq!(status, 200);
        let value: Value = serde_json::from_str(&body).unwrap();
        assert!(value["result"]["item"].is_null());

        for bad in [
            json!({ "method": "status", "params": {} }),
            json!({ "method": "status", "params": { "id": 0 } }),
            json!({ "method": "status", "params": { "id": -2 } }),
            json!({ "method": "status", "params": { "id": "7" } }),
            json!({ "method": "status", "params": { "id": 7.5 } }),
        ] {
            let (status, body) = dispatch_rpc(&host, true, &bad.to_string());
            assert_eq!(status, 400, "{bad}");
            let value: Value = serde_json::from_str(&body).unwrap();
            assert_eq!(value["ok"], json!(false), "{bad}");
            assert!(value["error"].as_str().unwrap().contains("id"), "{bad}");
        }
        assert_eq!(host.method_calls.borrow().len(), 2);

        *host.list_result.borrow_mut() = Err("db.failed: cannot read queue".to_string());
        let (status, body) = dispatch_rpc(&host, true, r#"{"method":"list","params":{}}"#);
        assert_eq!(status, 400);
        assert_eq!(
            serde_json::from_str::<Value>(&body).unwrap(),
            json!({ "ok": false, "error": "db.failed: cannot read queue" })
        );
    }

    #[test]
    fn rpc_queue_mutations_call_host_and_pass_errors_through() {
        let host = FakeHost::new();
        for method in ["pause", "resume", "retry", "remove"] {
            let request = json!({ "method": method, "params": { "id": 12 } }).to_string();
            let (status, body) = dispatch_rpc(&host, true, &request);
            assert_eq!(status, 200, "{method}");
            assert_eq!(
                serde_json::from_str::<Value>(&body).unwrap(),
                json!({ "ok": true, "result": {} })
            );
            let calls = host.method_calls.borrow();
            let expected_name: &'static str = match method {
                "pause" => "pause",
                "resume" => "resume",
                "retry" => "retry",
                _ => "remove",
            };
            assert_eq!(calls.last().unwrap(), &(expected_name, 12));
        }

        *host.mutation_result.borrow_mut() = Err("queue.not_found: download 99".to_string());
        let (status, body) = dispatch_rpc(&host, true, r#"{"method":"pause","params":{"id":99}}"#);
        assert_eq!(status, 400);
        assert_eq!(
            serde_json::from_str::<Value>(&body).unwrap(),
            json!({ "ok": false, "error": "queue.not_found: download 99" })
        );
    }

    #[test]
    fn bridge_port_file_is_plain_decimal_and_private() {
        let dir = std::env::temp_dir().join(format!(
            "zylra-bridge-port-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|duration| duration.as_nanos())
                .unwrap_or(0)
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("bridge_port");
        write_bridge_port_file(&dir, 47654).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert_eq!(text, "47654");
        assert_eq!(text.trim().parse::<u16>().unwrap(), 47654);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&path).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode, 0o600);
        }

        write_bridge_port_file(&dir, 51234).unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "51234");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&path).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode, 0o600);
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn rpc_ext_status_returns_the_status_value() {
        let host = FakeHost::new();
        let expected = host.ext_status_result.borrow().clone().unwrap();
        for request in [
            r#"{"method":"ext_status"}"#,
            r#"{"method":"ext_status","params":null}"#,
            r#"{"method":"ext_status","params":{}}"#,
            r#"{"method":"ext_status","params":{"ignored":true}}"#,
        ] {
            let (status, body) = dispatch_rpc(&host, true, request);
            assert_eq!(status, 200, "{request}");
            assert_eq!(
                serde_json::from_str::<Value>(&body).unwrap(),
                json!({ "ok": true, "result": expected }),
                "{request}"
            );
        }
        assert_eq!(*host.ext_status_calls.borrow(), 4);

        for bad in [
            r#"{"method":"ext_status","params":[]}"#,
            r#"{"method":"ext_status","params":"nope"}"#,
        ] {
            let (status, body) = dispatch_rpc(&host, true, bad);
            assert_eq!(status, 400, "{bad}");
            let value: Value = serde_json::from_str(&body).unwrap();
            assert_eq!(value["ok"], json!(false), "{bad}");
            assert!(value["error"].as_str().unwrap().contains("params"), "{bad}");
        }
        assert_eq!(*host.ext_status_calls.borrow(), 4);

        *host.ext_status_result.borrow_mut() = Err("status failed".to_string());
        let (status, body) = dispatch_rpc(&host, true, r#"{"method":"ext_status"}"#);
        assert_eq!(status, 400);
        assert_eq!(
            serde_json::from_str::<Value>(&body).unwrap(),
            json!({ "ok": false, "error": "status failed" })
        );
    }

    #[test]
    fn rpc_ext_setup_forwards_browser_and_never_force_policy() {
        let host = FakeHost::new();
        let expected = host.ext_setup_result.borrow().clone().unwrap();
        for (params, browser) in [
            // No params at all.
            (None, None),
            (Some(json!({})), None),
            (Some(json!({ "browser": "Brave" })), Some("Brave")),
            (Some(json!({ "browser": "  " })), None),
            (Some(json!({ "browser": "" })), None),
            // `force_policy` is always ignored: even `true` stays false.
            (Some(json!({ "browser": "", "force_policy": true })), None),
            (
                Some(json!({ "browser": "Chrome", "force_policy": true })),
                Some("Chrome"),
            ),
            (Some(json!({ "force_policy": true })), None),
        ] {
            let request = match &params {
                Some(params) => json!({ "method": "ext_setup", "params": params }).to_string(),
                None => json!({ "method": "ext_setup" }).to_string(),
            };
            let (status, body) = dispatch_rpc(&host, true, &request);
            assert_eq!(status, 200, "{request}");
            assert_eq!(
                serde_json::from_str::<Value>(&body).unwrap(),
                json!({ "ok": true, "result": expected }),
                "{request}"
            );
            let calls = host.ext_setup_calls.borrow();
            let (passed_browser, passed_force) = calls.last().unwrap();
            assert_eq!(passed_browser.as_deref(), browser, "{request}");
            assert!(!*passed_force, "force_policy must stay false: {request}");
        }

        for bad in [
            json!({ "method": "ext_setup", "params": { "browser": 5 } }),
            json!({ "method": "ext_setup", "params": { "browser": ["Brave"] } }),
            json!({ "method": "ext_setup", "params": { "browser": true } }),
            json!({ "method": "ext_setup", "params": { "browser": null } }),
        ] {
            let before = host.ext_setup_calls.borrow().len();
            let (status, body) = dispatch_rpc(&host, true, &bad.to_string());
            assert_eq!(status, 400, "{bad}");
            assert_eq!(
                serde_json::from_str::<Value>(&body).unwrap(),
                json!({ "ok": false, "error": "browser must be a string" }),
                "{bad}"
            );
            assert_eq!(host.ext_setup_calls.borrow().len(), before, "{bad}");
        }

        *host.ext_setup_result.borrow_mut() = Err("setup failed".to_string());
        let (status, body) = dispatch_rpc(&host, true, r#"{"method":"ext_setup","params":{}}"#);
        assert_eq!(status, 400);
        assert_eq!(
            serde_json::from_str::<Value>(&body).unwrap(),
            json!({ "ok": false, "error": "setup failed" })
        );
    }

    #[test]
    fn rpc_ext_methods_require_authorization_before_parsing() {
        for request in [
            r#"{"method":"ext_status","params":{}}"#,
            r#"{"method":"ext_setup","params":{"browser":"Brave"}}"#,
            "not-json",
        ] {
            let host = FakeHost::new();
            let (status, body) = dispatch_rpc(&host, false, request);
            assert_eq!(status, 401, "{request}");
            let value: Value = serde_json::from_str(&body).unwrap();
            assert_eq!(value["ok"], json!(false), "{request}");
            assert_eq!(value["error"], "missing or invalid token", "{request}");
            assert_eq!(*host.ext_status_calls.borrow(), 0, "{request}");
            assert!(host.ext_setup_calls.borrow().is_empty(), "{request}");
        }
    }

    #[test]
    fn run_blocking_runs_inline_and_offloads_on_a_multi_thread_runtime() {
        // No Tokio runtime: the closure runs inline.
        let inline: Result<u32, String> = run_blocking(|| Ok(7));
        assert_eq!(inline, Ok(7));

        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .unwrap();
        let result = runtime.block_on(async {
            let ok = tokio::spawn(async { run_blocking(|| Ok(9_u32)) })
                .await
                .unwrap();
            let err =
                tokio::spawn(async { run_blocking(|| Err::<u32, String>("boom".to_string())) })
                    .await
                    .unwrap();
            (ok, err)
        });
        assert_eq!(result.0, Ok(9));
        assert_eq!(result.1, Err("boom".to_string()));
    }
}
