//! Stub Zylra desktop app for the Windows/Wine control-plane harness (dev-only).
//! Zero dependencies: talks to kernel32 directly so it cross-compiles with
//! `rustc --target x86_64-pc-windows-gnu`.

use std::env;
use std::fs::OpenOptions;
use std::io::Write;
use std::slice;
use std::thread;
use std::time::Duration;

type Handle = *mut core::ffi::c_void;

const PIPE_ACCESS_DUPLEX: u32 = 0x0000_0003;
const PIPE_TYPE_BYTE: u32 = 0x0000_0000;
const PIPE_READMODE_BYTE: u32 = 0x0000_0000;
const PIPE_WAIT: u32 = 0x0000_0000;
const PIPE_UNLIMITED_INSTANCES: u32 = 255;
const INVALID_HANDLE_VALUE: isize = -1;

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
    fn DisconnectNamedPipe(handle: Handle) -> i32;
    fn ReadFile(
        handle: Handle,
        buffer: *mut u8,
        to_read: u32,
        read: *mut u32,
        overlapped: *mut core::ffi::c_void,
    ) -> i32;
    fn WriteFile(
        handle: Handle,
        buffer: *const u8,
        to_write: u32,
        written: *mut u32,
        overlapped: *mut core::ffi::c_void,
    ) -> i32;
    fn CloseHandle(handle: Handle) -> i32;
    fn Sleep(ms: u32);
}

fn fnv1a(bytes: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in bytes {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

fn pipe_name() -> Vec<u16> {
    let appdata = env::var("APPDATA").unwrap_or_default();
    let dir = format!("{}\\app.zylra.desktop", appdata);
    let name = format!("\\\\.\\pipe\\zylra-ipc-{:016x}", fnv1a(dir.to_lowercase().as_bytes()));
    let mut wide: Vec<u16> = name.encode_utf16().collect();
    wide.push(0);
    wide
}

fn log_line(text: &str) {
    if let Ok(path) = env::var("ZYLRA_STUB_LOG") {
        if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(path) {
            let _ = writeln!(file, "{}", text);
        }
    }
}

fn read_exact(handle: Handle, buffer: &mut [u8]) -> bool {
    let mut offset = 0usize;
    while offset < buffer.len() {
        let mut read = 0u32;
        let ok = unsafe {
            ReadFile(
                handle,
                buffer[offset..].as_mut_ptr(),
                (buffer.len() - offset) as u32,
                &mut read,
                core::ptr::null_mut(),
            )
        };
        if ok == 0 || read == 0 {
            return false;
        }
        offset += read as usize;
    }
    true
}

fn write_all(handle: Handle, buffer: &[u8]) -> bool {
    let mut offset = 0usize;
    while offset < buffer.len() {
        let mut written = 0u32;
        let ok = unsafe {
            WriteFile(
                handle,
                buffer[offset..].as_ptr(),
                (buffer.len() - offset) as u32,
                &mut written,
                core::ptr::null_mut(),
            )
        };
        if ok == 0 || written == 0 {
            return false;
        }
        offset += written as usize;
    }
    true
}

fn extract_string(body: &str, key: &str) -> String {
    let needle = format!("\"{}\":\"", key);
    body.find(&needle)
        .map(|at| {
            let rest = &body[at + needle.len()..];
            rest.split('"').next().unwrap_or("").to_string()
        })
        .unwrap_or_default()
}

fn reply_for(kind: &str, id: &str, token: &str) -> String {
    let payload = match kind {
        "hello" => format!(
            "{{\"appVersion\":\"0.5.4\",\"protocol\":{{\"min\":1,\"max\":1}},\"appRunning\":true,\"hostVersion\":\"\",\"seenToken\":\"{}\"}}",
            token
        ),
        "enqueue" => "{\"jobId\":1,\"duplicate\":false}".to_string(),
        "probe" => "{\"url\":\"\",\"engine\":\"idm\",\"title\":\"stub\",\"extractor\":\"stub\",\"thumbnail\":\"\",\"duration\":\"\",\"formats\":[]}".to_string(),
        "listJobs" => "{\"jobs\":[]}".to_string(),
        _ => "{}".to_string(),
    };
    if id.is_empty() {
        format!("{{\"v\":1,\"type\":\"{}\",\"payload\":{}}}", kind, payload)
    } else {
        format!(
            "{{\"v\":1,\"type\":\"{}\",\"id\":\"{}\",\"payload\":{}}}",
            kind, id, payload
        )
    }
}

fn serve(handle: usize, mode: String, close_after: usize) {
    let handle = handle as Handle;
    if mode == "hung" {
        let mut buffer = [0u8; 4096];
        while read_exact(handle, &mut buffer) {}
        unsafe {
            DisconnectNamedPipe(handle);
            CloseHandle(handle);
        }
        return;
    }
    let mut count = 0usize;
    loop {
        let mut header = [0u8; 4];
        if !read_exact(handle, &mut header) {
            break;
        }
        let length = u32::from_le_bytes(header) as usize;
        if length == 0 || length > 16 * 1024 * 1024 {
            break;
        }
        let mut body = vec![0u8; length];
        if !read_exact(handle, &mut body) {
            break;
        }
        let text = String::from_utf8_lossy(&body).into_owned();
        let kind = extract_string(&text, "type");
        let id = extract_string(&text, "id");
        let token = extract_string(&text, "token");
        log_line(&format!("frame {} token={}", kind, token));
        let reply = reply_for(&kind, &id, &token);
        let bytes = reply.as_bytes();
        if !write_all(handle, &(bytes.len() as u32).to_le_bytes()) {
            break;
        }
        if !write_all(handle, bytes) {
            break;
        }
        count += 1;
        if mode == "close_after_first" && count >= close_after {
            break;
        }
    }
    unsafe {
        DisconnectNamedPipe(handle);
        CloseHandle(handle);
    }
}

fn main() {
    let mode = env::var("ZYLRA_STUB_MODE").unwrap_or_else(|_| "normal".to_string());
    let delay: u64 = env::var("ZYLRA_STUB_DELAY_MS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(0);
    let close_after: usize = env::var("ZYLRA_STUB_CLOSE_AFTER")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(1);
    if delay > 0 {
        thread::sleep(Duration::from_millis(delay));
    }
    let name = pipe_name();
    let _ = slice::from_ref(&name);
    log_line(&format!("listening mode={}", mode));
    loop {
        let handle = unsafe {
            CreateNamedPipeW(
                name.as_ptr(),
                PIPE_ACCESS_DUPLEX,
                PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT,
                PIPE_UNLIMITED_INSTANCES,
                65536,
                65536,
                0,
                core::ptr::null_mut(),
            )
        };
        if handle as isize == INVALID_HANDLE_VALUE || handle.is_null() {
            log_line("CreateNamedPipeW failed");
            thread::sleep(Duration::from_millis(50));
            continue;
        }
        let connected = unsafe { ConnectNamedPipe(handle, core::ptr::null_mut()) };
        if connected == 0 {
            unsafe {
                CloseHandle(handle);
            }
            continue;
        }
        let mode = mode.clone();
        let handle_addr = handle as usize;
        thread::spawn(move || serve(handle_addr, mode, close_after));
        unsafe {
            Sleep(0);
        }
    }
}
