#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

//! Zylra native messaging host.
//!
//! Browsers launch this binary when the extension calls
//! `runtime.connectNative("com.zylra.bridge")`. It speaks the native-messaging
//! framing on stdin/stdout (`u32` native-endian length + UTF-8 JSON) and the
//! Zylra IPC framing on a local socket (`u32` little-endian length + JSON).
//!
//! It is deliberately dumb: no downloading, no URL parsing, no shell. It
//! forwards envelopes both ways, launches the desktop app when it is not
//! running, and injects the shared token into the handshake. The app keeps the
//! token in `<app-data>/extension_token` (mode 0600) and rejects anything else.

use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use serde_json::{json, Value};

const APP_ID: &str = "app.zylra.desktop";
const TOKEN_FILE: &str = "extension_token";
const APP_PATH_FILE: &str = "extension_app_path";
#[cfg(unix)]
const SOCKET_FILE: &str = "zylra-ipc.sock";
#[cfg(windows)]
const PIPE_PREFIX: &str = "zylra-ipc";

/// Chrome accepts at most 64 MiB from the browser and 1 MiB towards it. The
/// app path never carries anything near either limit.
const MAX_FROM_BROWSER: usize = 64 * 1024 * 1024;
const MAX_TO_BROWSER: usize = 1024 * 1024;
const MAX_APP_FRAME: usize = 4 * 1024 * 1024;

const HOST_VERSION: &str = env!("CARGO_PKG_VERSION");
/// How long a cold app start may take before the host gives up.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(12);
/// Do not relaunch the app more than once per window if it keeps dying.
const RELAUNCH_COOLDOWN: Duration = Duration::from_secs(20);

#[cfg(windows)]
fn fnv1a(bytes: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in bytes {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

/// Must match `src-tauri/src/ext_bridge.rs`.
#[cfg(windows)]
fn pipe_name(app_data_dir: &Path) -> String {
    let key = app_data_dir.to_string_lossy().to_lowercase();
    format!(r"\\.\pipe\{}-{:016x}", PIPE_PREFIX, fnv1a(key.as_bytes()))
}

#[cfg(unix)]
fn socket_path(app_data_dir: &Path) -> PathBuf {
    app_data_dir.join(SOCKET_FILE)
}

/// Mirrors Tauri's `app_data_dir` without pulling in a directories crate:
/// the platform data directory plus the app identifier.
fn app_data_dir() -> PathBuf {
    #[cfg(windows)]
    let base = std::env::var_os("APPDATA").map(PathBuf::from);
    #[cfg(target_os = "macos")]
    let base = std::env::var_os("HOME")
        .map(|home| PathBuf::from(home).join("Library/Application Support"));
    #[cfg(all(unix, not(target_os = "macos")))]
    let base = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".local/share")));
    base.unwrap_or_else(|| PathBuf::from(".")).join(APP_ID)
}

// ---------------------------------------------------------------------------
// Framing
// ---------------------------------------------------------------------------

fn read_exact_len<R: Read>(reader: &mut R, length: usize, max: usize) -> Option<Vec<u8>> {
    if length == 0 || length > max {
        return None;
    }
    let mut body = vec![0u8; length];
    reader.read_exact(&mut body).ok()?;
    Some(body)
}

fn read_browser_frame<R: Read>(reader: &mut R) -> Option<Vec<u8>> {
    let mut header = [0u8; 4];
    reader.read_exact(&mut header).ok()?;
    read_exact_len(
        reader,
        u32::from_ne_bytes(header) as usize,
        MAX_FROM_BROWSER,
    )
}

fn write_browser_frame<W: Write>(writer: &mut W, body: &[u8]) -> io::Result<()> {
    if body.len() > MAX_TO_BROWSER {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "message exceeds the browser limit",
        ));
    }
    writer.write_all(&(body.len() as u32).to_ne_bytes())?;
    writer.write_all(body)?;
    writer.flush()
}

// ---------------------------------------------------------------------------
// Local socket
// ---------------------------------------------------------------------------

enum Pipe {
    #[cfg(unix)]
    Unix(std::os::unix::net::UnixStream),
    #[cfg(windows)]
    Win(std::fs::File),
}

impl Pipe {
    fn connect(app_data_dir: &Path) -> io::Result<Pipe> {
        #[cfg(unix)]
        {
            let stream = std::os::unix::net::UnixStream::connect(socket_path(app_data_dir))?;
            stream.set_read_timeout(None)?;
            stream.set_write_timeout(Some(Duration::from_secs(20)))?;
            Ok(Pipe::Unix(stream))
        }
        #[cfg(windows)]
        {
            let name = pipe_name(app_data_dir);
            // ERROR_PIPE_BUSY is normal while the app is creating the next
            // pipe instance; the caller retries.
            std::fs::OpenOptions::new()
                .read(true)
                .write(true)
                .open(name)
                .map(Pipe::Win)
        }
    }

    fn try_clone(&self) -> io::Result<Pipe> {
        match self {
            #[cfg(unix)]
            Pipe::Unix(stream) => stream.try_clone().map(Pipe::Unix),
            #[cfg(windows)]
            Pipe::Win(file) => file.try_clone().map(Pipe::Win),
        }
    }

    fn read_message(&mut self) -> Option<Vec<u8>> {
        let mut header = [0u8; 4];
        match self {
            #[cfg(unix)]
            Pipe::Unix(stream) => stream.read_exact(&mut header).ok()?,
            #[cfg(windows)]
            Pipe::Win(file) => file.read_exact(&mut header).ok()?,
        };
        let length = u32::from_le_bytes(header) as usize;
        let mut body = vec![0u8; length];
        match self {
            #[cfg(unix)]
            Pipe::Unix(stream) => stream.read_exact(&mut body).ok()?,
            #[cfg(windows)]
            Pipe::Win(file) => file.read_exact(&mut body).ok()?,
        };
        Some(body)
    }

    fn write_message(&mut self, body: &[u8]) -> io::Result<()> {
        let header = (body.len() as u32).to_le_bytes();
        match self {
            #[cfg(unix)]
            Pipe::Unix(stream) => {
                stream.write_all(&header)?;
                stream.write_all(body)?;
                stream.flush()
            }
            #[cfg(windows)]
            Pipe::Win(file) => {
                file.write_all(&header)?;
                file.write_all(body)?;
                file.flush()
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Launching the desktop app
// ---------------------------------------------------------------------------

fn push_candidate(list: &mut Vec<PathBuf>, path: Option<PathBuf>) {
    if let Some(path) = path {
        if !list.contains(&path) {
            list.push(path);
        }
    }
}

fn app_candidates(app_data_dir: &Path) -> Vec<PathBuf> {
    let mut list = Vec::new();
    push_candidate(
        &mut list,
        std::env::var_os("ZYLRA_APP_PATH").map(PathBuf::from),
    );
    if let Ok(saved) = std::fs::read_to_string(app_data_dir.join(APP_PATH_FILE)) {
        let trimmed = saved.trim();
        if !trimmed.is_empty() {
            push_candidate(&mut list, Some(PathBuf::from(trimmed)));
        }
    }

    #[cfg(target_os = "linux")]
    {
        for path in [
            "/usr/bin/zylra",
            "/usr/local/bin/zylra",
            "/opt/zylra/zylra",
            "/app/bin/zylra",
        ] {
            push_candidate(&mut list, Some(PathBuf::from(path)));
        }
        if let Some(home) = std::env::var_os("HOME") {
            push_candidate(
                &mut list,
                Some(PathBuf::from(home).join(".local/bin/zylra")),
            );
        }
        if let Some(appimage) = std::env::var_os("APPIMAGE") {
            push_candidate(&mut list, Some(PathBuf::from(appimage)));
        }
    }

    #[cfg(target_os = "macos")]
    {
        for path in [
            "/Applications/Zylra.app/Contents/MacOS/zylra",
            "/Applications/Zylra.app/Contents/MacOS/Zylra",
        ] {
            push_candidate(&mut list, Some(PathBuf::from(path)));
        }
        if let Some(home) = std::env::var_os("HOME") {
            push_candidate(
                &mut list,
                Some(PathBuf::from(home).join("Applications/Zylra.app/Contents/MacOS/zylra")),
            );
        }
    }

    #[cfg(windows)]
    {
        if let Some(local) = std::env::var_os("LOCALAPPDATA") {
            let local = PathBuf::from(local);
            for name in [
                "Zylra\\zylra.exe",
                "Programs\\Zylra\\zylra.exe",
                "Zylra\\Zylra.exe",
            ] {
                push_candidate(&mut list, Some(local.join(name)));
            }
        }
        for key in ["ProgramFiles", "ProgramFiles(x86)"] {
            if let Some(programs) = std::env::var_os(key) {
                push_candidate(
                    &mut list,
                    Some(PathBuf::from(programs).join("Zylra\\zylra.exe")),
                );
            }
        }
    }

    list
}

fn find_on_path(name: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&path) {
        let candidate = dir.join(name);
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    None
}

fn app_binary(app_data_dir: &Path) -> Option<PathBuf> {
    let mut candidates = app_candidates(app_data_dir);
    #[cfg(windows)]
    candidates.push(PathBuf::from("zylra.exe"));
    #[cfg(not(windows))]
    candidates.push(PathBuf::from("zylra"));
    candidates.into_iter().find(|candidate| {
        candidate.is_absolute() && candidate.is_file()
            || (!candidate.is_absolute() && find_on_path(&candidate.to_string_lossy()).is_some())
    })
}

fn launch_app(app_data_dir: &Path) -> io::Result<()> {
    let binary = app_binary(app_data_dir).ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::NotFound,
            "the Zylra desktop application could not be located",
        )
    })?;
    let mut command = Command::new(binary);
    command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // CREATE_NO_WINDOW | DETACHED_PROCESS
        command.creation_flags(0x0800_0000 | 0x0000_0008);
    }
    command.spawn()?;
    Ok(())
}

// ---------------------------------------------------------------------------
// Shared connection state
// ---------------------------------------------------------------------------

struct Shared {
    app_data_dir: PathBuf,
    writer: Mutex<Option<Pipe>>,
    last_launch: Mutex<Option<Instant>>,
    browser_out: Mutex<io::Stdout>,
}

impl Shared {
    fn to_browser(&self, body: &[u8]) {
        if let Ok(mut out) = self.browser_out.lock() {
            let _ = write_browser_frame(&mut *out, body);
            let _ = out.flush();
        }
    }

    fn send_error(&self, id: Option<&str>, code: &str, message: &str) {
        let mut envelope = json!({
            "v": 1,
            "type": "error",
            "payload": { "code": code, "message": message },
        });
        if let Some(id) = id {
            envelope["id"] = Value::String(id.to_string());
        }
        if let Ok(body) = serde_json::to_vec(&envelope) {
            self.to_browser(&body);
        }
    }

    fn token(&self) -> Option<String> {
        let raw = std::fs::read_to_string(self.app_data_dir.join(TOKEN_FILE)).ok()?;
        let token = raw.trim().to_string();
        if token.len() == 64 && token.chars().all(|ch| ch.is_ascii_hexdigit()) {
            Some(token)
        } else {
            None
        }
    }
}

fn maybe_launch(shared: &Shared) {
    let mut last = match shared.last_launch.lock() {
        Ok(last) => last,
        Err(_) => return,
    };
    if let Some(at) = *last {
        if at.elapsed() < RELAUNCH_COOLDOWN {
            return;
        }
    }
    *last = Some(Instant::now());
    drop(last);
    if let Err(error) = launch_app(&shared.app_data_dir) {
        eprintln!("zylra-host: could not launch the app: {error}");
    }
}

/// Connects to a running app, launching it once when nothing is listening.
fn connect_with_launch(shared: &Shared) -> Option<Pipe> {
    if let Ok(pipe) = Pipe::connect(&shared.app_data_dir) {
        return Some(pipe);
    }
    maybe_launch(shared);
    let deadline = Instant::now() + CONNECT_TIMEOUT;
    while Instant::now() < deadline {
        thread::sleep(Duration::from_millis(250));
        if let Ok(pipe) = Pipe::connect(&shared.app_data_dir) {
            return Some(pipe);
        }
    }
    None
}

/// Stamps the host version onto the `hello` reply so diagnostics can show
/// both sides without a second round-trip.
fn stamp_host_version(body: Vec<u8>) -> Vec<u8> {
    let Ok(mut value) = serde_json::from_slice::<Value>(&body) else {
        return body;
    };
    if value.get("type").and_then(Value::as_str) != Some("hello") {
        return body;
    }
    match value.get_mut("payload").and_then(Value::as_object_mut) {
        Some(payload) => {
            payload.insert("hostVersion".into(), Value::String(HOST_VERSION.into()));
        }
        None => {
            value["payload"] = json!({ "hostVersion": HOST_VERSION });
        }
    }
    serde_json::to_vec(&value).unwrap_or(body)
}

fn spawn_app_reader(mut pipe: Pipe, shared: Arc<Shared>) {
    thread::spawn(move || {
        while let Some(body) = pipe.read_message() {
            shared.to_browser(&stamp_host_version(body));
        }
        if let Ok(mut writer) = shared.writer.lock() {
            *writer = None;
        }
        shared.to_browser(br#"{"v":1,"type":"disconnected","payload":{"message":"the Zylra app closed the connection"}}"#);
    });
}

fn ensure_writer(shared: &Arc<Shared>) -> Option<Pipe> {
    if let Ok(guard) = shared.writer.lock() {
        if let Some(pipe) = guard.as_ref().and_then(|pipe| pipe.try_clone().ok()) {
            return Some(pipe);
        }
    }
    let pipe = connect_with_launch(shared)?;
    let reader = pipe.try_clone().ok()?;
    if let Ok(mut writer) = shared.writer.lock() {
        *writer = Some(pipe);
    }
    spawn_app_reader(reader, shared.clone());
    shared
        .writer
        .lock()
        .ok()
        .and_then(|guard| guard.as_ref().and_then(|pipe| pipe.try_clone().ok()))
}

fn main() {
    if std::env::args()
        .skip(1)
        .any(|arg| arg == "--version" || arg == "-V")
    {
        println!("zylra-host {HOST_VERSION}");
        return;
    }
    let shared = Arc::new(Shared {
        app_data_dir: app_data_dir(),
        writer: Mutex::new(None),
        last_launch: Mutex::new(None),
        browser_out: Mutex::new(io::stdout()),
    });

    // Keep the browser's port usable while the app starts: the extension shows
    // "connecting" until the first real reply arrives.
    let stdin = io::stdin();
    let mut stdin = stdin.lock();
    while let Some(body) = read_browser_frame(&mut stdin) {
        let envelope: Value = match serde_json::from_slice(&body) {
            Ok(value) => value,
            Err(_) => continue,
        };
        let kind = envelope
            .get("type")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        let id = envelope
            .get("id")
            .and_then(Value::as_str)
            .map(str::to_string);

        let Some(mut writer) = ensure_writer(&shared) else {
            shared.send_error(
                id.as_deref(),
                "APP_UNAVAILABLE",
                "Zylra is not running and could not be started",
            );
            continue;
        };

        let mut outbound = envelope;
        if kind == "hello" {
            let Some(token) = shared.token() else {
                shared.send_error(
                    id.as_deref(),
                    "APP_UNAVAILABLE",
                    "the extension token is missing",
                );
                continue;
            };
            let slot = outbound
                .as_object_mut()
                .and_then(|object| object.get_mut("payload"))
                .and_then(Value::as_object_mut);
            match slot {
                Some(payload) => {
                    payload.insert("token".to_string(), Value::String(token));
                    payload.insert(
                        "hostVersion".to_string(),
                        Value::String(HOST_VERSION.to_string()),
                    );
                }
                None => {
                    outbound["payload"] = json!({
                        "token": token,
                        "hostVersion": HOST_VERSION,
                    });
                }
            }
        }

        let body = match serde_json::to_vec(&outbound) {
            Ok(body) => body,
            Err(_) => continue,
        };
        if body.len() > MAX_APP_FRAME {
            shared.send_error(id.as_deref(), "TOO_LARGE", "message is too large");
            continue;
        }
        if let Err(error) = writer.write_message(&body) {
            eprintln!("zylra-host: failed to forward a message: {error}");
            if let Ok(mut guard) = shared.writer.lock() {
                *guard = None;
            }
            shared.send_error(id.as_deref(), "APP_UNAVAILABLE", "Zylra stopped responding");
        }
    }
}
