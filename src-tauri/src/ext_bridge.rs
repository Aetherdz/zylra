//! Local IPC bridge for the Zylra browser extension.
//!
//! The browser never talks to this module directly. It spawns the tiny
//! `zylra-host` native-messaging process, which opens exactly one local socket
//! to this server and forwards framed JSON envelopes. The server owns the real
//! work: probing, queueing, cancelling and revealing downloads, all through the
//! same code paths the desktop UI uses.
//!
//! Security model:
//!   * The socket lives inside the per-user app-data directory with mode 0600
//!     (Unix) or a per-user named pipe (Windows) with a DACL restricted to the
//!     current user. The first pipe instance uses
//!     `FILE_FLAG_FIRST_PIPE_INSTANCE` so another process cannot squat the
//!     name, and the host verifies the pipe owner before sending the token.
//!   * The first frame must be `hello` carrying the 32-byte token stored in
//!     `<app-data>/extension_token` (0600). The token is compared in constant
//!     time and is never sent to the webview.
//!   * Frames are `u32` little-endian length + UTF-8 JSON, capped at 4 MiB.
//!     The host mirrors the same framing, so neither side can be tricked into
//!     an unbounded allocation.

use std::collections::HashMap;
use std::path::Path;
#[cfg(unix)]
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;

use serde_json::{json, Value};
use tauri::AppHandle;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::sync::{broadcast, mpsc};

use crate::commands;
use crate::models::{DownloadItem, DownloadOptions};
use crate::validate;
use crate::AppState;

/// Largest frame either side will accept. Probe payloads with hundreds of
/// formats stay far below this.
const MAX_FRAME: usize = 4 * 1024 * 1024;
/// How often the pump re-reads the queue while an extension is connected.
const POLL_INTERVAL: std::time::Duration = std::time::Duration::from_millis(700);
/// Protocol versions offered in `hello` (wire envelope `v` stays 1).
const PROTOCOL_MIN: u8 = 1;
const PROTOCOL_MAX: u8 = 2;
const MAX_CAPTURE_REFERRER_BYTES: usize = 2048;
const MAX_CAPTURE_USER_AGENT_BYTES: usize = 512;
const MAX_CAPTURE_COOKIE_BYTES: usize = 8192;
const MAX_CAPTURE_FILENAME_BYTES: usize = 255;
const MAX_CAPTURE_MIN_SIZE_BYTES: u64 = 100 * 1024 * 1024 * 1024;

static CLIENTS: AtomicU32 = AtomicU32::new(0);

/// Number of browser connections currently attached.
pub fn client_count() -> u32 {
    CLIENTS.load(Ordering::Relaxed)
}

struct ClientGuard;

impl ClientGuard {
    fn new() -> Self {
        CLIENTS.fetch_add(1, Ordering::Relaxed);
        Self
    }
}

impl Drop for ClientGuard {
    fn drop(&mut self) {
        CLIENTS.fetch_sub(1, Ordering::Relaxed);
    }
}

pub fn socket_description(app_data_dir: &Path) -> String {
    #[cfg(unix)]
    {
        socket_path(app_data_dir).to_string_lossy().into_owned()
    }
    #[cfg(windows)]
    {
        pipe_name(app_data_dir)
    }
}

/// The installer always places the host binary next to the app data, which is
/// the cheapest cross-platform proof that browser integration was installed.
pub fn host_binary_present(app_data_dir: &Path) -> bool {
    #[cfg(windows)]
    let name = "zylra-host.exe";
    #[cfg(not(windows))]
    let name = "zylra-host";
    app_data_dir.join("bin").join(name).is_file()
}

pub const TOKEN_FILE: &str = "extension_token";
pub const APP_PATH_FILE: &str = "extension_app_path";
#[cfg(unix)]
pub const SOCKET_FILE: &str = "zylra-ipc.sock";
#[cfg(windows)]
pub const PIPE_PREFIX: &str = "zylra-ipc";

#[cfg(windows)]
fn fnv1a(bytes: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in bytes {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

/// Stable per-user pipe name. Must match `native-host/src/main.rs` exactly.
#[cfg(windows)]
pub fn pipe_name(app_data_dir: &Path) -> String {
    let key = app_data_dir.to_string_lossy().to_lowercase();
    format!(r"\\.\pipe\{}-{:016x}", PIPE_PREFIX, fnv1a(key.as_bytes()))
}

/// Size in bytes of an ACL that holds one `ACCESS_ALLOWED_ACE` for a SID of
/// `sid_len` bytes: `sizeof(ACL)` (8) plus the fixed ACE prefix before the
/// variable-length SID (8).
#[cfg_attr(not(windows), allow(dead_code))]
fn acl_size_for_single_sid(sid_len: usize) -> Option<usize> {
    sid_len.checked_add(16)
}

#[cfg(windows)]
mod win {
    use std::ffi::c_void;
    use std::io;
    use std::mem::size_of;
    use std::ptr;

    use super::acl_size_for_single_sid;
    use tokio::net::windows::named_pipe::{NamedPipeServer, ServerOptions};

    type Handle = *mut c_void;
    type Psid = *mut c_void;
    type PsecurityDescriptor = *mut c_void;
    type Bool = i32;

    const TOKEN_QUERY: u32 = 0x0008;
    const TOKEN_USER_CLASS: i32 = 1;
    const SECURITY_DESCRIPTOR_REVISION: u32 = 1;
    const ACL_REVISION: u32 = 2;
    const GENERIC_ALL: u32 = 0x1000_0000;
    const SE_DACL_PROTECTED: u16 = 0x1000;

    #[repr(C)]
    struct SidAndAttributes {
        sid: Psid,
        attributes: u32,
    }

    #[repr(C)]
    struct TokenUser {
        user: SidAndAttributes,
    }

    #[repr(C)]
    struct Acl {
        acl_revision: u8,
        sbz1: u8,
        acl_size: u16,
        ace_count: u16,
        sbz2: u16,
    }

    #[repr(C)]
    struct SecurityDescriptor {
        revision: u8,
        sbz1: u8,
        control: u16,
        owner: Psid,
        group: Psid,
        sacl: *mut Acl,
        dacl: *mut Acl,
    }

    impl Default for SecurityDescriptor {
        fn default() -> Self {
            Self {
                revision: 0,
                sbz1: 0,
                control: 0,
                owner: ptr::null_mut(),
                group: ptr::null_mut(),
                sacl: ptr::null_mut(),
                dacl: ptr::null_mut(),
            }
        }
    }

    #[repr(C)]
    struct SecurityAttributes {
        n_length: u32,
        lp_security_descriptor: *mut c_void,
        b_inherit_handle: Bool,
    }

    #[link(name = "advapi32")]
    extern "system" {
        fn OpenProcessToken(
            process_handle: Handle,
            desired_access: u32,
            token_handle: *mut Handle,
        ) -> Bool;
        fn GetTokenInformation(
            token_handle: Handle,
            token_information_class: i32,
            token_information: *mut c_void,
            token_information_length: u32,
            return_length: *mut u32,
        ) -> Bool;
        fn GetLengthSid(sid: Psid) -> u32;
        fn InitializeSecurityDescriptor(
            security_descriptor: PsecurityDescriptor,
            revision: u32,
        ) -> Bool;
        fn SetSecurityDescriptorOwner(
            security_descriptor: PsecurityDescriptor,
            owner: Psid,
            owner_defaulted: Bool,
        ) -> Bool;
        fn SetSecurityDescriptorDacl(
            security_descriptor: PsecurityDescriptor,
            dacl_present: Bool,
            dacl: *const Acl,
            dacl_defaulted: Bool,
        ) -> Bool;
        fn SetSecurityDescriptorControl(
            security_descriptor: PsecurityDescriptor,
            bits_of_interest: u16,
            bits_to_set: u16,
        ) -> Bool;
        fn InitializeAcl(acl: *mut Acl, acl_length: u32, acl_revision: u32) -> Bool;
        fn AddAccessAllowedAce(
            acl: *mut Acl,
            ace_revision: u32,
            access_mask: u32,
            sid: Psid,
        ) -> Bool;
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn GetCurrentProcess() -> Handle;
        fn CloseHandle(handle: Handle) -> Bool;
    }

    fn invalid_data(message: &str) -> io::Error {
        io::Error::new(io::ErrorKind::InvalidData, message)
    }

    /// Returns the `TokenUser` buffer (kept alive for the SID pointer inside it)
    /// and the current process user's SID.
    fn current_user_sid() -> io::Result<(Vec<u64>, Psid)> {
        let mut token: Handle = ptr::null_mut();
        if unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) } == 0 {
            return Err(io::Error::last_os_error());
        }
        let result = (|| {
            let mut needed = 0u32;
            unsafe {
                GetTokenInformation(token, TOKEN_USER_CLASS, ptr::null_mut(), 0, &mut needed);
            }
            if needed == 0 {
                return Err(io::Error::last_os_error());
            }
            let needed_bytes = needed as usize;
            if needed_bytes < size_of::<TokenUser>() {
                return Err(invalid_data("token user buffer is too small"));
            }
            let mut buffer = vec![0u64; needed_bytes.div_ceil(size_of::<u64>())];
            let mut returned = 0u32;
            if unsafe {
                GetTokenInformation(
                    token,
                    TOKEN_USER_CLASS,
                    buffer.as_mut_ptr() as *mut c_void,
                    needed,
                    &mut returned,
                )
            } == 0
            {
                return Err(io::Error::last_os_error());
            }
            let token_user = unsafe { ptr::read_unaligned(buffer.as_ptr() as *const TokenUser) };
            let sid = token_user.user.sid;
            if sid.is_null() {
                return Err(invalid_data("token user SID is missing"));
            }
            let sid_len = unsafe { GetLengthSid(sid) };
            if sid_len == 0 || sid_len as usize > buffer.len().saturating_mul(size_of::<u64>()) {
                return Err(invalid_data("token user SID is invalid"));
            }
            Ok((buffer, sid))
        })();
        unsafe {
            CloseHandle(token);
        }
        result
    }

    fn user_only_acl(sid: Psid) -> io::Result<Vec<u32>> {
        if sid.is_null() {
            return Err(invalid_data("user SID is missing"));
        }
        let sid_len = unsafe { GetLengthSid(sid) } as usize;
        if sid_len == 0 {
            return Err(invalid_data("user SID is empty"));
        }
        let acl_len =
            acl_size_for_single_sid(sid_len).ok_or_else(|| invalid_data("ACL is too large"))?;
        let acl_len_u32 = u32::try_from(acl_len).map_err(|_| invalid_data("ACL is too large"))?;
        let mut acl = vec![0u32; acl_len.div_ceil(size_of::<u32>())];
        let acl_ptr = acl.as_mut_ptr() as *mut Acl;
        if unsafe { InitializeAcl(acl_ptr, acl_len_u32, ACL_REVISION) } == 0 {
            return Err(io::Error::last_os_error());
        }
        if unsafe { AddAccessAllowedAce(acl_ptr, ACL_REVISION, GENERIC_ALL, sid) } == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(acl)
    }

    /// Creates one pipe instance with `FILE_FLAG_FIRST_PIPE_INSTANCE` when
    /// `first` is true and a protected DACL that grants only the current user.
    pub fn create_pipe(name: &str, first: bool) -> io::Result<NamedPipeServer> {
        let (_token_buffer, sid) = current_user_sid()?;
        let acl = user_only_acl(sid)?;
        let mut descriptor = SecurityDescriptor::default();
        let descriptor_ptr = &mut descriptor as *mut SecurityDescriptor as PsecurityDescriptor;
        unsafe {
            if InitializeSecurityDescriptor(descriptor_ptr, SECURITY_DESCRIPTOR_REVISION) == 0 {
                return Err(io::Error::last_os_error());
            }
            if SetSecurityDescriptorOwner(descriptor_ptr, sid, 0) == 0 {
                return Err(io::Error::last_os_error());
            }
            if SetSecurityDescriptorDacl(descriptor_ptr, 1, acl.as_ptr() as *const Acl, 0) == 0 {
                return Err(io::Error::last_os_error());
            }
            if SetSecurityDescriptorControl(descriptor_ptr, SE_DACL_PROTECTED, SE_DACL_PROTECTED)
                == 0
            {
                return Err(io::Error::last_os_error());
            }
        }
        let mut attributes = SecurityAttributes {
            n_length: size_of::<SecurityAttributes>() as u32,
            lp_security_descriptor: descriptor_ptr,
            b_inherit_handle: 0,
        };
        let mut options = ServerOptions::new();
        if first {
            options.first_pipe_instance(true);
        }
        let result = unsafe {
            options.create_with_security_attributes_raw(
                name,
                &mut attributes as *mut SecurityAttributes as *mut c_void,
            )
        };
        drop(acl);
        drop(_token_buffer);
        result
    }
}

#[cfg(unix)]
pub fn socket_path(app_data_dir: &Path) -> PathBuf {
    app_data_dir.join(SOCKET_FILE)
}

fn random_token() -> Result<String, String> {
    let mut bytes = [0u8; 32];
    getrandom::getrandom(&mut bytes).map_err(|error| format!("cannot create token: {error}"))?;
    Ok(bytes.iter().map(|byte| format!("{byte:02x}")).collect())
}

fn ensure_token(app_data_dir: &Path) -> Result<String, String> {
    let path = app_data_dir.join(TOKEN_FILE);
    if let Ok(existing) = std::fs::read_to_string(&path) {
        let trimmed = existing.trim().to_string();
        if trimmed.len() == 64 && trimmed.chars().all(|ch| ch.is_ascii_hexdigit()) {
            return Ok(trimmed);
        }
    }
    let token = random_token()?;
    write_private(&path, token.as_bytes())?;
    Ok(token)
}

/// Writes a file only the current user can read. Windows inherits the ACL of
/// `%APPDATA%`, which is already user-scoped.
pub fn write_private(path: &Path, contents: &[u8]) -> Result<(), String> {
    std::fs::write(path, contents)
        .map_err(|error| format!("cannot write {}: {error}", path.display()))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600));
    }
    Ok(())
}

/// Remembers where the desktop binary lives so the native host can relaunch it
/// after the user closes the app.
pub fn remember_app_path(app_data_dir: &Path) {
    if let Ok(exe) = std::env::current_exe() {
        let _ = write_private(
            &app_data_dir.join(APP_PATH_FILE),
            exe.to_string_lossy().as_bytes(),
        );
    }
}

pub(crate) fn token_matches(expected: &str, received: &str) -> bool {
    let a = expected.as_bytes();
    let b = received.as_bytes();
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (left, right) in a.iter().zip(b.iter()) {
        diff |= left ^ right;
    }
    diff == 0
}

fn job_json(item: &DownloadItem) -> Value {
    let title = if item.title.trim().is_empty() {
        if item.extractor.trim().is_empty() {
            item.url.clone()
        } else {
            format!("{} · {}", item.extractor, item.url)
        }
    } else {
        item.title.clone()
    };
    json!({
        "jobId": item.id,
        "url": item.url,
        "title": title,
        "state": item.status,
        "percent": item.progress,
        "speed": item.speed,
        "eta": item.eta,
        "filename": item.file_path,
        "preset": item.preset,
        "downloadedBytes": item.downloaded_bytes,
        "totalBytes": item.total_bytes,
        "speedBps": item.speed_bps,
        "error": item.error,
        "errorCode": item.error_code,
        "createdAt": item.created_at,
    })
}

fn error_frame(id: Option<&str>, code: &str, message: &str) -> Value {
    let mut envelope = json!({
        "v": 1,
        "type": "error",
        "payload": { "code": code, "message": message },
    });
    if let Some(id) = id {
        envelope["id"] = Value::String(id.to_string());
    }
    envelope
}

fn response_frame(id: Option<&str>, kind: &str, payload: Value) -> Value {
    let mut envelope = json!({ "v": 1, "type": kind, "payload": payload });
    if let Some(id) = id {
        envelope["id"] = Value::String(id.to_string());
    }
    envelope
}

fn encode_frame(value: &Value) -> Option<Vec<u8>> {
    let body = serde_json::to_vec(value).ok()?;
    if body.len() > MAX_FRAME {
        return None;
    }
    let mut frame = Vec::with_capacity(body.len() + 4);
    frame.extend_from_slice(&(body.len() as u32).to_le_bytes());
    frame.extend_from_slice(&body);
    Some(frame)
}

async fn read_frame<R>(reader: &mut R) -> Option<Value>
where
    R: tokio::io::AsyncRead + Unpin,
{
    let mut length = [0u8; 4];
    reader.read_exact(&mut length).await.ok()?;
    let length = u32::from_le_bytes(length) as usize;
    if length == 0 || length > MAX_FRAME {
        return None;
    }
    let mut body = vec![0u8; length];
    reader.read_exact(&mut body).await.ok()?;
    serde_json::from_slice(&body).ok()
}

fn settings_options(state: &AppState, request: &Value) -> Result<DownloadOptions, String> {
    let settings = state.db.get_settings()?;
    let preset = request
        .get("preset")
        .and_then(Value::as_str)
        .unwrap_or("best");
    let preset = validate::validate_preset(preset)?;
    let playlist_all = request
        .get("playlist")
        .and_then(Value::as_str)
        .map(|value| value.eq_ignore_ascii_case("all"))
        .unwrap_or(false);
    let mut options = commands::download_options_from_settings(&settings);
    options.preset = preset;
    options.allow_playlist = playlist_all;
    options.video_format_id = request
        .get("formatId")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    options.audio_format_id = request
        .get("audioFormatId")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    Ok(options)
}

/// The extension offers its protocol version in `hello`. Missing/null means v1;
/// anything outside `PROTOCOL_MIN..=PROTOCOL_MAX` (or non-integer) is rejected
/// with a protocol error before any further frames are served.
fn negotiate_protocol(hello: &Value) -> Result<u8, String> {
    let Some(value) = hello
        .get("payload")
        .and_then(|payload| payload.get("protocol"))
    else {
        return Ok(PROTOCOL_MIN);
    };
    if value.is_null() {
        return Ok(PROTOCOL_MIN);
    }
    let Some(version) = value.as_u64() else {
        return Err("protocol must be an integer".to_string());
    };
    if version < u64::from(PROTOCOL_MIN) || version > u64::from(PROTOCOL_MAX) {
        return Err(format!("unsupported protocol version: {version}"));
    }
    Ok(version as u8)
}

fn truncate_utf8_bytes(raw: &str, max: usize) -> String {
    if raw.len() <= max {
        return raw.trim_end().to_string();
    }
    let mut end = max;
    while end > 0 && !raw.is_char_boundary(end) {
        end -= 1;
    }
    raw[..end].trim_end().to_string()
}

fn sanitize_capture_referrer(raw: &str) -> Option<String> {
    let mut parsed = url::Url::parse(raw.trim()).ok()?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return None;
    }
    let _ = parsed.set_username("");
    let _ = parsed.set_password(None);
    parsed.set_fragment(None);
    let serialized = parsed.to_string();
    if serialized.len() > MAX_CAPTURE_REFERRER_BYTES || serialized.chars().any(char::is_control) {
        return None;
    }
    Some(serialized)
}

fn sanitize_capture_user_agent(raw: &str) -> String {
    let cleaned: String = raw
        .chars()
        .map(|ch| if ch.is_control() { ' ' } else { ch })
        .collect();
    let collapsed = cleaned.split_whitespace().collect::<Vec<_>>().join(" ");
    truncate_utf8_bytes(&collapsed, MAX_CAPTURE_USER_AGENT_BYTES)
}

fn sanitize_capture_cookie(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.chars().any(char::is_control) || trimmed.len() > MAX_CAPTURE_COOKIE_BYTES {
        return Err("invalid cookie header".to_string());
    }
    Ok(trimmed.to_string())
}

pub(crate) fn sanitize_capture_filename(raw: &str) -> String {
    let base = raw.rsplit(['/', '\\']).next().unwrap_or("");
    // On Windows a name such as `C:report.pdf` parses as a drive-prefixed
    // path instead of a single normal component, and the other replaced
    // characters are illegal there too. Keep the result one portable name.
    let cleaned: String = base
        .chars()
        .filter(|ch| !ch.is_control())
        .map(|ch| match ch {
            '<' | '>' | ':' | '"' | '|' | '?' | '*' => '_',
            _ => ch,
        })
        .collect();
    let cleaned = truncate_utf8_bytes(cleaned.trim(), MAX_CAPTURE_FILENAME_BYTES);
    if cleaned.is_empty() || cleaned == "." || cleaned == ".." {
        String::new()
    } else {
        cleaned
    }
}

fn clamp_capture_min_size(raw: Option<u64>) -> u64 {
    raw.unwrap_or(0).min(MAX_CAPTURE_MIN_SIZE_BYTES)
}

fn capture_outcome_json(outcome: &commands::CaptureOutcome) -> Value {
    let mut payload = json!({ "captured": outcome.captured });
    if let Some(reason) = outcome.reason {
        payload["reason"] = json!(reason);
    }
    if let Some(job_id) = outcome.job_id {
        payload["jobId"] = json!(job_id);
    }
    if outcome.duplicate {
        payload["duplicate"] = json!(true);
    }
    if let Some(file_name) = &outcome.file_name {
        payload["fileName"] = json!(file_name);
    }
    if let Some(size_bytes) = outcome.size_bytes {
        payload["sizeBytes"] = json!(size_bytes);
    }
    if let Some(message) = &outcome.message {
        payload["message"] = json!(message);
    }
    payload
}

fn probe_json(preview: crate::models::UrlPreview) -> Value {
    let formats: Vec<Value> = preview
        .formats
        .iter()
        .map(|format| {
            json!({
                "formatId": format.format_id,
                "label": format.label,
                "kind": format.kind,
                "height": format.height,
                "ext": format.ext,
                "vcodec": format.vcodec,
                "acodec": format.acodec,
                "tbrKbps": format.tbr_kbps,
                "filesizeBytes": format.filesize_bytes,
                "language": format.language,
            })
        })
        .collect();
    json!({
        "url": preview.url,
        "engine": if preview.engine == "idm" { "idm" } else { "ytdlp" },
        "title": preview.title,
        "extractor": preview.extractor,
        "thumbnail": preview.thumbnail_url,
        "duration": preview.duration,
        "isPlaylist": false,
        "entryCount": 0,
        "formats": formats,
        "kind": preview.kind,
        "fileName": preview.file_name,
        "sizeBytes": preview.size_bytes,
    })
}

async fn dispatch(app: AppHandle, state: AppState, envelope: Value, negotiated: u8) -> Value {
    let id = envelope.get("id").and_then(Value::as_str);
    let kind = envelope.get("type").and_then(Value::as_str).unwrap_or("");
    let payload = envelope.get("payload").cloned().unwrap_or(Value::Null);
    let fail = |code: &str, message: String| error_frame(id, code, &message);

    match kind {
        "hello" => response_frame(
            id,
            "hello",
            json!({
                "appVersion": app.package_info().version.to_string(),
                "protocol": { "min": PROTOCOL_MIN, "max": PROTOCOL_MAX },
                "appRunning": true,
                "hostVersion": "",
            }),
        ),
        "capture" => {
            if negotiated < 2 {
                return fail(
                    "PROTOCOL_UNSUPPORTED",
                    "capture requires protocol 2".to_string(),
                );
            }
            let Some(url) = payload.get("url").and_then(Value::as_str) else {
                return fail("BAD_REQUEST", "capture needs a url".to_string());
            };
            let url_text = match validate::validate_url(url) {
                Ok(parsed) => parsed.to_string(),
                Err(message) => {
                    return response_frame(
                        id,
                        "capture",
                        json!({ "captured": false, "reason": "invalid", "message": message }),
                    );
                }
            };
            let cookie = match sanitize_capture_cookie(
                payload.get("cookie").and_then(Value::as_str).unwrap_or(""),
            ) {
                Ok(cookie) => cookie,
                Err(message) => return fail("BAD_REQUEST", message),
            };
            let context = crate::models::RequestContext {
                referrer: payload
                    .get("referrer")
                    .and_then(Value::as_str)
                    .and_then(sanitize_capture_referrer)
                    .unwrap_or_default(),
                user_agent: payload
                    .get("userAgent")
                    .and_then(Value::as_str)
                    .map(sanitize_capture_user_agent)
                    .unwrap_or_default(),
                cookie,
                captured_url: url_text.clone(),
            };
            let filename = payload
                .get("filename")
                .and_then(Value::as_str)
                .map(sanitize_capture_filename)
                .unwrap_or_default();
            let min_size =
                clamp_capture_min_size(payload.get("minSizeBytes").and_then(Value::as_u64));
            let outcome =
                commands::capture_download(&app, &state, url_text, context, filename, min_size)
                    .await;
            response_frame(id, "capture", capture_outcome_json(&outcome))
        }
        "probe" => {
            let Some(url) = payload.get("url").and_then(Value::as_str) else {
                return fail("BAD_REQUEST", "probe needs a url".to_string());
            };
            let url = url.to_string();
            match commands::probe_preview(&state, url).await {
                Ok(preview) => response_frame(id, "probe", probe_json(preview)),
                Err(message) => fail("PROBE_FAILED", message),
            }
        }
        "enqueue" => {
            let Some(url) = payload.get("url").and_then(Value::as_str) else {
                return fail("BAD_REQUEST", "enqueue needs a url".to_string());
            };
            let url = url.trim().to_string();
            if let Err(message) = validate::validate_url(&url) {
                return fail("BAD_URL", message);
            }
            let title = payload
                .get("title")
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim()
                .to_string();
            let options = match settings_options(&state, &payload) {
                Ok(options) => options,
                Err(message) => return fail("BAD_OPTIONS", message),
            };
            let bridge_app = app.clone();
            let bridge_state = state.clone();
            let summary = tauri::async_runtime::spawn_blocking(move || {
                commands::add_urls(&bridge_app, &bridge_state, vec![url], options)
            })
            .await;
            let summary = match summary {
                Ok(Ok(summary)) => summary,
                Ok(Err(message)) => return fail("ENQUEUE_FAILED", message),
                Err(error) => return fail("ENQUEUE_FAILED", format!("add task failed: {error}")),
            };
            let Some(result) = summary.results.into_iter().next() else {
                return fail("ENQUEUE_FAILED", "no result for url".to_string());
            };
            match result.status.as_str() {
                "added" => {
                    let job_id = result.id.unwrap_or(0);
                    if job_id > 0 && !title.is_empty() {
                        let _ = state.db.update_metadata(job_id, "", "", &title);
                    }
                    response_frame(
                        id,
                        "enqueue",
                        json!({ "jobId": job_id, "duplicate": false }),
                    )
                }
                "duplicate" => {
                    response_frame(id, "enqueue", json!({ "jobId": 0, "duplicate": true }))
                }
                _ => fail("BAD_URL", result.message),
            }
        }
        "cancel" => {
            let job_id = payload.get("jobId").and_then(Value::as_i64).unwrap_or(0);
            match commands::remove_download_internal(&app, &state, job_id) {
                Ok(()) => response_frame(id, "ok", json!({})),
                Err(message) => fail("CANCEL_FAILED", message),
            }
        }
        "listJobs" => match state.db.list_queue() {
            Ok(items) => {
                let jobs: Vec<Value> = items.iter().map(job_json).collect();
                response_frame(id, "listJobs", json!({ "jobs": jobs }))
            }
            Err(message) => fail("QUEUE_FAILED", message),
        },
        "revealFile" => {
            let job_id = payload.get("jobId").and_then(Value::as_i64).unwrap_or(0);
            match commands::reveal_in_folder_internal(&app, &state, job_id) {
                Ok(()) => response_frame(id, "ok", json!({})),
                Err(message) => fail("REVEAL_FAILED", message),
            }
        }
        "openApp" => {
            // Rebuilds the main window too when close-to-tray destroyed it, so
            // this brings the app up instead of being a no-op with no window.
            crate::focus_main_window(&app);
            response_frame(id, "ok", json!({}))
        }
        other => fail("UNKNOWN_METHOD", format!("unknown method: {other}")),
    }
}

/// Watches the queue while at least one extension client is attached and turns
/// status transitions into `jobUpdate` / `jobDone` / `jobError` events.
fn start_pump(state: AppState, events: broadcast::Sender<Vec<u8>>) {
    tauri::async_runtime::spawn(async move {
        let mut snapshot: HashMap<i64, (String, String)> = HashMap::new();
        let mut primed = false;
        loop {
            tokio::time::sleep(POLL_INTERVAL).await;
            if events.receiver_count() == 0 {
                snapshot.clear();
                primed = false;
                continue;
            }
            let Ok(items) = state.db.list_queue() else {
                continue;
            };
            let mut seen = HashMap::with_capacity(items.len());
            for item in &items {
                let job = job_json(item);
                let body = job.to_string();
                let previous = snapshot.get(&item.id);
                // Absorb the existing queue on the first pass so attaching a
                // client does not replay every historical row.
                if !primed {
                    seen.insert(item.id, (body, item.status.clone()));
                    continue;
                }
                let changed =
                    previous.map(|(text, status)| text != &body || status != &item.status);
                if changed.unwrap_or(true) {
                    if let Some(frame) = encode_frame(&json!({
                        "v": 1,
                        "type": "jobUpdate",
                        "payload": job,
                    })) {
                        let _ = events.send(frame);
                    }
                    if item.status == "completed"
                        && previous
                            .map(|(_, status)| status != "completed")
                            .unwrap_or(false)
                    {
                        if let Some(frame) = encode_frame(&json!({
                            "v": 1,
                            "type": "jobDone",
                            "payload": {
                                "jobId": item.id,
                                "path": item.file_path,
                                "title": job["title"],
                            },
                        })) {
                            let _ = events.send(frame);
                        }
                    }
                    if item.status == "error"
                        && previous
                            .map(|(_, status)| status != "error")
                            .unwrap_or(false)
                    {
                        if let Some(frame) = encode_frame(&json!({
                            "v": 1,
                            "type": "jobError",
                            "payload": {
                                "jobId": item.id,
                                "message": item.error,
                                "code": item.error_code,
                                "title": job["title"],
                            },
                        })) {
                            let _ = events.send(frame);
                        }
                    }
                }
                seen.insert(item.id, (body, item.status.clone()));
            }
            primed = true;
            snapshot = seen;
        }
    });
}

async fn serve_connection<S>(
    app: AppHandle,
    state: AppState,
    token: Arc<String>,
    stream: S,
    events: broadcast::Sender<Vec<u8>>,
) where
    S: tokio::io::AsyncRead + tokio::io::AsyncWrite + Send + 'static,
{
    let (mut read_half, mut write_half) = tokio::io::split(stream);
    let Some(first) = read_frame(&mut read_half).await else {
        return;
    };
    let kind = first.get("type").and_then(Value::as_str).unwrap_or("");
    let supplied = first
        .pointer("/payload/token")
        .and_then(Value::as_str)
        .unwrap_or("");
    if kind != "hello" || !token_matches(&token, supplied) {
        let frame = encode_frame(&error_frame(
            first.get("id").and_then(Value::as_str),
            "UNAUTHORIZED",
            "the extension token was rejected",
        ));
        if let Some(frame) = frame {
            let _ = write_half.write_all(&frame).await;
        }
        return;
    }

    let negotiated = match negotiate_protocol(&first) {
        Ok(version) => version,
        Err(message) => {
            let frame = encode_frame(&error_frame(
                first.get("id").and_then(Value::as_str),
                "PROTOCOL_UNSUPPORTED",
                &message,
            ));
            if let Some(frame) = frame {
                let _ = write_half.write_all(&frame).await;
            }
            let _ = write_half.shutdown().await;
            return;
        }
    };

    let _client = ClientGuard::new();
    let (tx_out, mut rx_out) = mpsc::channel::<Vec<u8>>(64);
    let mut rx_events = events.subscribe();

    let writer = tokio::spawn(async move {
        loop {
            tokio::select! {
                biased;
                event = rx_events.recv() => match event {
                    Ok(frame) => {
                        if write_half.write_all(&frame).await.is_err() {
                            break;
                        }
                    }
                    Err(broadcast::error::RecvError::Lagged(_)) => continue,
                    Err(broadcast::error::RecvError::Closed) => break,
                },
                response = rx_out.recv() => match response {
                    Some(frame) => {
                        if write_half.write_all(&frame).await.is_err() {
                            break;
                        }
                    }
                    None => break,
                },
            }
        }
        let _ = write_half.shutdown().await;
    });

    // Answer the handshake exactly once, then serve requests in order.
    if let Some(frame) =
        encode_frame(&dispatch(app.clone(), state.clone(), first, negotiated).await)
    {
        if tx_out.send(frame).await.is_err() {
            return;
        }
    }

    // Requests run concurrently. A probe takes seconds on sites that run a
    // JavaScript challenge; making the download click or the jobs refresh wait
    // behind it is exactly the delay the popup used to show. Replies carry an
    // id, so out-of-order frames are fine.
    let slots = Arc::new(tokio::sync::Semaphore::new(8));
    while let Some(envelope) = read_frame(&mut read_half).await {
        let Ok(permit) = slots.clone().acquire_owned().await else {
            break;
        };
        let app = app.clone();
        let state = state.clone();
        let tx = tx_out.clone();
        tauri::async_runtime::spawn(async move {
            let _permit = permit;
            if let Some(frame) = encode_frame(&dispatch(app, state, envelope, negotiated).await) {
                let _ = tx.send(frame).await;
            }
        });
    }
    drop(tx_out);
    let _ = writer.await;
}

/// Starts the extension IPC server. Returns silently when another Zylra
/// instance already owns the socket (the first instance keeps serving).
pub fn start(app: AppHandle, state: AppState) {
    let token = match ensure_token(&state.app_data_dir) {
        Ok(token) => Arc::new(token),
        Err(error) => {
            crate::logging::error(&format!("extension bridge disabled: {error}"));
            return;
        }
    };
    let (events, _) = broadcast::channel::<Vec<u8>>(256);
    start_pump(state.clone(), events.clone());

    #[cfg(unix)]
    {
        let path = socket_path(&state.app_data_dir);
        tauri::async_runtime::spawn(async move {
            if tokio::net::UnixStream::connect(&path).await.is_ok() {
                crate::logging::warn(&format!(
                    "extension bridge: another instance already listens on {}",
                    path.display()
                ));
                return;
            }
            let _ = std::fs::remove_file(&path);
            let listener = match tokio::net::UnixListener::bind(&path) {
                Ok(listener) => listener,
                Err(error) => {
                    crate::logging::error(&format!(
                        "extension bridge disabled: cannot bind socket: {error}"
                    ));
                    return;
                }
            };
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600));
            }
            loop {
                match listener.accept().await {
                    Ok((stream, _)) => {
                        let app = app.clone();
                        let state = state.clone();
                        let token = token.clone();
                        let events = events.clone();
                        tokio::spawn(serve_connection(app, state, token, stream, events));
                    }
                    Err(error) => {
                        crate::logging::warn(&format!("extension bridge accept failed: {error}"));
                        tokio::time::sleep(std::time::Duration::from_millis(400)).await;
                    }
                }
            }
        });
    }

    #[cfg(windows)]
    {
        let name = pipe_name(&state.app_data_dir);
        tauri::async_runtime::spawn(async move {
            let mut server = match win::create_pipe(&name, true) {
                Ok(server) => server,
                Err(error) => {
                    crate::logging::error(&format!(
                        "extension bridge disabled: cannot create pipe: {error}"
                    ));
                    return;
                }
            };
            loop {
                if let Err(error) = server.connect().await {
                    crate::logging::warn(&format!("extension bridge pipe connect failed: {error}"));
                    tokio::time::sleep(std::time::Duration::from_millis(400)).await;
                    continue;
                }
                let connected = server;
                match win::create_pipe(&name, false) {
                    Ok(next) => server = next,
                    Err(error) => {
                        crate::logging::error(&format!(
                            "extension bridge cannot create next pipe instance: {error}"
                        ));
                        return;
                    }
                }
                let app = app.clone();
                let state = state.clone();
                let token = token.clone();
                let events = events.clone();
                tokio::spawn(serve_connection(app, state, token, connected, events));
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn hello_with_protocol(value: Value) -> Value {
        json!({ "type": "hello", "payload": { "protocol": value } })
    }

    #[test]
    fn single_ace_acl_size_adds_acl_header_and_fixed_ace_prefix() {
        assert_eq!(acl_size_for_single_sid(0), Some(16));
        assert_eq!(acl_size_for_single_sid(12), Some(28));
        assert_eq!(acl_size_for_single_sid(usize::MAX), None);
    }

    #[test]
    fn protocol_negotiation_accepts_missing_1_and_2_only() {
        assert_eq!(negotiate_protocol(&json!({ "type": "hello" })), Ok(1));
        assert_eq!(negotiate_protocol(&hello_with_protocol(Value::Null)), Ok(1));
        assert_eq!(negotiate_protocol(&hello_with_protocol(json!(1))), Ok(1));
        assert_eq!(negotiate_protocol(&hello_with_protocol(json!(2))), Ok(2));
        assert!(negotiate_protocol(&hello_with_protocol(json!(0))).is_err());
        assert!(negotiate_protocol(&hello_with_protocol(json!(3))).is_err());
        assert!(negotiate_protocol(&hello_with_protocol(json!("2"))).is_err());
        assert!(negotiate_protocol(&hello_with_protocol(json!(1.5))).is_err());
        assert!(negotiate_protocol(&hello_with_protocol(json!(true))).is_err());
    }

    #[test]
    fn capture_referrer_strips_credentials_and_fragment() {
        assert_eq!(
            sanitize_capture_referrer("https://user:pass@site.example:8443/path?a=1#frag"),
            Some("https://site.example:8443/path?a=1".to_string())
        );
        assert_eq!(sanitize_capture_referrer("javascript:alert(1)"), None);
        assert_eq!(sanitize_capture_referrer("file:///etc/passwd"), None);
        assert_eq!(sanitize_capture_referrer("not a url"), None);
        let long = format!("https://site.example/{}", "a".repeat(2100));
        assert_eq!(sanitize_capture_referrer(&long), None);
    }

    #[test]
    fn capture_user_agent_sanitizes_control_chars_and_truncates() {
        assert_eq!(
            sanitize_capture_user_agent("  My\tBrowser\r\n  Name\u{0007}  "),
            "My Browser Name"
        );
        let long = "x".repeat(600);
        assert_eq!(sanitize_capture_user_agent(&long).len(), 512);
        let multibyte = "é".repeat(400);
        let truncated = sanitize_capture_user_agent(&multibyte);
        assert!(truncated.len() <= 512);
        assert!(truncated.is_char_boundary(truncated.len()));
    }

    #[test]
    fn capture_cookie_rejects_control_chars_and_oversized_headers() {
        assert_eq!(
            sanitize_capture_cookie("  a=1; b=2  "),
            Ok("a=1; b=2".to_string())
        );
        assert!(sanitize_capture_cookie("a=1\r\nX-Evil: 1").is_err());
        assert!(sanitize_capture_cookie("a=1\nb=2").is_err());
        assert!(sanitize_capture_cookie("a=1\0b=2").is_err());
        assert!(sanitize_capture_cookie(&"x".repeat(8193)).is_err());
    }

    #[test]
    fn capture_filename_keeps_basename_and_drops_traversal() {
        assert_eq!(
            sanitize_capture_filename("C:\\Users\\me\\..\\report.pdf"),
            "report.pdf"
        );
        assert_eq!(
            sanitize_capture_filename("https://site.example/downloads\\movie.mp4"),
            "movie.mp4"
        );
        assert_eq!(sanitize_capture_filename("../../"), "");
        assert_eq!(sanitize_capture_filename("."), "");
        assert_eq!(sanitize_capture_filename(".."), "");
        assert_eq!(
            sanitize_capture_filename("bad\u{0007}name.bin"),
            "badname.bin"
        );
        // Colons would turn the name into a Windows drive prefix; the other
        // characters are invalid file-name characters on Windows.
        assert_eq!(sanitize_capture_filename("C:report.pdf"), "C_report.pdf");
        assert_eq!(
            sanitize_capture_filename("a:report<1>|?.txt"),
            "a_report_1___.txt"
        );
        assert_eq!(sanitize_capture_filename("\"quoted\".txt"), "_quoted_.txt");
        let long = format!("{}.bin", "a".repeat(300));
        assert_eq!(sanitize_capture_filename(&long).len(), 255);
    }

    #[test]
    fn capture_min_size_defaults_and_clamps() {
        assert_eq!(clamp_capture_min_size(None), 0);
        assert_eq!(clamp_capture_min_size(Some(1024)), 1024);
        assert_eq!(
            clamp_capture_min_size(Some(100 * 1024 * 1024 * 1024 + 1)),
            100 * 1024 * 1024 * 1024
        );
    }

    #[test]
    fn capture_outcome_payload_contains_only_safe_fields() {
        let payload = capture_outcome_json(&commands::CaptureOutcome {
            captured: true,
            reason: None,
            job_id: Some(7),
            duplicate: false,
            file_name: Some("movie.mp4".to_string()),
            size_bytes: Some(4096),
            message: None,
        });
        assert_eq!(payload["captured"], json!(true));
        assert_eq!(payload["jobId"], json!(7));
        assert_eq!(payload["fileName"], json!("movie.mp4"));
        assert_eq!(payload["sizeBytes"], json!(4096));
        assert!(payload.get("cookie").is_none());
        assert!(payload.get("referrer").is_none());
        assert!(payload.get("userAgent").is_none());

        let rejected = capture_outcome_json(&commands::CaptureOutcome {
            captured: false,
            reason: Some("auth"),
            job_id: None,
            duplicate: false,
            file_name: None,
            size_bytes: None,
            message: Some("HTTP status 403".to_string()),
        });
        assert_eq!(rejected["reason"], json!("auth"));
        assert_eq!(rejected["message"], json!("HTTP status 403"));
        assert!(rejected.get("jobId").is_none());
    }
}
