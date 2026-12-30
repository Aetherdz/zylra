//! Dev-only headless driver for the real Zylra IDM engine.
//!
//! Compiles `src-tauri/src/idm_engine.rs` verbatim through `#[path]` with tiny
//! shims for the crate items it references (errors, checksum, models, validate),
//! so the benchmark runs the same code the app runs without Tauri.

#[path = "../../../src-tauri/src/errors.rs"]
mod errors;

#[path = "../../../src-tauri/src/idm_engine.rs"]
mod idm_engine;

mod checksum {
    use std::fs::File;
    use std::io::Read;
    use std::path::Path;

    use sha2::{Digest, Sha256};

    use crate::errors::raise;

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum ChecksumAlgorithm {
        Sha256,
        Sha1,
        Md5,
    }

    impl ChecksumAlgorithm {
        pub fn label(self) -> &'static str {
            match self {
                Self::Sha256 => "SHA-256",
                Self::Sha1 => "SHA-1",
                Self::Md5 => "MD5",
            }
        }
    }

    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct ExpectedChecksum {
        pub algorithm: ChecksumAlgorithm,
        pub digest: String,
    }

    /// Bench-only shim: the benchmark never passes an expected checksum, so
    /// SHA-256 is enough to keep the engine's verification path compiling.
    pub fn verify_file(path: &Path, expected: &ExpectedChecksum) -> Result<String, String> {
        if expected.algorithm != ChecksumAlgorithm::Sha256 {
            return Err("engine-bench shim only verifies SHA-256".to_string());
        }
        let mut file =
            File::open(path).map_err(|error| format!("cannot read file for checksum: {error}"))?;
        let mut hasher = Sha256::new();
        let mut buffer = [0u8; 64 * 1024];
        loop {
            let read = file
                .read(&mut buffer)
                .map_err(|error| format!("cannot read file for checksum: {error}"))?;
            if read == 0 {
                break;
            }
            hasher.update(&buffer[..read]);
        }
        let actual: String = hasher
            .finalize()
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect();
        if actual.eq_ignore_ascii_case(expected.digest.trim()) {
            Ok(actual)
        } else {
            Err(raise(
                "checksum.mismatch",
                format!(
                    "expected {} {}, got {}",
                    expected.algorithm.label(),
                    expected.digest,
                    actual
                ),
            ))
        }
    }
}

mod models {
    use serde::{Deserialize, Serialize};

    #[derive(Clone)]
    pub struct RequestContext {
        pub referrer: String,
        pub user_agent: String,
        pub cookie: String,
        pub captured_url: String,
    }

    #[derive(Debug, Clone, Serialize, Deserialize)]
    #[serde(rename_all = "camelCase")]
    pub struct SegmentRecord {
        pub index: u32,
        pub start: u64,
        pub end: u64,
        pub downloaded: u64,
    }

    #[derive(Debug, Clone, Serialize, Deserialize)]
    #[serde(rename_all = "camelCase")]
    pub struct SegmentTelemetry {
        pub index: u32,
        pub start: u64,
        pub end: u64,
        pub downloaded: u64,
        pub active: bool,
    }

    #[derive(Debug, Clone, Serialize, Deserialize)]
    #[serde(rename_all = "camelCase")]
    pub struct DownloadTelemetry {
        pub id: i64,
        pub downloaded_bytes: u64,
        pub total_bytes: u64,
        pub percent: f64,
        pub speed_bps: u64,
        pub eta: String,
        pub connections_active: u32,
        pub fragment_index: Option<u32>,
        pub fragment_count: Option<u32>,
    }
}

mod util {
    use sha2::{Digest, Sha256};
    use std::fs::File;
    use std::io::Read;
    use std::path::Path;

    pub fn sha256_file(path: &Path) -> Result<String, String> {
        let mut file = File::open(path).map_err(|e| format!("cannot open: {e}"))?;
        let mut hasher = Sha256::new();
        let mut buffer = [0_u8; 64 * 1024];
        loop {
            let read = file.read(&mut buffer).map_err(|e| format!("cannot read: {e}"))?;
            if read == 0 {
                break;
            }
            hasher.update(&buffer[..read]);
        }
        Ok(hasher.finalize().iter().map(|b| format!("{b:02x}")).collect())
    }
}

mod validate {
    use std::path::{Component, Path};

    /// Mirrors `src-tauri/src/validate.rs` so the engine's auto-connection
    /// clamp compiles against the bench shim.
    pub const MAX_CONNECTIONS: u32 = 32;

    pub fn sanitize_template(raw: &str) -> Result<String, String> {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            return Err("filename template is empty".to_string());
        }
        let mut output = String::with_capacity(raw.len());
        for ch in raw.chars() {
            if ch.is_control() {
                continue;
            }
            match ch {
                '/' | '\\' => output.push('-'),
                '<' | '>' | ':' | '"' | '|' | '?' | '*' => output.push('_'),
                _ => output.push(ch),
            }
        }
        while output.contains("..") {
            output = output.replace("..", "_");
        }
        let cleaned = output.trim().trim_matches('.').trim().to_string();
        if cleaned.is_empty() {
            return Err("filename template is empty".to_string());
        }
        let mut components = Path::new(&cleaned).components();
        match (components.next(), components.next()) {
            (Some(Component::Normal(_)), None) => Ok(cleaned),
            _ => Err("filename template must be a single file name".to_string()),
        }
    }
}

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use idm_engine::{IdmOutcome, IdmRequest, IdmProgress, ProbeResult};
use models::SegmentRecord;

fn arg_value(args: &[String], name: &str) -> Option<String> {
    args.iter()
        .position(|a| a == name)
        .and_then(|i| args.get(i + 1))
        .cloned()
}

fn peak_rss_kb() -> u64 {
    std::fs::read_to_string("/proc/self/status")
        .ok()
        .and_then(|text| {
            text.lines()
                .find(|line| line.starts_with("VmHWM:"))
                .and_then(|line| line.split_whitespace().nth(1))
                .and_then(|value| value.parse().ok())
        })
        .unwrap_or(0)
}

fn load_state(path: &Path) -> Vec<SegmentRecord> {
    std::fs::read_to_string(path)
        .ok()
        .and_then(|text| serde_json::from_str::<Vec<SegmentRecord>>(&text).ok())
        .unwrap_or_default()
}

fn save_state(path: &Path, segments: &[SegmentRecord]) {
    if let Ok(text) = serde_json::to_string(segments) {
        let _ = std::fs::write(path, text);
    }
}

struct RunStats {
    events: u64,
    event_times: Vec<Instant>,
}

enum Outcome {
    Completed { bytes: u64, resumed: bool },
    Paused,
}

async fn run_one(
    url: &str,
    dest: &Path,
    connections: u32,
    rate_bps: u64,
    state_path: Option<&Path>,
    stats: &Arc<Mutex<RunStats>>,
    cancel: Arc<AtomicBool>,
) -> Result<Outcome, String> {
    let client = idm_engine::build_client()?;
    let probe: ProbeResult = idm_engine::probe_or_start(&client, url).await;
    let resume = state_path.map(load_state).unwrap_or_default();
    let request = IdmRequest {
        dest: dest.to_path_buf(),
        probe,
        connections,
        rate: idm_engine::rate_handle(if rate_bps == 0 { None } else { Some(rate_bps) }),
        proxy: String::new(),
        expected_checksum: None,
        resume,
        cancel,
        warn: None,
        context: None,
    };
    let stats_cb = stats.clone();
    let state_cb = state_path.map(Path::to_path_buf);
    let last_save = Arc::new(Mutex::new(None::<Instant>));
    let outcome = idm_engine::download(request, move |progress: IdmProgress| {
        if let Ok(mut guard) = stats_cb.lock() {
            guard.events += 1;
            guard.event_times.push(Instant::now());
        }
        if let Some(path) = &state_cb {
            // Mirror the app: persist segments at most once per second.
            let mut last = last_save.lock().unwrap();
            if last.map(|at| at.elapsed() >= Duration::from_secs(1)).unwrap_or(true) {
                *last = Some(Instant::now());
                let records: Vec<SegmentRecord> = progress
                    .segments
                    .iter()
                    .map(|segment| SegmentRecord {
                        index: segment.index,
                        start: segment.start,
                        end: segment.end,
                        downloaded: segment.downloaded,
                    })
                    .collect();
                save_state(path, &records);
            }
        }
    })
    .await?;
    match outcome {
        IdmOutcome::Completed { bytes, resumed, .. } => {
            if let Some(path) = state_path {
                save_state(path, &[]);
            }
            Ok(Outcome::Completed { bytes, resumed })
        }
        IdmOutcome::Paused { segments } => {
            if let Some(path) = state_path {
                save_state(path, &segments);
            }
            Ok(Outcome::Paused)
        }
    }
}

#[tokio::main]
async fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let url_template = arg_value(&args, "--url").expect("--url");
    let dest_root = PathBuf::from(arg_value(&args, "--dest").expect("--dest"));
    let connections: u32 = arg_value(&args, "--connections")
        .and_then(|v| v.parse().ok())
        .unwrap_or(8);
    let rate: u64 = arg_value(&args, "--rate")
        .and_then(|v| v.parse().ok())
        .unwrap_or(0);
    let batch: usize = arg_value(&args, "--batch")
        .and_then(|v| v.parse().ok())
        .unwrap_or(1);
    let state_path = arg_value(&args, "--state").map(PathBuf::from);

    if batch == 1 {
        if let Some(parent) = dest_root.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
    } else {
        let _ = std::fs::create_dir_all(&dest_root);
    }

    let stats = Arc::new(Mutex::new(RunStats {
        events: 0,
        event_times: Vec::new(),
    }));
    let cancel = Arc::new(AtomicBool::new(false));

    let started = Instant::now();
    let mut total_bytes = 0_u64;
    let mut outcomes: Vec<String> = Vec::new();
    let mut resumed_any = false;
    for index in 0..batch {
        let url = url_template.replace("{i}", &index.to_string());
        let dest = if batch == 1 {
            dest_root.clone()
        } else {
            dest_root.join(format!("file-{index}.bin"))
        };
        let state = if batch == 1 {
            state_path.as_deref()
        } else {
            None
        };
        match run_one(
            &url,
            &dest,
            connections,
            rate,
            state,
            &stats,
            cancel.clone(),
        )
        .await
        {
            Ok(Outcome::Completed { bytes, resumed }) => {
                outcomes.push("completed".to_string());
                total_bytes += bytes;
                resumed_any |= resumed;
            }
            Ok(Outcome::Paused) => outcomes.push("paused".to_string()),
            Err(error) => outcomes.push(format!("error: {error}")),
        }
    }
    let wall = started.elapsed();
    let wall_ms = wall.as_millis() as u64;
    let events = stats.lock().map(|guard| guard.events).unwrap_or(0);
    let _ = Ordering::Relaxed;

    let report = serde_json::json!({
        "outcomes": outcomes,
        "bytes": total_bytes,
        "wallMs": wall_ms,
        "mbPerSec": if wall_ms > 0 { (total_bytes as f64 / 1_000_000.0) / (wall_ms as f64 / 1000.0) } else { 0.0 },
        "events": events,
        "eventsPerSec": if wall_ms > 0 { events as f64 / (wall_ms as f64 / 1000.0) } else { 0.0 },
        "peakRssKb": peak_rss_kb(),
        "resumed": resumed_any,
    });
    println!("{report}");
}
