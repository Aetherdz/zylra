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
//! On Windows the host verifies that the named pipe belongs to the current
//! user before sending the token, and fails closed on any mismatch or error.

use std::collections::{HashMap, HashSet};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self};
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

/// Chrome's native-messaging documentation (Imp 11) states 1 MB for a message
/// from the host to the browser and 4 GB for a message from the browser to
/// the host (https://developer.chrome.com/docs/apps/nativeMessaging).
/// `MAX_FROM_BROWSER` below is this host's own defensive cap, not Chrome's
/// limit; `MAX_TO_BROWSER` matches Chrome's documented 1 MB host reply limit.
const MAX_FROM_BROWSER: usize = 64 * 1024 * 1024;
const MAX_TO_BROWSER: usize = 1024 * 1024;
const MAX_APP_FRAME: usize = 4 * 1024 * 1024;

const PROTOCOL_MIN: u32 = 1;
const PROTOCOL_MAX: u32 = 2;

const HOST_VERSION: &str = env!("CARGO_PKG_VERSION");
/// How long a cold app start may take before the host gives up.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(12);
/// Connect retries run fast right after a launch, then back off (D2).
const FAST_CONNECT_WINDOW: Duration = Duration::from_secs(2);
const FAST_POLL_INTERVAL: Duration = Duration::from_millis(25);
const SLOW_POLL_INTERVAL: Duration = Duration::from_millis(250);
/// After a launch we triggered, report "starting" for this long (D2).
const STARTING_WINDOW: Duration = Duration::from_secs(15);
/// Do not relaunch the app more than once per window if it keeps dying.
const RELAUNCH_COOLDOWN: Duration = Duration::from_secs(20);
/// Per-request deadlines (D10), always below the extension's own timeouts
/// (hello 15 s, probe 25 s, enqueue 30 s, everything else 15 s).
const HELLO_DEADLINE: Duration = Duration::from_secs(3);
const PROBE_DEADLINE: Duration = Duration::from_secs(20);
const ENQUEUE_DEADLINE: Duration = Duration::from_secs(20);
const CAPTURE_DEADLINE: Duration = Duration::from_secs(20);
const SHORT_JOB_DEADLINE: Duration = Duration::from_secs(12);
/// Bounded FIFO queue between the stdin reader and the single job worker (Imp 4).
const QUEUE_CAPACITY: usize = 64;
const APP_CLOSED_FRAME: &str =
    r#"{"v":1,"type":"appClosed","payload":{"message":"the Zylra app closed the connection"}}"#;
/// Ids with this prefix belong to frames the host sends on its own behalf; the
/// app reply to such a frame must never be delivered to the browser.
const INTERNAL_FRAME_ID_PREFIX: &str = "__zylra_host_internal_";

/// Windows error code for a named pipe whose instances are all busy.
#[cfg(windows)]
const ERROR_PIPE_BUSY: i32 = 231;

/// How often the Windows reader checks for buffered bytes. It must never leave
/// a blocking read pending: a synchronous `ReadFile` that waits holds the pipe
/// file object lock and blocks writes on the same (or a duplicated) handle.
#[cfg(windows)]
const PIPE_POLL_INTERVAL: Duration = Duration::from_millis(2);

#[cfg(windows)]
mod win {
    use std::ffi::OsStr;
    use std::io;
    use std::mem::size_of;
    use std::os::windows::ffi::OsStrExt;
    use std::os::windows::io::AsRawHandle;
    use std::ptr;

    type Handle = *mut core::ffi::c_void;
    type Psid = *mut core::ffi::c_void;
    type PsecurityDescriptor = *mut core::ffi::c_void;
    type Bool = i32;

    const ERROR_SUCCESS: u32 = 0;
    const TOKEN_QUERY: u32 = 0x0008;
    const TOKEN_USER_CLASS: i32 = 1;
    const SE_FILE_OBJECT: i32 = 1;
    const OWNER_SECURITY_INFORMATION: u32 = 1;

    #[repr(C)]
    struct SidAndAttributes {
        sid: Psid,
        attributes: u32,
    }

    #[repr(C)]
    struct TokenUser {
        user: SidAndAttributes,
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn WaitNamedPipeW(name: *const u16, timeout_ms: u32) -> i32;
        fn OpenMutexW(access: u32, inherit: i32, name: *const u16) -> Handle;
        fn GetCurrentProcess() -> Handle;
        fn CloseHandle(handle: Handle) -> Bool;
        fn LocalFree(memory: *mut core::ffi::c_void) -> *mut core::ffi::c_void;
        fn PeekNamedPipe(
            handle: Handle,
            buffer: *mut core::ffi::c_void,
            buffer_size: u32,
            bytes_read: *mut u32,
            total_bytes_available: *mut u32,
            bytes_left: *mut u32,
        ) -> Bool;
    }

    /// Non-blocking count of bytes already buffered on the pipe. `PeekNamedPipe`
    /// returns immediately on a synchronous handle; reading only what it reports
    /// keeps the reader from ever blocking a concurrent write on the same pipe.
    pub fn pipe_bytes_available(file: &std::fs::File, available: &mut u32) -> bool {
        let ok = unsafe {
            PeekNamedPipe(
                file.as_raw_handle() as Handle,
                ptr::null_mut(),
                0,
                ptr::null_mut(),
                available,
                ptr::null_mut(),
            )
        };
        ok != 0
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
            token_information: *mut core::ffi::c_void,
            token_information_length: u32,
            return_length: *mut u32,
        ) -> Bool;
        fn GetLengthSid(sid: Psid) -> u32;
        fn GetSecurityInfo(
            handle: Handle,
            object_type: i32,
            security_info: u32,
            owner: *mut Psid,
            group: *mut Psid,
            dacl: *mut *mut core::ffi::c_void,
            sacl: *mut *mut core::ffi::c_void,
            security_descriptor: *mut PsecurityDescriptor,
        ) -> u32;
    }

    fn wide(text: &str) -> Vec<u16> {
        OsStr::new(text).encode_wide().chain(Some(0)).collect()
    }

    /// Waits up to `timeout_ms` for a busy pipe instance to become free.
    pub fn wait_named_pipe(name: &str, timeout_ms: u32) {
        let wide = wide(name);
        unsafe {
            WaitNamedPipeW(wide.as_ptr(), timeout_ms);
        }
    }

    /// The desktop app holds a per-user mutex named `<identifier>-sim` through
    /// tauri-plugin-single-instance. If it exists, the app is alive even if its
    /// IPC pipe is not ready yet (D2).
    pub fn single_instance_alive() -> bool {
        let wide = wide("app.zylra.desktop-sim");
        let handle = unsafe {
            OpenMutexW(0x0010_0000 /* SYNCHRONIZE */, 0, wide.as_ptr())
        };
        if handle.is_null() {
            false
        } else {
            unsafe {
                CloseHandle(handle);
            }
            true
        }
    }

    fn current_user_sid() -> io::Result<Vec<u8>> {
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
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "token user buffer is too small",
                ));
            }
            let mut buffer = vec![0u64; needed_bytes.div_ceil(size_of::<u64>())];
            let mut returned = 0u32;
            if unsafe {
                GetTokenInformation(
                    token,
                    TOKEN_USER_CLASS,
                    buffer.as_mut_ptr() as *mut core::ffi::c_void,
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
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "token user SID is missing",
                ));
            }
            let sid_len = unsafe { GetLengthSid(sid) } as usize;
            if sid_len == 0 || sid_len > buffer.len().saturating_mul(size_of::<u64>()) {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "token user SID is invalid",
                ));
            }
            Ok(unsafe { std::slice::from_raw_parts(sid as *const u8, sid_len) }.to_vec())
        })();
        unsafe {
            CloseHandle(token);
        }
        result
    }

    /// Verifies the owner of an already-opened pipe handle against the current
    /// process user. Failures of any kind return false so the caller fails
    /// closed and never sends the token.
    pub fn pipe_owned_by_current_user(file: &std::fs::File) -> bool {
        let Ok(current_sid) = current_user_sid() else {
            return false;
        };
        let mut owner: Psid = ptr::null_mut();
        let mut descriptor: PsecurityDescriptor = ptr::null_mut();
        let status = unsafe {
            GetSecurityInfo(
                file.as_raw_handle() as Handle,
                SE_FILE_OBJECT,
                OWNER_SECURITY_INFORMATION,
                &mut owner,
                ptr::null_mut(),
                ptr::null_mut(),
                ptr::null_mut(),
                &mut descriptor,
            )
        };
        let matches = if status == ERROR_SUCCESS && !owner.is_null() {
            let owner_len = unsafe { GetLengthSid(owner) } as usize;
            if owner_len == 0 {
                false
            } else {
                let owner_bytes =
                    unsafe { std::slice::from_raw_parts(owner as *const u8, owner_len) };
                super::owner_sid_matches_current(&current_sid, owner_bytes)
            }
        } else {
            false
        };
        if !descriptor.is_null() {
            unsafe {
                LocalFree(descriptor);
            }
        }
        matches
    }
}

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

/// Compares the current process user's SID with the named pipe owner's SID.
/// Valid Windows SIDs share one canonical binary layout, so exact byte
/// equality is SID equality; empty or truncated SIDs never match.
#[cfg_attr(not(windows), allow(dead_code))]
fn owner_sid_matches_current(current_sid: &[u8], pipe_owner_sid: &[u8]) -> bool {
    !current_sid.is_empty() && current_sid == pipe_owner_sid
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

/// Reads one app-side frame (`u32` little-endian length + JSON). Rejects a zero
/// or oversized length before allocating (D9), mirroring `read_browser_frame`.
#[cfg_attr(windows, allow(dead_code))]
fn read_app_frame<R: Read>(reader: &mut R) -> Option<Vec<u8>> {
    let mut header = [0u8; 4];
    reader.read_exact(&mut header).ok()?;
    read_exact_len(reader, u32::from_le_bytes(header) as usize, MAX_APP_FRAME)
}

/// Windows frame reader that never leaves a blocking read pending.
#[cfg(windows)]
fn read_app_frame_polling(file: &mut std::fs::File, alive: &dyn Fn() -> bool) -> Option<Vec<u8>> {
    let mut header = [0u8; 4];
    read_available_bytes(file, &mut header, alive)?;
    let length = u32::from_le_bytes(header) as usize;
    if length == 0 || length > MAX_APP_FRAME {
        return None;
    }
    let mut body = vec![0u8; length];
    read_available_bytes(file, &mut body, alive)?;
    Some(body)
}

/// Fills `buf` by reading only bytes `PeekNamedPipe` reports as buffered. A
/// synchronous `ReadFile` that waits on a Windows pipe holds the file object
/// lock, so a write on the same (or a duplicated) handle never completes; this
/// reader therefore polls instead of waiting inside `ReadFile`.
#[cfg(windows)]
fn read_available_bytes(
    file: &mut std::fs::File,
    buf: &mut [u8],
    alive: &dyn Fn() -> bool,
) -> Option<()> {
    let mut offset = 0usize;
    while offset < buf.len() {
        if !alive() {
            return None;
        }
        let mut available = 0u32;
        if !win::pipe_bytes_available(file, &mut available) {
            return None;
        }
        if available == 0 {
            thread::sleep(PIPE_POLL_INTERVAL);
            continue;
        }
        let take = (available as usize).min(buf.len() - offset);
        file.read_exact(&mut buf[offset..offset + take]).ok()?;
        offset += take;
    }
    Some(())
}

// ---------------------------------------------------------------------------
// Local socket
// ---------------------------------------------------------------------------

struct ConnectError {
    /// Windows ERROR_PIPE_BUSY: the pipe exists, so the app is alive.
    busy: bool,
    /// Windows pipe owner is not the current user (or could not be verified).
    untrusted: bool,
}

impl ConnectError {
    #[cfg(unix)]
    fn other(_error: io::Error) -> Self {
        ConnectError {
            busy: false,
            untrusted: false,
        }
    }
}

enum Pipe {
    #[cfg(unix)]
    Unix(std::os::unix::net::UnixStream),
    #[cfg(windows)]
    Win(std::fs::File),
}

impl Pipe {
    fn connect(app_data_dir: &Path) -> Result<Pipe, ConnectError> {
        #[cfg(unix)]
        {
            let stream = std::os::unix::net::UnixStream::connect(socket_path(app_data_dir))
                .map_err(ConnectError::other)?;
            stream.set_read_timeout(None).map_err(ConnectError::other)?;
            stream
                .set_write_timeout(Some(Duration::from_secs(20)))
                .map_err(ConnectError::other)?;
            Ok(Pipe::Unix(stream))
        }
        #[cfg(windows)]
        {
            let name = pipe_name(app_data_dir);
            match std::fs::OpenOptions::new()
                .read(true)
                .write(true)
                .open(&name)
            {
                Ok(file) => {
                    if !win::pipe_owned_by_current_user(&file) {
                        return Err(ConnectError {
                            busy: false,
                            untrusted: true,
                        });
                    }
                    Ok(Pipe::Win(file))
                }
                Err(error) => {
                    let busy = error.raw_os_error() == Some(ERROR_PIPE_BUSY);
                    Err(ConnectError {
                        busy,
                        untrusted: false,
                    })
                }
            }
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

    /// Reads one app frame. `alive` is checked while waiting so an abandoned or
    /// replaced reader exits instead of waiting on the old connection forever.
    fn read_message(&mut self, alive: &dyn Fn() -> bool) -> Option<Vec<u8>> {
        match self {
            #[cfg(unix)]
            Pipe::Unix(stream) => {
                let _ = alive;
                read_app_frame(stream)
            }
            #[cfg(windows)]
            Pipe::Win(file) => read_app_frame_polling(file, alive),
        }
    }

    #[cfg(windows)]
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

    /// Unix write with a per-request deadline: the socket write timeout bounds
    /// the synchronous write, so no helper thread is needed (D10).
    #[cfg(unix)]
    fn write_message_timeout(&mut self, body: &[u8], timeout: Duration) -> io::Result<()> {
        match self {
            Pipe::Unix(stream) => {
                stream.set_write_timeout(Some(timeout))?;
                let header = (body.len() as u32).to_le_bytes();
                let result = stream
                    .write_all(&header)
                    .and_then(|_| stream.write_all(body))
                    .and_then(|_| stream.flush());
                let _ = stream.set_write_timeout(Some(Duration::from_secs(20)));
                result
            }
        }
    }

    /// Best-effort unblock of a reader on an abandoned connection. On Windows
    /// the polling reader leaves on its own once `alive` sees the new
    /// generation, so dropping our handle is enough.
    fn shutdown_best_effort(&self) {
        #[cfg(unix)]
        match self {
            Pipe::Unix(stream) => {
                let _ = stream.shutdown(std::net::Shutdown::Both);
            }
        }
        #[cfg(windows)]
        {
            let _ = self;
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
                Some(PathBuf::from(home).join("Applications/Zylra.app/Contents/MacOS/Zylra")),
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

struct WriterConn {
    gen: u64,
    pipe: Pipe,
}

struct PendingRequest {
    deadline: Instant,
    gen: u64,
}

struct Shared {
    app_data_dir: PathBuf,
    writer: Mutex<Option<WriterConn>>,
    /// Incremented for every adopted or abandoned connection. A reader may only
    /// clear state that still belongs to its own generation (D8).
    generation: AtomicU64,
    /// Generation of the connection that completed an authenticated `hello`.
    /// Generations are unique, so a reconnected socket must handshake again.
    authenticated_gen: AtomicU64,
    /// Serializes connection attempts so two callers cannot adopt two sockets.
    connect_lock: Mutex<()>,
    /// Keeps frames whole and ordered while they are written to the app.
    write_lock: Mutex<()>,
    last_launch: Mutex<Option<Instant>>,
    /// Set when `maybe_launch` actually spawned the app (D2).
    launched_at: Mutex<Option<Instant>>,
    browser_out: Mutex<Box<dyn Write + Send>>,
    browser_gone: AtomicBool,
    pending: Mutex<HashMap<String, PendingRequest>>,
    timed_out: Mutex<HashSet<String>>,
}

impl Shared {
    fn new(app_data_dir: PathBuf) -> Self {
        Shared {
            app_data_dir,
            writer: Mutex::new(None),
            generation: AtomicU64::new(0),
            authenticated_gen: AtomicU64::new(0),
            connect_lock: Mutex::new(()),
            write_lock: Mutex::new(()),
            last_launch: Mutex::new(None),
            launched_at: Mutex::new(None),
            browser_out: Mutex::new(Box::new(io::stdout())),
            browser_gone: AtomicBool::new(false),
            pending: Mutex::new(HashMap::new()),
            timed_out: Mutex::new(HashSet::new()),
        }
    }

    fn to_browser(&self, body: &[u8]) {
        let result = match self.browser_out.lock() {
            Ok(mut out) => write_browser_frame(&mut *out, body),
            Err(_) => Ok(()),
        };
        if result.is_err() {
            // The browser closed our stdout; stop writing instead of pretending
            // the frame was delivered (Imp 2).
            self.browser_gone.store(true, Ordering::Relaxed);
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

fn maybe_launch(shared: &Shared) -> bool {
    let mut last = match shared.last_launch.lock() {
        Ok(last) => last,
        Err(_) => return false,
    };
    if let Some(at) = *last {
        if at.elapsed() < RELAUNCH_COOLDOWN {
            return false;
        }
    }
    *last = Some(Instant::now());
    drop(last);
    match launch_app(&shared.app_data_dir) {
        Ok(()) => {
            if let Ok(mut launched) = shared.launched_at.lock() {
                *launched = Some(Instant::now());
            }
            true
        }
        Err(error) => {
            eprintln!("zylra-host: could not launch the app: {error}");
            false
        }
    }
}

/// "Starting" signals (D2): a launch we triggered within the last 15 s, or a
/// live single-instance mutex on Windows (the app exists even if its pipe is
/// not ready yet).
fn app_starting(shared: &Shared) -> bool {
    if let Ok(launched) = shared.launched_at.lock() {
        if let Some(at) = *launched {
            if at.elapsed() < STARTING_WINDOW {
                return true;
            }
        }
    }
    #[cfg(windows)]
    {
        win::single_instance_alive()
    }
    #[cfg(not(windows))]
    {
        false
    }
}

fn writer_handle(shared: &Shared, expected_gen: Option<u64>) -> Option<(u64, Pipe)> {
    let guard = shared.writer.lock().ok()?;
    let conn = guard.as_ref()?;
    if let Some(gen) = expected_gen {
        if conn.gen != gen {
            return None;
        }
    }
    Some((conn.gen, conn.pipe.try_clone().ok()?))
}

fn adopt_connection(shared: &Arc<Shared>, pipe: Pipe) -> io::Result<u64> {
    let reader = pipe.try_clone()?;
    let gen = shared.generation.fetch_add(1, Ordering::SeqCst) + 1;
    {
        let mut guard = shared
            .writer
            .lock()
            .map_err(|_| io::Error::other("writer lock poisoned"))?;
        *guard = Some(WriterConn { gen, pipe });
    }
    spawn_app_reader(reader, shared.clone(), gen);
    Ok(gen)
}

/// Drops a stuck writer only if it is still the current generation.
fn abandon_writer(shared: &Shared, gen: u64) {
    if shared.generation.load(Ordering::SeqCst) != gen {
        return;
    }
    shared.generation.fetch_add(1, Ordering::SeqCst);
    let taken = match shared.writer.lock() {
        Ok(mut guard) => {
            if guard.as_ref().map(|conn| conn.gen) == Some(gen) {
                guard.take()
            } else {
                None
            }
        }
        Err(_) => None,
    };
    if let Some(conn) = taken {
        conn.pipe.shutdown_best_effort();
    }
}

/// One non-blocking connection attempt for `hello`. Returns the writer
/// generation when the app is reachable, or `Err(starting)` when it is not
/// (with the starting/closed signal computed from state, never a fixed sleep).
/// A passive hello probes the app without launching it.
fn ensure_writer_now(shared: &Arc<Shared>, passive: bool) -> Result<u64, bool> {
    if let Some((gen, _)) = writer_handle(shared, None) {
        return Ok(gen);
    }
    let Ok(_guard) = shared.connect_lock.try_lock() else {
        // A job worker is connecting or launching right now; that is a start
        // signal, never "closed" (D2).
        return Err(true);
    };
    if let Some((gen, _)) = writer_handle(shared, None) {
        return Ok(gen);
    }
    let mut busy = false;
    match Pipe::connect(&shared.app_data_dir) {
        Ok(pipe) => {
            if let Ok(gen) = adopt_connection(shared, pipe) {
                return Ok(gen);
            }
        }
        Err(error) => {
            if error.untrusted {
                return Err(false);
            }
            if error.busy {
                busy = true;
                #[cfg(windows)]
                {
                    win::wait_named_pipe(&pipe_name(&shared.app_data_dir), 250);
                    if let Ok(pipe) = Pipe::connect(&shared.app_data_dir) {
                        if let Ok(gen) = adopt_connection(shared, pipe) {
                            return Ok(gen);
                        }
                    }
                }
            } else if !passive {
                maybe_launch(shared);
            }
        }
    }
    Err(busy || app_starting(shared))
}

/// Connects to a running app, launching it once when nothing is listening.
/// Polls every 25 ms for the first 2 s, then every 250 ms up to 12 s (D2).
fn ensure_writer(shared: &Arc<Shared>) -> Option<u64> {
    let started = Instant::now();
    let mut attempted_launch = false;
    loop {
        if let Some((gen, _)) = writer_handle(shared, None) {
            return Some(gen);
        }
        if let Ok(_guard) = shared.connect_lock.try_lock() {
            if let Some((gen, _)) = writer_handle(shared, None) {
                return Some(gen);
            }
            match Pipe::connect(&shared.app_data_dir) {
                Ok(pipe) => {
                    if let Ok(gen) = adopt_connection(shared, pipe) {
                        return Some(gen);
                    }
                }
                Err(error) => {
                    if error.untrusted {
                        return None;
                    }
                    if !attempted_launch {
                        attempted_launch = true;
                        if !error.busy {
                            maybe_launch(shared);
                        }
                    }
                }
            }
        }
        let elapsed = started.elapsed();
        if elapsed >= CONNECT_TIMEOUT {
            return None;
        }
        let poll = if elapsed < FAST_CONNECT_WINDOW {
            FAST_POLL_INTERVAL
        } else {
            SLOW_POLL_INTERVAL
        };
        thread::sleep(poll);
    }
}

fn deadline_for(kind: &str) -> Duration {
    match kind {
        "probe" => PROBE_DEADLINE,
        "enqueue" => ENQUEUE_DEADLINE,
        "capture" => CAPTURE_DEADLINE,
        _ => SHORT_JOB_DEADLINE,
    }
}

enum ForwardError {
    Io,
    Timeout,
    Closed,
}

/// Writes one frame without blocking the caller past the request deadline. The
/// write runs in a helper thread so a stuck pipe cannot block the FIFO worker
/// or the inline hello path (D10); synchronous OS writes cannot be cancelled,
/// so the stuck thread is left to end with the pipe.
fn forward_to_app(
    shared: &Shared,
    body: &[u8],
    gen: u64,
    deadline: Instant,
) -> Result<(), ForwardError> {
    let _guard = shared.write_lock.lock().map_err(|_| ForwardError::Closed)?;
    write_to_app_locked(shared, body, gen, deadline)
}

/// Forwards an extension `hello` that already carries the injected token. Only
/// a successful write marks the connection generation authenticated.
fn forward_hello_to_app(
    shared: &Shared,
    body: &[u8],
    gen: u64,
    deadline: Instant,
) -> Result<(), ForwardError> {
    let _guard = shared.write_lock.lock().map_err(|_| ForwardError::Closed)?;
    write_to_app_locked(shared, body, gen, deadline)?;
    mark_authenticated(shared, gen);
    Ok(())
}

/// Caller must hold `write_lock`.
fn write_to_app_locked(
    shared: &Shared,
    body: &[u8],
    gen: u64,
    deadline: Instant,
) -> Result<(), ForwardError> {
    let (_, mut pipe) = writer_handle(shared, Some(gen)).ok_or(ForwardError::Closed)?;
    let remaining = deadline.saturating_duration_since(Instant::now());
    let wait = if remaining.is_zero() {
        Duration::from_millis(1)
    } else {
        remaining
    };
    #[cfg(unix)]
    {
        match pipe.write_message_timeout(body, wait) {
            Ok(()) => Ok(()),
            Err(error)
                if matches!(
                    error.kind(),
                    io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
                ) =>
            {
                Err(ForwardError::Timeout)
            }
            Err(_) => Err(ForwardError::Io),
        }
    }
    #[cfg(windows)]
    {
        // Windows synchronous pipe writes cannot be cancelled; run the write on
        // a helper thread and let the deadline bound the wait (D10). The stuck
        // thread ends when the abandoned pipe is closed and is never claimed to
        // be cancelled.
        let (sender, receiver) = mpsc::sync_channel::<io::Result<()>>(1);
        let owned = body.to_vec();
        thread::spawn(move || {
            let result = pipe.write_message(&owned);
            let _ = sender.send(result);
        });
        match receiver.recv_timeout(wait) {
            Ok(Ok(())) => Ok(()),
            Ok(Err(_)) => Err(ForwardError::Io),
            Err(_) => Err(ForwardError::Timeout),
        }
    }
}

fn is_authenticated(shared: &Shared, gen: u64) -> bool {
    shared.authenticated_gen.load(Ordering::SeqCst) == gen
}

fn mark_authenticated(shared: &Shared, gen: u64) {
    shared.authenticated_gen.store(gen, Ordering::SeqCst);
}

enum HelloAuthError {
    MissingToken,
    Forward(ForwardError),
}

fn internal_hello_body(gen: u64, token: &str) -> Option<Vec<u8>> {
    let envelope = json!({
        "v": 1,
        "type": "hello",
        "id": format!("{INTERNAL_FRAME_ID_PREFIX}hello_{gen}"),
        "payload": {
            "token": token,
            "hostVersion": HOST_VERSION,
            "protocol": PROTOCOL_MAX,
        },
    });
    let body = serde_json::to_vec(&envelope).ok()?;
    if body.len() > MAX_APP_FRAME {
        None
    } else {
        Some(body)
    }
}

/// Performs the authenticated `hello` handshake on a new connection generation
/// before any job frame is forwarded. The lock covers the check, write and mark
/// so concurrent hello/job paths never send two handshakes on one connection.
fn ensure_authenticated(
    shared: &Shared,
    gen: u64,
    deadline: Instant,
) -> Result<(), HelloAuthError> {
    let _guard = shared
        .write_lock
        .lock()
        .map_err(|_| HelloAuthError::Forward(ForwardError::Closed))?;
    if is_authenticated(shared, gen) {
        return Ok(());
    }
    let Some(token) = shared.token() else {
        return Err(HelloAuthError::MissingToken);
    };
    let body = internal_hello_body(gen, &token).ok_or(HelloAuthError::Forward(ForwardError::Io))?;
    write_to_app_locked(shared, &body, gen, deadline).map_err(HelloAuthError::Forward)?;
    mark_authenticated(shared, gen);
    Ok(())
}

fn frame_id(body: &[u8]) -> Option<String> {
    let value: Value = serde_json::from_slice(body).ok()?;
    value.get("id").and_then(Value::as_str).map(str::to_string)
}

fn register_pending(shared: &Shared, id: &str, gen: u64, deadline: Instant) {
    if let Ok(mut pending) = shared.pending.lock() {
        pending.insert(id.to_string(), PendingRequest { deadline, gen });
    }
}

/// Returns true when this call removed the pending entry (so the caller owns
/// emitting the error) and false when the watchdog already timed it out.
fn take_pending(shared: &Shared, id: &str) -> bool {
    shared
        .pending
        .lock()
        .map(|mut pending| pending.remove(id).is_some())
        .unwrap_or(false)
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
            payload
                .entry("appStarting".to_string())
                .or_insert(Value::Bool(false));
        }
        None => {
            value["payload"] = json!({ "hostVersion": HOST_VERSION, "appStarting": false });
        }
    }
    serde_json::to_vec(&value).unwrap_or(body)
}

fn deliver_app_frame(shared: &Shared, body: Vec<u8>) {
    let body = stamp_host_version(body);
    if body.len() > MAX_TO_BROWSER {
        let id = frame_id(&body);
        shared.send_error(
            id.as_deref(),
            "TOO_LARGE",
            "the Zylra app reply is too large for the browser",
        );
        return;
    }
    shared.to_browser(&body);
}

fn handle_app_frame(shared: &Shared, body: Vec<u8>) {
    if let Some(id) = frame_id(&body) {
        // Replies to host-internal frames (the handshake) have no browser
        // requester and must not surface as unsolicited frames.
        if id.starts_with(INTERNAL_FRAME_ID_PREFIX) {
            return;
        }
        let had_pending = shared
            .pending
            .lock()
            .map(|mut pending| pending.remove(&id).is_some())
            .unwrap_or(false);
        if !had_pending {
            let expired = shared
                .timed_out
                .lock()
                .map(|mut timed_out| timed_out.remove(&id))
                .unwrap_or(false);
            if expired {
                return;
            }
        }
    }
    deliver_app_frame(shared, body);
}

fn fail_pending_for_gen(shared: &Shared, gen: u64, code: &str, message: &str) {
    let ids: Vec<String> = match shared.pending.lock() {
        Ok(mut pending) => {
            let ids: Vec<String> = pending
                .iter()
                .filter(|(_, request)| request.gen == gen)
                .map(|(id, _)| id.clone())
                .collect();
            for id in &ids {
                pending.remove(id);
            }
            ids
        }
        Err(_) => Vec::new(),
    };
    for id in ids {
        if let Ok(mut timed_out) = shared.timed_out.lock() {
            if timed_out.len() > 256 {
                timed_out.clear();
            }
            timed_out.insert(id.clone());
        }
        shared.send_error(Some(&id), code, message);
    }
}

/// Reader EOF handling. Only the reader owning the current writer generation
/// may clear it or emit `appClosed` (D8).
fn handle_app_eof(shared: &Shared, gen: u64) {
    let is_current = shared.generation.load(Ordering::SeqCst) == gen
        && shared
            .writer
            .lock()
            .map(|guard| guard.as_ref().map(|conn| conn.gen) == Some(gen))
            .unwrap_or(false);
    fail_pending_for_gen(
        shared,
        gen,
        "APP_UNAVAILABLE",
        "the Zylra app closed the connection",
    );
    if !is_current {
        return;
    }
    shared.generation.fetch_add(1, Ordering::SeqCst);
    if let Ok(mut guard) = shared.writer.lock() {
        if guard.as_ref().map(|conn| conn.gen) == Some(gen) {
            *guard = None;
        }
    }
    shared.to_browser(APP_CLOSED_FRAME.as_bytes());
}

fn spawn_app_reader(mut pipe: Pipe, shared: Arc<Shared>, gen: u64) {
    thread::spawn(move || {
        while let Some(body) =
            pipe.read_message(&|| shared.generation.load(Ordering::SeqCst) == gen)
        {
            handle_app_frame(&shared, body);
        }
        handle_app_eof(&shared, gen);
    });
}

/// Fails every pending request whose deadline has passed (D10). Kept as a
/// function so the timeout path is unit-testable without sleeping.
fn expire_pending(shared: &Shared, now: Instant) {
    let expired: Vec<(String, u64)> = match shared.pending.lock() {
        Ok(mut pending) => {
            let ids: Vec<String> = pending
                .iter()
                .filter(|(_, request)| request.deadline <= now)
                .map(|(id, _)| id.clone())
                .collect();
            let mut out = Vec::new();
            for id in ids {
                if let Some(request) = pending.remove(&id) {
                    out.push((id, request.gen));
                }
            }
            out
        }
        Err(_) => Vec::new(),
    };
    for (id, gen) in expired {
        if let Ok(mut timed_out) = shared.timed_out.lock() {
            if timed_out.len() > 256 {
                timed_out.clear();
            }
            timed_out.insert(id.clone());
        }
        shared.send_error(
            Some(&id),
            "APP_TIMEOUT",
            "the Zylra app did not answer in time",
        );
        abandon_writer(shared, gen);
    }
}

fn spawn_watchdog(shared: Arc<Shared>) {
    thread::spawn(move || loop {
        thread::sleep(Duration::from_millis(50));
        expire_pending(&shared, Instant::now());
    });
}

fn send_hello_without_app(shared: &Shared, id: Option<&str>, starting: bool) {
    let mut envelope = json!({
        "v": 1,
        "type": "hello",
        "payload": {
            "appVersion": "",
            "appRunning": false,
            "appStarting": starting,
            "hostVersion": HOST_VERSION,
            "protocol": { "min": PROTOCOL_MIN, "max": PROTOCOL_MAX },
        },
    });
    if let Some(id) = id {
        envelope["id"] = Value::String(id.to_string());
    }
    if let Ok(body) = serde_json::to_vec(&envelope) {
        shared.to_browser(&body);
    }
}

/// Imp 3: the extension sends its offered `protocol` version in the hello
/// payload; compare it with the host's advertised range instead of advertising
/// it unused.
fn check_hello_protocol(outbound: &Value) -> Result<(), String> {
    let offered = outbound
        .pointer("/payload/protocol")
        .and_then(Value::as_u64);
    match offered {
        Some(version)
            if version >= u64::from(PROTOCOL_MIN) && version <= u64::from(PROTOCOL_MAX) =>
        {
            Ok(())
        }
        Some(version) => Err(format!(
            "protocol {version} is not supported (host supports {PROTOCOL_MIN}-{PROTOCOL_MAX})"
        )),
        None => Err(format!(
            "hello is missing protocol (host supports {PROTOCOL_MIN}-{PROTOCOL_MAX})"
        )),
    }
}

fn inject_hello_fields(outbound: &mut Value, token: &str) -> bool {
    let slot = outbound
        .as_object_mut()
        .and_then(|object| object.get_mut("payload"))
        .and_then(Value::as_object_mut);
    match slot {
        Some(payload) => {
            payload.insert("token".to_string(), Value::String(token.to_string()));
            payload.insert(
                "hostVersion".to_string(),
                Value::String(HOST_VERSION.to_string()),
            );
            true
        }
        None => {
            outbound["payload"] = json!({ "token": token, "hostVersion": HOST_VERSION });
            true
        }
    }
}

/// Passive hellos (auto-connect probes) ask whether the app is reachable
/// without starting it. Only an explicit JSON `true` counts.
fn hello_is_passive(outbound: &Value) -> bool {
    outbound
        .pointer("/payload/passive")
        .and_then(Value::as_bool)
        .unwrap_or(false)
}

/// `hello` stays inline on the stdin loop (Imp 4) and never waits for a cold
/// app start: if the app is reachable the frame is forwarded, otherwise the
/// host answers the handshake itself with `appRunning:false` and the D2
/// `appStarting` signal. `payload.passive: true` (auto-connect probing) makes
/// the same attempt without launching the app.
fn handle_hello_inline(shared: &Arc<Shared>, mut outbound: Value, id: Option<String>) {
    if let Err(message) = check_hello_protocol(&outbound) {
        shared.send_error(id.as_deref(), "PROTOCOL_UNSUPPORTED", &message);
        return;
    }
    let gen = match ensure_writer_now(shared, hello_is_passive(&outbound)) {
        Ok(gen) => gen,
        Err(starting) => {
            send_hello_without_app(shared, id.as_deref(), starting);
            return;
        }
    };
    let Some(token) = shared.token() else {
        shared.send_error(
            id.as_deref(),
            "APP_UNAVAILABLE",
            "the extension token is missing",
        );
        return;
    };
    inject_hello_fields(&mut outbound, &token);
    let body = match serde_json::to_vec(&outbound) {
        Ok(body) => body,
        Err(_) => return,
    };
    if body.len() > MAX_APP_FRAME {
        shared.send_error(id.as_deref(), "TOO_LARGE", "message is too large");
        return;
    }
    let deadline = Instant::now() + HELLO_DEADLINE;
    if let Some(id) = &id {
        register_pending(shared, id, gen, deadline);
    }
    match forward_hello_to_app(shared, &body, gen, deadline) {
        Ok(()) => {}
        Err(ForwardError::Io) => {
            if let Some(id) = &id {
                take_pending(shared, id);
            }
            abandon_writer(shared, gen);
            shared.send_error(
                id.as_deref(),
                "APP_UNAVAILABLE",
                "the Zylra app stopped responding",
            );
        }
        Err(ForwardError::Timeout) | Err(ForwardError::Closed) => {
            let owns_error = id
                .as_deref()
                .map(|id| take_pending(shared, id))
                .unwrap_or(true);
            abandon_writer(shared, gen);
            if owns_error {
                shared.send_error(
                    id.as_deref(),
                    "APP_TIMEOUT",
                    "the Zylra app did not answer in time",
                );
            }
        }
    }
}

fn handle_job_frame(shared: &Arc<Shared>, raw_body: Vec<u8>) {
    let envelope: Value = match serde_json::from_slice(&raw_body) {
        Ok(value) => value,
        Err(_) => return,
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
    if raw_body.len() > MAX_APP_FRAME {
        shared.send_error(id.as_deref(), "TOO_LARGE", "message is too large");
        return;
    }
    let Some(gen) = ensure_writer(shared) else {
        shared.send_error(
            id.as_deref(),
            "APP_UNAVAILABLE",
            "Zylra is not running and could not be started",
        );
        return;
    };
    let deadline = Instant::now() + deadline_for(&kind);
    match ensure_authenticated(shared, gen, deadline) {
        Ok(()) => {}
        Err(HelloAuthError::MissingToken) => {
            shared.send_error(
                id.as_deref(),
                "APP_UNAVAILABLE",
                "the extension token is missing",
            );
            return;
        }
        Err(HelloAuthError::Forward(ForwardError::Io)) => {
            abandon_writer(shared, gen);
            shared.send_error(
                id.as_deref(),
                "APP_UNAVAILABLE",
                "the Zylra app stopped responding",
            );
            return;
        }
        Err(HelloAuthError::Forward(ForwardError::Timeout))
        | Err(HelloAuthError::Forward(ForwardError::Closed)) => {
            abandon_writer(shared, gen);
            shared.send_error(
                id.as_deref(),
                "APP_TIMEOUT",
                "the Zylra app did not answer in time",
            );
            return;
        }
    }
    if let Some(id) = &id {
        register_pending(shared, id, gen, deadline);
    }
    match forward_to_app(shared, &raw_body, gen, deadline) {
        Ok(()) => {}
        Err(ForwardError::Io) => {
            if let Some(id) = &id {
                take_pending(shared, id);
            }
            abandon_writer(shared, gen);
            shared.send_error(
                id.as_deref(),
                "APP_UNAVAILABLE",
                "the Zylra app stopped responding",
            );
        }
        Err(ForwardError::Timeout) | Err(ForwardError::Closed) => {
            let owns_error = id
                .as_deref()
                .map(|id| take_pending(shared, id))
                .unwrap_or(true);
            abandon_writer(shared, gen);
            if owns_error {
                shared.send_error(
                    id.as_deref(),
                    "APP_TIMEOUT",
                    "the Zylra app did not answer in time",
                );
            }
        }
    }
}

fn main() {
    if std::env::args()
        .skip(1)
        .any(|arg| arg == "--version" || arg == "-V")
    {
        println!("zylra-host {HOST_VERSION}");
        return;
    }
    let shared = Arc::new(Shared::new(app_data_dir()));
    spawn_watchdog(shared.clone());

    let (queue_tx, queue_rx) = mpsc::sync_channel::<Vec<u8>>(QUEUE_CAPACITY);
    {
        let worker_shared = shared.clone();
        thread::spawn(move || {
            for body in queue_rx {
                handle_job_frame(&worker_shared, body);
            }
        });
    }

    // Keep the browser's port usable while the app starts: hello is answered on
    // this loop, other frames run FIFO on the worker (Imp 4).
    let stdin = io::stdin();
    let mut stdin = stdin.lock();
    while !shared.browser_gone.load(Ordering::Relaxed) {
        let Some(body) = read_browser_frame(&mut stdin) else {
            break;
        };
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
        if kind == "hello" {
            handle_hello_inline(&shared, envelope, id);
        } else if queue_tx.send(body).is_err() {
            break;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    struct TestWriter(Arc<Mutex<Vec<u8>>>);

    impl Write for TestWriter {
        fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
            self.0.lock().unwrap().extend_from_slice(buf);
            Ok(buf.len())
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    fn test_shared_with_dir(dir: PathBuf) -> (Arc<Shared>, Arc<Mutex<Vec<u8>>>) {
        let buffer = Arc::new(Mutex::new(Vec::new()));
        let mut shared = Shared::new(dir);
        shared.browser_out = Mutex::new(Box::new(TestWriter(buffer.clone())));
        (Arc::new(shared), buffer)
    }

    fn test_shared() -> (Arc<Shared>, Arc<Mutex<Vec<u8>>>) {
        test_shared_with_dir(PathBuf::from("/tmp/zylra-test"))
    }

    fn browser_frames(buffer: &Arc<Mutex<Vec<u8>>>) -> Vec<Value> {
        let data = buffer.lock().unwrap().clone();
        let mut frames = Vec::new();
        let mut offset = 0usize;
        while offset + 4 <= data.len() {
            let length = u32::from_ne_bytes(data[offset..offset + 4].try_into().unwrap()) as usize;
            offset += 4;
            if offset + length > data.len() {
                break;
            }
            frames.push(serde_json::from_slice(&data[offset..offset + length]).unwrap());
            offset += length;
        }
        frames
    }

    #[test]
    fn pipe_owner_sid_must_match_current_user_exactly() {
        let user = [1u8, 1, 0, 0, 0, 0, 0, 5, 21, 0, 0, 0];
        let other = [1u8, 1, 0, 0, 0, 0, 0, 5, 18, 0, 0, 0];
        assert!(owner_sid_matches_current(&user, &user));
        assert!(!owner_sid_matches_current(&user, &other));
        assert!(!owner_sid_matches_current(&user, &user[..user.len() - 1]));
        assert!(!owner_sid_matches_current(&[], &[]));
        assert!(!owner_sid_matches_current(&[], &user));
        assert!(!owner_sid_matches_current(&user, &[]));
    }

    #[test]
    fn app_frame_rejects_zero_and_oversized_lengths() {
        let zero = Cursor::new([0u8, 0, 0, 0]);
        let mut zero = zero;
        assert!(read_app_frame(&mut zero).is_none());

        // 4 GiB length prefix: rejected before allocating.
        let huge = Cursor::new([0xffu8, 0xff, 0xff, 0xff]);
        let mut huge = huge;
        assert!(read_app_frame(&mut huge).is_none());

        let body = b"{\"ok\":true}";
        let mut valid = Vec::new();
        valid.extend_from_slice(&(body.len() as u32).to_le_bytes());
        valid.extend_from_slice(body);
        assert_eq!(
            read_app_frame(&mut Cursor::new(valid)).unwrap(),
            body.to_vec()
        );
    }

    #[cfg(unix)]
    fn dummy_pipe() -> Pipe {
        let (stream, _other) = std::os::unix::net::UnixStream::pair().unwrap();
        Pipe::Unix(stream)
    }

    #[cfg(unix)]
    #[test]
    fn stale_reader_eof_keeps_new_writer_and_emits_nothing() {
        let (shared, buffer) = test_shared();
        shared.generation.store(2, Ordering::SeqCst);
        *shared.writer.lock().unwrap() = Some(WriterConn {
            gen: 2,
            pipe: dummy_pipe(),
        });
        handle_app_eof(&shared, 1);
        assert!(shared.writer.lock().unwrap().is_some());
        assert!(browser_frames(&buffer).is_empty());

        handle_app_eof(&shared, 2);
        assert!(shared.writer.lock().unwrap().is_none());
        let frames = browser_frames(&buffer);
        assert_eq!(frames.len(), 1);
        assert_eq!(frames[0]["type"], "appClosed");
    }

    #[test]
    fn oversized_app_reply_yields_too_large_with_request_id() {
        let (shared, buffer) = test_shared();
        let mut big = br#"{"v":1,"type":"listJobs","id":"req-9","payload":{"blob":""#.to_vec();
        big.extend(std::iter::repeat_n(b'x', MAX_TO_BROWSER + 1024));
        big.extend_from_slice(br#""}}"#);
        deliver_app_frame(&shared, big);
        let frames = browser_frames(&buffer);
        assert_eq!(frames.len(), 1);
        assert_eq!(frames[0]["type"], "error");
        assert_eq!(frames[0]["id"], "req-9");
        assert_eq!(frames[0]["payload"]["code"], "TOO_LARGE");
    }

    #[test]
    fn hello_self_answer_marks_starting_and_does_not_leak_token() {
        let (shared, buffer) = test_shared();
        send_hello_without_app(&shared, Some("req-1"), true);
        let frames = browser_frames(&buffer);
        assert_eq!(frames.len(), 1);
        assert_eq!(frames[0]["type"], "hello");
        assert_eq!(frames[0]["id"], "req-1");
        assert_eq!(frames[0]["payload"]["appRunning"], false);
        assert_eq!(frames[0]["payload"]["appStarting"], true);
        assert_eq!(frames[0]["payload"]["hostVersion"], HOST_VERSION);
        assert!(frames[0]["payload"].get("token").is_none());
    }

    #[test]
    fn hello_self_answer_reports_closed_without_start_signal() {
        let (shared, buffer) = test_shared();
        send_hello_without_app(&shared, Some("req-closed"), false);
        let frames = browser_frames(&buffer);
        assert_eq!(frames.len(), 1);
        assert_eq!(frames[0]["payload"]["appRunning"], false);
        assert_eq!(frames[0]["payload"]["appStarting"], false);
    }

    #[test]
    fn launched_window_marks_starting() {
        let (shared, buffer) = test_shared();
        *shared.launched_at.lock().unwrap() = Some(Instant::now());
        assert!(app_starting(&shared));
        send_hello_without_app(&shared, Some("req-2"), app_starting(&shared));
        let frames = browser_frames(&buffer);
        assert_eq!(frames[0]["payload"]["appStarting"], true);
        // An old launch no longer counts as starting.
        *shared.launched_at.lock().unwrap() =
            Some(Instant::now() - STARTING_WINDOW - Duration::from_secs(1));
        assert!(!app_starting(&shared));
    }

    #[cfg(unix)]
    #[test]
    fn expired_request_emits_app_timeout_and_abandons_writer() {
        let (shared, buffer) = test_shared();
        shared.generation.store(1, Ordering::SeqCst);
        *shared.writer.lock().unwrap() = Some(WriterConn {
            gen: 1,
            pipe: dummy_pipe(),
        });
        register_pending(
            &shared,
            "slow-1",
            1,
            Instant::now() - Duration::from_millis(1),
        );
        expire_pending(&shared, Instant::now());
        let frames = browser_frames(&buffer);
        assert_eq!(frames.len(), 1);
        assert_eq!(frames[0]["type"], "error");
        assert_eq!(frames[0]["id"], "slow-1");
        assert_eq!(frames[0]["payload"]["code"], "APP_TIMEOUT");
        assert!(shared.writer.lock().unwrap().is_none());
        // The late reply for the expired request is dropped.
        handle_app_frame(
            &shared,
            br#"{"v":1,"type":"probe","id":"slow-1","payload":{}}"#.to_vec(),
        );
        assert_eq!(browser_frames(&buffer).len(), 1);
    }

    #[cfg(unix)]
    #[test]
    fn forward_to_app_times_out_when_app_never_reads() {
        use std::os::unix::net::UnixStream;
        let (shared, buffer) = test_shared();
        let (writer, _app_side) = UnixStream::pair().unwrap();
        // A 4 MiB frame fills the default socket buffer and blocks while
        // nobody reads the peer.
        let gen = 7;
        shared.generation.store(gen, Ordering::SeqCst);
        *shared.writer.lock().unwrap() = Some(WriterConn {
            gen,
            pipe: Pipe::Unix(writer),
        });
        let body = vec![b'x'; MAX_APP_FRAME];
        let started = Instant::now();
        let outcome = forward_to_app(
            &shared,
            &body,
            gen,
            Instant::now() + Duration::from_millis(150),
        );
        assert!(matches!(outcome, Err(ForwardError::Timeout)));
        assert!(started.elapsed() < Duration::from_secs(2));
        assert!(browser_frames(&buffer).is_empty());
    }

    /// Regression: a synchronous pending read on the Windows pipe used to block
    /// writes on a duplicated handle, so forwarded frames never reached the app.
    #[cfg(windows)]
    #[test]
    fn windows_forwarded_frame_reaches_app_while_reader_waits() {
        use std::fs::{File, OpenOptions};
        use std::os::windows::io::FromRawHandle;

        type Handle = *mut core::ffi::c_void;
        const PIPE_ACCESS_DUPLEX: u32 = 0x0000_0003;
        const PIPE_TYPE_BYTE: u32 = 0;
        const PIPE_READMODE_BYTE: u32 = 0;
        const PIPE_WAIT: u32 = 0;
        const PIPE_UNLIMITED_INSTANCES: u32 = 255;
        const INVALID_HANDLE_VALUE: isize = -1;
        const ERROR_PIPE_CONNECTED: u32 = 535;

        #[link(name = "kernel32")]
        extern "system" {
            fn CreateNamedPipeW(
                name: *const u16,
                open_mode: u32,
                pipe_mode: u32,
                max_instances: u32,
                out_buffer_size: u32,
                in_buffer_size: u32,
                default_timeout: u32,
                security: *mut core::ffi::c_void,
            ) -> Handle;
            fn ConnectNamedPipe(handle: Handle, overlapped: *mut core::ffi::c_void) -> i32;
            fn GetLastError() -> u32;
        }

        let name = format!(r"\\.\pipe\zylra-host-test-{}", std::process::id());
        let wide: Vec<u16> = name.encode_utf16().chain(std::iter::once(0)).collect();
        let (created_tx, created_rx) = mpsc::channel::<()>();
        let (reply_tx, reply_rx) = mpsc::channel::<Vec<u8>>();
        let server_name = wide.clone();
        let app = thread::spawn(move || {
            let handle = unsafe {
                CreateNamedPipeW(
                    server_name.as_ptr(),
                    PIPE_ACCESS_DUPLEX,
                    PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT,
                    PIPE_UNLIMITED_INSTANCES,
                    65536,
                    65536,
                    0,
                    std::ptr::null_mut(),
                )
            };
            assert!(handle as isize != INVALID_HANDLE_VALUE);
            created_tx.send(()).unwrap();
            let ok = unsafe { ConnectNamedPipe(handle, std::ptr::null_mut()) };
            if ok == 0 {
                assert_eq!(unsafe { GetLastError() }, ERROR_PIPE_CONNECTED);
            }
            let mut server_file: File = unsafe { File::from_raw_handle(handle as _) };
            let body = read_app_frame(&mut server_file).expect("forwarded frame");
            reply_tx.send(body).unwrap();
            let reply = br#"{"v":1,"type":"probe","id":"job-1","payload":{"ok":true}}"#;
            server_file
                .write_all(&(reply.len() as u32).to_le_bytes())
                .unwrap();
            server_file.write_all(reply).unwrap();
            server_file.flush().unwrap();
            thread::sleep(Duration::from_millis(500));
        });

        created_rx
            .recv_timeout(Duration::from_secs(2))
            .expect("server pipe created");
        let client = OpenOptions::new()
            .read(true)
            .write(true)
            .open(&name)
            .expect("open test pipe");
        let dir = std::env::temp_dir().join(format!("zylra-host-wintest-{}", std::process::id()));
        let (shared, buffer) = test_shared_with_dir(dir.clone());
        let gen = adopt_connection(&shared, Pipe::Win(client)).expect("adopt connection");
        let body =
            br#"{"v":1,"type":"probe","id":"job-1","payload":{"url":"https://example.test"}}"#;
        let outcome = forward_to_app(&shared, body, gen, Instant::now() + Duration::from_secs(2));
        assert!(matches!(outcome, Ok(())), "forward must not time out");
        let seen = reply_rx
            .recv_timeout(Duration::from_secs(2))
            .expect("app receives the forwarded frame");
        assert_eq!(seen, body.to_vec());
        let deadline = Instant::now() + Duration::from_secs(2);
        loop {
            if browser_frames(&buffer)
                .iter()
                .any(|frame| frame["type"] == "probe" && frame["id"] == "job-1")
            {
                break;
            }
            assert!(
                Instant::now() < deadline,
                "app reply never reached the browser"
            );
            thread::sleep(Duration::from_millis(5));
        }
        app.join().unwrap();
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn hello_protocol_is_checked() {
        let hello = |protocol: Option<u64>| {
            let mut envelope = json!({ "v": 1, "type": "hello", "payload": {} });
            if let Some(version) = protocol {
                envelope["payload"]["protocol"] = json!(version);
            }
            envelope
        };
        assert!(check_hello_protocol(&hello(Some(1))).is_ok());
        assert!(check_hello_protocol(&hello(Some(2))).is_ok());
        assert!(check_hello_protocol(&hello(Some(0))).is_err());
        assert!(check_hello_protocol(&hello(Some(3))).is_err());
        assert!(check_hello_protocol(&hello(None)).is_err());
    }

    #[test]
    fn hello_self_answer_advertises_protocol_range_without_token() {
        let dir = std::env::temp_dir().join(format!("zylra-host-proto-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let token = "a".repeat(64);
        std::fs::write(dir.join(TOKEN_FILE), &token).unwrap();
        let (shared, buffer) = test_shared_with_dir(dir.clone());
        send_hello_without_app(&shared, Some("req-proto"), false);
        let frames = browser_frames(&buffer);
        assert_eq!(frames.len(), 1);
        assert_eq!(frames[0]["payload"]["protocol"]["min"], PROTOCOL_MIN);
        assert_eq!(frames[0]["payload"]["protocol"]["max"], PROTOCOL_MAX);
        assert_eq!(frames[0]["payload"]["protocol"]["min"], 1);
        assert_eq!(frames[0]["payload"]["protocol"]["max"], 2);
        assert!(frames[0]["payload"].get("token").is_none());
        assert!(!String::from_utf8_lossy(&buffer.lock().unwrap()).contains(&token));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn capture_and_enqueue_deadlines_are_twenty_seconds() {
        assert_eq!(deadline_for("capture"), Duration::from_secs(20));
        assert_eq!(deadline_for("enqueue"), Duration::from_secs(20));
    }

    #[test]
    fn passive_flag_only_reads_boolean_true() {
        assert!(!hello_is_passive(
            &json!({ "v": 1, "type": "hello", "payload": { "protocol": 1 } })
        ));
        assert!(!hello_is_passive(&json!({
            "v": 1,
            "type": "hello",
            "payload": { "protocol": 1, "passive": false }
        })));
        assert!(!hello_is_passive(&json!({
            "v": 1,
            "type": "hello",
            "payload": { "protocol": 1, "passive": "true" }
        })));
        assert!(!hello_is_passive(&json!({
            "v": 1,
            "type": "hello",
            "payload": { "protocol": 1, "passive": 1 }
        })));
        assert!(hello_is_passive(&json!({
            "v": 1,
            "type": "hello",
            "payload": { "protocol": 1, "passive": true }
        })));
    }

    #[test]
    fn passive_hello_offline_never_launches_or_leaks_token() {
        let dir = std::env::temp_dir().join(format!("zylra-host-passive-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let (shared, buffer) = test_shared_with_dir(dir.clone());
        let hello = json!({
            "v": 1,
            "type": "hello",
            "id": "passive-1",
            "payload": { "protocol": 1, "passive": true },
        });
        handle_hello_inline(&shared, hello, Some("passive-1".to_string()));
        let frames = browser_frames(&buffer);
        assert_eq!(frames.len(), 1);
        assert_eq!(frames[0]["type"], "hello");
        assert_eq!(frames[0]["id"], "passive-1");
        assert_eq!(frames[0]["payload"]["appRunning"], false);
        assert_eq!(frames[0]["payload"]["appStarting"], false);
        assert_eq!(frames[0]["payload"]["hostVersion"], HOST_VERSION);
        assert!(frames[0]["payload"].get("token").is_none());
        assert!(shared.last_launch.lock().unwrap().is_none());
        assert!(shared.launched_at.lock().unwrap().is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn new_connection_sends_authenticated_hello_before_job() {
        use std::os::unix::net::UnixListener;
        use std::sync::mpsc;

        let dir = std::env::temp_dir().join(format!("zylra-host-handshake-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let token = "a".repeat(64);
        std::fs::write(dir.join(TOKEN_FILE), &token).unwrap();
        let (shared, buffer) = test_shared_with_dir(dir.clone());

        // The app is down: a passive hello is answered by the host itself and
        // must not connect or launch it.
        let hello = json!({
            "v": 1,
            "type": "hello",
            "id": "passive-handshake",
            "payload": { "protocol": 1, "passive": true },
        });
        handle_hello_inline(&shared, hello, Some("passive-handshake".to_string()));
        let frames = browser_frames(&buffer);
        assert_eq!(frames.len(), 1);
        assert_eq!(frames[0]["type"], "hello");
        assert_eq!(frames[0]["id"], "passive-handshake");
        assert_eq!(frames[0]["payload"]["appRunning"], false);
        assert!(frames[0]["payload"].get("token").is_none());
        assert!(shared.writer.lock().unwrap().is_none());
        assert!(shared.last_launch.lock().unwrap().is_none());
        assert!(shared.launched_at.lock().unwrap().is_none());

        // The app starts and accepts one connection.
        let listener = UnixListener::bind(socket_path(&dir)).unwrap();
        let (seen_tx, seen_rx) = mpsc::channel::<Value>();
        let (hold_tx, hold_rx) = mpsc::channel::<()>();
        let app = thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            for _ in 0..2 {
                let body = read_app_frame(&mut stream).expect("frame from host");
                seen_tx
                    .send(serde_json::from_slice(&body).unwrap())
                    .unwrap();
            }
            let _ = hold_rx.recv();
        });

        let job = json!({
            "v": 1,
            "type": "enqueue",
            "id": "job-1",
            "payload": { "url": "https://example.test/file.bin" },
        });
        handle_job_frame(&shared, serde_json::to_vec(&job).unwrap());

        let first = seen_rx
            .recv_timeout(Duration::from_secs(2))
            .expect("the app receives the handshake");
        assert_eq!(first["v"], 1);
        assert_eq!(first["type"], "hello");
        assert_eq!(first["payload"]["token"], token);
        assert_eq!(first["payload"]["protocol"], PROTOCOL_MAX);
        assert_eq!(first["payload"]["protocol"], 2);

        let second = seen_rx
            .recv_timeout(Duration::from_secs(2))
            .expect("the app receives the job after the handshake");
        assert_eq!(second["v"], 1);
        assert_eq!(second["type"], "enqueue");
        assert_eq!(second["id"], "job-1");
        assert_eq!(second["payload"]["url"], "https://example.test/file.bin");

        // The browser only got the passive self-answer; the internal handshake
        // never surfaces and the token never leaks to it.
        let frames = browser_frames(&buffer);
        assert_eq!(frames.len(), 1);
        assert_eq!(frames[0]["id"], "passive-handshake");
        let raw_browser = buffer.lock().unwrap().clone();
        assert!(!String::from_utf8_lossy(&raw_browser).contains(&token));

        let _ = hold_tx.send(());
        app.join().unwrap();
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn internal_host_hello_reply_is_not_delivered_to_browser() {
        let (shared, buffer) = test_shared();
        let id = format!("{INTERNAL_FRAME_ID_PREFIX}hello_1");
        let reply = json!({
            "v": 1,
            "type": "hello",
            "id": id,
            "payload": { "appVersion": "1.0.0", "appRunning": true },
        });
        handle_app_frame(&shared, serde_json::to_vec(&reply).unwrap());
        assert!(browser_frames(&buffer).is_empty());
    }

    #[test]
    fn authenticated_state_is_bound_to_connection_generation() {
        let (shared, _buffer) = test_shared();
        mark_authenticated(&shared, 1);
        assert!(is_authenticated(&shared, 1));
        assert!(!is_authenticated(&shared, 2));
    }

    #[cfg(unix)]
    #[test]
    fn extension_hello_authenticates_connection_for_following_job() {
        use std::os::unix::net::UnixListener;
        use std::sync::mpsc;

        let dir = std::env::temp_dir().join(format!("zylra-host-ext-hello-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let token = "b".repeat(64);
        std::fs::write(dir.join(TOKEN_FILE), &token).unwrap();
        let (shared, buffer) = test_shared_with_dir(dir.clone());

        let listener = UnixListener::bind(socket_path(&dir)).unwrap();
        let (seen_tx, seen_rx) = mpsc::channel::<Value>();
        let (hold_tx, hold_rx) = mpsc::channel::<()>();
        let app = thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            for _ in 0..2 {
                let body = read_app_frame(&mut stream).expect("frame from host");
                seen_tx
                    .send(serde_json::from_slice(&body).unwrap())
                    .unwrap();
            }
            let _ = hold_rx.recv();
        });

        let hello = json!({
            "v": 1,
            "type": "hello",
            "id": "ext-hello",
            "payload": { "protocol": 2 },
        });
        handle_hello_inline(&shared, hello, Some("ext-hello".to_string()));

        let first = seen_rx
            .recv_timeout(Duration::from_secs(2))
            .expect("the extension hello is forwarded");
        assert_eq!(first["type"], "hello");
        assert_eq!(first["id"], "ext-hello");
        assert_eq!(first["payload"]["token"], token);
        assert_eq!(first["payload"]["protocol"], 2);

        let job = json!({
            "v": 1,
            "type": "enqueue",
            "id": "job-after-hello",
            "payload": { "url": "https://example.test/second.bin" },
        });
        handle_job_frame(&shared, serde_json::to_vec(&job).unwrap());

        let second = seen_rx
            .recv_timeout(Duration::from_secs(2))
            .expect("the job is forwarded without a second handshake");
        assert_eq!(second["type"], "enqueue");
        assert_eq!(second["id"], "job-after-hello");
        assert!(browser_frames(&buffer).is_empty());
        assert!(!String::from_utf8_lossy(&buffer.lock().unwrap()).contains(&token));

        let _ = hold_tx.send(());
        app.join().unwrap();
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn job_without_token_fails_and_never_writes_to_app() {
        use std::os::unix::net::UnixListener;

        let dir = std::env::temp_dir().join(format!("zylra-host-no-token-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let (shared, buffer) = test_shared_with_dir(dir.clone());
        let listener = UnixListener::bind(socket_path(&dir)).unwrap();

        let job = json!({
            "v": 1,
            "type": "enqueue",
            "id": "job-no-token",
            "payload": { "url": "https://example.test/file.bin" },
        });
        handle_job_frame(&shared, serde_json::to_vec(&job).unwrap());

        let frames = browser_frames(&buffer);
        assert_eq!(frames.len(), 1);
        assert_eq!(frames[0]["type"], "error");
        assert_eq!(frames[0]["id"], "job-no-token");
        assert_eq!(frames[0]["payload"]["code"], "APP_UNAVAILABLE");
        assert_eq!(
            frames[0]["payload"]["message"],
            "the extension token is missing"
        );

        listener.set_nonblocking(true).unwrap();
        match listener.accept() {
            Ok((mut stream, _)) => {
                stream.set_nonblocking(true).unwrap();
                let mut byte = [0u8; 1];
                let outcome = io::Read::read(&mut stream, &mut byte);
                assert!(matches!(
                    outcome,
                    Err(ref error) if error.kind() == io::ErrorKind::WouldBlock
                ));
            }
            Err(error) => assert_eq!(error.kind(), io::ErrorKind::WouldBlock),
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}
