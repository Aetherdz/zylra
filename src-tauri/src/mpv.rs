//! External `mpv` playback backend.
//!
//! Video opens in mpv's own OS window and audio plays headlessly while the
//! Zylra modal stays mounted as a lightweight controller. Nothing is decoded
//! inside the WebView in this mode, so playback does not compete with the UI
//! renderer for memory or GPU resources. mpv is driven over its newline
//! delimited JSON IPC channel (Unix domain socket or Windows named pipe).

use std::collections::hash_map::DefaultHasher;
use std::collections::{HashMap, VecDeque};
use std::ffi::{OsStr, OsString};
use std::fs;
use std::hash::{Hash, Hasher};
use std::io::{self, BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ExitStatus, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use serde_json::{json, Value};
use tauri::AppHandle;

use crate::models::{
    MediaSourceRef, MpvControlAction, MpvExitInfo, MpvExitReason, MpvSessionState,
    MpvSessionStatus, MpvStartOptions, MpvStatus, PlaybackBackend,
};

/// How long mpv has to expose its IPC endpoint after spawn.
const IPC_CONNECT_TIMEOUT: Duration = Duration::from_secs(6);
/// Minimum mpv release that understands every option passed in `build_args`.
/// Below this the playback flags are not guaranteed and mpv exits early.
const MIN_MPV_VERSION: (u64, u64, u64) = (0, 34, 0);
/// A control command must be acknowledged by mpv within this window.
const COMMAND_REPLY_TIMEOUT: Duration = Duration::from_secs(5);
/// Interval for checking pending command acknowledgements.
const WATCHDOG_INTERVAL: Duration = Duration::from_millis(200);
/// Position-only updates are emitted at most this often while playing.
const STATE_EMIT_INTERVAL: Duration = Duration::from_millis(200);
/// Shortest/longest accepted playback session id used as IPC endpoint salt.
const SESSION_ID_MIN: usize = 8;
const SESSION_ID_MAX: usize = 64;
/// Bound on remembered early-stop requests for starts that have not reached
/// the manager yet. Prevents unbounded growth from arbitrary stop calls.
const CANCELLED_START_LIMIT: usize = 32;
/// Upper bound for a single IPC event line; mpv JSON events are normally tiny.
const MAX_IPC_LINE_BYTES: usize = 1024 * 1024;

/// Properties observed after connecting. Ids are stable within a session.
const OBSERVED_PROPERTIES: [(u64, &str); 10] = [
    (1, "time-pos"),
    (2, "duration"),
    (3, "pause"),
    (4, "volume"),
    (5, "mute"),
    (6, "speed"),
    (7, "fullscreen"),
    (8, "eof-reached"),
    (9, "paused-for-cache"),
    (10, "path"),
];

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Event delivery boundary so session logic can be tested without a Tauri runtime.
pub trait EventSink: Send + Sync {
    fn emit_state(&self, state: &MpvSessionState);
    fn emit_exit(&self, info: &MpvExitInfo);
}

struct TauriSink {
    app: AppHandle,
}

impl EventSink for TauriSink {
    fn emit_state(&self, state: &MpvSessionState) {
        crate::emit::emit_main(&self.app, "mpv-state", state.clone());
    }

    fn emit_exit(&self, info: &MpvExitInfo) {
        crate::emit::emit_main(&self.app, "mpv-exit", info.clone());
    }
}

/// Resolves mpv together with the version observed during the same probe so a
/// supported check costs one `mpv --version` call. Snap and Flatpak copies are
/// skipped for PATH lookups because their private `/tmp` hides the IPC socket.
/// mpv is located without accepting a frontend-supplied path: explicit
/// override first, then managed `<app-data>/bin/mpv`, then `PATH`.
fn discover_mpv(app_data_dir: &Path) -> Option<(PathBuf, String)> {
    if let Some(configured) = std::env::var_os("ZYLRA_MPV_PATH") {
        if let Some(candidate) = supported_mpv_candidate(&PathBuf::from(configured)) {
            return Some(candidate);
        }
    }
    if let Some(candidate) = crate::ytdlp::resolve_tool(app_data_dir, "mpv")
        .filter(|resolved| !is_isolated_package_path(resolved))
        .and_then(|resolved| supported_mpv_candidate(&resolved))
    {
        return Some(candidate);
    }
    #[cfg(target_os = "linux")]
    {
        for candidate in ["/usr/bin/mpv", "/usr/local/bin/mpv"] {
            if let Some(path) = supported_mpv_candidate(Path::new(candidate)) {
                return Some(path);
            }
        }
    }
    #[cfg(target_os = "macos")]
    {
        for candidate in [
            "/opt/homebrew/bin/mpv",
            "/usr/local/bin/mpv",
            "/opt/local/bin/mpv",
            "/Applications/mpv.app/Contents/MacOS/mpv",
        ] {
            if let Some(path) = supported_mpv_candidate(Path::new(candidate)) {
                return Some(path);
            }
        }
    }
    #[cfg(windows)]
    {
        let mut candidates: Vec<PathBuf> = Vec::new();
        for variable in [
            "ProgramFiles",
            "ProgramFiles(x86)",
            "ProgramData",
            "LOCALAPPDATA",
        ] {
            if let Some(base) = std::env::var_os(variable) {
                candidates.push(PathBuf::from(&base).join("mpv").join("mpv.exe"));
                candidates.push(PathBuf::from(&base).join("mpv").join("bin").join("mpv.exe"));
            }
        }
        if let Some(profile) = std::env::var_os("USERPROFILE") {
            candidates.push(
                PathBuf::from(profile)
                    .join("scoop")
                    .join("apps")
                    .join("mpv")
                    .join("current")
                    .join("mpv.exe"),
            );
        }
        for candidate in candidates {
            if let Some(path) = supported_mpv_candidate(&candidate) {
                return Some(path);
            }
        }
    }
    None
}

/// Returns true when `pid` names a process that still exists. `kill(pid, 0)`
/// only checks existence: success or EPERM (owned by another user) both mean
/// alive, while ESRCH means no such process.
#[cfg(unix)]
fn endpoint_pid_is_alive(pid: u32) -> bool {
    if pid == 0 || pid > i32::MAX as u32 {
        return false;
    }
    let result = unsafe { libc::kill(pid as libc::pid_t, 0) };
    if result == 0 {
        return true;
    }
    std::io::Error::last_os_error().raw_os_error() == Some(libc::EPERM)
}

/// Removes socket directories left behind by crashed or killed instances.
/// Only directories owned by the current user and matching our prefix are
/// touched; live processes (and the current process) are skipped.
#[cfg(unix)]
pub fn cleanup_stale_endpoints() {
    use std::os::unix::fs::MetadataExt;
    let current_pid = std::process::id();
    let euid = unsafe { libc::geteuid() };
    let mut roots = vec![std::env::temp_dir()];
    let tmp = PathBuf::from("/tmp");
    if !roots.contains(&tmp) {
        roots.push(tmp);
    }
    for root in roots {
        let Ok(entries) = fs::read_dir(&root) else {
            continue;
        };
        for entry in entries.flatten() {
            let name = entry.file_name();
            let name = name.to_string_lossy();
            let Some(rest) = name.strip_prefix("zylra-mpv-") else {
                continue;
            };
            let pid: u32 = rest
                .split('-')
                .next()
                .and_then(|part| part.parse().ok())
                .unwrap_or(0);
            if pid == current_pid {
                continue;
            }
            let Ok(metadata) = entry.metadata() else {
                continue;
            };
            if !metadata.is_dir() || metadata.uid() != euid {
                continue;
            }
            let stale = if pid > 0 {
                !endpoint_pid_is_alive(pid)
            } else {
                // `create_endpoint` always encodes the pid; remove anything
                // else matching our prefix only after it has aged out.
                metadata
                    .modified()
                    .ok()
                    .and_then(|modified| modified.elapsed().ok())
                    .is_some_and(|age| age >= Duration::from_secs(300))
            };
            if stale {
                let _ = fs::remove_dir_all(entry.path());
            }
        }
    }
}

#[cfg(not(unix))]
pub fn cleanup_stale_endpoints() {}

/// Picks the playback engine for a prepared media item.
///
/// `None`/`"auto"` prefers mpv when it is installed and otherwise falls back
/// to the built-in HTML5 player. `force_html5` (used by the modal fallback)
/// always selects HTML5, even if mpv was explicitly requested.
pub fn choose_backend(
    requested: Option<&str>,
    force_html5: bool,
    mpv_available: bool,
) -> Result<PlaybackBackend, String> {
    match requested {
        None | Some("auto") | Some("html5") | Some("mpv") => {}
        Some(other) => {
            return Err(format!(
                "player.backend_invalid: unknown playback backend {other}"
            ))
        }
    }
    if force_html5 || requested == Some("html5") {
        return Ok(PlaybackBackend::Html5);
    }
    if requested == Some("mpv") && !mpv_available {
        return Err(
            "player.mpv_unavailable: mpv 0.34.0 or newer is not installed on this computer"
                .to_string(),
        );
    }
    Ok(if mpv_available {
        PlaybackBackend::Mpv
    } else {
        PlaybackBackend::Html5
    })
}

fn is_executable_file(path: &Path) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        path.metadata()
            .map(|meta| meta.is_file() && meta.permissions().mode() & 0o111 != 0)
            .unwrap_or(false)
    }
    #[cfg(not(unix))]
    {
        path.is_file()
    }
}

fn parse_mpv_version_line(line: &str) -> Option<String> {
    let mut parts = line.split_whitespace();
    match (parts.next(), parts.next()) {
        (Some("mpv"), Some(version)) => Some(version.to_string()),
        _ => None,
    }
}

fn mpv_version(path: &Path) -> Option<String> {
    let line = crate::ytdlp::version_of(path, &["--version"])?;
    parse_mpv_version_line(&line)
}

/// Parses the numeric `major.minor.patch` prefix of an mpv version string
/// (accepts a leading `v` and trailing build metadata such as `-g1234`).
fn parse_mpv_version(value: &str) -> Option<(u64, u64, u64)> {
    let trimmed = value.trim();
    let trimmed = trimmed
        .strip_prefix("mpv")
        .map(str::trim)
        .unwrap_or(trimmed);
    let trimmed = trimmed.strip_prefix('v').unwrap_or(trimmed);
    let mut parts = trimmed
        .split(|ch: char| !ch.is_ascii_digit())
        .filter(|part| !part.is_empty());
    let major = parts.next()?.parse().ok()?;
    let minor = parts.next()?.parse().ok()?;
    let patch = parts.next().and_then(|part| part.parse().ok()).unwrap_or(0);
    Some((major, minor, patch))
}

fn mpv_version_supported(version: &str) -> bool {
    parse_mpv_version(version).is_some_and(|parsed| parsed >= MIN_MPV_VERSION)
}

/// Snap and Flatpak launchers run in a private mount namespace with their own
/// `/tmp`, so an mpv socket created by Zylra is unreachable from them.
fn is_isolated_package_path(path: &Path) -> bool {
    if !cfg!(target_os = "linux") {
        return false;
    }
    let text = path.to_string_lossy();
    text.starts_with("/snap/")
        || text.starts_with("/var/lib/flatpak/")
        || text.contains("/.local/share/flatpak/")
}

fn supported_mpv_candidate(candidate: &Path) -> Option<(PathBuf, String)> {
    if !is_executable_file(candidate) {
        return None;
    }
    let version = mpv_version(candidate)?;
    if mpv_version_supported(&version) {
        Some((candidate.to_path_buf(), version))
    } else {
        None
    }
}

fn validate_session_id(session_id: &str) -> Result<(), String> {
    let length_ok = (SESSION_ID_MIN..=SESSION_ID_MAX).contains(&session_id.len());
    let chars_ok = session_id
        .bytes()
        .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-');
    if length_ok && chars_ok {
        Ok(())
    } else {
        Err("player.mpv_failed: invalid playback session id".to_string())
    }
}

/// Caps untrusted start options to safe ranges.
fn sanitize_options(options: &MpvStartOptions) -> MpvStartOptions {
    MpvStartOptions {
        start_seconds: if options.start_seconds.is_finite() {
            options.start_seconds.clamp(0.0, 86_400.0)
        } else {
            0.0
        },
        volume: if options.volume.is_finite() {
            options.volume.clamp(0.0, 100.0)
        } else {
            100.0
        },
        muted: options.muted,
        speed: if options.speed.is_finite() {
            options.speed.clamp(0.25, 4.0)
        } else {
            1.0
        },
        loop_playback: options.loop_playback,
    }
}

#[derive(Debug, Clone)]
struct SessionCore {
    state: MpvSessionState,
    loaded: bool,
    paused: bool,
    eof_reached: bool,
    cache_paused: bool,
}

#[derive(Debug, Default, Clone, Copy)]
struct EventOutcome {
    changed: bool,
    force: bool,
}

#[derive(Debug, Default)]
struct ControlOutcome {
    commands: Vec<Value>,
    changed: bool,
    force: bool,
}

impl SessionCore {
    fn new(
        session_id: String,
        source: MediaSourceRef,
        is_audio: bool,
        options: &MpvStartOptions,
    ) -> Self {
        let options = sanitize_options(options);
        Self {
            state: MpvSessionState {
                session_id,
                source,
                is_audio,
                has_window: !is_audio,
                status: MpvSessionStatus::Starting,
                position: options.start_seconds,
                duration: 0.0,
                volume: options.volume,
                muted: options.muted,
                speed: options.speed,
                loop_playback: options.loop_playback,
                fullscreen: false,
                buffering: false,
                error: None,
            },
            loaded: false,
            paused: false,
            eof_reached: false,
            cache_paused: false,
        }
    }

    fn recompute(&mut self) {
        if self.state.status == MpvSessionStatus::Error {
            self.state.buffering = false;
            return;
        }
        if self.eof_reached && !self.state.loop_playback {
            self.state.status = MpvSessionStatus::Ended;
            self.state.buffering = false;
        } else if !self.loaded {
            self.state.status = MpvSessionStatus::Starting;
            self.state.buffering = false;
        } else if self.paused {
            self.state.status = MpvSessionStatus::Paused;
            self.state.buffering = false;
        } else {
            self.state.status = MpvSessionStatus::Playing;
            self.state.buffering = self.cache_paused;
        }
    }

    fn fail(&mut self, error: String) {
        self.state.status = MpvSessionStatus::Error;
        self.state.error = Some(error);
        self.state.buffering = false;
    }

    fn apply_event(&mut self, value: &Value) -> EventOutcome {
        let Some(event) = value.get("event").and_then(Value::as_str) else {
            return EventOutcome::default();
        };
        match event {
            "property-change" => self.apply_property_change(value),
            "file-loaded" => {
                self.loaded = true;
                self.eof_reached = false;
                self.recompute();
                EventOutcome {
                    changed: true,
                    force: true,
                }
            }
            "start-file" => {
                if self.state.loop_playback {
                    self.eof_reached = false;
                }
                self.recompute();
                EventOutcome {
                    changed: true,
                    force: true,
                }
            }
            "end-file" => self.apply_end_file(value),
            _ => EventOutcome::default(),
        }
    }

    fn apply_property_change(&mut self, value: &Value) -> EventOutcome {
        let name = value
            .get("name")
            .and_then(Value::as_str)
            .map(str::to_string)
            .or_else(|| {
                value
                    .get("id")
                    .and_then(Value::as_u64)
                    .and_then(property_name)
                    .map(str::to_string)
            });
        let data = value.get("data");
        match name.as_deref() {
            Some("time-pos") => {
                let Some(seconds) = data.and_then(Value::as_f64).filter(|v| v.is_finite()) else {
                    return EventOutcome::default();
                };
                let seconds = seconds.max(0.0);
                let changed = (self.state.position - seconds).abs() > 1e-3;
                self.state.position = seconds;
                if !self.loaded {
                    self.loaded = true;
                    self.recompute();
                    return EventOutcome {
                        changed: true,
                        force: true,
                    };
                }
                EventOutcome {
                    changed,
                    force: false,
                }
            }
            Some("duration") => {
                let Some(seconds) = data.and_then(Value::as_f64).filter(|v| v.is_finite()) else {
                    return EventOutcome::default();
                };
                if seconds <= 0.0 {
                    return EventOutcome::default();
                }
                let changed = (self.state.duration - seconds).abs() > 1e-3 || !self.loaded;
                self.state.duration = seconds;
                self.loaded = true;
                self.recompute();
                EventOutcome {
                    changed,
                    force: changed,
                }
            }
            Some("pause") => {
                let Some(paused) = data.and_then(Value::as_bool) else {
                    return EventOutcome::default();
                };
                let before_status = self.state.status;
                let before_buffering = self.state.buffering;
                self.paused = paused;
                self.recompute();
                let changed =
                    before_status != self.state.status || before_buffering != self.state.buffering;
                EventOutcome {
                    changed,
                    force: true,
                }
            }
            Some("volume") => {
                let Some(volume) = data.and_then(Value::as_f64).filter(|v| v.is_finite()) else {
                    return EventOutcome::default();
                };
                let volume = volume.clamp(0.0, 100.0);
                let changed = (self.state.volume - volume).abs() > 0.01;
                self.state.volume = volume;
                EventOutcome {
                    changed,
                    force: true,
                }
            }
            Some("mute") => {
                let Some(muted) = data.and_then(Value::as_bool) else {
                    return EventOutcome::default();
                };
                let changed = self.state.muted != muted;
                self.state.muted = muted;
                EventOutcome {
                    changed,
                    force: true,
                }
            }
            Some("speed") => {
                let Some(speed) = data.and_then(Value::as_f64).filter(|v| v.is_finite()) else {
                    return EventOutcome::default();
                };
                let speed = speed.clamp(0.25, 4.0);
                let changed = (self.state.speed - speed).abs() > 1e-3;
                self.state.speed = speed;
                EventOutcome {
                    changed,
                    force: true,
                }
            }
            Some("fullscreen") => {
                let Some(fullscreen) = data.and_then(Value::as_bool) else {
                    return EventOutcome::default();
                };
                let next = fullscreen && !self.state.is_audio;
                let changed = self.state.fullscreen != next;
                self.state.fullscreen = next;
                EventOutcome {
                    changed,
                    force: true,
                }
            }
            Some("eof-reached") => {
                let Some(eof_reached) = data.and_then(Value::as_bool) else {
                    return EventOutcome::default();
                };
                let before_status = self.state.status;
                self.eof_reached = eof_reached;
                self.recompute();
                let changed = before_status != self.state.status;
                EventOutcome {
                    changed,
                    force: true,
                }
            }
            Some("paused-for-cache") => {
                let Some(cache_paused) = data.and_then(Value::as_bool) else {
                    return EventOutcome::default();
                };
                let before = self.state.buffering;
                self.cache_paused = cache_paused;
                self.recompute();
                let changed = before != self.state.buffering;
                EventOutcome {
                    changed,
                    force: true,
                }
            }
            Some("path") => {
                let loaded = data
                    .and_then(Value::as_str)
                    .is_some_and(|path| !path.trim().is_empty());
                if loaded && !self.loaded {
                    self.loaded = true;
                    self.recompute();
                    return EventOutcome {
                        changed: true,
                        force: true,
                    };
                }
                EventOutcome::default()
            }
            _ => EventOutcome::default(),
        }
    }

    fn apply_end_file(&mut self, value: &Value) -> EventOutcome {
        let reason = value
            .get("reason")
            .and_then(Value::as_str)
            .unwrap_or_default();
        match reason {
            "error" => {
                // mpv reports end-file failures in `file_error`; `error` is
                // only present on command replies.
                let detail = value
                    .get("file_error")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|detail| !detail.is_empty())
                    .unwrap_or("playback error");
                self.fail(format!("player.mpv_failed: {detail}"));
                EventOutcome {
                    changed: true,
                    force: true,
                }
            }
            "eof" => {
                if !self.state.loop_playback {
                    self.eof_reached = true;
                }
                self.loaded = true;
                self.recompute();
                EventOutcome {
                    changed: true,
                    force: true,
                }
            }
            _ => EventOutcome::default(),
        }
    }

    fn apply_control(&mut self, action: &MpvControlAction) -> ControlOutcome {
        match action {
            // State-changing properties below are only updated from mpv's
            // `property-change` events. Updating them here would surface a
            // value mpv may have rejected; controls only send the command.
            MpvControlAction::SetPaused { paused } => ControlOutcome {
                commands: vec![json!({"command": ["set_property", "pause", paused]})],
                changed: false,
                force: false,
            },
            MpvControlAction::Seek { seconds } => {
                let mut target = if seconds.is_finite() {
                    seconds.max(0.0)
                } else {
                    0.0
                };
                if self.state.duration > 0.0 && target > self.state.duration {
                    target = self.state.duration;
                }
                self.state.position = target;
                ControlOutcome {
                    commands: vec![json!({"command": ["seek", target, "absolute"]})],
                    changed: true,
                    force: true,
                }
            }
            MpvControlAction::SetVolume { volume } => {
                let volume = if volume.is_finite() {
                    volume.clamp(0.0, 100.0)
                } else {
                    self.state.volume
                };
                ControlOutcome {
                    commands: vec![json!({"command": ["set_property", "volume", volume]})],
                    changed: false,
                    force: false,
                }
            }
            MpvControlAction::SetMuted { muted } => ControlOutcome {
                commands: vec![json!({"command": ["set_property", "mute", muted]})],
                changed: false,
                force: false,
            },
            MpvControlAction::SetSpeed { speed } => {
                let speed = if speed.is_finite() {
                    speed.clamp(0.25, 4.0)
                } else {
                    self.state.speed
                };
                ControlOutcome {
                    commands: vec![json!({"command": ["set_property", "speed", speed]})],
                    changed: false,
                    force: false,
                }
            }
            MpvControlAction::SetLoop { loop_playback } => {
                self.state.loop_playback = *loop_playback;
                self.recompute();
                ControlOutcome {
                    commands: vec![json!({
                        "command": [
                            "set_property",
                            "loop-file",
                            if *loop_playback { "inf" } else { "no" }
                        ]
                    })],
                    changed: true,
                    force: true,
                }
            }
            MpvControlAction::SetFullscreen { fullscreen } => {
                if !self.state.has_window {
                    return ControlOutcome::default();
                }
                ControlOutcome {
                    commands: vec![json!({
                        "command": ["set_property", "fullscreen", fullscreen]
                    })],
                    changed: false,
                    force: false,
                }
            }
            MpvControlAction::Replay {} => {
                if self.state.status == MpvSessionStatus::Error {
                    return ControlOutcome::default();
                }
                self.loaded = true;
                self.paused = false;
                self.eof_reached = false;
                self.state.position = 0.0;
                self.state.error = None;
                self.recompute();
                ControlOutcome {
                    commands: vec![
                        json!({"command": ["seek", 0, "absolute"]}),
                        json!({"command": ["set_property", "pause", false]}),
                    ],
                    changed: true,
                    force: true,
                }
            }
            MpvControlAction::ShowWindow {} => {
                if !self.state.has_window {
                    return ControlOutcome::default();
                }
                ControlOutcome {
                    commands: vec![
                        json!({"command": ["set_property", "window-minimized", false]}),
                        json!({"command": ["set_property", "force-window", "yes"]}),
                    ],
                    changed: false,
                    force: false,
                }
            }
        }
    }
}

fn property_name(id: u64) -> Option<&'static str> {
    OBSERVED_PROPERTIES
        .iter()
        .find(|(value, _)| *value == id)
        .map(|(_, name)| *name)
}

struct PendingCommand {
    label: String,
    sent_at: Instant,
}

struct SessionInner {
    core: SessionCore,
    finished: bool,
    last_emit: Instant,
    next_request_id: u64,
    pending_commands: HashMap<u64, PendingCommand>,
}

struct MpvSession {
    session_id: String,
    sink: Arc<dyn EventSink>,
    child: Mutex<Child>,
    #[cfg(windows)]
    job: Option<windows_job::JobObject>,
    control_tx: Mutex<Option<mpsc::Sender<String>>>,
    inner: Mutex<SessionInner>,
    exited: AtomicBool,
    stop_requested: AtomicBool,
    endpoint_dir: Option<PathBuf>,
}

fn command_label(value: &Value) -> String {
    let Some(parts) = value.get("command").and_then(Value::as_array) else {
        return "command".to_string();
    };
    let label = parts
        .iter()
        .take(2)
        .map(|part| match part {
            Value::String(text) => text.clone(),
            other => other.to_string(),
        })
        .collect::<Vec<_>>()
        .join(" ");
    if label.is_empty() {
        "command".to_string()
    } else {
        label.chars().take(80).collect()
    }
}

impl MpvSession {
    fn snapshot(&self) -> MpvSessionState {
        lock(&self.inner).core.state.clone()
    }

    /// Commands issued while the IPC endpoint is still connecting wait in the
    /// writer queue. Their reply window starts only once the channel is ready,
    /// otherwise a slow mpv start could trip the watchdog before the command
    /// is even written.
    fn restart_pending_command_clock(&self) {
        let now = Instant::now();
        let mut inner = lock(&self.inner);
        for command in inner.pending_commands.values_mut() {
            command.sent_at = now;
        }
    }

    fn send_command(&self, mut value: Value) {
        let line = {
            let mut inner = lock(&self.inner);
            if inner.finished {
                return;
            }
            inner.next_request_id = inner.next_request_id.wrapping_add(1).max(1);
            let request_id = inner.next_request_id;
            let label = command_label(&value);
            inner.pending_commands.insert(
                request_id,
                PendingCommand {
                    label,
                    sent_at: Instant::now(),
                },
            );
            let Some(object) = value.as_object_mut() else {
                return;
            };
            object.insert("request_id".to_string(), json!(request_id));
            let Ok(line) = serde_json::to_string(&value) else {
                inner.pending_commands.remove(&request_id);
                return;
            };
            format!("{line}\n")
        };
        let sender = lock(&self.control_tx).clone();
        if let Some(sender) = sender {
            let _ = sender.send(line);
        }
    }

    fn handle_mpv_event(&self, value: &Value) -> EventOutcome {
        if let Some(request_id) = value.get("request_id").and_then(Value::as_u64) {
            let pending = {
                let mut inner = lock(&self.inner);
                inner.pending_commands.remove(&request_id)
            };
            if let Some(error) = value.get("error").and_then(Value::as_str) {
                if !error.is_empty() && error != "success" {
                    // A rejected command (for example seek before the file is
                    // loaded) must not end the session. Fatal playback errors
                    // arrive through `end-file`; keep the session alive and
                    // only record the rejection.
                    let label = pending
                        .map(|command| command.label)
                        .unwrap_or_else(|| "command".to_string());
                    crate::logging::warn(&format!("mpv rejected {label}: {error}"));
                    return EventOutcome::default();
                }
            }
            if value.get("event").is_none() {
                return EventOutcome::default();
            }
        }
        let mut inner = lock(&self.inner);
        if inner.finished {
            return EventOutcome::default();
        }
        inner.core.apply_event(value)
    }

    fn emit_if_due(&self, force: bool) {
        let state = {
            let mut inner = lock(&self.inner);
            if inner.finished {
                return;
            }
            let now = Instant::now();
            if !force && now.saturating_duration_since(inner.last_emit) < STATE_EMIT_INTERVAL {
                return;
            }
            inner.last_emit = now;
            inner.core.state.clone()
        };
        self.sink.emit_state(&state);
    }

    fn control(&self, action: MpvControlAction) {
        if self.exited.load(Ordering::SeqCst) {
            return;
        }
        let outcome = {
            let mut inner = lock(&self.inner);
            if inner.finished {
                return;
            }
            inner.core.apply_control(&action)
        };
        for command in outcome.commands {
            self.send_command(command);
        }
        if outcome.changed {
            self.emit_if_due(outcome.force);
        }
    }

    fn finish_exit(&self, reason: MpvExitReason, error: Option<String>) {
        if self.exited.swap(true, Ordering::SeqCst) {
            return;
        }
        let (emit_state, state, info) = {
            let mut inner = lock(&self.inner);
            inner.finished = true;
            inner.pending_commands.clear();
            let mut emit_state = false;
            match reason {
                MpvExitReason::Error => {
                    if inner.core.state.status != MpvSessionStatus::Error {
                        let detail = error.clone().unwrap_or_else(|| {
                            "player.mpv_failed: mpv playback failed".to_string()
                        });
                        inner.core.fail(detail);
                    }
                    emit_state = true;
                }
                MpvExitReason::Eof => {
                    inner.core.eof_reached = true;
                    inner.core.recompute();
                    emit_state = true;
                }
                MpvExitReason::Stopped | MpvExitReason::Quit => {}
            }
            let state = inner.core.state.clone();
            let error = error.or_else(|| {
                if state.status == MpvSessionStatus::Error {
                    state.error.clone()
                } else {
                    None
                }
            });
            let info = MpvExitInfo {
                session_id: self.session_id.clone(),
                reason,
                position: state.position,
                duration: state.duration,
                error,
            };
            (emit_state, state, info)
        };
        if let Some(sender) = lock(&self.control_tx).take() {
            drop(sender);
        }
        cleanup_endpoint(self.endpoint_dir.as_deref());
        if emit_state {
            self.sink.emit_state(&state);
        }
        self.sink.emit_exit(&info);
    }

    /// Stops the process as an explicit user/app stop. The exit event is
    /// emitted immediately so the controller can close without waiting for
    /// process teardown; the reader thread still reaps the child.
    fn stop_now(&self, reason: MpvExitReason) {
        self.stop_requested.store(true, Ordering::SeqCst);
        {
            let mut child = lock(&self.child);
            let _ = child.kill();
        }
        self.finish_exit(reason, None);
    }
}

#[derive(Default)]
struct ManagerState {
    active: Option<Arc<MpvSession>>,
    cancelled_starts: VecDeque<String>,
}

pub struct MpvManager {
    lifecycle: Mutex<()>,
    state: Mutex<ManagerState>,
    /// Cached process-wide discovery result. Probing spawns `mpv --version`;
    /// caching keeps repeated status queries off the main thread's critical
    /// path and avoids running the binary again for every call.
    discovery: Mutex<Option<DiscoveryCache>>,
}

#[derive(Clone)]
struct DiscoveryCache {
    app_data_dir: PathBuf,
    path: Option<PathBuf>,
    version: Option<String>,
}

impl Default for MpvManager {
    fn default() -> Self {
        Self::new()
    }
}

impl MpvManager {
    pub fn new() -> Self {
        Self {
            lifecycle: Mutex::new(()),
            state: Mutex::new(ManagerState::default()),
            discovery: Mutex::new(None),
        }
    }

    /// Returns the cached mpv path and version, probing once per app-data dir.
    fn resolve_mpv(&self, app_data_dir: &Path) -> (Option<PathBuf>, Option<String>) {
        let mut cache = lock(&self.discovery);
        if let Some(entry) = cache.as_ref() {
            if entry.app_data_dir == app_data_dir {
                return (entry.path.clone(), entry.version.clone());
            }
        }
        let found = discover_mpv(app_data_dir);
        let entry = DiscoveryCache {
            app_data_dir: app_data_dir.to_path_buf(),
            path: found.as_ref().map(|(path, _)| path.clone()),
            version: found.map(|(_, version)| version),
        };
        let result = (entry.path.clone(), entry.version.clone());
        *cache = Some(entry);
        result
    }

    fn detach(&self, session: &Arc<MpvSession>) {
        let mut state = lock(&self.state);
        if state
            .active
            .as_ref()
            .is_some_and(|current| Arc::ptr_eq(current, session))
        {
            state.active = None;
        }
    }

    /// Spawns a new mpv session, replacing any previous one. `subtitle_files`
    /// are validated sidecar paths; `extra_args` is reserved for tests.
    #[allow(clippy::too_many_arguments)]
    fn start(
        self: &Arc<Self>,
        sink: Arc<dyn EventSink>,
        session_id: String,
        source: MediaSourceRef,
        media_path: PathBuf,
        title: String,
        is_audio: bool,
        options: MpvStartOptions,
        mpv_path: PathBuf,
        subtitle_files: Vec<PathBuf>,
        extra_args: Vec<String>,
    ) -> Result<MpvSessionState, String> {
        validate_session_id(&session_id)?;
        let options = sanitize_options(&options);
        // Serialize the whole start/stop/shutdown lifecycle. If stop or
        // shutdown runs first it records/cancels this id; if it runs while we
        // hold the lifecycle lock it waits and then sees the installed session
        // instead of racing a half-started process.
        let _lifecycle_guard = lock(&self.lifecycle);
        let previous = {
            let mut state = lock(&self.state);
            if state.cancelled_starts.iter().any(|id| id == &session_id) {
                state.cancelled_starts.retain(|id| id != &session_id);
                return Err(
                    "player.mpv_stopped: playback was stopped before it started".to_string()
                );
            }
            state.active.take()
        };
        if let Some(previous) = previous {
            previous.stop_now(MpvExitReason::Stopped);
        }
        let (endpoint_dir, endpoint) = create_endpoint(&session_id)
            .map_err(|error| format!("player.mpv_failed: cannot create mpv endpoint: {error}"))?;
        let args = build_args(
            &endpoint,
            &media_path,
            &title,
            is_audio,
            &options,
            &subtitle_files,
        );
        let child = match spawn_mpv_process(&mpv_path, &extra_args, &args) {
            Ok(child) => child,
            Err(error) => {
                cleanup_endpoint(endpoint_dir.as_deref());
                return Err(format!("player.mpv_failed: cannot start mpv: {error}"));
            }
        };
        #[cfg(windows)]
        let job = windows_job::JobObject::attach(&child);
        let core = SessionCore::new(session_id.clone(), source, is_audio, &options);
        let (sender, receiver) = mpsc::channel::<String>();
        let session = Arc::new(MpvSession {
            session_id: session_id.clone(),
            sink,
            child: Mutex::new(child),
            #[cfg(windows)]
            job,
            control_tx: Mutex::new(Some(sender)),
            inner: Mutex::new(SessionInner {
                core,
                finished: false,
                last_emit: Instant::now()
                    .checked_sub(STATE_EMIT_INTERVAL)
                    .unwrap_or_else(Instant::now),
                next_request_id: 0,
                pending_commands: HashMap::new(),
            }),
            exited: AtomicBool::new(false),
            stop_requested: AtomicBool::new(false),
            endpoint_dir,
        });
        lock(&self.state).active = Some(Arc::clone(&session));
        let manager = Arc::clone(self);
        let session_thread = Arc::clone(&session);
        let reader_name = format!("mpv-read-{}", &session_id[..session_id.len().min(12)]);
        let spawned = thread::Builder::new()
            .name(reader_name)
            .spawn(move || run_session(session_thread, manager, receiver, endpoint));
        if let Err(error) = spawned {
            self.detach(&session);
            {
                let mut child = lock(&session.child);
                let _ = child.kill();
                let _ = child.wait();
            }
            cleanup_endpoint(session.endpoint_dir.as_deref());
            return Err(format!(
                "player.mpv_failed: cannot start mpv control thread: {error}"
            ));
        }
        Ok(session.snapshot())
    }

    pub fn control(&self, session_id: &str, action: MpvControlAction) {
        let session = {
            let state = lock(&self.state);
            match state.active.as_ref() {
                Some(session) if session.session_id == session_id => Some(Arc::clone(session)),
                _ => None,
            }
        };
        if let Some(session) = session {
            session.control(action);
        }
    }

    pub fn stop(&self, session_id: &str) {
        let _lifecycle_guard = lock(&self.lifecycle);
        let session = {
            let mut state = lock(&self.state);
            let matches = state
                .active
                .as_ref()
                .is_some_and(|session| session.session_id == session_id);
            if matches {
                state.active.take()
            } else {
                // A stop can arrive while start_mpv_playback is still doing
                // its DB/process setup. Remember it so that start aborts
                // instead of installing an orphan session afterwards.
                if validate_session_id(session_id).is_ok()
                    && !state.cancelled_starts.iter().any(|id| id == session_id)
                {
                    if state.cancelled_starts.len() >= CANCELLED_START_LIMIT {
                        state.cancelled_starts.pop_front();
                    }
                    state.cancelled_starts.push_back(session_id.to_string());
                }
                None
            }
        };
        if let Some(session) = session {
            session.stop_now(MpvExitReason::Stopped);
        }
    }

    pub fn shutdown(&self) {
        let _lifecycle_guard = lock(&self.lifecycle);
        let session = lock(&self.state).active.take();
        if let Some(session) = session {
            session.stop_now(MpvExitReason::Stopped);
        }
    }

    pub fn session_state(&self) -> Option<MpvSessionState> {
        let session = {
            let state = lock(&self.state);
            state.active.as_ref().map(Arc::clone)?
        };
        if session.exited.load(Ordering::SeqCst) {
            return None;
        }
        Some(session.snapshot())
    }

    /// Returns whether a supported mpv is installed, using the same cached
    /// discovery as `status` and `start_for_media`.
    pub fn is_available(&self, app_data_dir: &Path) -> bool {
        self.resolve_mpv(app_data_dir).0.is_some()
    }

    pub fn status(&self, app_data_dir: &Path) -> MpvStatus {
        let (path, version) = self.resolve_mpv(app_data_dir);
        match path {
            Some(path) => MpvStatus {
                available: true,
                version,
                path: Some(path.to_string_lossy().into_owned()),
                session: self.session_state(),
            },
            None => MpvStatus {
                available: false,
                path: None,
                version: None,
                session: self.session_state(),
            },
        }
    }
}

impl Drop for MpvManager {
    fn drop(&mut self) {
        let _lifecycle_guard = lock(&self.lifecycle);
        let session = lock(&self.state).active.take();
        if let Some(session) = session {
            session.stop_now(MpvExitReason::Stopped);
        }
    }
}

fn endpoint_token(session_id: &str) -> String {
    let mut hasher = DefaultHasher::new();
    std::process::id().hash(&mut hasher);
    session_id.hash(&mut hasher);
    format!("{:016x}", hasher.finish())
}

#[cfg(unix)]
fn create_endpoint(session_id: &str) -> std::io::Result<(Option<PathBuf>, PathBuf)> {
    use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
    let name = format!(
        "zylra-mpv-{}-{}",
        std::process::id(),
        endpoint_token(session_id)
    );
    let mut dir = std::env::temp_dir().join(&name);
    if dir.join("ipc.sock").as_os_str().len() > 90 {
        dir = PathBuf::from("/tmp").join(&name);
    }
    let _ = fs::remove_dir_all(&dir);
    let mut builder = fs::DirBuilder::new();
    builder.mode(0o700);
    builder.create(&dir)?;
    let _ = fs::set_permissions(&dir, fs::Permissions::from_mode(0o700));
    let endpoint = dir.join("ipc.sock");
    Ok((Some(dir), endpoint))
}

#[cfg(not(unix))]
fn create_endpoint(session_id: &str) -> std::io::Result<(Option<PathBuf>, PathBuf)> {
    let endpoint = PathBuf::from(format!(
        r"\\.\pipe\zylra-mpv-{}-{}",
        std::process::id(),
        endpoint_token(session_id)
    ));
    Ok((None, endpoint))
}

fn cleanup_endpoint(dir: Option<&Path>) {
    #[cfg(unix)]
    if let Some(dir) = dir {
        let _ = fs::remove_dir_all(dir);
    }
    #[cfg(not(unix))]
    let _ = dir;
}

fn flag_with_value(flag: &str, value: &OsStr) -> OsString {
    let mut out = OsString::from(flag);
    out.push("=");
    out.push(value);
    out
}

fn push_arg(args: &mut Vec<OsString>, value: impl AsRef<OsStr>) {
    args.push(value.as_ref().to_os_string());
}

fn build_args(
    endpoint: &Path,
    media_path: &Path,
    title: &str,
    is_audio: bool,
    options: &MpvStartOptions,
    subtitle_files: &[PathBuf],
) -> Vec<OsString> {
    let mut args: Vec<OsString> = Vec::new();
    push_arg(&mut args, "--no-config");
    push_arg(&mut args, "--terminal=no");
    args.push(flag_with_value("--input-ipc-server", endpoint.as_os_str()));
    push_arg(&mut args, "--idle=no");
    push_arg(&mut args, "--keep-open=yes");
    push_arg(&mut args, "--save-position-on-quit=no");
    push_arg(&mut args, "--resume-playback=no");
    push_arg(&mut args, "--load-scripts=no");
    push_arg(&mut args, "--ytdl=no");
    push_arg(&mut args, "--msg-level=all=error");
    // Keep demuxer buffering bounded so tall-ratio/high-bitrate files do not
    // inflate RSS; seeking still works through the low-level back buffer.
    push_arg(&mut args, "--demuxer-max-bytes=32MiB");
    push_arg(&mut args, "--demuxer-max-back-bytes=8MiB");
    if !title.is_empty() {
        push_arg(&mut args, format!("--force-media-title={title}"));
    }
    if options.start_seconds > 0.0 {
        push_arg(&mut args, format!("--start={}", options.start_seconds));
    }
    push_arg(&mut args, format!("--speed={}", options.speed));
    push_arg(&mut args, format!("--volume={}", options.volume));
    push_arg(
        &mut args,
        if options.muted {
            "--mute=yes"
        } else {
            "--mute=no"
        },
    );
    push_arg(
        &mut args,
        if options.loop_playback {
            "--loop-file=inf"
        } else {
            "--loop-file=no"
        },
    );
    if is_audio {
        push_arg(&mut args, "--vid=no");
        push_arg(&mut args, "--force-window=no");
        push_arg(&mut args, "--osc=no");
        push_arg(&mut args, "--osd-level=0");
        push_arg(&mut args, "--audio-display=no");
    } else {
        push_arg(&mut args, "--force-window=yes");
        push_arg(&mut args, "--osc=yes");
        push_arg(&mut args, "--hwdec=auto-safe");
        push_arg(&mut args, "--sub-auto=no");
        for path in subtitle_files {
            args.push(flag_with_value("--sub-file", path.as_os_str()));
        }
    }
    push_arg(&mut args, "--");
    args.push(media_path.as_os_str().to_os_string());
    args
}

#[cfg(unix)]
type IpcStream = std::os::unix::net::UnixStream;
#[cfg(windows)]
type IpcStream = windows_pipe::WindowsPipe;

#[cfg(unix)]
fn connect_ipc(endpoint: &Path) -> std::io::Result<IpcStream> {
    std::os::unix::net::UnixStream::connect(endpoint)
}

#[cfg(windows)]
fn connect_ipc(endpoint: &Path) -> std::io::Result<IpcStream> {
    windows_pipe::connect(endpoint)
}

/// Windows named-pipe client using overlapped I/O so a pending read from the
/// reader thread never blocks command writes from the writer thread.
#[cfg(windows)]
mod windows_pipe {
    use super::*;
    use std::io::Read;
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Foundation::{
        CloseHandle, GetLastError, ERROR_IO_PENDING, GENERIC_READ, GENERIC_WRITE, HANDLE,
        INVALID_HANDLE_VALUE, WAIT_OBJECT_0,
    };
    use windows_sys::Win32::Storage::FileSystem::{
        CreateFileW, ReadFile, WriteFile, FILE_FLAG_OVERLAPPED, OPEN_EXISTING,
    };
    use windows_sys::Win32::System::Threading::{CreateEventW, WaitForSingleObject, INFINITE};
    use windows_sys::Win32::System::IO::{GetOverlappedResult, OVERLAPPED};

    struct Event(HANDLE);

    impl Event {
        fn new() -> io::Result<Self> {
            let handle = unsafe { CreateEventW(std::ptr::null(), 1, 0, std::ptr::null()) };
            if handle.is_null() {
                return Err(io::Error::last_os_error());
            }
            Ok(Self(handle))
        }
    }

    impl Drop for Event {
        fn drop(&mut self) {
            unsafe {
                CloseHandle(self.0);
            }
        }
    }

    struct PipeHandle {
        handle: HANDLE,
    }

    unsafe impl Send for PipeHandle {}
    unsafe impl Sync for PipeHandle {}

    impl Drop for PipeHandle {
        fn drop(&mut self) {
            unsafe {
                CloseHandle(self.handle);
            }
        }
    }

    #[derive(Clone)]
    pub(super) struct WindowsPipe {
        inner: Arc<PipeHandle>,
    }

    impl WindowsPipe {
        fn try_clone(&self) -> io::Result<Self> {
            Ok(Self {
                inner: Arc::clone(&self.inner),
            })
        }
    }

    pub(super) fn connect(endpoint: &Path) -> io::Result<WindowsPipe> {
        let wide: Vec<u16> = endpoint
            .as_os_str()
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
        let handle = unsafe {
            CreateFileW(
                wide.as_ptr(),
                GENERIC_READ | GENERIC_WRITE,
                0,
                std::ptr::null(),
                OPEN_EXISTING,
                FILE_FLAG_OVERLAPPED,
                std::ptr::null_mut(),
            )
        };
        if handle.is_null() || handle == INVALID_HANDLE_VALUE {
            let error = unsafe { GetLastError() };
            return Err(io::Error::from_raw_os_error(error as i32));
        }
        Ok(WindowsPipe {
            inner: Arc::new(PipeHandle { handle }),
        })
    }

    fn wait_for_operation(
        event: HANDLE,
        handle: HANDLE,
        overlapped: &OVERLAPPED,
    ) -> io::Result<()> {
        let wait = unsafe { WaitForSingleObject(event, INFINITE) };
        if wait != WAIT_OBJECT_0 {
            return Err(io::Error::last_os_error());
        }
        let mut transferred: u32 = 0;
        let result = unsafe { GetOverlappedResult(handle, overlapped, &mut transferred, 0) };
        if result == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    }

    fn overlapped_read(handle: HANDLE, buffer: &mut [u8]) -> io::Result<usize> {
        if buffer.is_empty() {
            return Ok(0);
        }
        let event = Event::new()?;
        let mut overlapped: OVERLAPPED = unsafe { std::mem::zeroed() };
        overlapped.hEvent = event.0;
        let mut transferred: u32 = 0;
        let len = buffer.len().min(u32::MAX as usize) as u32;
        let ok = unsafe {
            ReadFile(
                handle,
                buffer.as_mut_ptr(),
                len,
                &mut transferred,
                &mut overlapped,
            )
        };
        if ok == 0 {
            let error = unsafe { GetLastError() };
            if error != ERROR_IO_PENDING {
                return Err(io::Error::from_raw_os_error(error as i32));
            }
            let wait = unsafe { WaitForSingleObject(event.0, INFINITE) };
            if wait != WAIT_OBJECT_0 {
                return Err(io::Error::last_os_error());
            }
            let result = unsafe { GetOverlappedResult(handle, &overlapped, &mut transferred, 0) };
            if result == 0 {
                return Err(io::Error::last_os_error());
            }
        }
        Ok(transferred as usize)
    }

    fn overlapped_write(handle: HANDLE, buffer: &[u8]) -> io::Result<usize> {
        if buffer.is_empty() {
            return Ok(0);
        }
        let event = Event::new()?;
        let mut overlapped: OVERLAPPED = unsafe { std::mem::zeroed() };
        overlapped.hEvent = event.0;
        let mut transferred: u32 = 0;
        let len = buffer.len().min(u32::MAX as usize) as u32;
        let ok = unsafe {
            WriteFile(
                handle,
                buffer.as_ptr(),
                len,
                &mut transferred,
                &mut overlapped,
            )
        };
        if ok == 0 {
            let error = unsafe { GetLastError() };
            if error != ERROR_IO_PENDING {
                return Err(io::Error::from_raw_os_error(error as i32));
            }
            wait_for_operation(event.0, handle, &overlapped)?;
            let mut done: u32 = 0;
            let result = unsafe { GetOverlappedResult(handle, &overlapped, &mut done, 0) };
            if result == 0 {
                return Err(io::Error::last_os_error());
            }
            return Ok(done as usize);
        }
        Ok(transferred as usize)
    }

    impl Read for WindowsPipe {
        fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
            overlapped_read(self.inner.handle, buffer)
        }
    }

    impl Write for WindowsPipe {
        fn write(&mut self, buffer: &[u8]) -> io::Result<usize> {
            overlapped_write(self.inner.handle, buffer)
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }
}

/// Keeps mpv inside a Windows Job Object so the OS terminates it if Zylra's
/// process crashes or is killed (the job handle closes with the process).
#[cfg(windows)]
mod windows_job {
    use super::*;
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
    use windows_sys::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation,
        SetInformationJobObject, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
        JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
    };

    pub(super) struct JobObject {
        handle: HANDLE,
    }

    unsafe impl Send for JobObject {}
    unsafe impl Sync for JobObject {}

    impl JobObject {
        pub(super) fn attach(child: &Child) -> Option<Self> {
            unsafe {
                let handle = CreateJobObjectW(std::ptr::null(), std::ptr::null());
                if handle.is_null() {
                    return None;
                }
                let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
                info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
                let configured = SetInformationJobObject(
                    handle,
                    JobObjectExtendedLimitInformation,
                    &info as *const JOBOBJECT_EXTENDED_LIMIT_INFORMATION as *const std::ffi::c_void,
                    std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
                );
                if configured == 0 {
                    CloseHandle(handle);
                    return None;
                }
                let process = child.as_raw_handle() as HANDLE;
                if AssignProcessToJobObject(handle, process) == 0 {
                    CloseHandle(handle);
                    return None;
                }
                Some(Self { handle })
            }
        }
    }

    impl Drop for JobObject {
        fn drop(&mut self) {
            unsafe {
                CloseHandle(self.handle);
            }
        }
    }
}

#[cfg(not(target_os = "linux"))]
fn spawn_mpv_process(
    mpv_path: &Path,
    extra_args: &[String],
    args: &[OsString],
) -> io::Result<Child> {
    let mut command = crate::ytdlp::hidden_command(mpv_path);
    command
        .args(extra_args)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    command.spawn()
}

#[cfg(target_os = "linux")]
fn spawn_mpv_process(
    mpv_path: &Path,
    extra_args: &[String],
    args: &[OsString],
) -> io::Result<Child> {
    linux_spawn::spawn(mpv_path, extra_args, args)
}

/// Spawns mpv from one process-lifetime thread on Linux. `PR_SET_PDEATHSIG`
/// is tied to the thread that created the child, so using a dedicated parent
/// thread ensures mpv receives SIGTERM if Zylra dies unexpectedly instead of
/// being orphaned (even when the process is killed abruptly).
#[cfg(target_os = "linux")]
mod linux_spawn {
    use super::*;
    use std::os::unix::process::CommandExt;
    use std::process::Command;
    use std::sync::OnceLock;

    struct SpawnRequest {
        mpv_path: PathBuf,
        extra_args: Vec<String>,
        args: Vec<OsString>,
        reply: mpsc::Sender<io::Result<Child>>,
    }

    static SPAWNER: OnceLock<mpsc::Sender<SpawnRequest>> = OnceLock::new();

    fn sender() -> &'static mpsc::Sender<SpawnRequest> {
        SPAWNER.get_or_init(|| {
            let (sender, receiver) = mpsc::channel::<SpawnRequest>();
            let _ = thread::Builder::new()
                .name("mpv-spawn-parent".to_string())
                .spawn(move || {
                    while let Ok(request) = receiver.recv() {
                        let result = spawn_with_pdeathsig(&request);
                        let _ = request.reply.send(result);
                    }
                });
            sender
        })
    }

    fn spawn_with_pdeathsig(request: &SpawnRequest) -> io::Result<Child> {
        let parent_pid = std::process::id() as libc::pid_t;
        let mut command = Command::new(&request.mpv_path);
        command
            .args(&request.extra_args)
            .args(&request.args)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        unsafe {
            command.pre_exec(move || {
                if libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGTERM) != 0 {
                    return Err(io::Error::last_os_error());
                }
                if libc::getppid() != parent_pid {
                    libc::_exit(1);
                }
                Ok(())
            });
        }
        command.spawn()
    }

    fn spawn_fallback(
        mpv_path: &Path,
        extra_args: &[String],
        args: &[OsString],
    ) -> io::Result<Child> {
        let mut command = Command::new(mpv_path);
        command
            .args(extra_args)
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        command.spawn()
    }

    pub(super) fn spawn(
        mpv_path: &Path,
        extra_args: &[String],
        args: &[OsString],
    ) -> io::Result<Child> {
        let (reply, response) = mpsc::channel();
        let request = SpawnRequest {
            mpv_path: mpv_path.to_path_buf(),
            extra_args: extra_args.to_vec(),
            args: args.to_vec(),
            reply,
        };
        if sender().send(request).is_err() {
            return spawn_fallback(mpv_path, extra_args, args);
        }
        response
            .recv()
            .map_err(|_| io::Error::other("mpv parent thread stopped"))?
    }
}

fn writer_loop(mut stream: IpcStream, receiver: mpsc::Receiver<String>) {
    for (id, name) in OBSERVED_PROPERTIES {
        let line = format!("{{\"command\":[\"observe_property\",{id},\"{name}\"]}}\n");
        if stream.write_all(line.as_bytes()).is_err() {
            return;
        }
    }
    if stream.flush().is_err() {
        return;
    }
    while let Ok(line) = receiver.recv() {
        if stream.write_all(line.as_bytes()).is_err() {
            break;
        }
        if stream.flush().is_err() {
            break;
        }
    }
}

fn try_reap(session: &MpvSession) -> Option<ExitStatus> {
    let mut child = lock(&session.child);
    child.try_wait().unwrap_or_default()
}

fn kill_and_wait(session: &MpvSession) {
    let mut child = lock(&session.child);
    if matches!(child.try_wait(), Ok(None)) {
        let _ = child.kill();
    }
    let _ = child.wait();
}

fn wait_for_child(session: &MpvSession) -> std::io::Result<ExitStatus> {
    let mut child = lock(&session.child);
    if child.try_wait()?.is_none() {
        // The IPC channel died while mpv is still alive; it can no longer be
        // controlled, so terminate it instead of leaving an orphan window.
        let _ = child.kill();
    }
    child.wait()
}

fn early_exit_outcome(session: &MpvSession, status: ExitStatus) -> (MpvExitReason, Option<String>) {
    if session.stop_requested.load(Ordering::SeqCst) {
        return (MpvExitReason::Stopped, None);
    }
    (
        MpvExitReason::Error,
        Some(format!(
            "player.mpv_failed: mpv exited before playback started ({status})"
        )),
    )
}

fn exit_outcome(session: &MpvSession, status: ExitStatus) -> (MpvExitReason, Option<String>) {
    if session.stop_requested.load(Ordering::SeqCst) {
        return (MpvExitReason::Stopped, None);
    }
    let inner = lock(&session.inner);
    if inner.core.state.status == MpvSessionStatus::Error {
        let error = inner
            .core
            .state
            .error
            .clone()
            .unwrap_or_else(|| "player.mpv_failed: mpv playback failed".to_string());
        return (MpvExitReason::Error, Some(error));
    }
    if !status.success() {
        return (
            MpvExitReason::Error,
            Some(format!(
                "player.mpv_failed: mpv exited unexpectedly ({status})"
            )),
        );
    }
    // Live EOF is delivered as an `Ended` state while mpv stays open under
    // `--keep-open=yes`. Once the process itself has exited, the session is
    // detached and cannot be replayed, so any successful exit is a quit.
    (MpvExitReason::Quit, None)
}

/// Reads one bounded IPC line. Returns `false` only at EOF; an oversized line
/// is drained up to its newline and returned as an empty line to skip.
fn read_ipc_line<R: BufRead>(reader: &mut R, out: &mut Vec<u8>) -> std::io::Result<bool> {
    out.clear();
    let mut overflow = false;
    loop {
        let (chunk_len, newline) = {
            let available = match reader.fill_buf() {
                Ok(bytes) => bytes,
                Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
                Err(error) => return Err(error),
            };
            if available.is_empty() {
                return Ok(!overflow && !out.is_empty());
            }
            let newline_at = available.iter().position(|&byte| byte == b'\n');
            let chunk = &available[..newline_at.unwrap_or(available.len())];
            if !overflow {
                if out.len().saturating_add(chunk.len()) > MAX_IPC_LINE_BYTES {
                    overflow = true;
                    out.clear();
                } else {
                    out.extend_from_slice(chunk);
                }
            }
            (chunk.len(), newline_at.is_some())
        };
        reader.consume(chunk_len + usize::from(newline));
        if newline {
            return Ok(true);
        }
    }
}

/// A blocked or unresponsive mpv must not leave the UI waiting forever on a
/// command that never receives a reply. This watchdog checks pending command
/// acknowledgements and fails the session if one exceeds the timeout.
fn spawn_command_watchdog(session: &Arc<MpvSession>) {
    let watched = Arc::clone(session);
    let name = format!(
        "mpv-watch-{}",
        &session.session_id[..session.session_id.len().min(12)]
    );
    let _ = thread::Builder::new().name(name).spawn(move || loop {
        if watched.exited.load(Ordering::SeqCst) {
            break;
        }
        let timed_out = {
            let mut inner = lock(&watched.inner);
            if inner.finished {
                None
            } else {
                let now = Instant::now();
                let expired = inner
                    .pending_commands
                    .iter()
                    .filter(|(_, command)| {
                        now.saturating_duration_since(command.sent_at) >= COMMAND_REPLY_TIMEOUT
                    })
                    .min_by_key(|(id, _)| **id)
                    .map(|(&id, _)| id);
                expired.and_then(|id| inner.pending_commands.remove(&id))
            }
        };
        if let Some(command) = timed_out {
            watched.finish_exit(
                MpvExitReason::Error,
                Some(format!(
                    "player.mpv_failed: mpv did not reply to {}",
                    command.label
                )),
            );
            // finish_exit only marks the session logically; terminate the
            // unresponsive process so the reader thread is released.
            let _ = lock(&watched.child).kill();
            break;
        }
        thread::sleep(WATCHDOG_INTERVAL);
    });
}

fn run_session(
    session: Arc<MpvSession>,
    manager: Arc<MpvManager>,
    receiver: mpsc::Receiver<String>,
    endpoint: PathBuf,
) {
    let deadline = Instant::now() + IPC_CONNECT_TIMEOUT;
    let stream = loop {
        if let Ok(stream) = connect_ipc(&endpoint) {
            break stream;
        }
        if let Some(status) = try_reap(&session) {
            manager.detach(&session);
            let (reason, error) = early_exit_outcome(&session, status);
            session.finish_exit(reason, error);
            return;
        }
        if session.stop_requested.load(Ordering::SeqCst) {
            kill_and_wait(&session);
            manager.detach(&session);
            session.finish_exit(MpvExitReason::Stopped, None);
            return;
        }
        if Instant::now() >= deadline {
            kill_and_wait(&session);
            manager.detach(&session);
            session.finish_exit(
                MpvExitReason::Error,
                Some("player.mpv_failed: mpv did not open its control channel".to_string()),
            );
            return;
        }
        thread::sleep(Duration::from_millis(40));
    };

    let fail_control = |error: std::io::Error| {
        kill_and_wait(&session);
        manager.detach(&session);
        session.finish_exit(
            MpvExitReason::Error,
            Some(format!(
                "player.mpv_failed: cannot start mpv control channel: {error}"
            )),
        );
    };
    let write_stream = match stream.try_clone() {
        Ok(stream) => stream,
        Err(error) => {
            fail_control(error);
            return;
        }
    };
    session.restart_pending_command_clock();
    if let Err(error) = thread::Builder::new()
        .name(format!(
            "mpv-write-{}",
            &session.session_id[..session.session_id.len().min(12)]
        ))
        .spawn(move || writer_loop(write_stream, receiver))
    {
        fail_control(error);
        return;
    }
    spawn_command_watchdog(&session);

    let mut reader = BufReader::new(stream);
    let mut line = Vec::new();
    loop {
        if session.exited.load(Ordering::SeqCst) {
            break;
        }
        match read_ipc_line(&mut reader, &mut line) {
            Ok(true) => {}
            Ok(false) | Err(_) => break,
        }
        if line.is_empty() {
            continue;
        }
        let text = String::from_utf8_lossy(&line);
        let trimmed = text.trim();
        if trimmed.is_empty() {
            continue;
        }
        let Ok(value) = serde_json::from_str::<Value>(trimmed) else {
            continue;
        };
        let outcome = session.handle_mpv_event(&value);
        if outcome.changed {
            session.emit_if_due(outcome.force);
        }
    }

    let status = wait_for_child(&session);
    manager.detach(&session);
    if session.stop_requested.load(Ordering::SeqCst) {
        session.finish_exit(MpvExitReason::Stopped, None);
        return;
    }
    match status {
        Ok(status) => {
            let (reason, error) = exit_outcome(&session, status);
            session.finish_exit(reason, error);
        }
        Err(error) => {
            session.finish_exit(
                MpvExitReason::Error,
                Some(format!("player.mpv_failed: cannot wait for mpv: {error}")),
            );
        }
    }
}

/// Resolves and starts an mpv session for a DB-backed media item.
pub fn start_for_media(
    app: &AppHandle,
    state: &crate::AppState,
    session_id: String,
    source: MediaSourceRef,
    options: MpvStartOptions,
) -> Result<MpvSessionState, String> {
    validate_session_id(&session_id)?;
    if source.id <= 0 {
        return Err("player.mpv_failed: invalid media id".to_string());
    }
    let kind = source.kind.as_str();
    let Some((title, raw_path, _thumbnail)) = state.db.get_playable_item(kind, source.id)? else {
        return Err("player.mpv_failed: media item not found".to_string());
    };
    let media_path = PathBuf::from(&raw_path);
    if !media_path.is_file() {
        return Err("player.mpv_failed: downloaded file is missing on disk".to_string());
    }
    if !crate::player::is_playable_extension(&media_path) {
        return Err("player.mpv_failed: this file format is not playable".to_string());
    }
    let mpv_path = state
        .mpv
        .resolve_mpv(&state.app_data_dir)
        .0
        .ok_or_else(|| {
            "player.mpv_unavailable: mpv 0.34.0 or newer is not installed on this computer"
                .to_string()
        })?;
    let (_mime, is_audio) = crate::player::mime_for_path(&media_path);
    let subtitle_files = if is_audio {
        Vec::new()
    } else {
        crate::player::discover_subtitle_files(&media_path)
    };
    let sink: Arc<dyn EventSink> = Arc::new(TauriSink { app: app.clone() });
    state.mpv.start(
        sink,
        session_id,
        source,
        media_path,
        title,
        is_audio,
        options,
        mpv_path,
        subtitle_files,
        Vec::new(),
    )
}

// ---------------------------------------------------------------------------
// Tauri commands
// ---------------------------------------------------------------------------

#[tauri::command]
pub async fn start_mpv_playback(
    app: AppHandle,
    state: tauri::State<'_, crate::AppState>,
    session_id: String,
    source: MediaSourceRef,
    options: MpvStartOptions,
) -> Result<MpvSessionState, String> {
    let state = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        start_for_media(&app, &state, session_id, source, options)
    })
    .await
    .map_err(|error| format!("player.mpv_failed: start task failed: {error}"))?
}

#[tauri::command]
pub fn mpv_control(
    state: tauri::State<'_, crate::AppState>,
    session_id: String,
    action: MpvControlAction,
) {
    state.mpv.control(&session_id, action);
}

#[tauri::command]
pub fn stop_mpv_playback(state: tauri::State<'_, crate::AppState>, session_id: String) {
    state.mpv.stop(&session_id);
}

#[tauri::command]
pub async fn mpv_status(state: tauri::State<'_, crate::AppState>) -> Result<MpvStatus, String> {
    let mpv = Arc::clone(&state.mpv);
    let app_data_dir = state.app_data_dir.clone();
    tauri::async_runtime::spawn_blocking(move || Ok(mpv.status(&app_data_dir)))
        .await
        .map_err(|error| format!("mpv status task failed: {error}"))?
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::MediaSourceKind;
    use serde_json::json;
    #[cfg(unix)]
    use std::process::Command;
    use std::sync::atomic::AtomicUsize;

    fn source(kind: MediaSourceKind, id: i64) -> MediaSourceRef {
        MediaSourceRef { kind, id }
    }

    #[test]
    fn backend_choice_prefers_mpv_and_keeps_html5_fallback() {
        assert_eq!(
            choose_backend(None, false, true).unwrap(),
            PlaybackBackend::Mpv
        );
        assert_eq!(
            choose_backend(None, false, false).unwrap(),
            PlaybackBackend::Html5
        );
        assert_eq!(
            choose_backend(Some("auto"), false, true).unwrap(),
            PlaybackBackend::Mpv
        );
        assert_eq!(
            choose_backend(Some("auto"), false, false).unwrap(),
            PlaybackBackend::Html5
        );
        assert_eq!(
            choose_backend(Some("html5"), false, true).unwrap(),
            PlaybackBackend::Html5
        );
        assert_eq!(
            choose_backend(Some("mpv"), false, true).unwrap(),
            PlaybackBackend::Mpv
        );
        assert_eq!(
            choose_backend(Some("mpv"), true, true).unwrap(),
            PlaybackBackend::Html5
        );
        assert_eq!(
            choose_backend(None, true, true).unwrap(),
            PlaybackBackend::Html5
        );
    }

    #[test]
    fn backend_choice_reports_structured_errors() {
        let missing = choose_backend(Some("mpv"), false, false).unwrap_err();
        assert!(missing.starts_with("player.mpv_unavailable:"));
        let invalid = choose_backend(Some("video"), false, true).unwrap_err();
        assert!(invalid.starts_with("player.backend_invalid:"));
    }

    fn options() -> MpvStartOptions {
        MpvStartOptions {
            start_seconds: 12.5,
            volume: 70.0,
            muted: false,
            speed: 1.25,
            loop_playback: false,
        }
    }

    fn property(id: u64, name: &str, data: Value) -> Value {
        json!({"event": "property-change", "id": id, "name": name, "data": data})
    }

    #[test]
    fn session_id_validation_accepts_uuid_and_rejects_unsafe_values() {
        assert!(validate_session_id("550e8400-e29b-41d4-a716-446655440000").is_ok());
        assert!(validate_session_id("Abc_123-xy").is_ok());
        assert!(validate_session_id("short").is_err());
        assert!(validate_session_id(&"a".repeat(65)).is_err());
        assert!(validate_session_id("bad/session/id").is_err());
        assert!(validate_session_id("bad session").is_err());
    }

    #[test]
    fn options_are_sanitized() {
        let sanitized = sanitize_options(&MpvStartOptions {
            start_seconds: f64::NAN,
            volume: 250.0,
            muted: true,
            speed: 0.01,
            loop_playback: true,
        });
        assert_eq!(sanitized.start_seconds, 0.0);
        assert_eq!(sanitized.volume, 100.0);
        assert_eq!(sanitized.speed, 0.25);
        assert!(sanitized.muted);
        assert!(sanitized.loop_playback);
    }

    #[test]
    fn args_separate_audio_and_video_layouts() {
        let endpoint = Path::new("/tmp/zylra-test/ipc.sock");
        let media = Path::new("/media/-weird name.mkv");
        let sidecar = Path::new("/media/weird.en.srt");
        let video = build_args(
            endpoint,
            media,
            "Title With Spaces",
            false,
            &options(),
            &[sidecar.to_path_buf()],
        );
        let video: Vec<String> = video
            .iter()
            .map(|arg| arg.to_string_lossy().into_owned())
            .collect();
        assert!(video.contains(&"--no-config".to_string()));
        assert!(video.contains(&"--terminal=no".to_string()));
        assert!(video.contains(&"--input-ipc-server=/tmp/zylra-test/ipc.sock".to_string()));
        assert!(video.contains(&"--keep-open=yes".to_string()));
        assert!(video.contains(&"--start=12.5".to_string()));
        assert!(video.contains(&"--speed=1.25".to_string()));
        assert!(video.contains(&"--volume=70".to_string()));
        assert!(video.contains(&"--force-media-title=Title With Spaces".to_string()));
        assert!(video.contains(&"--force-window=yes".to_string()));
        assert!(video.contains(&"--sub-auto=no".to_string()));
        assert!(video.contains(&"--sub-file=/media/weird.en.srt".to_string()));
        assert_eq!(
            video.last().map(String::as_str),
            Some("/media/-weird name.mkv")
        );
        assert_eq!(video[video.len() - 2], "--");
        assert!(!video.iter().any(|arg| arg.contains("--vid=no")));

        let audio = build_args(endpoint, media, "Song", true, &options(), &[]);
        let audio: Vec<String> = audio
            .iter()
            .map(|arg| arg.to_string_lossy().into_owned())
            .collect();
        assert!(audio.contains(&"--vid=no".to_string()));
        assert!(audio.contains(&"--force-window=no".to_string()));
        assert!(audio.contains(&"--osc=no".to_string()));
        assert!(audio.contains(&"--audio-display=no".to_string()));
        assert!(!audio.iter().any(|arg| arg.starts_with("--sub-file=")));
        assert!(!audio
            .iter()
            .any(|arg| arg.starts_with("--force-window=yes")));
    }

    #[test]
    fn core_tracks_loading_playing_paused_and_ended() {
        let mut core = SessionCore::new(
            "session-1234".to_string(),
            source(MediaSourceKind::Queue, 7),
            false,
            &options(),
        );
        assert_eq!(core.state.status, MpvSessionStatus::Starting);
        assert_eq!(core.state.position, 12.5);
        assert_eq!(core.state.volume, 70.0);
        assert!(core.state.has_window);
        assert!(!core.state.is_audio);

        let out = core.apply_event(&property(10, "path", json!("/media/movie.mkv")));
        assert!(out.changed && out.force);
        assert_eq!(core.state.status, MpvSessionStatus::Playing);

        let out = core.apply_event(&property(2, "duration", json!(120.0)));
        assert!(out.changed);
        assert_eq!(core.state.duration, 120.0);

        core.apply_event(&property(1, "time-pos", json!(15.25)));
        assert_eq!(core.state.position, 15.25);
        let changed = core.apply_event(&property(1, "time-pos", json!(16.0)));
        assert!(changed.changed);
        assert!(!changed.force);

        core.apply_event(&property(3, "pause", json!(true)));
        assert_eq!(core.state.status, MpvSessionStatus::Paused);
        core.apply_event(&property(3, "pause", json!(false)));
        assert_eq!(core.state.status, MpvSessionStatus::Playing);

        core.apply_event(&property(9, "paused-for-cache", json!(true)));
        assert!(core.state.buffering);
        core.apply_event(&property(9, "paused-for-cache", json!(false)));
        assert!(!core.state.buffering);

        core.apply_event(&property(8, "eof-reached", json!(true)));
        assert_eq!(core.state.status, MpvSessionStatus::Ended);
        assert!(!core.state.buffering);
    }

    #[test]
    fn core_normalizes_volume_speed_fullscreen_and_audio_windows() {
        let mut audio = SessionCore::new(
            "session-audio".to_string(),
            source(MediaSourceKind::History, 9),
            true,
            &options(),
        );
        assert!(audio.state.is_audio);
        assert!(!audio.state.has_window);
        audio.apply_event(&property(2, "duration", json!(60.0)));
        audio.apply_event(&property(10, "path", json!("/media/song.mp3")));
        audio.apply_event(&property(4, "volume", json!(140.0)));
        assert_eq!(audio.state.volume, 100.0);
        audio.apply_event(&property(6, "speed", json!(9.0)));
        assert_eq!(audio.state.speed, 4.0);
        audio.apply_event(&property(7, "fullscreen", json!(true)));
        assert!(!audio.state.fullscreen);
        let outcome = audio.apply_control(&MpvControlAction::SetFullscreen { fullscreen: true });
        assert!(outcome.commands.is_empty());
        let outcome = audio.apply_control(&MpvControlAction::ShowWindow {});
        assert!(outcome.commands.is_empty());
    }

    #[test]
    fn core_end_file_error_and_replay() {
        let mut core = SessionCore::new(
            "session-error".to_string(),
            source(MediaSourceKind::Queue, 1),
            false,
            &options(),
        );
        core.apply_event(&property(10, "path", json!("/media/bad.mkv")));
        let out = core.apply_event(
            &json!({"event": "end-file", "reason": "error", "file_error": "unrecognized file format"}),
        );
        assert!(out.changed);
        assert_eq!(core.state.status, MpvSessionStatus::Error);
        assert_eq!(
            core.state.error.as_deref(),
            Some("player.mpv_failed: unrecognized file format")
        );
        let replay = core.apply_control(&MpvControlAction::Replay {});
        assert!(replay.commands.is_empty());
    }

    #[test]
    fn core_replay_resets_ended_state() {
        let mut core = SessionCore::new(
            "session-replay".to_string(),
            source(MediaSourceKind::Queue, 2),
            false,
            &options(),
        );
        core.apply_event(&json!({"event": "file-loaded"}));
        core.apply_event(&property(2, "duration", json!(30.0)));
        core.apply_event(&property(1, "time-pos", json!(30.0)));
        core.apply_event(&property(8, "eof-reached", json!(true)));
        assert_eq!(core.state.status, MpvSessionStatus::Ended);
        let outcome = core.apply_control(&MpvControlAction::Replay {});
        assert!(outcome.changed && outcome.force);
        assert_eq!(outcome.commands.len(), 2);
        assert_eq!(core.state.status, MpvSessionStatus::Playing);
        assert_eq!(core.state.position, 0.0);
    }

    #[test]
    fn core_loop_keeps_playing_at_eof() {
        let mut core = SessionCore::new(
            "session-loop".to_string(),
            source(MediaSourceKind::History, 3),
            true,
            &MpvStartOptions {
                loop_playback: true,
                ..MpvStartOptions::default()
            },
        );
        core.apply_event(&json!({"event": "file-loaded"}));
        core.apply_event(&property(2, "duration", json!(5.0)));
        core.apply_event(&property(8, "eof-reached", json!(true)));
        assert_eq!(core.state.status, MpvSessionStatus::Playing);
        let outcome = core.apply_control(&MpvControlAction::SetLoop {
            loop_playback: false,
        });
        assert_eq!(core.state.status, MpvSessionStatus::Ended);
        assert_eq!(outcome.commands.len(), 1);
        let command = outcome.commands[0].to_string();
        assert!(command.contains("\"loop-file\""));
        assert!(command.contains("\"no\""));
    }

    #[test]
    fn controls_clamp_and_emit_expected_ipc_commands() {
        let mut core = SessionCore::new(
            "session-control".to_string(),
            source(MediaSourceKind::Queue, 4),
            false,
            &options(),
        );
        core.apply_event(&json!({"event": "file-loaded"}));
        core.apply_event(&property(2, "duration", json!(100.0)));

        let seek = core.apply_control(&MpvControlAction::Seek { seconds: 250.0 });
        assert_eq!(core.state.position, 100.0);
        assert_eq!(seek.commands[0]["command"][0], "seek");

        // Controls send commands only; state follows mpv's property-change
        // events so a rejected command can never surface in the UI.
        let volume = core.apply_control(&MpvControlAction::SetVolume { volume: -5.0 });
        assert!(!volume.changed);
        assert_eq!(volume.commands[0]["command"][2], 0.0);
        assert_eq!(core.state.volume, 70.0);
        core.apply_event(&property(4, "volume", json!(0.0)));
        assert_eq!(core.state.volume, 0.0);

        let speed = core.apply_control(&MpvControlAction::SetSpeed { speed: 99.0 });
        assert!(!speed.changed);
        assert_eq!(speed.commands[0]["command"][2], 4.0);
        assert_eq!(core.state.speed, 1.25);
        core.apply_event(&property(6, "speed", json!(4.0)));
        assert_eq!(core.state.speed, 4.0);

        let muted = core.apply_control(&MpvControlAction::SetMuted { muted: true });
        assert!(!muted.changed);
        assert_eq!(muted.commands[0]["command"][1], "mute");
        assert!(!core.state.muted);
        core.apply_event(&property(5, "mute", json!(true)));
        assert!(core.state.muted);

        let paused = core.apply_control(&MpvControlAction::SetPaused { paused: true });
        assert!(!paused.changed);
        assert_eq!(paused.commands[0]["command"][1], "pause");
        assert_eq!(core.state.status, MpvSessionStatus::Playing);
        core.apply_event(&property(3, "pause", json!(true)));
        assert_eq!(core.state.status, MpvSessionStatus::Paused);

        let fs = core.apply_control(&MpvControlAction::SetFullscreen { fullscreen: true });
        assert!(!fs.changed);
        assert_eq!(fs.commands[0]["command"][1], "fullscreen");
        assert!(!core.state.fullscreen);
        core.apply_event(&property(7, "fullscreen", json!(true)));
        assert!(core.state.fullscreen);
    }

    #[test]
    fn wire_types_match_frontend_contract() {
        let state = MpvSessionState {
            session_id: "session-1234".to_string(),
            source: source(MediaSourceKind::Queue, 5),
            is_audio: false,
            has_window: true,
            status: MpvSessionStatus::Playing,
            position: 1.0,
            duration: 2.0,
            volume: 100.0,
            muted: false,
            speed: 1.0,
            loop_playback: true,
            fullscreen: false,
            buffering: false,
            error: None,
        };
        let value = serde_json::to_value(&state).unwrap();
        assert_eq!(value["sessionId"], "session-1234");
        assert_eq!(value["source"]["kind"], "queue");
        assert_eq!(value["isAudio"], false);
        assert_eq!(value["hasWindow"], true);
        assert_eq!(value["loop"], true);
        assert!(value.get("loopPlayback").is_none());

        let action: MpvControlAction =
            serde_json::from_value(json!({"type": "setLoop", "loop": true})).unwrap();
        assert!(matches!(
            action,
            MpvControlAction::SetLoop {
                loop_playback: true
            }
        ));
        let action: MpvControlAction = serde_json::from_value(json!({"type": "replay"})).unwrap();
        assert!(matches!(action, MpvControlAction::Replay {}));
        let action: MpvControlAction =
            serde_json::from_value(json!({"type": "showWindow"})).unwrap();
        assert!(matches!(action, MpvControlAction::ShowWindow {}));

        let info = MediaStreamInfoForTest::sample();
        let value = serde_json::to_value(info).unwrap();
        assert_eq!(value["backend"], "mpv");
        assert_eq!(value["source"]["kind"], "history");
    }

    struct MediaStreamInfoForTest;
    impl MediaStreamInfoForTest {
        fn sample() -> crate::models::MediaStreamInfo {
            crate::models::MediaStreamInfo {
                url: String::new(),
                mime: "video/mp4".to_string(),
                title: "clip".to_string(),
                is_audio: false,
                transcoded: false,
                file_path: "/media/clip.mp4".to_string(),
                thumbnail: String::new(),
                subtitles: Vec::new(),
                backend: PlaybackBackend::Mpv,
                source: Some(source(MediaSourceKind::History, 8)),
            }
        }
    }

    struct RecordingSink {
        states: Mutex<Vec<MpvSessionState>>,
        exits: Mutex<Vec<MpvExitInfo>>,
    }

    impl RecordingSink {
        fn new() -> Arc<Self> {
            Arc::new(Self {
                states: Mutex::new(Vec::new()),
                exits: Mutex::new(Vec::new()),
            })
        }

        fn wait_for_state<F: Fn(&MpvSessionState) -> bool>(
            &self,
            predicate: F,
        ) -> Option<MpvSessionState> {
            let deadline = Instant::now() + Duration::from_secs(6);
            while Instant::now() < deadline {
                if let Some(state) = lock(&self.states)
                    .iter()
                    .rev()
                    .find(|state| predicate(state))
                    .cloned()
                {
                    return Some(state);
                }
                thread::sleep(Duration::from_millis(25));
            }
            None
        }

        fn wait_for_exit(&self) -> Option<MpvExitInfo> {
            let deadline = Instant::now() + Duration::from_secs(6);
            while Instant::now() < deadline {
                if let Some(exit) = lock(&self.exits).first().cloned() {
                    return Some(exit);
                }
                thread::sleep(Duration::from_millis(25));
            }
            None
        }

        fn state_count(&self) -> usize {
            lock(&self.states).len()
        }

        /// Waits for a matching state that was recorded after `start` so a
        /// previous phase with the same status cannot satisfy the wait.
        fn wait_for_state_after<F: Fn(&MpvSessionState) -> bool>(
            &self,
            start: usize,
            predicate: F,
        ) -> Option<MpvSessionState> {
            let deadline = Instant::now() + Duration::from_secs(8);
            while Instant::now() < deadline {
                let states = lock(&self.states);
                if let Some(state) = states.iter().skip(start).find(|state| predicate(state)) {
                    return Some(state.clone());
                }
                drop(states);
                thread::sleep(Duration::from_millis(25));
            }
            None
        }
    }

    impl EventSink for RecordingSink {
        fn emit_state(&self, state: &MpvSessionState) {
            lock(&self.states).push(state.clone());
        }

        fn emit_exit(&self, info: &MpvExitInfo) {
            lock(&self.exits).push(info.clone());
        }
    }

    /// Builds a short silent PCM WAV without external tools.
    fn write_test_wav(path: &Path, seconds: u32) {
        let sample_rate = 8_000u32;
        let samples = sample_rate * seconds;
        let data_len = samples * 2;
        let mut bytes = Vec::with_capacity(44 + data_len as usize);
        bytes.extend_from_slice(b"RIFF");
        bytes.extend_from_slice(&(36 + data_len).to_le_bytes());
        bytes.extend_from_slice(b"WAVEfmt ");
        bytes.extend_from_slice(&16u32.to_le_bytes());
        bytes.extend_from_slice(&1u16.to_le_bytes());
        bytes.extend_from_slice(&1u16.to_le_bytes());
        bytes.extend_from_slice(&sample_rate.to_le_bytes());
        bytes.extend_from_slice(&(sample_rate * 2).to_le_bytes());
        bytes.extend_from_slice(&2u16.to_le_bytes());
        bytes.extend_from_slice(&16u16.to_le_bytes());
        bytes.extend_from_slice(b"data");
        bytes.extend_from_slice(&data_len.to_le_bytes());
        bytes.resize(44 + data_len as usize, 0);
        fs::write(path, bytes).unwrap();
    }

    #[test]
    fn mpv_session_round_trip_when_mpv_is_installed() {
        let Some(mpv_path) = MpvManager::new()
            .resolve_mpv(Path::new("/nonexistent-zylra-app-data"))
            .0
        else {
            return;
        };
        static NEXT_ID: AtomicUsize = AtomicUsize::new(1);
        let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
        let wav =
            std::env::temp_dir().join(format!("zylra-mpv-test-{}-{id}.wav", std::process::id()));
        write_test_wav(&wav, 6);
        let sink = RecordingSink::new();
        let manager = Arc::new(MpvManager::new());
        let session_id = format!("test-session-{}-{id}", std::process::id());
        let state = manager
            .start(
                sink.clone(),
                session_id.clone(),
                source(MediaSourceKind::Queue, 1),
                wav.clone(),
                "Test tone".to_string(),
                true,
                MpvStartOptions {
                    start_seconds: 0.0,
                    volume: 50.0,
                    muted: true,
                    speed: 1.0,
                    loop_playback: false,
                },
                mpv_path,
                Vec::new(),
                vec![
                    "--vo=null".to_string(),
                    "--ao=null".to_string(),
                    "--audio-display=no".to_string(),
                ],
            )
            .expect("mpv session starts");
        assert_eq!(state.session_id, session_id);
        assert_eq!(state.status, MpvSessionStatus::Starting);
        assert!(state.is_audio);
        assert!(!state.has_window);

        let loaded = sink
            .wait_for_state(|state| {
                state.status == MpvSessionStatus::Playing && state.duration > 0.0
            })
            .expect("mpv reports playing");
        assert!(
            loaded.duration > 0.0,
            "duration observed: {}",
            loaded.duration
        );
        assert!(loaded.volume <= 100.0);

        // Stale sessions are ignored and never disturb the active one.
        manager.control(
            "unknown-session",
            MpvControlAction::SetPaused { paused: true },
        );
        manager.control(&session_id, MpvControlAction::SetPaused { paused: true });
        let paused = sink
            .wait_for_state(|state| state.status == MpvSessionStatus::Paused)
            .expect("mpv pauses");
        assert_eq!(paused.session_id, session_id);

        manager.control(&session_id, MpvControlAction::SetPaused { paused: false });
        sink.wait_for_state(|state| state.status == MpvSessionStatus::Playing)
            .expect("mpv resumes");

        manager.control(&session_id, MpvControlAction::Seek { seconds: 1.0 });
        manager.control(&session_id, MpvControlAction::SetVolume { volume: 75.0 });
        manager.control(&session_id, MpvControlAction::SetSpeed { speed: 1.5 });
        manager.control(
            &session_id,
            MpvControlAction::SetLoop {
                loop_playback: true,
            },
        );
        let updated = sink
            .wait_for_state(|state| {
                state.loop_playback
                    && (state.volume - 75.0).abs() < 0.5
                    && (state.speed - 1.5).abs() < 0.01
            })
            .expect("controls applied");
        assert!(updated.loop_playback);

        manager.stop(&session_id);
        let exit = sink.wait_for_exit().expect("stopped exit emitted");
        assert_eq!(exit.session_id, session_id);
        assert_eq!(exit.reason, MpvExitReason::Stopped);
        assert!(manager.session_state().is_none());
        // Repeated stop after teardown is harmless and does not revive a session.
        manager.stop(&session_id);
        let _ = fs::remove_file(&wav);
    }

    static REAL_MPV_TEST_ID: AtomicUsize = AtomicUsize::new(1);

    fn installed_mpv() -> Option<PathBuf> {
        MpvManager::new()
            .resolve_mpv(Path::new("/nonexistent-zylra-app-data"))
            .0
    }

    fn test_media_path(suffix: &str) -> PathBuf {
        let id = REAL_MPV_TEST_ID.fetch_add(1, Ordering::Relaxed);
        std::env::temp_dir().join(format!(
            "zylra-mpv-test-{}-{id}-{suffix}",
            std::process::id()
        ))
    }

    fn test_session_id(kind: &str) -> String {
        let id = REAL_MPV_TEST_ID.fetch_add(1, Ordering::Relaxed);
        format!("test-{kind}-{}-{id}", std::process::id())
    }

    fn null_output_args() -> Vec<String> {
        vec![
            "--vo=null".to_string(),
            "--ao=null".to_string(),
            "--audio-display=no".to_string(),
        ]
    }

    fn playback_options(loop_playback: bool) -> MpvStartOptions {
        MpvStartOptions {
            start_seconds: 0.0,
            volume: 50.0,
            muted: true,
            speed: 1.0,
            loop_playback,
        }
    }

    fn start_audio_session(
        manager: &Arc<MpvManager>,
        sink: &Arc<RecordingSink>,
        mpv_path: &Path,
        session_id: &str,
        media: PathBuf,
        loop_playback: bool,
    ) -> MpvSessionState {
        manager
            .start(
                sink.clone(),
                session_id.to_string(),
                source(MediaSourceKind::Queue, 1),
                media,
                "Test tone".to_string(),
                true,
                playback_options(loop_playback),
                mpv_path.to_path_buf(),
                Vec::new(),
                null_output_args(),
            )
            .expect("mpv session starts")
    }

    #[cfg(unix)]
    fn expected_endpoint_dir(session_id: &str) -> Option<PathBuf> {
        let name = format!(
            "zylra-mpv-{}-{}",
            std::process::id(),
            endpoint_token(session_id)
        );
        let mut dir = std::env::temp_dir().join(&name);
        if dir.join("ipc.sock").as_os_str().len() > 90 {
            dir = PathBuf::from("/tmp").join(&name);
        }
        Some(dir)
    }

    #[cfg(not(unix))]
    fn expected_endpoint_dir(_session_id: &str) -> Option<PathBuf> {
        None
    }

    #[cfg(target_os = "linux")]
    fn process_uses_endpoint(endpoint_dir: &Path) -> bool {
        let needle = endpoint_dir.to_string_lossy().into_owned();
        let Ok(entries) = fs::read_dir("/proc") else {
            return false;
        };
        for entry in entries.flatten() {
            let is_pid = entry
                .file_name()
                .to_str()
                .is_some_and(|name| !name.is_empty() && name.chars().all(|c| c.is_ascii_digit()));
            if !is_pid {
                continue;
            }
            let Ok(cmdline) = fs::read(entry.path().join("cmdline")) else {
                continue;
            };
            if String::from_utf8_lossy(&cmdline).contains(&needle) {
                return true;
            }
        }
        false
    }

    #[cfg(not(target_os = "linux"))]
    fn process_uses_endpoint(_endpoint_dir: &Path) -> bool {
        false
    }

    #[test]
    fn mpv_reaches_eof_and_replays_when_mpv_is_installed() {
        let Some(mpv_path) = installed_mpv() else {
            return;
        };
        let wav = test_media_path("eof-replay.wav");
        write_test_wav(&wav, 2);
        let manager = Arc::new(MpvManager::new());
        let sink = RecordingSink::new();
        let session_id = test_session_id("eof-replay");
        let started =
            start_audio_session(&manager, &sink, &mpv_path, &session_id, wav.clone(), false);
        assert_eq!(started.session_id, session_id);

        let loaded = sink
            .wait_for_state(|state| {
                state.status == MpvSessionStatus::Playing && state.duration > 0.0
            })
            .expect("mpv reports playing");
        assert!(
            loaded.duration > 1.5,
            "duration observed: {}",
            loaded.duration
        );

        let ended = sink
            .wait_for_state(|state| state.status == MpvSessionStatus::Ended)
            .expect("mpv reports ended at EOF");
        assert!(ended.error.is_none(), "{:?}", ended.error);
        assert!(
            ended.position > 1.0,
            "ended position should be near the end: {}",
            ended.position
        );

        let before_replay = sink.state_count();
        manager.control(&session_id, MpvControlAction::Replay {});
        sink.wait_for_state_after(before_replay, |state| {
            state.status == MpvSessionStatus::Playing && state.position < 0.5
        })
        .expect("replay restarts from the beginning");
        let ended_again = sink
            .wait_for_state_after(before_replay, |state| {
                state.status == MpvSessionStatus::Ended
            })
            .expect("replayed playback reaches EOF again");
        assert!(ended_again.error.is_none(), "{:?}", ended_again.error);
        assert!(
            ended_again.position > 1.0,
            "replayed position should reach the end: {}",
            ended_again.position
        );

        manager.stop(&session_id);
        let exit = sink.wait_for_exit().expect("stopped exit emitted");
        assert_eq!(exit.reason, MpvExitReason::Stopped);
        let _ = fs::remove_file(&wav);
    }

    #[test]
    fn mpv_loop_playback_crosses_eof_until_disabled_when_mpv_is_installed() {
        let Some(mpv_path) = installed_mpv() else {
            return;
        };
        let wav = test_media_path("loop-eof.wav");
        write_test_wav(&wav, 1);
        let manager = Arc::new(MpvManager::new());
        let sink = RecordingSink::new();
        let session_id = test_session_id("loop-eof");
        start_audio_session(&manager, &sink, &mpv_path, &session_id, wav.clone(), true);
        sink.wait_for_state(|state| {
            state.status == MpvSessionStatus::Playing && state.duration > 0.0
        })
        .expect("mpv reports playing");

        // The one-second clip must survive at least two end-of-file boundaries
        // without entering Ended while loop playback is enabled.
        let deadline = Instant::now() + Duration::from_millis(2600);
        while Instant::now() < deadline {
            let states = lock(&sink.states);
            for state in states.iter() {
                assert_ne!(
                    state.status,
                    MpvSessionStatus::Ended,
                    "looping playback must not report ended"
                );
            }
            drop(states);
            thread::sleep(Duration::from_millis(40));
        }
        assert_eq!(
            manager.session_state().map(|state| state.status),
            Some(MpvSessionStatus::Playing)
        );

        let before_disable = sink.state_count();
        manager.control(
            &session_id,
            MpvControlAction::SetLoop {
                loop_playback: false,
            },
        );
        let ended = sink
            .wait_for_state_after(before_disable, |state| {
                state.status == MpvSessionStatus::Ended
            })
            .expect("mpv ends once loop playback is disabled");
        assert!(ended.error.is_none(), "{:?}", ended.error);

        manager.stop(&session_id);
        let exit = sink.wait_for_exit().expect("stopped exit emitted");
        assert_eq!(exit.reason, MpvExitReason::Stopped);
        let _ = fs::remove_file(&wav);
    }

    #[test]
    fn mpv_corrupt_media_fails_with_structured_error_when_mpv_is_installed() {
        let Some(mpv_path) = installed_mpv() else {
            return;
        };
        let broken = test_media_path("broken.wav");
        fs::write(&broken, b"this is not a playable wave file").unwrap();
        let manager = Arc::new(MpvManager::new());
        let sink = RecordingSink::new();
        let session_id = test_session_id("broken");
        let _ = start_audio_session(
            &manager,
            &sink,
            &mpv_path,
            &session_id,
            broken.clone(),
            false,
        );

        let failed = sink
            .wait_for_state(|state| state.status == MpvSessionStatus::Error)
            .expect("mpv reports a playback error");
        let message = failed.error.unwrap_or_default();
        assert!(
            message.starts_with("player.mpv_failed:"),
            "unexpected error: {message}"
        );
        let exit = sink.wait_for_exit().expect("failed mpv exits");
        assert_eq!(exit.reason, MpvExitReason::Error);
        assert!(
            exit.error
                .as_deref()
                .unwrap_or_default()
                .starts_with("player.mpv_failed:"),
            "unexpected exit error: {:?}",
            exit.error
        );
        assert!(manager.session_state().is_none());
        if let Some(endpoint) = expected_endpoint_dir(&session_id) {
            assert!(
                !endpoint.exists(),
                "failed session endpoint must be removed"
            );
        }
        let _ = fs::remove_file(&broken);
    }

    #[cfg(unix)]
    #[test]
    fn mpv_replacement_and_immediate_stop_leave_no_orphans_when_mpv_is_installed() {
        let Some(mpv_path) = installed_mpv() else {
            return;
        };
        let manager = Arc::new(MpvManager::new());

        let path_a = test_media_path("replace-a.wav");
        write_test_wav(&path_a, 20);
        let sink_a = RecordingSink::new();
        let id_a = test_session_id("replace-a");
        let state_a =
            start_audio_session(&manager, &sink_a, &mpv_path, &id_a, path_a.clone(), false);
        assert_eq!(state_a.session_id, id_a);
        let endpoint_a = expected_endpoint_dir(&id_a).expect("unix endpoint dir");

        let path_b = test_media_path("replace-b.wav");
        write_test_wav(&path_b, 20);
        let sink_b = RecordingSink::new();
        let id_b = test_session_id("replace-b");
        let _ = start_audio_session(&manager, &sink_b, &mpv_path, &id_b, path_b.clone(), false);
        let replaced = sink_a.wait_for_exit().expect("replaced session stops");
        assert_eq!(replaced.session_id, id_a);
        assert_eq!(replaced.reason, MpvExitReason::Stopped);
        assert!(
            !endpoint_a.exists(),
            "replaced session endpoint must be cleaned"
        );
        sink_b
            .wait_for_state(|state| {
                state.status == MpvSessionStatus::Playing && state.duration > 0.0
            })
            .expect("replacement session plays");
        let endpoint_b = expected_endpoint_dir(&id_b).expect("unix endpoint dir");
        manager.stop(&id_b);
        let stopped_b = sink_b.wait_for_exit().expect("replacement stops");
        assert_eq!(stopped_b.reason, MpvExitReason::Stopped);
        assert!(manager.session_state().is_none());
        assert!(!endpoint_b.exists());

        let path_c = test_media_path("replace-c.wav");
        write_test_wav(&path_c, 20);
        let sink_c = RecordingSink::new();
        let id_c = test_session_id("replace-c");
        let state_c =
            start_audio_session(&manager, &sink_c, &mpv_path, &id_c, path_c.clone(), false);
        assert_eq!(state_c.session_id, id_c);
        let endpoint_c = expected_endpoint_dir(&id_c).expect("unix endpoint dir");
        manager.stop(&id_c);
        let stopped_c = sink_c.wait_for_exit().expect("immediate stop exits");
        assert_eq!(stopped_c.reason, MpvExitReason::Stopped);
        assert!(!endpoint_c.exists());

        for endpoint in [&endpoint_a, &endpoint_b, &endpoint_c] {
            let deadline = Instant::now() + Duration::from_secs(4);
            while process_uses_endpoint(endpoint) && Instant::now() < deadline {
                thread::sleep(Duration::from_millis(30));
            }
            assert!(
                !process_uses_endpoint(endpoint),
                "mpv process for {} must be reaped",
                endpoint.display()
            );
        }
        let _ = fs::remove_file(&path_a);
        let _ = fs::remove_file(&path_b);
        let _ = fs::remove_file(&path_c);
    }

    #[test]
    fn ipc_reader_keeps_non_utf8_and_skips_oversized_lines() {
        let mut input = Vec::new();
        input.extend_from_slice(b"{\"event\":\"ok\"}\n");
        input.extend_from_slice(b"{\"path\":\"bad\xff\xfe\"}\n");
        input.extend(vec![b'x'; MAX_IPC_LINE_BYTES + 16]);
        input.push(b'\n');
        input.extend_from_slice(b"{\"event\":\"after\"}\n");
        let mut reader = BufReader::new(input.as_slice());
        let mut line = Vec::new();

        assert!(read_ipc_line(&mut reader, &mut line).unwrap());
        assert_eq!(line, b"{\"event\":\"ok\"}");
        assert!(read_ipc_line(&mut reader, &mut line).unwrap());
        assert_eq!(line, b"{\"path\":\"bad\xff\xfe\"}");
        assert!(read_ipc_line(&mut reader, &mut line).unwrap());
        assert!(
            line.is_empty(),
            "oversized line must be skipped, not parsed"
        );
        assert!(read_ipc_line(&mut reader, &mut line).unwrap());
        assert_eq!(line, b"{\"event\":\"after\"}");
        assert!(!read_ipc_line(&mut reader, &mut line).unwrap());
    }

    #[test]
    fn version_parser_enforces_minimum_supported_release() {
        assert_eq!(parse_mpv_version("0.37.0"), Some((0, 37, 0)));
        assert_eq!(parse_mpv_version("mpv 0.36.0"), Some((0, 36, 0)));
        assert_eq!(parse_mpv_version("v0.34.0-g1234"), Some((0, 34, 0)));
        assert_eq!(parse_mpv_version("0.34"), Some((0, 34, 0)));
        assert_eq!(parse_mpv_version("nonsense"), None);
        assert!(mpv_version_supported("0.34.0"));
        assert!(mpv_version_supported("0.37.0"));
        assert!(!mpv_version_supported("0.33.9"));
        assert!(!mpv_version_supported("unknown"));
    }

    #[test]
    fn version_line_must_identify_mpv() {
        assert_eq!(
            parse_mpv_version_line("mpv 0.38.0 Copyright (C) 2000-2024"),
            Some("0.38.0".to_string())
        );
        assert_eq!(
            parse_mpv_version_line("mpv v0.37.0"),
            Some("v0.37.0".to_string())
        );
        assert_eq!(parse_mpv_version_line("Qt version 5.15.2"), None);
        assert_eq!(parse_mpv_version_line(""), None);
    }

    #[test]
    fn stop_before_start_cancels_only_the_pending_session() {
        let manager = Arc::new(MpvManager::new());
        let sink = RecordingSink::new();
        let pending_id = "pending-session-1";
        manager.stop(pending_id);

        let declined = manager
            .start(
                sink.clone(),
                pending_id.to_string(),
                source(MediaSourceKind::Queue, 1),
                PathBuf::from("missing.mp4"),
                "clip".to_string(),
                false,
                MpvStartOptions::default(),
                PathBuf::from("/nonexistent-zylra-mpv"),
                Vec::new(),
                Vec::new(),
            )
            .unwrap_err();
        assert!(declined.starts_with("player.mpv_stopped:"), "{declined}");
        assert!(declined.contains("stopped before it started"), "{declined}");
        assert!(manager.session_state().is_none());

        // An unrelated session still reaches normal spawn handling.
        let other = manager
            .start(
                sink,
                "other-session-1".to_string(),
                source(MediaSourceKind::Queue, 2),
                PathBuf::from("missing.mp4"),
                "clip".to_string(),
                false,
                MpvStartOptions::default(),
                PathBuf::from("/nonexistent-zylra-mpv"),
                Vec::new(),
                Vec::new(),
            )
            .unwrap_err();
        assert!(other.contains("cannot start mpv"), "{other}");

        for index in 0..(CANCELLED_START_LIMIT + 4) {
            manager.stop(&format!("pending-{index:08}"));
        }
        assert_eq!(
            lock(&manager.state).cancelled_starts.len(),
            CANCELLED_START_LIMIT
        );
    }

    #[test]
    fn isolated_package_paths_are_rejected() {
        #[cfg(target_os = "linux")]
        {
            assert!(is_isolated_package_path(Path::new("/snap/bin/mpv")));
            assert!(is_isolated_package_path(Path::new(
                "/var/lib/flatpak/exports/bin/io.mpv.Mpv"
            )));
            assert!(is_isolated_package_path(Path::new(
                "/home/user/.local/share/flatpak/exports/bin/io.mpv.Mpv"
            )));
        }
        assert!(!is_isolated_package_path(Path::new("/usr/bin/mpv")));
    }

    #[cfg(unix)]
    #[test]
    fn endpoint_liveness_distinguishes_running_and_missing_pids() {
        assert!(endpoint_pid_is_alive(std::process::id()));
        assert!(!endpoint_pid_is_alive(0));
        assert!(!endpoint_pid_is_alive(u32::MAX / 2));
    }

    #[test]
    fn manager_caches_mpv_discovery_result() {
        let manager = MpvManager::new();
        let dir = Path::new("/nonexistent-zylra-app-data-cache-test");
        let first = manager.status(dir);
        let second = manager.status(dir);
        assert_eq!(first.available, second.available);
        let cache = lock(&manager.discovery);
        let entry = cache.as_ref().expect("discovery result is cached");
        assert_eq!(entry.app_data_dir, dir);
    }

    #[test]
    fn manager_is_available_matches_cached_status() {
        let dir = Path::new("/nonexistent-zylra-app-data-availability-test");
        let unavailable = MpvManager::new();
        *lock(&unavailable.discovery) = Some(DiscoveryCache {
            app_data_dir: dir.to_path_buf(),
            path: None,
            version: None,
        });
        assert!(!unavailable.is_available(dir));
        assert!(!unavailable.status(dir).available);

        let available = MpvManager::new();
        *lock(&available.discovery) = Some(DiscoveryCache {
            app_data_dir: dir.to_path_buf(),
            path: Some(PathBuf::from("/opt/fake/mpv")),
            version: Some("0.37.0".to_string()),
        });
        assert!(available.is_available(dir));
        assert_eq!(available.status(dir).path.as_deref(), Some("/opt/fake/mpv"));
    }

    #[cfg(unix)]
    fn test_session_with_child(
        session_id: &str,
        pending: Vec<(u64, PendingCommand)>,
    ) -> (Arc<MpvSession>, Arc<RecordingSink>) {
        let child = Command::new("sleep")
            .arg("30")
            .spawn()
            .expect("spawn sleep stand-in for mpv");
        let sink = RecordingSink::new();
        let session = Arc::new(MpvSession {
            session_id: session_id.to_string(),
            sink: sink.clone(),
            child: Mutex::new(child),
            control_tx: Mutex::new(None),
            inner: Mutex::new(SessionInner {
                core: SessionCore::new(
                    session_id.to_string(),
                    source(MediaSourceKind::Queue, 1),
                    false,
                    &options(),
                ),
                finished: false,
                last_emit: Instant::now(),
                next_request_id: 0,
                pending_commands: pending.into_iter().collect(),
            }),
            exited: AtomicBool::new(false),
            stop_requested: AtomicBool::new(false),
            endpoint_dir: None,
        });
        (session, sink)
    }

    #[cfg(unix)]
    #[test]
    fn rejected_mpv_command_does_not_end_session() {
        let (session, sink) = test_session_with_child(
            "reject-session",
            vec![(
                7,
                PendingCommand {
                    label: "seek".to_string(),
                    sent_at: Instant::now(),
                },
            )],
        );
        let outcome =
            session.handle_mpv_event(&json!({"request_id": 7, "error": "property unavailable"}));
        assert!(!outcome.changed);
        assert!(!session.exited.load(Ordering::SeqCst));
        assert_eq!(session.snapshot().status, MpvSessionStatus::Starting);
        assert!(lock(&session.inner).pending_commands.is_empty());
        assert!(lock(&sink.exits).is_empty());
        let _ = lock(&session.child).kill();
    }

    #[cfg(unix)]
    #[test]
    fn watchdog_kills_unresponsive_mpv_after_failing_session() {
        let (session, sink) = test_session_with_child(
            "watchdog-session",
            vec![(
                3,
                PendingCommand {
                    label: "pause".to_string(),
                    sent_at: Instant::now() - COMMAND_REPLY_TIMEOUT - Duration::from_secs(1),
                },
            )],
        );
        spawn_command_watchdog(&session);
        let exit = sink.wait_for_exit().expect("watchdog emits exit");
        assert_eq!(exit.reason, MpvExitReason::Error);
        assert!(
            exit.error
                .unwrap_or_default()
                .contains("did not reply to pause"),
            "exit error should name the unanswered command"
        );
        let deadline = Instant::now() + Duration::from_secs(3);
        let mut reaped = false;
        while Instant::now() < deadline {
            let mut child = lock(&session.child);
            if let Ok(Some(status)) = child.try_wait() {
                assert!(!status.success(), "watchdog must terminate mpv");
                reaped = true;
                break;
            }
            drop(child);
            thread::sleep(Duration::from_millis(20));
        }
        assert!(reaped, "watchdog must kill the unresponsive process");
    }

    #[cfg(unix)]
    #[test]
    fn watchdog_grants_full_reply_window_to_commands_queued_before_connect() {
        let (session, sink) = test_session_with_child(
            "watchdog-queued",
            vec![(
                4,
                PendingCommand {
                    label: "pause".to_string(),
                    sent_at: Instant::now() - COMMAND_REPLY_TIMEOUT - Duration::from_secs(1),
                },
            )],
        );
        session.restart_pending_command_clock();
        spawn_command_watchdog(&session);
        thread::sleep(Duration::from_millis(350));
        assert!(
            lock(&sink.exits).is_empty(),
            "a command queued before IPC connected must not expire instantly"
        );
        let _ = lock(&session.child).kill();
        session.finish_exit(MpvExitReason::Stopped, None);
    }
}
