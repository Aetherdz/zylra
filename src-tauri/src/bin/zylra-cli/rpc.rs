//! Endpoint discovery, the authenticated HTTP/1.1 JSON RPC client and
//! starting the desktop app (`--hidden`).
//!
//! The HTTP client, bridge-file reading, desktop-binary discovery and the
//! classic `--launch` behaviour are ported unchanged from the original
//! single-file CLI. On top of that, [`connect_auto`] implements the
//! auto-start used by URL mode, `-b`, `-f`, the interactive screen and
//! `ext`: return the running app if reachable, otherwise fail at once on
//! a display-less Linux box, complain if Zylra is not installed, or launch
//! it with `--hidden` (no window) after printing `Starting Zylra…` to
//! stderr.

use std::fmt;
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::{Duration, Instant};

use serde_json::{json, Value};

use crate::args::GlobalOpts;
use crate::error::{transport, CliError};

const APP_IDENTIFIER: &str = "app.zylra.desktop";

/// Maximum response size accepted from the bridge (headers + body).
const MAX_RESPONSE_BYTES: usize = 32 * 1024 * 1024;
/// Maximum request body the CLI will send.
const MAX_REQUEST_BODY_BYTES: usize = 1024 * 1024;

const CONNECT_TIMEOUT: Duration = Duration::from_secs(5);
const IO_TIMEOUT: Duration = Duration::from_secs(120);
const HEALTH_TIMEOUT: Duration = Duration::from_secs(2);
const LAUNCH_TIMEOUT: Duration = Duration::from_secs(20);
const LAUNCH_POLL_INTERVAL: Duration = Duration::from_millis(100);

#[derive(Clone)]
pub struct Endpoint {
    pub port: u16,
    token: String,
}

impl fmt::Debug for Endpoint {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Endpoint")
            .field("port", &self.port)
            .field("token", &"<redacted>")
            .finish()
    }
}

impl Endpoint {
    pub fn new(port: u16, token: impl Into<String>) -> Self {
        Endpoint {
            port,
            token: token.into(),
        }
    }
    pub fn client(&self) -> RpcClient {
        RpcClient::new(self.port, self.token.clone(), CONNECT_TIMEOUT, IO_TIMEOUT)
    }
    pub fn health_client(&self) -> RpcClient {
        RpcClient::new(
            self.port,
            self.token.clone(),
            HEALTH_TIMEOUT,
            HEALTH_TIMEOUT,
        )
    }
}

#[derive(Clone)]
pub struct RpcClient {
    port: u16,
    token: String,
    connect_timeout: Duration,
    io_timeout: Duration,
}

impl fmt::Debug for RpcClient {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RpcClient")
            .field("port", &self.port)
            .field("token", &"<redacted>")
            .finish()
    }
}

impl RpcClient {
    pub fn new(port: u16, token: String, connect_timeout: Duration, io_timeout: Duration) -> Self {
        RpcClient {
            port,
            token,
            connect_timeout,
            io_timeout,
        }
    }

    pub fn call(&self, method: &str, params: Value) -> Result<Value, CliError> {
        let body_value = json!({ "method": method, "params": params });
        let body = serde_json::to_vec(&body_value)
            .map_err(|error| transport(format!("cannot encode request: {error}")))?;
        if body.len() > MAX_REQUEST_BODY_BYTES {
            // The caller asked for something too large: a usage error in
            // the original CLI, not a transport failure.
            return Err(CliError::Usage(format!(
                "request body exceeds the {MAX_REQUEST_BODY_BYTES}-byte limit"
            )));
        }

        let address = SocketAddr::from(([127, 0, 0, 1], self.port));
        let mut stream =
            TcpStream::connect_timeout(&address, self.connect_timeout).map_err(|error| {
                CliError::NotRunning(format!(
                    "cannot connect to Zylra on 127.0.0.1:{}: {error}",
                    self.port
                ))
            })?;
        let _ = stream.set_nodelay(true);
        stream
            .set_read_timeout(Some(self.io_timeout))
            .map_err(|error| transport(format!("cannot set read timeout: {error}")))?;
        stream
            .set_write_timeout(Some(self.io_timeout))
            .map_err(|error| transport(format!("cannot set write timeout: {error}")))?;

        let head = format!(
            "POST /rpc HTTP/1.1\r\n\
             Host: 127.0.0.1:{}\r\n\
             Authorization: Bearer {}\r\n\
             Content-Type: application/json\r\n\
             Content-Length: {}\r\n\
             Connection: close\r\n\
             \r\n",
            self.port,
            self.token,
            body.len()
        );
        let mut request = Vec::with_capacity(head.len() + body.len());
        request.extend_from_slice(head.as_bytes());
        request.extend_from_slice(&body);
        stream
            .write_all(&request)
            .map_err(|error| transport(format!("failed to send request: {error}")))?;
        stream
            .flush()
            .map_err(|error| transport(format!("failed to send request: {error}")))?;

        let response = read_response(&mut stream, MAX_RESPONSE_BYTES)?;
        classify_response(response)
    }
}

#[derive(Debug)]
struct HttpResponse {
    status: u16,
    body: Vec<u8>,
}

fn find_header_end(bytes: &[u8]) -> Option<usize> {
    bytes.windows(4).position(|window| window == b"\r\n\r\n")
}

/// Reads one HTTP/1.1 response, enforcing `cap` over headers and body.
fn read_response<R: Read>(reader: &mut R, cap: usize) -> Result<HttpResponse, CliError> {
    let mut buf: Vec<u8> = Vec::new();
    let mut chunk = [0u8; 8192];

    let header_end = loop {
        if let Some(position) = find_header_end(&buf) {
            let end = position + 4;
            if end > cap {
                return Err(transport(format!(
                    "response headers exceed the {cap}-byte response limit"
                )));
            }
            break end;
        }
        if buf.len() >= cap {
            return Err(transport(format!(
                "response exceeds the {cap}-byte response limit"
            )));
        }
        match reader.read(&mut chunk) {
            Ok(0) => {
                return Err(transport(
                    "connection closed before the response headers were complete",
                ))
            }
            Ok(count) => {
                buf.extend_from_slice(&chunk[..count]);
                if buf.len() > cap && find_header_end(&buf).is_none() {
                    return Err(transport(format!(
                        "response exceeds the {cap}-byte response limit"
                    )));
                }
            }
            Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(error) => return Err(transport(format!("failed to read response: {error}"))),
        }
    };

    let head = std::str::from_utf8(&buf[..header_end - 4])
        .map_err(|_| transport("response headers are not valid UTF-8"))?;
    let mut lines = head.split("\r\n");
    let status_line = lines
        .next()
        .ok_or_else(|| transport("response is missing a status line"))?;
    let mut status_parts = status_line.split_whitespace();
    let version = status_parts.next().unwrap_or("");
    if version != "HTTP/1.1" {
        return Err(transport(format!(
            "unsupported HTTP response version `{version}`"
        )));
    }
    let status_text = status_parts
        .next()
        .ok_or_else(|| transport("response status line is malformed"))?;
    let status: u16 = status_text
        .parse()
        .map_err(|_| transport(format!("invalid HTTP status code `{status_text}`")))?;
    if !(100..=599).contains(&status) {
        return Err(transport(format!(
            "invalid HTTP status code `{status_text}`"
        )));
    }

    let mut content_length: Option<usize> = None;
    for line in lines {
        if line.is_empty() {
            continue;
        }
        if line.starts_with(' ') || line.starts_with('\t') {
            return Err(transport(
                "obsolete folded response header is not supported",
            ));
        }
        let Some((name, value)) = line.split_once(':') else {
            return Err(transport(format!(
                "malformed response header line `{line}`"
            )));
        };
        let name = name.trim();
        if name.is_empty() || name.contains(char::is_whitespace) {
            return Err(transport(format!(
                "malformed response header line `{line}`"
            )));
        }
        let name_lower = name.to_ascii_lowercase();
        let value = value.trim();
        match name_lower.as_str() {
            "transfer-encoding" => {
                return Err(transport(format!(
                    "unsupported Transfer-Encoding header `{value}`"
                )));
            }
            "content-length" => {
                if value.is_empty() || !value.bytes().all(|byte| byte.is_ascii_digit()) {
                    return Err(transport("invalid Content-Length header"));
                }
                let parsed: usize = value
                    .parse()
                    .map_err(|_| transport("invalid Content-Length header"))?;
                match content_length {
                    Some(previous) if previous != parsed => {
                        return Err(transport("conflicting Content-Length headers"))
                    }
                    _ => content_length = Some(parsed),
                }
            }
            _ => {}
        }
    }

    let content_length =
        content_length.ok_or_else(|| transport("response is missing a Content-Length header"))?;
    if content_length > cap {
        return Err(transport(format!(
            "response body of {content_length} bytes exceeds the {cap}-byte response limit"
        )));
    }
    let total = header_end
        .checked_add(content_length)
        .ok_or_else(|| transport("response length overflow"))?;
    if total > cap {
        return Err(transport(format!(
            "response of {total} bytes exceeds the {cap}-byte response limit"
        )));
    }

    let mut body = buf[header_end..].to_vec();
    if body.len() > content_length {
        body.truncate(content_length);
    }
    let mut remaining = content_length - body.len();
    while remaining > 0 {
        let want = remaining.min(chunk.len());
        match reader.read(&mut chunk[..want]) {
            Ok(0) => {
                return Err(transport(
                    "connection closed before the full response body was received",
                ))
            }
            Ok(count) => {
                body.extend_from_slice(&chunk[..count]);
                remaining -= count;
            }
            Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(error) => return Err(transport(format!("failed to read response body: {error}"))),
        }
    }

    Ok(HttpResponse { status, body })
}

fn describe_http_error(status: u16, body: &[u8]) -> String {
    let text = String::from_utf8_lossy(body);
    let trimmed = text.trim();
    if trimmed.is_empty() {
        format!("HTTP {status}")
    } else {
        let snippet: String = trimmed.chars().take(200).collect();
        format!("HTTP {status}: {snippet}")
    }
}

fn classify_response(response: HttpResponse) -> Result<Value, CliError> {
    let status_ok = (200..300).contains(&response.status);
    let parsed: Result<Value, _> = serde_json::from_slice(&response.body);
    let object = parsed.as_ref().ok().and_then(Value::as_object);
    let ok_field = object
        .and_then(|map| map.get("ok"))
        .and_then(Value::as_bool);

    match ok_field {
        Some(true) if status_ok => Ok(object
            .and_then(|map| map.get("result"))
            .cloned()
            .unwrap_or(Value::Null)),
        Some(false) => {
            let message = object
                .and_then(|map| map.get("error"))
                .and_then(Value::as_str)
                .map(str::to_string)
                .unwrap_or_else(|| describe_http_error(response.status, &response.body));
            Err(CliError::Rpc(message))
        }
        Some(true) => Err(CliError::Rpc(describe_http_error(
            response.status,
            &response.body,
        ))),
        None => {
            if !status_ok {
                let message = object
                    .and_then(|map| map.get("error"))
                    .and_then(Value::as_str)
                    .map(str::to_string)
                    .unwrap_or_else(|| describe_http_error(response.status, &response.body));
                Err(CliError::Rpc(message))
            } else if parsed.is_ok() {
                Err(transport("malformed response: missing boolean `ok` field"))
            } else {
                Err(transport("malformed response: body is not valid JSON"))
            }
        }
    }
}

// ---------------------------------------------------------------------------
// App data directory and bridge endpoint files
// ---------------------------------------------------------------------------

fn non_empty_env(name: &str) -> Option<std::ffi::OsString> {
    std::env::var_os(name).filter(|value| !value.is_empty())
}

#[cfg(target_os = "windows")]
fn default_app_data_dir() -> Option<PathBuf> {
    non_empty_env("APPDATA").map(|base| PathBuf::from(base).join(APP_IDENTIFIER))
}

#[cfg(target_os = "macos")]
fn default_app_data_dir() -> Option<PathBuf> {
    non_empty_env("HOME").map(|home| {
        PathBuf::from(home)
            .join("Library")
            .join("Application Support")
            .join(APP_IDENTIFIER)
    })
}

#[cfg(all(unix, not(target_os = "macos")))]
fn default_app_data_dir() -> Option<PathBuf> {
    let base = non_empty_env("XDG_DATA_HOME")
        .map(PathBuf::from)
        .or_else(|| {
            non_empty_env("HOME").map(|home| PathBuf::from(home).join(".local").join("share"))
        })?;
    Some(base.join(APP_IDENTIFIER))
}

#[cfg(not(any(unix, target_os = "windows")))]
fn default_app_data_dir() -> Option<PathBuf> {
    non_empty_env("HOME").map(|home| {
        PathBuf::from(home)
            .join(".local")
            .join("share")
            .join(APP_IDENTIFIER)
    })
}

pub fn app_data_dir(global: &GlobalOpts) -> Result<PathBuf, CliError> {
    if let Some(dir) = &global.app_data {
        return Ok(dir.clone());
    }
    default_app_data_dir().ok_or_else(|| {
        CliError::NotRunning("cannot determine the app data directory; pass --app-data".to_string())
    })
}

fn read_bridge_port(dir: &Path) -> Result<u16, CliError> {
    let path = dir.join("bridge_port");
    let text = std::fs::read_to_string(&path).map_err(|error| {
        CliError::NotRunning(format!(
            "bridge port file is unavailable at {}: {error}",
            path.display()
        ))
    })?;
    let trimmed = text.trim();
    let port: u16 = trimmed.parse().map_err(|_| {
        CliError::NotRunning(format!(
            "bridge port file at {} is not a valid port",
            path.display()
        ))
    })?;
    if port == 0 {
        return Err(CliError::NotRunning(format!(
            "bridge port file at {} is not a valid port",
            path.display()
        )));
    }
    Ok(port)
}

fn read_bridge_token(dir: &Path) -> Result<String, CliError> {
    let path = dir.join("bridge_token");
    let text = std::fs::read_to_string(&path).map_err(|error| {
        CliError::NotRunning(format!(
            "bridge token file is unavailable at {}: {error}",
            path.display()
        ))
    })?;
    let token = text.trim().to_string();
    if token.is_empty() {
        return Err(CliError::NotRunning(format!(
            "bridge token file at {} is empty",
            path.display()
        )));
    }
    if token
        .chars()
        .any(|ch| ch == '\r' || ch == '\n' || ch == '\0')
    {
        return Err(CliError::NotRunning(format!(
            "bridge token file at {} is malformed",
            path.display()
        )));
    }
    Ok(token)
}

pub fn resolve_endpoint(global: &GlobalOpts) -> Result<Endpoint, CliError> {
    let dir = app_data_dir(global)?;
    let token = read_bridge_token(&dir)?;
    let port = match global.port {
        Some(port) => port,
        None => read_bridge_port(&dir)?,
    };
    Ok(Endpoint::new(port, token))
}

// ---------------------------------------------------------------------------
// Launching the desktop app
// ---------------------------------------------------------------------------

fn push_unique(candidates: &mut Vec<PathBuf>, candidate: PathBuf) {
    if !candidates.iter().any(|existing| existing == &candidate) {
        candidates.push(candidate);
    }
}

fn desktop_binary_name() -> &'static str {
    if cfg!(windows) {
        "zylra.exe"
    } else {
        "zylra"
    }
}

fn push_desktop_binary_candidates(candidates: &mut Vec<PathBuf>, dir: &Path) {
    push_unique(candidates, dir.join(desktop_binary_name()));
    #[cfg(target_os = "macos")]
    push_unique(candidates, dir.join("Zylra"));
}

fn desktop_binary_candidates(
    current_exe: &Path,
    argv0: Option<&Path>,
    extra_dirs: &[PathBuf],
) -> Vec<PathBuf> {
    let mut candidates = Vec::new();
    let Some(dir) = current_exe.parent() else {
        return candidates;
    };
    push_unique(&mut candidates, dir.join(desktop_binary_name()));

    #[cfg(unix)]
    if let Some(argv0) = argv0 {
        if let Some(name) = argv0.file_name().and_then(|name| name.to_str()) {
            if let Some(index) = name.find("-cli") {
                let stripped = format!("{}{}", &name[..index], &name[index + 4..]);
                if !stripped.is_empty() {
                    push_unique(&mut candidates, dir.join(stripped));
                }
                if index > 0 {
                    push_unique(&mut candidates, dir.join(&name[..index]));
                }
            }
        }
    }
    #[cfg(not(unix))]
    let _ = argv0;

    for extra_dir in extra_dirs {
        push_desktop_binary_candidates(&mut candidates, extra_dir);
    }
    candidates
}

#[cfg(all(unix, not(target_os = "macos")))]
fn standard_desktop_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Some(home) = non_empty_env("HOME") {
        dirs.push(PathBuf::from(home).join(".local").join("bin"));
    }
    dirs.extend([
        PathBuf::from("/usr/local/bin"),
        PathBuf::from("/usr/bin"),
        PathBuf::from("/opt/zylra"),
    ]);
    dirs
}

#[cfg(target_os = "macos")]
fn standard_desktop_dirs() -> Vec<PathBuf> {
    let mut dirs = vec![PathBuf::from("/Applications/Zylra.app/Contents/MacOS")];
    if let Some(home) = non_empty_env("HOME") {
        dirs.push(
            PathBuf::from(home)
                .join("Applications")
                .join("Zylra.app")
                .join("Contents")
                .join("MacOS"),
        );
    }
    dirs.extend([
        PathBuf::from("/opt/homebrew/bin"),
        PathBuf::from("/usr/local/bin"),
        PathBuf::from("/usr/bin"),
    ]);
    dirs
}

#[cfg(windows)]
fn standard_desktop_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Some(local) = non_empty_env("LOCALAPPDATA") {
        let base = PathBuf::from(local);
        dirs.push(base.join("Zylra"));
        dirs.push(base.join("Programs").join("Zylra"));
    }
    if let Some(program_files) = non_empty_env("PROGRAMFILES") {
        dirs.push(PathBuf::from(program_files).join("Zylra"));
    }
    if let Some(program_files_x86) = non_empty_env("PROGRAMFILES(X86)") {
        dirs.push(PathBuf::from(program_files_x86).join("Zylra"));
    }
    dirs
}

#[cfg(not(any(unix, windows)))]
fn standard_desktop_dirs() -> Vec<PathBuf> {
    Vec::new()
}

fn desktop_search_dirs() -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = match std::env::var_os("PATH") {
        Some(path) => std::env::split_paths(&path)
            .filter(|dir| !dir.as_os_str().is_empty())
            .collect(),
        None => Vec::new(),
    };
    dirs.extend(standard_desktop_dirs());
    dirs
}

fn find_desktop_binary() -> Result<PathBuf, CliError> {
    let current_exe = std::env::current_exe().map_err(|error| {
        CliError::NotRunning(format!("cannot locate the zylra-cli executable: {error}"))
    })?;
    let argv0 = std::env::args_os().next().map(PathBuf::from);
    let search_dirs = desktop_search_dirs();
    let candidates = desktop_binary_candidates(&current_exe, argv0.as_deref(), &search_dirs);
    for candidate in &candidates {
        if candidate.is_file() {
            return Ok(candidate.clone());
        }
    }
    let looked = candidates
        .iter()
        .map(|path| path.display().to_string())
        .collect::<Vec<_>>()
        .join(", ");
    Err(CliError::NotRunning(format!(
        "cannot find the Zylra desktop binary (looked for {looked})"
    )))
}

#[cfg(unix)]
fn detach_command(command: &mut std::process::Command) {
    use std::os::unix::process::CommandExt;
    command.process_group(0);
}

#[cfg(windows)]
fn detach_command(command: &mut std::process::Command) {
    use std::os::windows::process::CommandExt;
    const DETACHED_PROCESS: u32 = 0x0000_0008;
    const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
    command.creation_flags(DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP);
}

#[cfg(not(any(unix, windows)))]
fn detach_command(_command: &mut std::process::Command) {}

pub fn is_health_ok(result: &Value) -> bool {
    result.get("status").and_then(Value::as_str) == Some("ok")
}

fn try_health(endpoint: &Endpoint) -> Result<Value, CliError> {
    endpoint.health_client().call("health", json!({}))
}

/// Launches the desktop binary detached and waits until its bridge answers
/// health checks. With `hidden` the binary gets `--hidden` (no window) and
/// a missing binary is reported as "not installed"; without it (the classic
/// `--launch` flag) the old visible-window behaviour is preserved. With
/// `announce`, `Starting Zylra…` is printed to stderr while waiting.
fn launch_and_wait(
    global: &GlobalOpts,
    hidden: bool,
    announce: bool,
) -> Result<Endpoint, CliError> {
    let binary = match find_desktop_binary() {
        Ok(binary) => binary,
        Err(error) => {
            if hidden {
                return Err(CliError::NotRunning(
                    "Zylra is not installed; get it at https://zylra.aether-dz.cv".to_string(),
                ));
            }
            return Err(error);
        }
    };
    if announce {
        let _ = writeln!(std::io::stderr(), "Starting Zylra\u{2026}");
    }
    let mut command = std::process::Command::new(&binary);
    if hidden {
        command.arg("--hidden");
    }
    command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    detach_command(&mut command);
    let _child = command.spawn().map_err(|error| {
        CliError::NotRunning(format!("failed to launch {}: {error}", binary.display()))
    })?;

    let deadline = Instant::now() + LAUNCH_TIMEOUT;
    loop {
        if let Ok(endpoint) = resolve_endpoint(global) {
            if let Ok(result) = try_health(&endpoint) {
                if is_health_ok(&result) {
                    return Ok(endpoint);
                }
            }
        }
        if Instant::now() >= deadline {
            return Err(CliError::NotRunning(format!(
                "timed out after {} seconds waiting for Zylra to start",
                LAUNCH_TIMEOUT.as_secs()
            )));
        }
        std::thread::sleep(LAUNCH_POLL_INTERVAL);
    }
}

fn ensure_running_with_launch(global: &GlobalOpts) -> Result<Endpoint, CliError> {
    match resolve_endpoint(global) {
        Ok(endpoint) => match try_health(&endpoint) {
            Ok(result) if is_health_ok(&result) => return Ok(endpoint),
            Ok(_) => return Err(transport("unexpected health response from the running app")),
            Err(CliError::NotRunning(_)) => {}
            Err(other) => return Err(other),
        },
        Err(CliError::NotRunning(_)) => {}
        Err(other) => return Err(other),
    }
    launch_and_wait(global, false, false)
}

/// Existing `--launch` semantics (add/list/... still require `--launch`).
pub fn call_rpc(global: &GlobalOpts, method: &str, params: Value) -> Result<Value, CliError> {
    if !global.launch {
        let endpoint = resolve_endpoint(global)?;
        return endpoint.client().call(method, params);
    }
    let endpoint = ensure_running_with_launch(global)?;
    endpoint.client().call(method, params)
}

/// True when either value is present and non-empty.
#[cfg(any(target_os = "linux", test))]
fn has_display_env(
    display: Option<&std::ffi::OsStr>,
    wayland_display: Option<&std::ffi::OsStr>,
) -> bool {
    let present = |value: Option<&std::ffi::OsStr>| value.is_some_and(|value| !value.is_empty());
    present(display) || present(wayland_display)
}

#[cfg(target_os = "linux")]
fn linux_display_available() -> bool {
    has_display_env(
        std::env::var_os("DISPLAY").as_deref(),
        std::env::var_os("WAYLAND_DISPLAY").as_deref(),
    )
}

/// Auto-starting modes: return the running endpoint or launch the app with
/// `--hidden`, printing `Starting Zylra…` to stderr while waiting. On Linux
/// without a display this fails at once (exit 3) instead of waiting for the
/// launch timeout; a missing desktop binary is reported as "not installed".
pub fn connect_auto(global: &GlobalOpts) -> Result<Endpoint, CliError> {
    match resolve_endpoint(global) {
        Ok(endpoint) => match try_health(&endpoint) {
            Ok(result) if is_health_ok(&result) => return Ok(endpoint),
            Ok(_) => return Err(transport("unexpected health response from the running app")),
            Err(CliError::NotRunning(_)) => {}
            Err(other) => return Err(other),
        },
        Err(CliError::NotRunning(_)) => {}
        Err(other) => return Err(other),
    }

    #[cfg(target_os = "linux")]
    if !linux_display_available() {
        return Err(CliError::NotRunning(
            "no display available: neither DISPLAY nor WAYLAND_DISPLAY is set, \
             so Zylra cannot be started here. Start Zylra yourself, or run this \
             command in a graphical session."
                .to_string(),
        ));
    }

    launch_and_wait(global, true, true)
}

/// `connect_auto` followed by one RPC call.
pub fn call_auto(global: &GlobalOpts, method: &str, params: Value) -> Result<Value, CliError> {
    let endpoint = connect_auto(global)?;
    endpoint.client().call(method, params)
}

// ---------------------------------------------------------------------------
// Test support: a tiny scripted HTTP server shared by the unit tests of the
// CLI modules (each test file would otherwise re-implement it).
// ---------------------------------------------------------------------------

#[cfg(test)]
pub(crate) mod test_support {
    use super::find_header_end;
    use std::io::{Read, Write};
    use std::net::{TcpListener, TcpStream};
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Arc, Mutex};
    use std::time::Duration;

    pub fn http_response(status_line: &str, body: &str) -> Vec<u8> {
        format!(
            "HTTP/1.1 {status_line}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
            body.len(),
            body
        )
        .into_bytes()
    }

    pub fn read_http_request(stream: &mut TcpStream) -> String {
        let mut buf = Vec::new();
        let mut chunk = [0u8; 4096];
        loop {
            if let Some(position) = find_header_end(&buf) {
                let head = String::from_utf8_lossy(&buf[..position]).to_string();
                let content_length = head
                    .lines()
                    .find_map(|line| {
                        let (name, value) = line.split_once(':')?;
                        if name.trim().eq_ignore_ascii_case("content-length") {
                            value.trim().parse::<usize>().ok()
                        } else {
                            None
                        }
                    })
                    .unwrap_or(0);
                if buf.len() >= position + 4 + content_length {
                    return String::from_utf8_lossy(&buf).into_owned();
                }
            }
            match stream.read(&mut chunk) {
                Ok(0) => return String::from_utf8_lossy(&buf).into_owned(),
                Ok(count) => buf.extend_from_slice(&chunk[..count]),
                Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
                Err(_) => return String::from_utf8_lossy(&buf).into_owned(),
            }
        }
    }

    /// Extracts the RPC `method` string from a captured raw request.
    pub fn request_method(raw: &str) -> String {
        let Some((_, body)) = raw.split_once("\r\n\r\n") else {
            return String::new();
        };
        serde_json::from_str::<serde_json::Value>(body)
            .ok()
            .and_then(|value| {
                value
                    .get("method")
                    .and_then(serde_json::Value::as_str)
                    .map(str::to_string)
            })
            .unwrap_or_default()
    }

    /// Extracts the JSON-RPC body of a captured raw request.
    pub fn request_value(raw: &str) -> serde_json::Value {
        let body = raw
            .split_once("\r\n\r\n")
            .map(|(_, body)| body)
            .unwrap_or("");
        serde_json::from_str(body).unwrap_or(serde_json::Value::Null)
    }

    /// A loopback server that answers each connection by calling `handler`
    /// with the raw request text. The handler returns the response body
    /// (without HTTP framing), or `None` to drop the connection without
    /// answering (simulating a dead app).
    pub struct ScriptedServer {
        port: u16,
        shutdown: Arc<AtomicBool>,
        requests: Arc<Mutex<Vec<String>>>,
        handle: Option<std::thread::JoinHandle<()>>,
    }

    impl ScriptedServer {
        pub fn start<F>(mut handler: F) -> Self
        where
            F: FnMut(&str) -> Option<String> + Send + 'static,
        {
            let listener = TcpListener::bind(("127.0.0.1", 0)).expect("bind scripted server");
            listener
                .set_nonblocking(true)
                .expect("nonblocking listener");
            let port = listener.local_addr().expect("scripted addr").port();
            let shutdown = Arc::new(AtomicBool::new(false));
            let requests = Arc::new(Mutex::new(Vec::new()));
            let thread_shutdown = Arc::clone(&shutdown);
            let thread_requests = Arc::clone(&requests);
            let handle = std::thread::spawn(move || {
                while !thread_shutdown.load(Ordering::Relaxed) {
                    match listener.accept() {
                        Ok((mut stream, _)) => {
                            // Accepted sockets inherit non-blocking mode from
                            // the listener on BSD/macOS; switch them back so a
                            // read never returns WouldBlock before the request
                            // has arrived.
                            let _ = stream.set_nonblocking(false);
                            let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
                            let _ = stream.set_write_timeout(Some(Duration::from_secs(5)));
                            let request = read_http_request(&mut stream);
                            thread_requests
                                .lock()
                                .expect("requests lock")
                                .push(request.clone());
                            if let Some(body) = handler(&request) {
                                let _ = stream.write_all(&http_response("200 OK", &body));
                                let _ = stream.flush();
                            }
                        }
                        Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                            std::thread::sleep(Duration::from_millis(2));
                        }
                        Err(_) => break,
                    }
                }
            });
            ScriptedServer {
                port,
                shutdown,
                requests,
                handle: Some(handle),
            }
        }

        pub fn port(&self) -> u16 {
            self.port
        }

        pub fn requests(&self) -> Vec<String> {
            self.requests.lock().expect("requests lock").clone()
        }

        pub fn methods(&self) -> Vec<String> {
            self.requests()
                .iter()
                .map(|raw| request_method(raw))
                .collect()
        }

        pub fn finish(mut self) -> Vec<String> {
            self.shutdown.store(true, Ordering::Relaxed);
            if let Some(handle) = self.handle.take() {
                let _ = handle.join();
            }
            self.requests()
        }
    }

    impl Drop for ScriptedServer {
        fn drop(&mut self) {
            self.shutdown.store(true, Ordering::Relaxed);
            if let Some(handle) = self.handle.take() {
                // The accept loop polls the shutdown flag every 2 ms, so
                // this join returns promptly.
                let _ = handle.join();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::test_support::*;
    use super::*;
    use serde_json::json;
    use std::io::Cursor;
    use std::net::TcpListener;

    fn test_client(port: u16, token: &str) -> RpcClient {
        RpcClient::new(
            port,
            token.to_string(),
            Duration::from_secs(2),
            Duration::from_secs(2),
        )
    }

    #[test]
    fn http_client_sends_required_headers_and_parses_result() {
        let body = r#"{"ok":true,"result":{"version":"0.6.3"}}"#.to_string();
        let server = ScriptedServer::start(move |_| Some(body.clone()));
        let port = server.port();
        let result = test_client(port, "secret-token-value")
            .call("version", json!({}))
            .expect("rpc result");
        assert_eq!(result, json!({ "version": "0.6.3" }));
        let requests = server.finish();
        assert_eq!(requests.len(), 1);
        let request = &requests[0];
        assert!(request.starts_with("POST /rpc HTTP/1.1\r\n"), "{request}");
        assert!(request.contains(&format!("Host: 127.0.0.1:{port}\r\n")));
        assert!(request.contains("Authorization: Bearer secret-token-value\r\n"));
        assert!(request.contains("Content-Type: application/json\r\n"));
        assert!(request.contains("Connection: close\r\n"));
        let lowered = request.to_ascii_lowercase();
        assert!(!lowered.contains("\r\norigin:"), "{request}");
        let (head, raw_body) = request.split_once("\r\n\r\n").expect("request split");
        let expected_body = json!({ "method": "version", "params": {} }).to_string();
        assert_eq!(raw_body, expected_body);
        assert!(head.contains(&format!("Content-Length: {}\r\n", raw_body.len())));
        assert!(!raw_body.contains('\n'));
    }

    #[test]
    fn http_client_error_passthrough_and_status_classification() {
        let body =
            r#"{"ok":false,"error":"download.not_found: no download with id 9"}"#.to_string();
        let server = ScriptedServer::start(move |_| Some(body.clone()));
        let port = server.port();
        let error = test_client(port, "tok")
            .call("status", json!({ "id": 9 }))
            .expect_err("expected rpc error");
        let _ = server.finish();
        assert_eq!(
            error,
            CliError::Rpc("download.not_found: no download with id 9".to_string())
        );
        assert_eq!(error.exit_code(), 4);
        assert!(!error.display_message().contains("tok"));

        // ok:false on HTTP 200 is an RPC error (status-gone items).
        let body = r#"{"ok":false,"error":"queue.item_not_found: 5"}"#.to_string();
        let server = ScriptedServer::start(move |_| Some(body.clone()));
        let error = test_client(server.port(), "tok")
            .call("status", json!({ "id": 5 }))
            .expect_err("expected rpc error");
        let _ = server.finish();
        assert_eq!(error, CliError::Rpc("queue.item_not_found: 5".to_string()));

        let body = r#"{"ok":true,"result":{"items":[]}}"#.to_string();
        let server = ScriptedServer::start(move |_| {
            let _ = body;
            Some("not-json".to_string())
        });
        let error = test_client(server.port(), "tok")
            .call("list", json!({}))
            .expect_err("expected transport error");
        let _ = server.finish();
        assert!(matches!(error, CliError::Transport(_)));
        assert_eq!(error.exit_code(), 5);
        assert!(error.display_message().contains("not valid JSON"));
    }

    #[test]
    fn connection_refused_is_app_not_running_without_leaking_token() {
        let listener = TcpListener::bind(("127.0.0.1", 0)).expect("bind temp listener");
        let port = listener.local_addr().expect("addr").port();
        drop(listener);
        let error = test_client(port, "super-secret-token")
            .call("list", json!({}))
            .expect_err("expected not running");
        assert!(matches!(error, CliError::NotRunning(_)));
        assert_eq!(error.exit_code(), 3);
        assert!(!error.display_message().contains("super-secret-token"));
    }

    #[test]
    fn oversized_and_malformed_responses_are_rejected() {
        let response = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
            MAX_RESPONSE_BYTES + 1
        );
        let mut cursor = Cursor::new(response.into_bytes());
        let error = read_response(&mut cursor, MAX_RESPONSE_BYTES).expect_err("oversized");
        assert!(matches!(error, CliError::Transport(_)));
        assert!(error.display_message().contains("exceeds"));
        assert!(error.display_message().contains("response limit"));
    }

    #[test]
    fn read_response_rejects_chunked_missing_length_and_truncation() {
        let mut chunked = Cursor::new(
            b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\nContent-Length: 2\r\n\r\n{}"
                .to_vec(),
        );
        let error = read_response(&mut chunked, 1024).expect_err("chunked must fail");
        assert!(matches!(error, CliError::Transport(_)));
        assert!(error.display_message().contains("Transfer-Encoding"));

        for version in ["HTTP/1.0", "HTTP/2", "http/1.1"] {
            let mut unsupported = Cursor::new(
                format!("{version} 200 OK\r\nContent-Length: 2\r\n\r\n{{}}").into_bytes(),
            );
            let error = read_response(&mut unsupported, 1024).expect_err("version must fail");
            assert!(matches!(error, CliError::Transport(_)), "{version}");
        }

        let mut missing =
            Cursor::new(b"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\n\r\n{}".to_vec());
        let error = read_response(&mut missing, 1024).expect_err("missing length must fail");
        assert!(error.display_message().contains("missing a Content-Length"));

        let mut truncated = Cursor::new(
            b"HTTP/1.1 200 OK\r\nContent-Length: 10\r\nConnection: close\r\n\r\n{}".to_vec(),
        );
        let error = read_response(&mut truncated, 1024).expect_err("truncated body must fail");
        assert!(error.display_message().contains("full response body"));

        let mut conflicting = Cursor::new(
            b"HTTP/1.1 200 OK\r\nContent-Length: 1\r\nContent-Length: 2\r\n\r\n{}".to_vec(),
        );
        assert!(read_response(&mut conflicting, 1024)
            .expect_err("conflicting lengths must fail")
            .display_message()
            .contains("conflicting Content-Length"));

        let mut folded = Cursor::new(
            b"HTTP/1.1 200 OK\r\nX-Test: a\r\n  b\r\nContent-Length: 0\r\n\r\n".to_vec(),
        );
        assert!(read_response(&mut folded, 1024).is_err());

        let mut small_cap = Cursor::new(b"HTTP/1.1 200 OK\r\nContent-Length: 100\r\n\r\n".to_vec());
        assert!(read_response(&mut small_cap, 64)
            .expect_err("cap must reject declared body")
            .display_message()
            .contains("exceeds"));

        let mut ok = Cursor::new(
            b"HTTP/1.1 200 OK\r\ncontent-length: 2\r\nX-Ignored: yes\r\n\r\n{}trailing".to_vec(),
        );
        let response = read_response(&mut ok, 1024).expect("valid response");
        assert_eq!(response.status, 200);
        assert_eq!(response.body, b"{}");
    }

    #[test]
    fn request_body_cap_is_enforced() {
        let listener = TcpListener::bind(("127.0.0.1", 0)).expect("bind");
        let port = listener.local_addr().expect("addr").port();
        let huge = "x".repeat(MAX_REQUEST_BODY_BYTES + 1);
        let error = test_client(port, "tok")
            .call("add", json!({ "urls": [huge], "options": {} }))
            .expect_err("request cap");
        assert!(matches!(error, CliError::Usage(_)));
        assert!(error.display_message().contains("request body exceeds"));
    }

    #[test]
    fn health_ok_requires_status_ok() {
        assert!(is_health_ok(&json!({ "version": "0.6.3", "status": "ok" })));
        assert!(!is_health_ok(&json!({ "status": "starting" })));
        assert!(!is_health_ok(&json!({})));
        assert!(!is_health_ok(&Value::Null));
    }

    #[test]
    fn endpoint_and_client_debug_redact_token() {
        let endpoint = Endpoint::new(1234, "very-secret");
        let debug = format!("{endpoint:?}");
        assert!(!debug.contains("very-secret"), "{debug}");
        assert!(debug.contains("1234"));
        let client = endpoint.client();
        assert!(!format!("{client:?}").contains("very-secret"));
    }

    #[test]
    fn resolve_endpoint_reads_token_and_port_files() {
        use std::sync::atomic::{AtomicU64, Ordering};
        struct TempDir(PathBuf);
        impl TempDir {
            fn new() -> Self {
                static COUNTER: AtomicU64 = AtomicU64::new(0);
                let unique = COUNTER.fetch_add(1, Ordering::Relaxed);
                let path = std::env::temp_dir()
                    .join(format!("zylra-rpc-test-{}-{unique}", std::process::id()));
                let _ = std::fs::remove_dir_all(&path);
                std::fs::create_dir_all(&path).expect("create temp dir");
                TempDir(path)
            }
        }
        impl Drop for TempDir {
            fn drop(&mut self) {
                let _ = std::fs::remove_dir_all(&self.0);
            }
        }

        let dir = TempDir::new();
        let mut global = GlobalOpts {
            app_data: Some(dir.0.clone()),
            ..Default::default()
        };

        // Missing token file -> NotRunning (exit 3).
        let error = resolve_endpoint(&global).expect_err("missing token");
        assert!(matches!(error, CliError::NotRunning(_)));
        assert_eq!(error.exit_code(), 3);

        std::fs::write(dir.0.join("bridge_token"), "tok-123\n").expect("write token");
        std::fs::write(dir.0.join("bridge_port"), "4321\n").expect("write port");
        let endpoint = resolve_endpoint(&global).expect("resolve from files");
        assert_eq!(endpoint.port, 4321);
        assert!(!format!("{endpoint:?}").contains("tok-123"));

        // --port overrides the port file but the token still comes from disk.
        global.port = Some(9999);
        assert_eq!(resolve_endpoint(&global).expect("override").port, 9999);

        // app_data_dir honours --app-data.
        assert_eq!(app_data_dir(&global).expect("dir"), dir.0);
    }

    #[cfg(unix)]
    #[test]
    fn desktop_binary_candidates_locate_zylra_sibling() {
        let no_extra: &[PathBuf] = &[];
        let candidates = desktop_binary_candidates(
            Path::new("/opt/zylra/zylra-cli"),
            Some(Path::new("zylra-cli")),
            no_extra,
        );
        assert_eq!(candidates[0], PathBuf::from("/opt/zylra/zylra"));

        let candidates = desktop_binary_candidates(
            Path::new("/opt/zylra/zylra-cli-x86_64-unknown-linux-gnu"),
            Some(Path::new("zylra-cli-x86_64-unknown-linux-gnu")),
            no_extra,
        );
        assert!(candidates.contains(&PathBuf::from("/opt/zylra/zylra")));
        assert!(candidates.contains(&PathBuf::from("/opt/zylra/zylra-x86_64-unknown-linux-gnu")));
    }

    #[test]
    fn display_env_detection() {
        use std::ffi::OsStr;
        assert!(!has_display_env(None, None));
        assert!(!has_display_env(Some(OsStr::new("")), Some(OsStr::new(""))));
        assert!(has_display_env(Some(OsStr::new(":0")), None));
        assert!(has_display_env(None, Some(OsStr::new("wayland-1"))));
        assert!(has_display_env(
            Some(OsStr::new("")),
            Some(OsStr::new("wayland-0"))
        ));
    }
}
