//! IDM-style multi-segment download engine.
//!
//! The engine probes a direct HTTP(S) URL, splits the payload into range chunks,
//! downloads the chunks over parallel connections (dynamic work distribution),
//! persists per-segment progress, supports resumable part files, an instant
//! token-bucket style rate limit and optional SHA-256 verification.

use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex as StdMutex, OnceLock};
use std::time::{Duration, Instant};

use futures_util::StreamExt;
use reqwest::header::{
    CONTENT_DISPOSITION, CONTENT_LENGTH, CONTENT_RANGE, CONTENT_TYPE, ETAG, LAST_MODIFIED, RANGE,
};
use reqwest::{Client, StatusCode};
use serde::{Deserialize, Serialize};
#[cfg(test)]
use sha2::{Digest, Sha256};
use tokio::io::{AsyncSeekExt, AsyncWriteExt};
use tokio::sync::{Mutex, Notify};

use crate::errors;
use crate::models::{DownloadTelemetry, SegmentRecord, SegmentTelemetry};
use crate::util::sha256_file;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProbeResult {
    pub url: String,
    pub final_url: String,
    pub content_length: Option<u64>,
    pub accepts_ranges: bool,
    pub etag: String,
    pub last_modified: String,
    pub content_type: String,
    pub file_name: String,
    pub requires_https: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlannedSegment {
    pub index: u32,
    pub start: u64,
    pub end: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IdmProgress {
    pub downloaded_bytes: u64,
    pub total_bytes: u64,
    pub speed_bps: u64,
    pub connections_active: u32,
    pub segments: Vec<SegmentTelemetry>,
}

#[derive(Debug, Clone)]
pub enum IdmOutcome {
    Completed {
        path: PathBuf,
        bytes: u64,
        sha256: Option<String>,
        resumed: bool,
    },
    Paused {
        segments: Vec<SegmentRecord>,
    },
}

pub struct IdmRequest {
    pub dest: PathBuf,
    pub probe: ProbeResult,
    pub connections: u32,
    pub rate: RateHandle,
    pub proxy: String,
    pub expected_sha256: Option<String>,
    pub resume: Vec<SegmentRecord>,
    pub cancel: Arc<AtomicBool>,
    pub warn: Option<Arc<dyn Fn(&str) + Send + Sync>>,
}

/// An atomic bytes-per-second limit shared with the engine. `0` means unlimited.
pub type RateHandle = Arc<AtomicU64>;

#[allow(dead_code)]
pub fn rate_handle(rate_bps: Option<u64>) -> RateHandle {
    Arc::new(AtomicU64::new(rate_bps.unwrap_or(0)))
}

#[allow(dead_code)]
pub fn build_client() -> Result<Client, String> {
    build_client_with_proxy(None)
}

/// Builds a client, routing every request through `proxy` when it is not empty.
/// Supported schemes are `http`, `https`, `socks5` and `socks5h`.
pub fn build_client_with_proxy(proxy: Option<&str>) -> Result<Client, String> {
    build_client_with_timeouts(proxy, Duration::from_secs(10), Duration::from_secs(30))
}

/// Builds a client with an explicit connect/read timeout pair. Callers that
/// test timeout handling get their own pooled client instead of mixing with
/// the production defaults.
pub fn build_client_with_timeouts(
    proxy: Option<&str>,
    connect: Duration,
    read: Duration,
) -> Result<Client, String> {
    let key = format!(
        "{}|{}|{}",
        proxy.map(str::trim).unwrap_or(""),
        connect.as_millis(),
        read.as_millis()
    );
    static POOL: OnceLock<StdMutex<HashMap<String, Client>>> = OnceLock::new();
    let pool = POOL.get_or_init(|| StdMutex::new(HashMap::new()));
    if let Ok(guard) = pool.lock() {
        if let Some(client) = guard.get(&key) {
            return Ok(client.clone());
        }
    }
    let mut builder = Client::builder()
        .connect_timeout(connect)
        // No global deadline: big transfers must outlive any fixed wall clock.
        // A stalled socket fails after `read` of silence, and a dead connection
        // is dropped long before it could occupy a worker indefinitely.
        .read_timeout(read)
        .user_agent(concat!("Zylra/", env!("CARGO_PKG_VERSION")))
        // Segment workers hammer the same host, so keep their sockets warm and
        // stop Nagle from holding small range reads back.
        .pool_max_idle_per_host(32)
        .pool_idle_timeout(Duration::from_secs(90))
        .tcp_nodelay(true)
        .redirect(reqwest::redirect::Policy::limited(10));
    if let Some(raw) = proxy.map(str::trim).filter(|value| !value.is_empty()) {
        let parsed = reqwest::Proxy::all(raw)
            .map_err(|error| format!("proxy configuration is not valid: {error}"))?;
        builder = builder.proxy(parsed);
    }
    let client = builder
        .build()
        .map_err(|error| format!("cannot build HTTP client: {error}"))?;
    if let Ok(mut guard) = pool.lock() {
        // Proxy settings change rarely; keep the cache bounded.
        if guard.len() >= 8 {
            guard.clear();
        }
        guard.insert(key, client.clone());
    }
    Ok(client)
}

fn header_value(response: &reqwest::Response, name: reqwest::header::HeaderName) -> String {
    response
        .headers()
        .get(name)
        .and_then(|value| value.to_str().ok())
        .unwrap_or("")
        .trim()
        .to_string()
}

fn parse_total_from_content_range(value: &str) -> Option<u64> {
    value.rsplit('/').next()?.trim().parse::<u64>().ok()
}

fn percent_decode(raw: &str) -> String {
    fn nibble(byte: u8) -> Option<u8> {
        match byte {
            b'0'..=b'9' => Some(byte - b'0'),
            b'a'..=b'f' => Some(byte - b'a' + 10),
            b'A'..=b'F' => Some(byte - b'A' + 10),
            _ => None,
        }
    }
    let bytes = raw.as_bytes();
    let mut output: Vec<u8> = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%' && index + 2 < bytes.len() {
            // Decode on raw bytes: slicing `raw` here would panic when the
            // two characters after `%` cut through a multi-byte UTF-8 glyph.
            if let (Some(high), Some(low)) = (nibble(bytes[index + 1]), nibble(bytes[index + 2])) {
                output.push((high << 4) | low);
                index += 3;
                continue;
            }
        }
        output.push(bytes[index]);
        index += 1;
    }
    String::from_utf8_lossy(&output).into_owned()
}

pub fn filename_from_disposition(value: &str) -> Option<String> {
    for part in value.split(';') {
        let part = part.trim();
        if let Some(encoded) = part.strip_prefix("filename*=") {
            let encoded = encoded.trim().trim_matches('"');
            let value = encoded.split("''").nth(1).unwrap_or(encoded);
            let decoded = percent_decode(value).trim().to_string();
            if !decoded.is_empty() {
                return Some(decoded);
            }
        }
        if let Some(plain) = part.strip_prefix("filename=") {
            let decoded = plain.trim().trim_matches('"').to_string();
            if !decoded.is_empty() {
                return Some(decoded);
            }
        }
    }
    None
}

pub fn filename_from_url(url: &str) -> String {
    if let Ok(parsed) = url::Url::parse(url) {
        if let Some(segment) = parsed.path_segments().and_then(|mut iter| iter.next_back()) {
            let decoded = percent_decode(segment).trim().to_string();
            if !decoded.is_empty() {
                return decoded;
            }
        }
    }
    "download.bin".to_string()
}

fn safe_filename(raw: &str) -> String {
    let base = std::path::Path::new(raw)
        .file_name()
        .map(|value| value.to_string_lossy().into_owned())
        .unwrap_or_else(|| "download.bin".to_string());
    crate::validate::sanitize_template(&base).unwrap_or_else(|_| "download.bin".to_string())
}

/// A probe is metadata, never the download itself: one round trip, hard cap.
const PROBE_TIMEOUT: Duration = Duration::from_secs(6);
/// Two clicks seconds apart must not pay for the same HEAD twice.
const PROBE_CACHE_TTL: Duration = Duration::from_secs(10 * 60);
const PROBE_CACHE_LIMIT: usize = 200;

fn probe_cache(
) -> &'static std::sync::Mutex<std::collections::HashMap<String, (Instant, ProbeResult)>> {
    static CACHE: std::sync::OnceLock<
        std::sync::Mutex<std::collections::HashMap<String, (Instant, ProbeResult)>>,
    > = std::sync::OnceLock::new();
    CACHE.get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()))
}

/// Remembers what the preview already learned so the transfer can start with
/// the first byte instead of repeating the request.
pub fn remember_probe(probe: &ProbeResult) {
    let Ok(mut cache) = probe_cache().lock() else {
        return;
    };
    if cache.len() >= PROBE_CACHE_LIMIT {
        cache.retain(|_, (at, _)| at.elapsed() < PROBE_CACHE_TTL);
        if cache.len() >= PROBE_CACHE_LIMIT {
            cache.clear();
        }
    }
    cache.insert(probe.url.clone(), (Instant::now(), probe.clone()));
}

pub fn cached_probe(url: &str) -> Option<ProbeResult> {
    let mut cache = probe_cache().lock().ok()?;
    let (at, probe) = cache.get(url)?;
    if at.elapsed() >= PROBE_CACHE_TTL {
        cache.remove(url);
        return None;
    }
    Some(probe.clone())
}

/// Drops a cached probe so a restart asks the server for fresh headers.
pub fn forget_probe(url: &str) {
    if let Ok(mut cache) = probe_cache().lock() {
        cache.remove(url);
    }
}

/// What we know about a URL that never answered a probe: enough to start a
/// single-stream transfer and let the response report its own length.
pub fn minimal_probe(url: &str) -> ProbeResult {
    ProbeResult {
        url: url.to_string(),
        final_url: url.to_string(),
        content_length: None,
        accepts_ranges: false,
        etag: String::new(),
        last_modified: String::new(),
        content_type: String::new(),
        file_name: safe_filename(&filename_from_url(url)),
        requires_https: url.starts_with("https://"),
    }
}

/// One GET with a one-byte range: the server answers with the same headers a
/// HEAD would send, and a host that mishandles HEAD still works.
pub async fn probe_direct_url(client: &Client, url: &str) -> Result<ProbeResult, String> {
    let parsed = url::Url::parse(url).map_err(|_| "download URL is not valid".to_string())?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return Err("download URL must use HTTP or HTTPS".to_string());
    }

    let response = client
        .get(url)
        .header(RANGE, "bytes=0-0")
        .timeout(PROBE_TIMEOUT)
        .send()
        .await
        .map_err(|error| format!("URL probe failed: {error}"))?;

    let status = response.status();
    if !status.is_success() {
        return Err(format!("URL probe failed with HTTP status {status}"));
    }

    let final_url = response.url().to_string();
    let requires_https = response.url().scheme() == "https" || parsed.scheme() == "https";
    let content_type = header_value(&response, CONTENT_TYPE);
    let etag = header_value(&response, ETAG);
    let last_modified = header_value(&response, LAST_MODIFIED);
    let disposition = header_value(&response, CONTENT_DISPOSITION);
    let ranged = status == StatusCode::PARTIAL_CONTENT;
    // A 200 answer to our `Range: bytes=0-0` probe means the server ignored
    // Range, whatever Accept-Ranges claims; go straight to single-stream instead
    // of starting segment workers that would each be rejected.
    let mut accepts_ranges = ranged;
    let content_length = if ranged {
        parse_total_from_content_range(&header_value(&response, CONTENT_RANGE))
    } else {
        header_value(&response, CONTENT_LENGTH)
            .parse::<u64>()
            .ok()
            .filter(|value| *value > 0)
    };
    if content_length.is_none() {
        // A chunked reply has no length; segments cannot be planned without it.
        accepts_ranges = false;
    }

    let file_name = filename_from_disposition(&disposition)
        .or_else(|| {
            url::Url::parse(&final_url).ok().and_then(|parsed| {
                parsed
                    .path_segments()
                    .and_then(|mut iter| iter.next_back())
                    .map(percent_decode)
            })
        })
        .filter(|value| !value.trim().is_empty())
        .unwrap_or_else(|| "download.bin".to_string());

    if ranged {
        // Drain the one-byte range reply so the pooled connection stays reusable
        // for the download that follows.
        let _ = response.bytes().await;
    }
    Ok(ProbeResult {
        url: url.to_string(),
        final_url,
        content_length,
        accepts_ranges,
        etag,
        last_modified,
        content_type,
        file_name: safe_filename(&file_name),
        requires_https,
    })
}

/// Probe for a transfer that is about to start: cached answer first, and never
/// a hard failure for a slow host. A real HTTP error still surfaces from the
/// download itself, with the same message the user needs.
pub async fn probe_or_start(client: &Client, url: &str) -> ProbeResult {
    if let Some(probe) = cached_probe(url) {
        return probe;
    }
    match probe_direct_url(client, url).await {
        Ok(probe) => {
            remember_probe(&probe);
            probe
        }
        Err(_) => minimal_probe(url),
    }
}

/// Splits a total size into `connections * 2` chunks so idle workers can pull
/// more work. The last chunk may be smaller; tiny payloads stay single-stream.
pub fn plan_segments(total: u64, connections: u32) -> Vec<PlannedSegment> {
    if total == 0 || connections <= 1 || total <= 2 * 1024 * 1024 {
        return vec![PlannedSegment {
            index: 0,
            start: 0,
            end: total.saturating_sub(1),
        }];
    }
    let workers = connections.max(2) as u64;
    let mut chunk = total / (workers * 2);
    let minimum = 1024 * 1024;
    if chunk < minimum {
        chunk = minimum;
    }
    if chunk >= total {
        return vec![PlannedSegment {
            index: 0,
            start: 0,
            end: total - 1,
        }];
    }
    let mut segments = Vec::new();
    let mut start = 0_u64;
    let mut index = 0_u32;
    while start < total {
        let end = (start + chunk - 1).min(total - 1);
        segments.push(PlannedSegment { index, start, end });
        index += 1;
        start = end + 1;
    }
    segments
}

pub fn segmented_part_path(dest: &Path, index: u32) -> PathBuf {
    let mut raw = dest.as_os_str().to_os_string();
    raw.push(format!(".part.{index}"));
    PathBuf::from(raw)
}

pub fn single_part_path(dest: &Path) -> PathBuf {
    let mut raw = dest.as_os_str().to_os_string();
    raw.push(".part");
    PathBuf::from(raw)
}

/// Sparse scratch file that every segment writes into at its final offset.
/// Using one file removes the 2x disk spike and the long post-download merge.
pub fn segment_store_path(dest: &Path) -> PathBuf {
    let mut raw = dest.as_os_str().to_os_string();
    raw.push(".part.seg");
    PathBuf::from(raw)
}

pub async fn cleanup_segment_parts(dest: &Path, segments: &[SegmentRecord]) {
    let _ = tokio::fs::remove_file(segment_store_path(dest)).await;
    for segment in segments {
        // Remove scratch files from older engine versions too.
        let _ = tokio::fs::remove_file(segmented_part_path(dest, segment.index)).await;
    }
}

#[allow(dead_code)]
pub async fn cleanup_single_part(dest: &Path) {
    let _ = tokio::fs::remove_file(single_part_path(dest)).await;
}

#[derive(Clone)]
pub struct RateLimiter {
    rate: RateHandle,
    /// Shared pacing clock so that every connection draws from one global
    /// budget instead of each throttling itself independently.
    clock: Arc<Mutex<Instant>>,
}

impl RateLimiter {
    pub fn new(rate: RateHandle) -> Self {
        Self {
            rate,
            clock: Arc::new(Mutex::new(Instant::now())),
        }
    }

    /// Reserves a global time slot for `bytes` and waits until that slot has
    /// elapsed. Because the clock is shared and strict, the aggregate speed of
    /// all workers converges on the configured rate instead of multiplying it
    /// by the connection count. Rate changes apply immediately.
    pub async fn consume(&self, bytes: u64) {
        let rate = self.rate.load(Ordering::Relaxed);
        if rate == 0 || bytes == 0 {
            return;
        }
        let seconds = (bytes as f64 / rate as f64).min(30.0);
        let duration = Duration::from_secs_f64(seconds);
        let wake_at = {
            let mut clock = self.clock.lock().await;
            let now = Instant::now();
            let base = if *clock > now { *clock } else { now };
            let next = base + duration;
            *clock = next;
            next
        };
        let now = Instant::now();
        if wake_at > now {
            tokio::time::sleep(wake_at - now).await;
        }
    }
}

const MIN_STEAL_BYTES: u64 = 256 * 1024;

struct SegmentBounds {
    end: u64,
    downloaded: u64,
    reserved: u64,
}

struct LiveSegment {
    index: u32,
    start: u64,
    bounds: std::sync::Mutex<SegmentBounds>,
    active: AtomicBool,
}

impl LiveSegment {
    fn new(index: u32, start: u64, end: u64, downloaded: u64) -> Self {
        Self {
            index,
            start,
            bounds: std::sync::Mutex::new(SegmentBounds {
                end,
                downloaded,
                reserved: downloaded,
            }),
            active: AtomicBool::new(false),
        }
    }

    fn record(&self) -> SegmentRecord {
        let b = self.bounds.lock().unwrap();
        SegmentRecord {
            index: self.index,
            start: self.start,
            end: b.end,
            downloaded: b.downloaded,
        }
    }

    fn telemetry(&self) -> SegmentTelemetry {
        let b = self.bounds.lock().unwrap();
        SegmentTelemetry {
            index: self.index,
            start: self.start,
            end: b.end,
            downloaded: b.downloaded,
            active: self.active.load(Ordering::Relaxed),
        }
    }

    fn progress_pair(&self) -> (u64, u64) {
        let b = self.bounds.lock().unwrap();
        let len = if b.end >= self.start {
            b.end - self.start + 1
        } else {
            0
        };
        (b.downloaded, len)
    }

    fn remaining_unreserved(&self) -> u64 {
        let b = self.bounds.lock().unwrap();
        let cur_pos = self.start + b.reserved;
        if b.end >= cur_pos {
            b.end - cur_pos + 1
        } else {
            0
        }
    }

    fn try_steal(&self, min_remaining: u64) -> Option<(u64, u64)> {
        let mut b = self.bounds.lock().ok()?;
        let cur_pos = self.start + b.reserved;
        if b.end < cur_pos {
            return None;
        }
        let rem = b.end - cur_pos + 1;
        if rem < min_remaining {
            return None;
        }
        let mid = cur_pos + rem / 2 - 1;
        let stolen_start = mid + 1;
        let stolen_end = b.end;
        b.end = mid;
        Some((stolen_start, stolen_end))
    }
}

struct Shared {
    total: AtomicU64,
    downloaded: AtomicU64,
    active: AtomicU64,
    segments: std::sync::Mutex<Vec<Arc<LiveSegment>>>,
    cancel: Arc<AtomicBool>,
    done: AtomicBool,
    done_notify: Notify,
    abort: AtomicBool,
    worker_limit: AtomicUsize,
}

impl Shared {
    fn halve_worker_limit(&self) -> usize {
        let mut current = self.worker_limit.load(Ordering::Relaxed).max(1);
        loop {
            let next = (current / 2).max(1);
            match self.worker_limit.compare_exchange_weak(
                current,
                next,
                Ordering::Relaxed,
                Ordering::Relaxed,
            ) {
                Ok(_) => return next,
                Err(actual) => current = actual.max(1),
            }
        }
    }

    fn records(&self) -> Vec<SegmentRecord> {
        self.segments
            .lock()
            .unwrap()
            .iter()
            .map(|seg| seg.record())
            .collect()
    }

    fn telemetry(&self) -> Vec<SegmentTelemetry> {
        self.segments
            .lock()
            .unwrap()
            .iter()
            .map(|seg| seg.telemetry())
            .collect()
    }

    fn steal_work(&self, min_remaining: u64) -> Option<usize> {
        let mut segments = self.segments.lock().ok()?;
        let mut best_idx: Option<usize> = None;
        let mut best_rem = 0_u64;
        for (idx, seg) in segments.iter().enumerate() {
            if !seg.active.load(Ordering::Relaxed) {
                continue;
            }
            let rem = seg.remaining_unreserved();
            if rem >= min_remaining && rem > best_rem {
                best_rem = rem;
                best_idx = Some(idx);
            }
        }
        let victim = best_idx?;
        let (stolen_start, stolen_end) = segments[victim].try_steal(min_remaining)?;
        let new_index = segments.len() as u32;
        segments.push(Arc::new(LiveSegment::new(
            new_index,
            stolen_start,
            stolen_end,
            0,
        )));
        Some(segments.len() - 1)
    }
}

enum ChunkError {
    Cancelled,
    RangeUnsupported,
    RangeRejected,
    Fatal(String),
    Transient {
        message: String,
        retry_after: Option<Duration>,
    },
    Overloaded {
        message: String,
        retry_after: Option<Duration>,
    },
}

const MAX_RETRY_AFTER: Duration = Duration::from_secs(60);
const MAX_BACKOFF: Duration = Duration::from_secs(30);
const WHOLE_JOB_RETRIES: u32 = 5;
const HOST_LIMIT_TTL: Duration = Duration::from_secs(10 * 60);
const HOST_LIMIT_CAP: usize = 256;

fn retry_after_from_headers(headers: &reqwest::header::HeaderMap) -> Option<Duration> {
    let raw = headers.get(reqwest::header::RETRY_AFTER)?.to_str().ok()?;
    let seconds: u64 = raw.trim().parse().ok()?;
    Some(Duration::from_secs(seconds).min(MAX_RETRY_AFTER))
}

fn classify_status(
    status: StatusCode,
    headers: Option<&reqwest::header::HeaderMap>,
    prefix: &str,
) -> ChunkError {
    let retry_after = headers.and_then(retry_after_from_headers);
    match status.as_u16() {
        416 => ChunkError::RangeRejected,
        200 => ChunkError::RangeUnsupported,
        429 | 503 => ChunkError::Overloaded {
            message: format!("{prefix}: server overloaded (HTTP {status})"),
            retry_after,
        },
        408 | 500..=599 => ChunkError::Transient {
            message: format!("{prefix} with HTTP status {status}"),
            retry_after,
        },
        _ => ChunkError::Fatal(format!("{prefix} with HTTP status {status}")),
    }
}

fn is_disk_full(error: &std::io::Error) -> bool {
    error.kind() == std::io::ErrorKind::StorageFull
        || error.raw_os_error() == Some(28)
        || error
            .to_string()
            .to_ascii_lowercase()
            .contains("no space left")
}

fn local_write_error(context: &str, error: &std::io::Error) -> ChunkError {
    if is_disk_full(error) {
        ChunkError::Fatal(format!("{context}: disk full ({error})"))
    } else {
        ChunkError::Fatal(format!("{context}: {error}"))
    }
}

fn host_limits() -> &'static StdMutex<HashMap<String, (usize, Instant)>> {
    static MAP: OnceLock<StdMutex<HashMap<String, (usize, Instant)>>> = OnceLock::new();
    MAP.get_or_init(|| StdMutex::new(HashMap::new()))
}

fn host_limit_key(url: &str) -> Option<String> {
    let parsed = url::Url::parse(url).ok()?;
    let host = parsed.host_str()?;
    let port = parsed.port_or_known_default()?;
    Some(format!("{host}:{port}"))
}

fn remembered_host_limit(url: &str) -> Option<usize> {
    let key = host_limit_key(url)?;
    let mut map = host_limits().lock().ok()?;
    let now = Instant::now();
    if let Some((limit, at)) = map.get(&key).copied() {
        if now.duration_since(at) < HOST_LIMIT_TTL {
            return Some(limit.max(1));
        }
    }
    map.remove(&key);
    None
}

fn remember_host_limit(url: &str, limit: usize) {
    let Some(key) = host_limit_key(url) else {
        return;
    };
    let Ok(mut map) = host_limits().lock() else {
        return;
    };
    let now = Instant::now();
    if map.len() >= HOST_LIMIT_CAP {
        map.retain(|_, (_, at)| now.duration_since(*at) < HOST_LIMIT_TTL);
        if map.len() >= HOST_LIMIT_CAP {
            map.clear();
        }
    }
    let limit = limit.max(1);
    match map.get_mut(&key) {
        Some((stored, at)) if now.duration_since(*at) < HOST_LIMIT_TTL => {
            *stored = (*stored).min(limit).max(1);
            *at = now;
        }
        _ => {
            map.insert(key, (limit, now));
        }
    }
}

fn mix64(mut x: u64) -> u64 {
    x ^= x >> 30;
    x = x.wrapping_mul(0xbf58_476d_1ce4_e5b9);
    x ^= x >> 27;
    x = x.wrapping_mul(0x94d0_49bb_1331_11eb);
    x ^ (x >> 31)
}

static JITTER_COUNTER: AtomicU64 = AtomicU64::new(0x9E37_79B9_7F4A_7C15);

fn entropy_seed() -> u64 {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_nanos() as u64)
        .unwrap_or(0);
    let counter = JITTER_COUNTER.fetch_add(0x9E37_79B9_7F4A_7C15, Ordering::Relaxed);
    mix64(nanos ^ counter.rotate_left(17))
}

fn backoff_hi(attempt: u32, base_ms: u64, cap: Duration) -> Duration {
    let shift = attempt.min(20);
    Duration::from_millis(base_ms.saturating_mul(1u64 << shift)).min(cap)
}

fn full_jitter(hi: Duration, seed: u64) -> Duration {
    if hi.is_zero() {
        return Duration::ZERO;
    }
    let nanos = hi.as_nanos().min(u64::MAX as u128) as u64;
    let value = ((mix64(seed) >> 11) as u128 * nanos as u128) >> 53;
    Duration::from_nanos(value as u64)
}

fn jittered_backoff(attempt: u32, base_ms: u64, cap: Duration) -> Duration {
    full_jitter(backoff_hi(attempt, base_ms, cap), entropy_seed())
}

/// Sleeps for `delay`, checking cancel/abort at most every 250 ms. Returns
/// `false` when the wait was interrupted by cancellation or abort.
async fn sleep_cancel_aware(
    cancel: &AtomicBool,
    abort: Option<&AtomicBool>,
    delay: Duration,
) -> bool {
    let mut remaining = delay;
    loop {
        if cancel.load(Ordering::Relaxed) {
            return false;
        }
        if let Some(abort) = abort {
            if abort.load(Ordering::Relaxed) {
                return false;
            }
        }
        if remaining.is_zero() {
            return true;
        }
        let step = remaining.min(Duration::from_millis(250));
        tokio::time::sleep(step).await;
        remaining = remaining.saturating_sub(step);
    }
}

fn segment_downloaded(shared: &Shared, index: usize) -> u64 {
    let segments = shared.segments.lock().unwrap();
    segments
        .get(index)
        .map(|segment| segment.progress_pair().0)
        .unwrap_or(0)
}

struct ActiveGuard<'a> {
    shared: &'a Shared,
    segment: Arc<LiveSegment>,
}

impl<'a> ActiveGuard<'a> {
    fn new(shared: &'a Shared, segment: Arc<LiveSegment>) -> Self {
        shared.active.fetch_add(1, Ordering::Relaxed);
        segment.active.store(true, Ordering::Relaxed);
        Self { shared, segment }
    }
}

impl Drop for ActiveGuard<'_> {
    fn drop(&mut self) {
        self.shared.active.fetch_sub(1, Ordering::Relaxed);
        self.segment.active.store(false, Ordering::Relaxed);
        if let Ok(mut b) = self.segment.bounds.lock() {
            b.reserved = b.downloaded;
        }
    }
}

async fn part_size(path: &Path) -> u64 {
    tokio::fs::metadata(path)
        .await
        .map(|meta| meta.len())
        .unwrap_or(0)
}

async fn download_chunk(
    client: &Client,
    url: &str,
    etag: &str,
    dest: &Path,
    shared: &Shared,
    index: usize,
    rate: &RateLimiter,
) -> Result<(), ChunkError> {
    let segment = {
        let segments = shared.segments.lock().unwrap();
        segments[index].clone()
    };
    let (existing, length, end) = {
        let mut b = segment.bounds.lock().unwrap();
        b.reserved = b.downloaded;
        let len = if b.end >= segment.start {
            b.end - segment.start + 1
        } else {
            0
        };
        (b.downloaded.min(len), len, b.end)
    };
    if length == 0 || existing >= length {
        return Ok(());
    }
    let store = segment_store_path(dest);
    if shared.cancel.load(Ordering::Relaxed) {
        return Err(ChunkError::Cancelled);
    }
    if shared.abort.load(Ordering::Relaxed) {
        return Ok(());
    }

    let start = segment.start + existing;
    let mut request = client
        .get(url)
        .header(RANGE, format!("bytes={start}-{end}"));
    // If-Range makes the server fall back to a full 200 response when the file
    // changed since the partial bytes were written, instead of silently mixing
    // two revisions together.
    if existing > 0 && !etag.trim().is_empty() && etag.starts_with('"') {
        request = request.header(reqwest::header::IF_RANGE, etag.to_string());
    }
    let response = match request.send().await {
        Ok(response) => response,
        Err(error) => {
            let message = format!("segment request failed: {error}");
            let (done, _) = segment.progress_pair();
            if error.is_connect() || done == existing {
                return Err(ChunkError::Overloaded {
                    message,
                    retry_after: None,
                });
            }
            return Err(ChunkError::Transient {
                message,
                retry_after: None,
            });
        }
    };

    let status = response.status();
    if status == StatusCode::RANGE_NOT_SATISFIABLE {
        let (done, len) = segment.progress_pair();
        if done >= len {
            return Ok(());
        }
        return Err(ChunkError::RangeRejected);
    }
    if status == StatusCode::OK {
        return Err(ChunkError::RangeUnsupported);
    }
    if !status.is_success() {
        return Err(classify_status(
            status,
            Some(response.headers()),
            "segment failed",
        ));
    }

    let guard = ActiveGuard::new(shared, segment.clone());
    let mut file = tokio::fs::OpenOptions::new()
        .write(true)
        .open(&store)
        .await
        .map_err(|error| local_write_error("cannot open scratch file", &error))?;
    file.seek(std::io::SeekFrom::Start(start))
        .await
        .map_err(|error| local_write_error("cannot seek scratch file", &error))?;

    let mut stream = response.bytes_stream();
    while let Some(item) = stream.next().await {
        if shared.cancel.load(Ordering::Relaxed) {
            let _ = file.flush().await;
            drop(guard);
            return Err(ChunkError::Cancelled);
        }
        if shared.abort.load(Ordering::Relaxed) {
            let _ = file.flush().await;
            drop(guard);
            return Ok(());
        }
        let bytes = item.map_err(|error| ChunkError::Transient {
            message: format!("segment stream failed: {error}"),
            retry_after: None,
        })?;
        if bytes.is_empty() {
            continue;
        }
        let take = {
            let mut b = segment.bounds.lock().unwrap();
            let avail = (b.end + 1).saturating_sub(segment.start + b.downloaded);
            let take = (bytes.len() as u64).min(avail) as usize;
            if take > 0 {
                b.reserved = b.downloaded + take as u64;
            }
            take
        };
        if take == 0 {
            break;
        }
        file.write_all(&bytes[..take])
            .await
            .map_err(|error| local_write_error("cannot write segment", &error))?;
        let written = take as u64;
        {
            let mut b = segment.bounds.lock().unwrap();
            b.downloaded += written;
            b.reserved = b.downloaded;
        }
        shared.downloaded.fetch_add(written, Ordering::Relaxed);
        rate.consume(written).await;
        if take < bytes.len() {
            break;
        }
    }
    file.flush()
        .await
        .map_err(|error| local_write_error("cannot flush segment", &error))?;
    drop(guard);

    let (downloaded, current_length) = segment.progress_pair();
    if downloaded < current_length {
        return Err(ChunkError::Transient {
            message: format!(
                "segment {} ended early ({downloaded}/{current_length} bytes)",
                segment.index
            ),
            retry_after: None,
        });
    }
    Ok(())
}

async fn publish_no_clobber(part: &Path, dest: &Path) -> Result<PathBuf, String> {
    match tokio::fs::hard_link(part, dest).await {
        Ok(()) => {
            tokio::fs::remove_file(part)
                .await
                .map_err(|error| format!("cannot remove scratch file after linking: {error}"))?;
            Ok(dest.to_path_buf())
        }
        Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {
            let parent = dest.parent().unwrap_or_else(|| Path::new("."));
            let stem = dest
                .file_stem()
                .map(|value| value.to_os_string())
                .unwrap_or_else(|| std::ffi::OsString::from("download"));
            let ext = dest.extension().map(|value| value.to_os_string());
            for number in 1..=1000_u32 {
                let mut name = stem.clone();
                name.push(format!(" ({number})"));
                if let Some(ext) = &ext {
                    name.push(".");
                    name.push(ext);
                }
                let candidate = parent.join(name);
                match tokio::fs::hard_link(part, &candidate).await {
                    Ok(()) => {
                        tokio::fs::remove_file(part).await.map_err(|error| {
                            format!("cannot remove scratch file after linking: {error}")
                        })?;
                        return Ok(candidate);
                    }
                    Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
                    Err(error) => {
                        return Err(format!(
                            "cannot publish download at {}: {error}",
                            candidate.display()
                        ));
                    }
                }
            }
            Err("cannot choose a free file name: too many existing copies".to_string())
        }
        Err(error) => Err(format!(
            "cannot publish download at {} without overwriting existing files: {error}",
            dest.display()
        )),
    }
}

async fn finalize(
    dest: &Path,
    part: &Path,
    expected_sha256: Option<&str>,
) -> Result<(PathBuf, u64, Option<String>), String> {
    let size = part_size(part).await;
    let digest = if let Some(expected) = expected_sha256 {
        let path = part.to_path_buf();
        let expected = expected.to_ascii_lowercase();
        let actual = tokio::task::spawn_blocking(move || sha256_file(&path))
            .await
            .map_err(|error| format!("checksum task failed: {error}"))??;
        if actual != expected {
            let _ = tokio::fs::remove_file(part).await;
            return Err(format!(
                "SHA-256 mismatch: expected {expected}, got {actual}"
            ));
        }
        Some(actual)
    } else {
        None
    };

    let published = publish_no_clobber(part, dest).await?;
    Ok((published, size, digest))
}

async fn single_stream_attempt(
    client: &Client,
    req: &IdmRequest,
    progress: &Arc<dyn Fn(IdmProgress) + Send + Sync>,
) -> Result<IdmOutcome, ChunkError> {
    let dest = req.dest.clone();
    let part = single_part_path(&dest);
    let rate = RateLimiter::new(req.rate.clone());
    let mut existing = part_size(&part).await;
    let known_total = req.probe.content_length.unwrap_or(0);
    if known_total > 0 && existing >= known_total {
        let _ = tokio::fs::remove_file(&part).await;
        existing = 0;
    }

    // A stale `.part` makes the resumed Range unsatisfiable (HTTP 416).
    // Delete the partial file and fetch once from zero instead of looping on
    // the same rejected range; a second rejection is a real server error.
    let mut restarted_from_zero = false;
    let response = loop {
        if req.cancel.load(Ordering::Relaxed) {
            return Err(ChunkError::Cancelled);
        }
        let mut request = client.get(&req.probe.final_url);
        if existing > 0 {
            request = request.header(RANGE, format!("bytes={existing}-"));
            let etag = req.probe.etag.trim();
            if etag.starts_with('"') {
                request = request.header(reqwest::header::IF_RANGE, etag.to_string());
            }
        }
        let response = request.send().await.map_err(|error| {
            let message = format!("download request failed: {error}");
            if error.is_connect() {
                ChunkError::Overloaded {
                    message,
                    retry_after: None,
                }
            } else {
                ChunkError::Transient {
                    message,
                    retry_after: None,
                }
            }
        })?;
        let status = response.status();
        if !status.is_success() {
            if status == StatusCode::RANGE_NOT_SATISFIABLE {
                let _ = tokio::fs::remove_file(&part).await;
                if existing > 0 && !restarted_from_zero {
                    existing = 0;
                    restarted_from_zero = true;
                    continue;
                }
                return Err(ChunkError::Fatal(errors::raise(
                    "download.range_rejected",
                    "server rejected the download range (HTTP 416)",
                )));
            }
            return Err(classify_status(
                status,
                Some(response.headers()),
                "download failed",
            ));
        }
        break response;
    };
    let status = response.status();
    let total = if status == StatusCode::PARTIAL_CONTENT {
        parse_total_from_content_range(&header_value(&response, CONTENT_RANGE))
            .unwrap_or(known_total)
    } else {
        header_value(&response, CONTENT_LENGTH)
            .parse::<u64>()
            .ok()
            .unwrap_or(known_total)
    };
    let resumed = status == StatusCode::PARTIAL_CONTENT && existing > 0;
    let mut downloaded = if resumed { existing } else { 0 };
    if !resumed && existing > 0 {
        let _ = tokio::fs::remove_file(&part).await;
    }

    let file = tokio::fs::OpenOptions::new()
        .create(true)
        .write(true)
        .append(resumed)
        .truncate(!resumed)
        .open(&part)
        .await
        .map_err(|error| local_write_error("cannot open partial file", &error))?;
    // One sequential writer: pool network chunks into 1 MiB before each
    // blocking-pool write instead of one fs round-trip per socket read.
    let mut file = tokio::io::BufWriter::with_capacity(1024 * 1024, file);

    let segment = Arc::new(LiveSegment::new(0, 0, total.saturating_sub(1), downloaded));
    segment.active.store(true, Ordering::Relaxed);
    let shared = Shared {
        total: AtomicU64::new(total),
        downloaded: AtomicU64::new(downloaded),
        active: AtomicU64::new(1),
        segments: std::sync::Mutex::new(vec![segment.clone()]),
        cancel: req.cancel.clone(),
        done: AtomicBool::new(false),
        done_notify: Notify::new(),
        abort: AtomicBool::new(false),
        worker_limit: AtomicUsize::new(1),
    };
    let shared_arc = Arc::new(shared);
    let reporter = spawn_reporter(shared_arc.clone(), progress.clone());

    let mut stream = response.bytes_stream();
    let mut paused = false;
    let mut failure: Option<ChunkError> = None;
    while let Some(item) = stream.next().await {
        if req.cancel.load(Ordering::Relaxed) {
            paused = true;
            break;
        }
        let bytes = match item {
            Ok(bytes) => bytes,
            Err(error) => {
                let _ = file.flush().await;
                failure = Some(ChunkError::Transient {
                    message: format!("download stream failed, partial file kept: {error}"),
                    retry_after: None,
                });
                break;
            }
        };
        if bytes.is_empty() {
            continue;
        }
        let written = bytes.len() as u64;
        if let Err(error) = file.write_all(&bytes).await {
            let _ = file.flush().await;
            failure = Some(local_write_error(
                "download interrupted, partial file kept",
                &error,
            ));
            break;
        }
        downloaded += written;
        shared_arc.downloaded.store(downloaded, Ordering::Relaxed);
        if let Ok(mut b) = segment.bounds.lock() {
            b.downloaded = downloaded;
            b.reserved = downloaded;
        }
        rate.consume(written).await;
    }
    if failure.is_none() {
        if let Err(error) = file.flush().await {
            failure = Some(local_write_error("cannot flush partial file", &error));
        }
    }
    drop(file);

    // Always stop and join the reporter, including error exits; otherwise it
    // keeps emitting progress every 250 ms for the lifetime of the process.
    shared_arc.done.store(true, Ordering::Relaxed);
    shared_arc.done_notify.notify_one();
    let _ = reporter.await;

    if let Some(error) = failure {
        return Err(error);
    }
    if paused {
        return Ok(IdmOutcome::Paused {
            segments: vec![SegmentRecord {
                index: 0,
                start: 0,
                end: total.saturating_sub(1),
                downloaded,
            }],
        });
    }

    if total > 0 && downloaded != total {
        return Err(ChunkError::Transient {
            message: format!(
                "download ended early ({downloaded}/{total} bytes); partial file kept"
            ),
            retry_after: None,
        });
    }

    let (path, bytes, sha) = finalize(&dest, &part, req.expected_sha256.as_deref())
        .await
        .map_err(ChunkError::Fatal)?;
    Ok(IdmOutcome::Completed {
        path,
        bytes,
        sha256: sha,
        resumed,
    })
}

async fn single_stream(
    client: Client,
    req: IdmRequest,
    progress: Arc<dyn Fn(IdmProgress) + Send + Sync>,
) -> Result<IdmOutcome, String> {
    if req.cancel.load(Ordering::Relaxed) {
        return Ok(IdmOutcome::Paused {
            segments: req.resume.clone(),
        });
    }
    let part = single_part_path(&req.dest);
    let mut retries: u32 = 0;
    loop {
        if req.cancel.load(Ordering::Relaxed) {
            let existing = part_size(&part).await;
            let total = req.probe.content_length.unwrap_or(0);
            return Ok(IdmOutcome::Paused {
                segments: vec![SegmentRecord {
                    index: 0,
                    start: 0,
                    end: total.saturating_sub(1),
                    downloaded: existing,
                }],
            });
        }
        let before = part_size(&part).await;
        let failure = match single_stream_attempt(&client, &req, &progress).await {
            Ok(outcome) => return Ok(outcome),
            Err(ChunkError::Cancelled) => {
                let existing = part_size(&part).await;
                let total = req.probe.content_length.unwrap_or(0);
                return Ok(IdmOutcome::Paused {
                    segments: vec![SegmentRecord {
                        index: 0,
                        start: 0,
                        end: total.saturating_sub(1),
                        downloaded: existing,
                    }],
                });
            }
            Err(ChunkError::Fatal(message)) => return Err(message),
            Err(ChunkError::RangeRejected) => {
                return Err(errors::raise(
                    "download.range_rejected",
                    "server rejected the download range (HTTP 416)",
                ))
            }
            Err(ChunkError::RangeUnsupported) => {
                return Err(
                    "download failed: server does not support the requested transfer".to_string(),
                )
            }
            Err(ChunkError::Transient {
                message,
                retry_after,
            })
            | Err(ChunkError::Overloaded {
                message,
                retry_after,
            }) => (message, retry_after),
        };
        let (message, retry_after) = failure;
        let after = part_size(&part).await;
        if after > before {
            retries = 0;
        }
        retries += 1;
        if retries > WHOLE_JOB_RETRIES {
            return Err(message);
        }
        let delay = match retry_after {
            Some(delay) => delay.min(MAX_RETRY_AFTER),
            None => jittered_backoff(retries.saturating_sub(1), 1000, MAX_BACKOFF),
        };
        if !sleep_cancel_aware(&req.cancel, None, delay).await {
            let existing = part_size(&part).await;
            let total = req.probe.content_length.unwrap_or(0);
            return Ok(IdmOutcome::Paused {
                segments: vec![SegmentRecord {
                    index: 0,
                    start: 0,
                    end: total.saturating_sub(1),
                    downloaded: existing,
                }],
            });
        }
    }
}

fn spawn_reporter(
    shared: Arc<Shared>,
    progress: Arc<dyn Fn(IdmProgress) + Send + Sync>,
) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        let mut last_bytes = shared.downloaded.load(Ordering::Relaxed);
        let mut last_at = Instant::now();
        loop {
            // Waking on completion removes the up-to-250 ms reporter tail
            // that dominated small files; periodic ticks stay at 250 ms.
            tokio::select! {
                _ = tokio::time::sleep(Duration::from_millis(250)) => {}
                _ = shared.done_notify.notified() => break,
            }
            let downloaded = shared.downloaded.load(Ordering::Relaxed);
            let elapsed = last_at.elapsed().as_secs_f64().max(0.001);
            let speed = (((downloaded.saturating_sub(last_bytes)) as f64) / elapsed) as u64;
            last_bytes = downloaded;
            last_at = Instant::now();
            progress(IdmProgress {
                downloaded_bytes: downloaded,
                total_bytes: shared.total.load(Ordering::Relaxed),
                speed_bps: speed,
                connections_active: shared.active.load(Ordering::Relaxed) as u32,
                segments: shared.telemetry(),
            });
            if shared.done.load(Ordering::Relaxed) {
                break;
            }
        }
        progress(IdmProgress {
            downloaded_bytes: shared.downloaded.load(Ordering::Relaxed),
            total_bytes: shared.total.load(Ordering::Relaxed),
            speed_bps: 0,
            connections_active: 0,
            segments: shared.telemetry(),
        });
    })
}

/// Runs a segmented download and returns a terminal outcome. A `Paused` outcome
/// expects the caller to persist the returned segment records.
pub async fn download<F>(req: IdmRequest, progress: F) -> Result<IdmOutcome, String>
where
    F: Fn(IdmProgress) + Send + Sync + 'static,
{
    let progress: Arc<dyn Fn(IdmProgress) + Send + Sync> = Arc::new(progress);
    let _ = &req.warn;
    if req.cancel.load(Ordering::Relaxed) {
        return Ok(IdmOutcome::Paused {
            segments: req.resume.clone(),
        });
    }
    let proxy = if req.proxy.trim().is_empty() {
        None
    } else {
        Some(req.proxy.as_str())
    };
    let client = build_client_with_proxy(proxy)?;
    let total = req.probe.content_length.unwrap_or(0);

    if !req.probe.accepts_ranges || total == 0 || req.connections <= 1 {
        return single_stream(client, req, progress).await;
    }

    let mut restart_from_zero = false;
    let mut range_restart_used = false;
    let mut whole_attempt: u32 = 0;
    let mut resume_cursor: Vec<SegmentRecord> = req.resume.clone();
    loop {
        // Resume only when the stored plan still matches the remote size and
        // this attempt is not a clean restart from zero.
        let attempt_resume: Vec<SegmentRecord> = if restart_from_zero {
            Vec::new()
        } else {
            resume_cursor.clone()
        };
        let mut segments: Vec<PlannedSegment> = attempt_resume
            .iter()
            .map(|record| PlannedSegment {
                index: record.index,
                start: record.start,
                end: record.end,
            })
            .collect();
        let resume_valid = !restart_from_zero
            && !segments.is_empty()
            && segments
                .iter()
                .map(|segment| segment.end.saturating_sub(segment.start) + 1)
                .sum::<u64>()
                == total;
        if !resume_valid {
            segments = plan_segments(total, req.connections);
        }

        // Resume offsets come from the persisted records; the scratch file itself
        // is sparse and no longer encodes progress through its length.
        let store = segment_store_path(&req.dest);
        let store_size = if restart_from_zero {
            0
        } else {
            part_size(&store).await
        };
        let mut resume_progress: std::collections::HashMap<u32, u64> =
            std::collections::HashMap::new();
        if resume_valid && store_size == total {
            for record in &attempt_resume {
                resume_progress.insert(record.index, record.downloaded);
            }
        } else {
            // A missing or wrong-sized scratch file means the persisted offsets no
            // longer describe real bytes; start from zero instead of trusting them.
            let scratch = tokio::fs::File::create(&store)
                .await
                .map_err(|error| format!("cannot create scratch file: {error}"))?;
            scratch
                .set_len(total)
                .await
                .map_err(|error| format!("cannot preallocate scratch file: {error}"))?;
        }

        let mut initial_downloaded = 0_u64;
        let mut live: Vec<Arc<LiveSegment>> = Vec::with_capacity(segments.len());
        for segment in &segments {
            let length = segment.end.saturating_sub(segment.start) + 1;
            let existing = resume_progress
                .get(&segment.index)
                .copied()
                .unwrap_or(0)
                .min(length);
            initial_downloaded += existing;
            live.push(Arc::new(LiveSegment::new(
                segment.index,
                segment.start,
                segment.end,
                existing,
            )));
        }

        let initial_len = live.len();
        let requested_workers = (req.connections as usize).max(2);
        let capped_workers = match remembered_host_limit(&req.probe.final_url) {
            Some(limit) => requested_workers.min(limit.max(1)),
            None => requested_workers,
        };
        let worker_count = capped_workers.min(initial_len).max(1);
        let shared = Arc::new(Shared {
            total: AtomicU64::new(total),
            downloaded: AtomicU64::new(initial_downloaded),
            active: AtomicU64::new(0),
            segments: std::sync::Mutex::new(live),
            cancel: req.cancel.clone(),
            done: AtomicBool::new(false),
            done_notify: Notify::new(),
            abort: AtomicBool::new(false),
            worker_limit: AtomicUsize::new(worker_count),
        });
        let reporter = spawn_reporter(shared.clone(), progress.clone());

        let queue = Arc::new(Mutex::new(VecDeque::from_iter(0..initial_len)));
        let mut handles = Vec::new();
        let rate = RateLimiter::new(req.rate.clone());
        for worker_id in 0..worker_count {
            let client = client.clone();
            let url = req.probe.final_url.clone();
            let etag = req.probe.etag.clone();
            let dest = req.dest.clone();
            let shared = shared.clone();
            let queue = queue.clone();
            let rate = rate.clone();
            handles.push(tokio::spawn(async move {
                'worker: loop {
                    if shared.abort.load(Ordering::Relaxed) || shared.cancel.load(Ordering::Relaxed)
                    {
                        break 'worker;
                    }
                    if worker_id >= shared.worker_limit.load(Ordering::Relaxed) {
                        break 'worker;
                    }
                    let next_index = { queue.lock().await.pop_front() };
                    let index = match next_index {
                        Some(idx) => idx,
                        None => match shared.steal_work(MIN_STEAL_BYTES) {
                            Some(idx) => idx,
                            None => break 'worker,
                        },
                    };
                    let mut attempt = 0_u32;
                    loop {
                        if shared.abort.load(Ordering::Relaxed)
                            || shared.cancel.load(Ordering::Relaxed)
                        {
                            break 'worker;
                        }
                        if worker_id >= shared.worker_limit.load(Ordering::Relaxed) {
                            queue.lock().await.push_front(index);
                            break 'worker;
                        }
                        let before = segment_downloaded(&shared, index);
                        match download_chunk(&client, &url, &etag, &dest, &shared, index, &rate)
                            .await
                        {
                            Ok(()) => break,
                            Err(ChunkError::Cancelled) => return Err(ChunkError::Cancelled),
                            Err(ChunkError::RangeUnsupported) => {
                                // Stop the remaining workers so the fallback can
                                // start immediately instead of waiting for them.
                                shared.abort.store(true, Ordering::Relaxed);
                                return Err(ChunkError::RangeUnsupported);
                            }
                            Err(ChunkError::RangeRejected) => {
                                shared.abort.store(true, Ordering::Relaxed);
                                return Err(ChunkError::RangeRejected);
                            }
                            Err(ChunkError::Fatal(message)) => {
                                shared.abort.store(true, Ordering::Relaxed);
                                return Err(ChunkError::Fatal(message));
                            }
                            Err(ChunkError::Overloaded {
                                message: _,
                                retry_after,
                            }) => {
                                let after = segment_downloaded(&shared, index);
                                if after > before {
                                    attempt = 0;
                                }
                                let new_limit = shared.halve_worker_limit();
                                remember_host_limit(&url, new_limit);
                                queue.lock().await.push_front(index);
                                attempt += 1;
                                let delay = match retry_after {
                                    Some(delay) => delay.min(MAX_RETRY_AFTER),
                                    None => jittered_backoff(
                                        attempt.saturating_sub(1),
                                        400,
                                        MAX_BACKOFF,
                                    ),
                                };
                                if !sleep_cancel_aware(&shared.cancel, Some(&shared.abort), delay)
                                    .await
                                {
                                    return Ok(());
                                }
                                break;
                            }
                            Err(ChunkError::Transient {
                                message,
                                retry_after,
                            }) => {
                                let after = segment_downloaded(&shared, index);
                                if after > before {
                                    attempt = 0;
                                }
                                attempt += 1;
                                if attempt >= 3
                                    || shared.cancel.load(Ordering::Relaxed)
                                    || shared.abort.load(Ordering::Relaxed)
                                {
                                    shared.abort.store(true, Ordering::Relaxed);
                                    return Err(ChunkError::Transient {
                                        message,
                                        retry_after,
                                    });
                                }
                                let delay = match retry_after {
                                    Some(delay) => delay.min(MAX_RETRY_AFTER),
                                    None => jittered_backoff(
                                        attempt.saturating_sub(1),
                                        400,
                                        MAX_BACKOFF,
                                    ),
                                };
                                if !sleep_cancel_aware(&shared.cancel, Some(&shared.abort), delay)
                                    .await
                                {
                                    return Ok(());
                                }
                            }
                        }
                    }
                }
                Ok(())
            }));
        }

        let mut fatal_message: Option<String> = None;
        let mut transient_error: Option<String> = None;
        let mut range_rejected = false;
        let mut range_unsupported = false;
        for handle in handles {
            match handle.await {
                Ok(Ok(())) => {}
                Ok(Err(ChunkError::RangeRejected)) => {
                    range_rejected = true;
                }
                Ok(Err(ChunkError::RangeUnsupported)) => {
                    range_unsupported = true;
                }
                Ok(Err(ChunkError::Fatal(message))) => {
                    if fatal_message.is_none() {
                        fatal_message = Some(message);
                    }
                }
                Ok(Err(ChunkError::Transient { message, .. }))
                | Ok(Err(ChunkError::Overloaded { message, .. })) => {
                    if transient_error.is_none() {
                        transient_error = Some(message);
                    }
                }
                Ok(Err(ChunkError::Cancelled)) => {}
                Err(error) => {
                    if fatal_message.is_none() {
                        fatal_message = Some(format!("segment worker panicked: {error}"));
                    }
                }
            }
        }

        shared.done.store(true, Ordering::Relaxed);
        shared.done_notify.notify_one();
        let _ = reporter.await;

        let cancelled = shared.cancel.load(Ordering::Relaxed);
        if cancelled {
            return Ok(IdmOutcome::Paused {
                segments: shared.records(),
            });
        }
        if range_rejected {
            // A segment range was rejected (HTTP 416) even though the stored
            // plan and partial data looked valid. Delete every partial file and
            // retry the transfer once from zero; a second rejection is final.
            let mut stale = shared.records();
            stale.extend_from_slice(&req.resume);
            cleanup_segment_parts(&req.dest, &stale).await;
            if range_restart_used {
                return Err(errors::raise(
                    "download.range_rejected",
                    "server rejected the download range (HTTP 416) even after restarting from zero",
                ));
            }
            range_restart_used = true;
            restart_from_zero = true;
            resume_cursor.clear();
            continue;
        }
        if range_unsupported {
            // One worker received a full 200 reply to a Range request. Aborted
            // peers may report generic errors first, so decide on the flag.
            cleanup_segment_parts(&req.dest, &shared.records()).await;
            return single_stream(client, req, progress).await;
        }
        if let Some(message) = fatal_message {
            return Err(message);
        }
        if let Some(message) = transient_error {
            if whole_attempt >= WHOLE_JOB_RETRIES {
                return Err(message);
            }
            let delay = jittered_backoff(whole_attempt, 1000, MAX_BACKOFF);
            // Keep the durable scratch file and the current in-memory progress
            // so the next attempt resumes where this one stopped.
            resume_cursor = shared.records();
            restart_from_zero = false;
            whole_attempt += 1;
            if !sleep_cancel_aware(&req.cancel, None, delay).await {
                return Ok(IdmOutcome::Paused {
                    segments: shared.records(),
                });
            }
            continue;
        }

        let final_segments = shared.segments.lock().unwrap().clone();
        for segment in &final_segments {
            let (downloaded, length) = segment.progress_pair();
            if downloaded < length {
                return Err(format!(
                    "segment {} is incomplete ({downloaded}/{length} bytes)",
                    segment.index
                ));
            }
        }

        // The scratch file is already byte-for-byte the final payload, so the
        // link below is instant instead of a full second copy.
        {
            let scratch = tokio::fs::OpenOptions::new()
                .write(true)
                .open(&store)
                .await
                .map_err(|error| format!("cannot reopen scratch file: {error}"))?;
            scratch
                .sync_all()
                .await
                .map_err(|error| format!("cannot flush scratch file: {error}"))?;
        }

        let (path, bytes, sha) =
            finalize(&req.dest, &store, req.expected_sha256.as_deref()).await?;
        return Ok(IdmOutcome::Completed {
            path,
            bytes,
            sha256: sha,
            resumed: initial_downloaded > 0,
        });
    }
}

pub fn telemetry_for(id: i64, progress: &IdmProgress) -> DownloadTelemetry {
    DownloadTelemetry {
        id,
        downloaded_bytes: progress.downloaded_bytes,
        total_bytes: progress.total_bytes,
        speed_bps: progress.speed_bps,
        connections_active: progress.connections_active,
        segments: progress.segments.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::atomic::AtomicU32;

    #[test]
    fn plan_segments_covers_entire_file() {
        let total = 20 * 1024 * 1024_u64;
        let segments = plan_segments(total, 8);
        assert!(segments.len() >= 2);
        let mut expected_start = 0_u64;
        for (index, segment) in segments.iter().enumerate() {
            assert_eq!(segment.index, index as u32);
            assert_eq!(segment.start, expected_start);
            assert!(segment.end >= segment.start);
            expected_start = segment.end + 1;
        }
        assert_eq!(expected_start, total);
    }

    #[test]
    fn small_files_use_a_single_segment() {
        let segments = plan_segments(1024, 8);
        assert_eq!(
            segments,
            vec![PlannedSegment {
                index: 0,
                start: 0,
                end: 1023
            }]
        );
        let segments = plan_segments(10 * 1024 * 1024, 1);
        assert_eq!(segments.len(), 1);
    }

    #[test]
    fn filename_parsing_handles_plain_and_rfc5987() {
        assert_eq!(
            filename_from_disposition("attachment; filename=\"my file.zip\"").as_deref(),
            Some("my file.zip")
        );
        assert_eq!(
            filename_from_disposition("attachment; filename*=UTF-8''na%C3%AFve.bin").as_deref(),
            Some("naïve.bin")
        );
        assert_eq!(
            filename_from_url("https://example.com/files/report%202024.pdf"),
            "report 2024.pdf"
        );
    }

    #[test]
    fn percent_decode_handles_encoded_and_malformed_bytes() {
        assert_eq!(percent_decode("na%C3%AFve.bin"), "naïve.bin");
        assert_eq!(percent_decode("report%202024.pdf"), "report 2024.pdf");
        assert_eq!(percent_decode("%aé"), "%aé");
        assert_eq!(percent_decode("100%é%2"), "100%é%2");
        assert_eq!(percent_decode("%GG%20x"), "%GG x");
    }

    #[test]
    fn safe_filename_strips_traversal() {
        assert_eq!(safe_filename("../../etc/passwd"), "passwd");
        assert!(!safe_filename("a/b\\c").contains('/'));
    }

    #[test]
    fn content_range_total_parses() {
        assert_eq!(
            parse_total_from_content_range("bytes 0-0/12345"),
            Some(12345)
        );
        assert_eq!(parse_total_from_content_range("garbage"), None);
    }

    fn serve_ranges(body: Vec<u8>, accept_count: usize) -> (String, Arc<AtomicU32>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let accepts = Arc::new(AtomicU32::new(0));
        let counter = accepts.clone();
        std::thread::spawn(move || {
            for _ in 0..accept_count {
                let Ok((mut stream, _)) = listener.accept() else {
                    break;
                };
                counter.fetch_add(1, Ordering::Relaxed);
                let mut request = Vec::new();
                let mut buffer = [0_u8; 2048];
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
                let method = text.lines().next().unwrap_or("");
                let total = body.len();
                if method.starts_with("HEAD") {
                    let header = format!(
                        "HTTP/1.1 200 OK\r\nContent-Length: {total}\r\nAccept-Ranges: bytes\r\nETag: \"test\"\r\nContent-Type: application/octet-stream\r\nConnection: close\r\n\r\n"
                    );
                    let _ = stream.write_all(header.as_bytes());
                    continue;
                }
                let range = text
                    .lines()
                    .find_map(|line| {
                        line.trim()
                            .to_ascii_lowercase()
                            .strip_prefix("range:")
                            .map(|value| value.trim().to_string())
                    })
                    .and_then(|value| {
                        let value = value.strip_prefix("bytes=")?;
                        let mut parts = value.split('-');
                        let start = parts.next()?.parse::<usize>().ok()?;
                        let end = parts
                            .next()
                            .filter(|value| !value.is_empty())
                            .and_then(|value| value.parse::<usize>().ok())
                            .unwrap_or(total - 1);
                        Some((start.min(total - 1), end.min(total - 1)))
                    });
                if let Some((start, end)) = range {
                    let chunk = &body[start..=end];
                    let header = format!(
                        "HTTP/1.1 206 Partial Content\r\nContent-Length: {}\r\nContent-Range: bytes {start}-{end}/{total}\r\nAccept-Ranges: bytes\r\nConnection: close\r\n\r\n",
                        chunk.len()
                    );
                    let _ = stream.write_all(header.as_bytes());
                    let _ = stream.write_all(chunk);
                } else {
                    let header = format!(
                        "HTTP/1.1 200 OK\r\nContent-Length: {total}\r\nAccept-Ranges: bytes\r\nConnection: close\r\n\r\n"
                    );
                    let _ = stream.write_all(header.as_bytes());
                    let _ = stream.write_all(&body);
                }
            }
        });
        (format!("http://{address}/file.bin"), accepts)
    }

    #[tokio::test]
    async fn segmented_download_completes_and_verifies() {
        let body: Vec<u8> = (0..(3 * 1024 * 1024))
            .map(|index| (index % 251) as u8)
            .collect();
        let (url, _accepts) = serve_ranges(body.clone(), 40);
        let dir = std::env::temp_dir().join(format!("zylra-idm-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let dest = dir.join("payload.bin");
        let client = build_client().unwrap();
        let probe = probe_direct_url(&client, &url).await.unwrap();
        assert_eq!(probe.content_length, Some(body.len() as u64));
        assert!(probe.accepts_ranges);
        let digest = {
            let mut hasher = Sha256::new();
            hasher.update(&body);
            let bytes = hasher.finalize();
            let mut text = String::new();
            for byte in bytes {
                text.push_str(&format!("{byte:02x}"));
            }
            text
        };
        let outcome = download(
            IdmRequest {
                dest: dest.clone(),
                probe,
                connections: 4,
                rate: rate_handle(None),
                proxy: String::new(),
                expected_sha256: Some(digest.clone()),
                resume: Vec::new(),
                cancel: Arc::new(AtomicBool::new(false)),
                warn: None,
            },
            |_| {},
        )
        .await
        .unwrap();
        match outcome {
            IdmOutcome::Completed { bytes, sha256, .. } => {
                assert_eq!(bytes, body.len() as u64);
                assert_eq!(sha256.as_deref(), Some(digest.as_str()));
            }
            other => panic!("unexpected outcome: {other:?}"),
        }
        assert_eq!(std::fs::read(&dest).unwrap(), body);
        // Positioned writes leave no scratch or per-segment files behind.
        assert!(!segment_store_path(&dest).exists());
        assert!(!segmented_part_path(&dest, 0).exists());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn rate_limit_is_shared_across_workers() {
        let limiter = RateLimiter::new(rate_handle(Some(1024 * 1024)));
        let start = Instant::now();
        let mut handles = Vec::new();
        for _ in 0..4 {
            let limiter = limiter.clone();
            handles.push(tokio::spawn(async move {
                for _ in 0..4 {
                    limiter.consume(64 * 1024).await;
                }
            }));
        }
        for handle in handles {
            handle.await.unwrap();
        }
        let elapsed = start.elapsed().as_secs_f64();
        // 1 MiB total at 1 MiB/s must take about a second even with 4 workers.
        assert!(elapsed >= 0.9, "rate limiter too fast: {elapsed}s");
        assert!(elapsed < 2.0, "rate limiter too slow: {elapsed}s");
    }

    #[tokio::test]
    async fn pause_returns_resumable_segments() {
        let body: Vec<u8> = (0..(4 * 1024 * 1024))
            .map(|index| (index % 253) as u8)
            .collect();
        let (url, _accepts) = serve_ranges(body.clone(), 40);
        let dir = std::env::temp_dir().join(format!("zylra-idm-pause-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let dest = dir.join("payload.bin");
        let client = build_client().unwrap();
        let probe = probe_direct_url(&client, &url).await.unwrap();
        let cancel = Arc::new(AtomicBool::new(false));
        let cancel_on_progress = cancel.clone();
        let outcome = download(
            IdmRequest {
                dest: dest.clone(),
                probe,
                connections: 4,
                rate: rate_handle(Some(1024 * 1024)),
                proxy: String::new(),
                expected_sha256: None,
                resume: Vec::new(),
                cancel,
                warn: None,
            },
            move |progress| {
                if progress.downloaded_bytes > 0 {
                    cancel_on_progress.store(true, Ordering::Relaxed);
                }
            },
        )
        .await
        .unwrap();
        match outcome {
            IdmOutcome::Paused { segments } => {
                assert!(!segments.is_empty());
            }
            other => panic!("unexpected outcome: {other:?}"),
        }
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn cancelled_before_start_returns_without_downloading() {
        let body: Vec<u8> = (0..(2 * 1024 * 1024))
            .map(|index| (index % 241) as u8)
            .collect();
        let (url, _accepts) = serve_ranges(body, 8);
        let dir = std::env::temp_dir().join(format!("zylra-idm-pre-cancel-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let dest = dir.join("payload.bin");
        let client = build_client().unwrap();
        let probe = probe_direct_url(&client, &url).await.unwrap();
        let outcome = download(
            IdmRequest {
                dest: dest.clone(),
                probe,
                connections: 4,
                rate: rate_handle(None),
                proxy: String::new(),
                expected_sha256: None,
                resume: Vec::new(),
                cancel: Arc::new(AtomicBool::new(true)),
                warn: None,
            },
            |_| {},
        )
        .await
        .unwrap();
        match outcome {
            IdmOutcome::Paused { segments } => assert!(segments.is_empty()),
            other => panic!("unexpected outcome: {other:?}"),
        }
        assert!(!dest.exists());
        assert!(!segment_store_path(&dest).exists());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn work_stealing_splits_slow_segment() {
        let body: Vec<u8> = (0..(4 * 1024 * 1024))
            .map(|index| (index % 251) as u8)
            .collect();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let payload = Arc::new(body.clone());
        let server_payload = payload.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let data = server_payload.clone();
                std::thread::spawn(move || {
                    let mut stream = stream;
                    let mut buf = [0_u8; 4096];
                    let Ok(n) = stream.read(&mut buf) else {
                        return;
                    };
                    if n == 0 {
                        return;
                    }
                    let req = String::from_utf8_lossy(&buf[..n]);
                    let first_line = req.lines().next().unwrap_or("");
                    let is_head = first_line.starts_with("HEAD ");
                    let range = req
                        .lines()
                        .find(|line| line.to_ascii_lowercase().starts_with("range:"))
                        .and_then(|line| line.split_once(':'))
                        .map(|(_, val)| val.trim().to_string());
                    let (start, end, status) = if let Some(r) = range {
                        let r = r.trim_start_matches("bytes=");
                        let (s, e) = r.split_once('-').unwrap();
                        let s = s.parse::<usize>().unwrap();
                        let e = if e.is_empty() {
                            data.len() - 1
                        } else {
                            e.parse::<usize>().unwrap().min(data.len() - 1)
                        };
                        (s, e, "206 Partial Content")
                    } else {
                        (0, data.len() - 1, "200 OK")
                    };
                    let len = end - start + 1;
                    let mut header = format!(
                        "HTTP/1.1 {status}\r\nContent-Length: {len}\r\nAccept-Ranges: bytes\r\nConnection: close\r\n"
                    );
                    if status.starts_with("206") {
                        header.push_str(&format!(
                            "Content-Range: bytes {start}-{end}/{}\r\n",
                            data.len()
                        ));
                    }
                    header.push_str("\r\n");
                    if stream.write_all(header.as_bytes()).is_err() {
                        return;
                    }
                    if is_head {
                        return;
                    }
                    if start == 0 && len > 1024 {
                        // Throttle segment 0 so other workers finish and steal its tail.
                        let mut pos = start;
                        while pos <= end {
                            let chunk_end = (pos + 16 * 1024).min(end + 1);
                            if stream.write_all(&data[pos..chunk_end]).is_err() {
                                return;
                            }
                            pos = chunk_end;
                            std::thread::sleep(Duration::from_millis(40));
                        }
                    } else {
                        let _ = stream.write_all(&data[start..=end]);
                    }
                });
            }
        });

        let dir = std::env::temp_dir().join(format!("zylra-idm-steal-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let dest = dir.join("steal.bin");
        let url = format!("http://{addr}/steal.bin");
        let client = build_client().unwrap();
        let probe = probe_direct_url(&client, &url).await.unwrap();
        let max_segments = Arc::new(AtomicU32::new(0));
        let max_segments_cb = max_segments.clone();
        let outcome = download(
            IdmRequest {
                dest: dest.clone(),
                probe,
                connections: 4,
                rate: rate_handle(None),
                proxy: String::new(),
                expected_sha256: None,
                resume: Vec::new(),
                cancel: Arc::new(AtomicBool::new(false)),
                warn: None,
            },
            move |p| {
                max_segments_cb.fetch_max(p.segments.len() as u32, Ordering::Relaxed);
            },
        )
        .await
        .unwrap();
        match outcome {
            IdmOutcome::Completed { bytes, .. } => assert_eq!(bytes, body.len() as u64),
            other => panic!("unexpected outcome: {other:?}"),
        }
        assert_eq!(std::fs::read(&dest).unwrap(), body);
        assert!(
            max_segments.load(Ordering::Relaxed) > 4,
            "expected idle workers to steal from slow segment 0"
        );
        let _ = std::fs::remove_dir_all(dir);
    }
    #[tokio::test]
    async fn probe_costs_one_request_and_learns_the_size() {
        use std::sync::atomic::AtomicUsize;

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let hits = Arc::new(AtomicUsize::new(0));
        let counter = hits.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { break };
                let mut buffer = [0_u8; 2048];
                let _ = stream.read(&mut buffer);
                counter.fetch_add(1, Ordering::SeqCst);
                let _ = stream.write_all(
                    b"HTTP/1.1 206 Partial Content\r\nContent-Range: bytes 0-0/10485760\r\n\
                      Content-Length: 1\r\nAccept-Ranges: bytes\r\nETag: \"v1\"\r\n\
                      Content-Disposition: attachment; filename=\"probe.bin\"\r\n\r\nX",
                );
            }
        });

        let client = build_client().unwrap();
        let started = Instant::now();
        let probe = probe_direct_url(&client, &format!("http://{addr}/file.bin"))
            .await
            .unwrap();
        assert_eq!(
            hits.load(Ordering::SeqCst),
            1,
            "probe must be one round trip"
        );
        assert_eq!(probe.content_length, Some(10 * 1024 * 1024));
        assert!(probe.accepts_ranges);
        // ETag keeps its HTTP quoting; the download only compares it verbatim.
        assert_eq!(probe.etag, "\"v1\"");
        assert_eq!(probe.file_name, "probe.bin");
        assert!(started.elapsed() < Duration::from_secs(3));
    }

    #[tokio::test]
    async fn stalled_host_starts_anyway_instead_of_hanging() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(stream) = stream else { break };
                // Accept, send nothing: the worst case a real host can produce.
                std::thread::sleep(Duration::from_secs(30));
                drop(stream);
            }
        });

        let client = build_client().unwrap();
        let url = format!("http://{addr}/stalled.bin?case=stalled");
        let started = Instant::now();
        let probe = probe_or_start(&client, &url).await;
        let elapsed = started.elapsed();
        assert!(
            elapsed < PROBE_TIMEOUT + Duration::from_secs(2),
            "probe waited {elapsed:?} before starting"
        );
        assert!(probe.content_length.is_none());
        assert!(!probe.accepts_ranges);
    }

    #[tokio::test]
    async fn single_stream_fallback_completes_without_ranges() {
        let body: Vec<u8> = (0..(512 * 1024)).map(|index| (index % 239) as u8).collect();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let payload = Arc::new(body.clone());
        let served = payload.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let data = served.clone();
                std::thread::spawn(move || {
                    let mut stream = stream;
                    let mut buffer = [0_u8; 2048];
                    let _ = stream.read(&mut buffer);
                    // No Accept-Ranges and always 200: the engine must use its
                    // single-stream path instead of segments.
                    let header = format!(
                        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nContent-Type: application/octet-stream\r\nConnection: close\r\n\r\n",
                        data.len()
                    );
                    if stream.write_all(header.as_bytes()).is_err() {
                        return;
                    }
                    let _ = stream.write_all(&data);
                });
            }
        });
        let dir = std::env::temp_dir().join(format!("zylra-idm-single-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let dest = dir.join("single.bin");
        let url = format!("http://{address}/single.bin");
        let client = build_client().unwrap();
        let probe = probe_direct_url(&client, &url).await.unwrap();
        assert!(!probe.accepts_ranges);
        assert_eq!(probe.content_length, Some(body.len() as u64));
        let outcome = download(
            IdmRequest {
                dest: dest.clone(),
                probe,
                connections: 4,
                rate: rate_handle(None),
                proxy: String::new(),
                expected_sha256: None,
                resume: Vec::new(),
                cancel: Arc::new(AtomicBool::new(false)),
                warn: None,
            },
            |_| {},
        )
        .await
        .unwrap();
        match outcome {
            IdmOutcome::Completed { bytes, .. } => assert_eq!(bytes, body.len() as u64),
            other => panic!("unexpected outcome: {other:?}"),
        }
        assert_eq!(std::fs::read(&dest).unwrap(), body);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn single_stream_failure_stops_progress_reporter() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        std::thread::spawn(move || {
            for attempt in 0..8 {
                let Ok((mut stream, _)) = listener.accept() else {
                    break;
                };
                let _ = read_request(&mut stream);
                if attempt == 0 {
                    let header =
                        "HTTP/1.1 200 OK\r\nContent-Length: 1048576\r\nConnection: close\r\n\r\n";
                    let _ = stream.write_all(header.as_bytes());
                    let _ = stream.write_all(&[7_u8; 4096]);
                    // Closing after 4 KiB while promising 1 MiB triggers a stream error.
                } else {
                    // Every retry hits an overloaded reply with no delay so the
                    // exhaustion path finishes quickly.
                    let header = "HTTP/1.1 503 Service Unavailable\r\nRetry-After: 0\r\nContent-Length: 0\r\nConnection: close\r\n\r\n";
                    let _ = stream.write_all(header.as_bytes());
                }
            }
        });
        let dir = std::env::temp_dir().join(format!("zylra-idm-reporter-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let dest = dir.join("broken.bin");
        let url = format!("http://{address}/broken.bin");
        let events = Arc::new(AtomicU32::new(0));
        let counter = events.clone();
        let error = download(
            IdmRequest {
                dest: dest.clone(),
                probe: manual_probe(&url, 1_048_576),
                connections: 1,
                rate: rate_handle(None),
                proxy: String::new(),
                expected_sha256: None,
                resume: Vec::new(),
                cancel: Arc::new(AtomicBool::new(false)),
                warn: None,
            },
            move |_| {
                counter.fetch_add(1, Ordering::Relaxed);
            },
        )
        .await
        .expect_err("a truncated stream must fail");
        assert!(
            error.contains("download stream failed") || error.contains("503"),
            "unexpected error: {error}"
        );
        let after_error = events.load(Ordering::Relaxed);
        tokio::time::sleep(Duration::from_millis(700)).await;
        assert_eq!(
            events.load(Ordering::Relaxed),
            after_error,
            "the reporter kept emitting progress after the stream failed"
        );
        let _ = std::fs::remove_dir_all(dest.parent().unwrap());
    }

    #[tokio::test]
    async fn segmented_download_falls_back_when_server_returns_200() {
        let body: Vec<u8> = (0..(3 * 1024 * 1024))
            .map(|index| (index % 241) as u8)
            .collect();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let served = Arc::new(body.clone());
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let data = served.clone();
                std::thread::spawn(move || {
                    let mut stream = stream;
                    let _ = read_request(&mut stream);
                    // Range requests are answered with a full 200 body.
                    let header = format!(
                        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        data.len()
                    );
                    if stream.write_all(header.as_bytes()).is_err() {
                        return;
                    }
                    let _ = stream.write_all(&data);
                });
            }
        });
        let dir = std::env::temp_dir().join(format!("zylra-idm-200-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let dest = dir.join("fallback.bin");
        let url = format!("http://{address}/fallback.bin");
        let outcome = download(
            IdmRequest {
                dest: dest.clone(),
                probe: manual_probe(&url, body.len() as u64),
                connections: 4,
                rate: rate_handle(None),
                proxy: String::new(),
                expected_sha256: None,
                resume: Vec::new(),
                cancel: Arc::new(AtomicBool::new(false)),
                warn: None,
            },
            |_| {},
        )
        .await
        .unwrap();
        match outcome {
            IdmOutcome::Completed { bytes, .. } => assert_eq!(bytes, body.len() as u64),
            other => panic!("unexpected outcome: {other:?}"),
        }
        assert_eq!(std::fs::read(&dest).unwrap(), body);
        assert!(!segment_store_path(&dest).exists());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn remembered_probe_skips_the_network() {
        let probe = minimal_probe("https://example.com/never-requested.zip");
        remember_probe(&probe);
        let cached = cached_probe(&probe.url).expect("cached probe");
        assert_eq!(cached.url, probe.url);
        assert_eq!(cached.file_name, "never-requested.zip");
    }
    fn read_request(stream: &mut std::net::TcpStream) -> String {
        let mut request = Vec::new();
        let mut buffer = [0_u8; 2048];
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
        String::from_utf8_lossy(&request).into_owned()
    }

    fn request_range(text: &str) -> Option<(usize, usize)> {
        let line = text.lines().find_map(|line| {
            line.trim()
                .to_ascii_lowercase()
                .strip_prefix("range:")
                .map(|value| value.trim().to_string())
        })?;
        let value = line.strip_prefix("bytes=")?;
        let (start, end) = value.split_once('-')?;
        let start = start.parse::<usize>().ok()?;
        let end = if end.is_empty() {
            usize::MAX
        } else {
            end.parse::<usize>().ok()?
        };
        Some((start, end))
    }

    fn manual_probe(url: &str, total: u64) -> ProbeResult {
        let mut probe = minimal_probe(url);
        probe.final_url = url.to_string();
        probe.content_length = Some(total);
        probe.accepts_ranges = true;
        probe
    }

    /// Serves `body` for plain GETs, and answers every Range request (or every
    /// request when `reject_plain`) with HTTP 416.
    fn serve_416(body: Vec<u8>, reject_plain: bool) -> (String, Arc<AtomicU32>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let hits = Arc::new(AtomicU32::new(0));
        let counter = hits.clone();
        std::thread::spawn(move || {
            for _ in 0..16 {
                let Ok((mut stream, _)) = listener.accept() else {
                    break;
                };
                let data = body.clone();
                let counter = counter.clone();
                std::thread::spawn(move || {
                    let text = read_request(&mut stream);
                    counter.fetch_add(1, Ordering::Relaxed);
                    if request_range(&text).is_some() || reject_plain {
                        let header = format!(
                            "HTTP/1.1 416 Range Not Satisfiable\r\nContent-Range: bytes */{}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                            data.len()
                        );
                        let _ = stream.write_all(header.as_bytes());
                        return;
                    }
                    let header = format!(
                        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nContent-Type: application/octet-stream\r\nConnection: close\r\n\r\n",
                        data.len()
                    );
                    if stream.write_all(header.as_bytes()).is_err() {
                        return;
                    }
                    let _ = stream.write_all(&data);
                });
            }
        });
        (format!("http://{address}/file.bin"), hits)
    }

    /// Serves valid 206 slices until `reject_nonzero` non-zero start ranges were
    /// rejected with 416, or rejects every such range when `None`.
    fn serve_ranges_rejecting_nonzero(body: Vec<u8>, reject_nonzero: Option<usize>) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let rejected = Arc::new(AtomicU32::new(0));
        let payload = Arc::new(body);
        std::thread::spawn(move || {
            for _ in 0..64 {
                let Ok((mut stream, _)) = listener.accept() else {
                    break;
                };
                let data = payload.clone();
                let rejected = rejected.clone();
                std::thread::spawn(move || {
                    let text = read_request(&mut stream);
                    let total = data.len();
                    let Some((start, end)) = request_range(&text) else {
                        let header = format!(
                            "HTTP/1.1 200 OK\r\nContent-Length: {total}\r\nConnection: close\r\n\r\n"
                        );
                        if stream.write_all(header.as_bytes()).is_err() {
                            return;
                        }
                        let _ = stream.write_all(&data);
                        return;
                    };
                    let start = start.min(total.saturating_sub(1));
                    let end = end.min(total - 1);
                    if start > 0 {
                        let seen = rejected.fetch_add(1, Ordering::Relaxed);
                        let reject = match reject_nonzero {
                            Some(limit) => (seen as usize) < limit,
                            None => true,
                        };
                        if reject {
                            let header = format!(
                                "HTTP/1.1 416 Range Not Satisfiable\r\nContent-Range: bytes */{total}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                            );
                            let _ = stream.write_all(header.as_bytes());
                            return;
                        }
                    }
                    let chunk = &data[start..=end];
                    let header = format!(
                        "HTTP/1.1 206 Partial Content\r\nContent-Length: {}\r\nContent-Range: bytes {start}-{end}/{total}\r\nAccept-Ranges: bytes\r\nConnection: close\r\n\r\n",
                        chunk.len()
                    );
                    if stream.write_all(header.as_bytes()).is_err() {
                        return;
                    }
                    let _ = stream.write_all(chunk);
                });
            }
        });
        format!("http://{address}/segmented.bin")
    }

    #[tokio::test]
    async fn single_stream_restarts_from_zero_when_range_is_rejected() {
        let body: Vec<u8> = (0..(256 * 1024)).map(|index| (index % 223) as u8).collect();
        let (url, hits) = serve_416(body.clone(), false);
        let dir = std::env::temp_dir().join(format!("zylra-idm-416-single-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let dest = dir.join("stale.bin");
        let part = single_part_path(&dest);
        std::fs::write(&part, b"stale partial bytes").unwrap();
        let mut probe = minimal_probe(&url);
        probe.final_url = url.clone();
        probe.content_length = Some(body.len() as u64);
        let outcome = download(
            IdmRequest {
                dest: dest.clone(),
                probe,
                connections: 1,
                rate: rate_handle(None),
                proxy: String::new(),
                expected_sha256: None,
                resume: Vec::new(),
                cancel: Arc::new(AtomicBool::new(false)),
                warn: None,
            },
            |_| {},
        )
        .await
        .unwrap();
        match outcome {
            IdmOutcome::Completed { bytes, .. } => assert_eq!(bytes, body.len() as u64),
            other => panic!("unexpected outcome: {other:?}"),
        }
        assert_eq!(std::fs::read(&dest).unwrap(), body);
        assert!(!part.exists());
        assert_eq!(
            hits.load(Ordering::Relaxed),
            2,
            "one rejected range then one clean fetch from zero"
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn persistent_range_rejection_returns_tagged_error() {
        let body: Vec<u8> = (0..(128 * 1024)).map(|index| (index % 211) as u8).collect();
        let (url, hits) = serve_416(body.clone(), true);
        let dir = std::env::temp_dir().join(format!("zylra-idm-416-fail-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let dest = dir.join("rejected.bin");
        let part = single_part_path(&dest);
        std::fs::write(&part, b"stale partial bytes").unwrap();
        let mut probe = minimal_probe(&url);
        probe.final_url = url.clone();
        probe.content_length = Some(body.len() as u64);
        let error = download(
            IdmRequest {
                dest: dest.clone(),
                probe,
                connections: 1,
                rate: rate_handle(None),
                proxy: String::new(),
                expected_sha256: None,
                resume: Vec::new(),
                cancel: Arc::new(AtomicBool::new(false)),
                warn: None,
            },
            |_| {},
        )
        .await
        .expect_err("a persistent 416 must fail");
        assert!(
            error.starts_with("download.range_rejected:"),
            "unexpected error: {error}"
        );
        assert!(!part.exists());
        assert_eq!(hits.load(Ordering::Relaxed), 2);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn segmented_download_restarts_from_zero_after_416() {
        let body: Vec<u8> = (0..(3 * 1024 * 1024))
            .map(|index| (index % 257) as u8)
            .collect();
        let nonzero = plan_segments(body.len() as u64, 4)
            .iter()
            .filter(|segment| segment.start > 0)
            .count();
        assert!(nonzero >= 1);
        let url = serve_ranges_rejecting_nonzero(body.clone(), Some(nonzero));
        let dir = std::env::temp_dir().join(format!("zylra-idm-416-seg-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let dest = dir.join("segmented.bin");
        let outcome = download(
            IdmRequest {
                dest: dest.clone(),
                probe: manual_probe(&url, body.len() as u64),
                connections: 4,
                rate: rate_handle(None),
                proxy: String::new(),
                expected_sha256: None,
                resume: Vec::new(),
                cancel: Arc::new(AtomicBool::new(false)),
                warn: None,
            },
            |_| {},
        )
        .await
        .unwrap();
        match outcome {
            IdmOutcome::Completed { bytes, resumed, .. } => {
                assert_eq!(bytes, body.len() as u64);
                assert!(!resumed);
            }
            other => panic!("unexpected outcome: {other:?}"),
        }
        assert_eq!(std::fs::read(&dest).unwrap(), body);
        assert!(!segment_store_path(&dest).exists());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn persistent_segmented_416_returns_tagged_error() {
        let body: Vec<u8> = (0..(3 * 1024 * 1024))
            .map(|index| (index % 251) as u8)
            .collect();
        let url = serve_ranges_rejecting_nonzero(body.clone(), None);
        let dir =
            std::env::temp_dir().join(format!("zylra-idm-416-segfail-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let dest = dir.join("segmented-fail.bin");
        let error = download(
            IdmRequest {
                dest: dest.clone(),
                probe: manual_probe(&url, body.len() as u64),
                connections: 4,
                rate: rate_handle(None),
                proxy: String::new(),
                expected_sha256: None,
                resume: Vec::new(),
                cancel: Arc::new(AtomicBool::new(false)),
                warn: None,
            },
            |_| {},
        )
        .await
        .expect_err("a persistent segmented 416 must fail");
        assert!(
            error.starts_with("download.range_rejected:"),
            "unexpected error: {error}"
        );
        assert!(!segment_store_path(&dest).exists());
        let _ = std::fs::remove_dir_all(dir);
    }

    fn sha256_hex(data: &[u8]) -> String {
        let mut hasher = Sha256::new();
        hasher.update(data);
        hasher
            .finalize()
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect()
    }

    fn send_body_response(
        stream: &mut std::net::TcpStream,
        data: &[u8],
        text: &str,
        truncate: Option<usize>,
        stall: Option<Duration>,
    ) {
        let total = data.len();
        let (status, start, end) = match request_range(text) {
            Some((start, end)) => {
                let start = start.min(total - 1);
                let end = end.min(total - 1);
                ("206 Partial Content", start, end)
            }
            None => ("200 OK", 0, total - 1),
        };
        let chunk = &data[start..=end];
        let mut header = format!(
            "HTTP/1.1 {status}\r\nContent-Length: {}\r\nAccept-Ranges: bytes\r\nConnection: close\r\n",
            chunk.len()
        );
        if status.starts_with("206") {
            header.push_str(&format!("Content-Range: bytes {start}-{end}/{total}\r\n"));
        }
        header.push_str("\r\n");
        if stream.write_all(header.as_bytes()).is_err() {
            return;
        }
        if let Some(stall) = stall {
            std::thread::sleep(stall);
            return;
        }
        let limit = truncate
            .map(|value| value.min(chunk.len()))
            .unwrap_or(chunk.len());
        let _ = stream.write_all(&chunk[..limit]);
    }

    #[tokio::test]
    async fn finalize_does_not_clobber_existing_destination() {
        let body: Vec<u8> = (0..(512 * 1024)).map(|index| (index % 239) as u8).collect();
        let (url, _accepts) = serve_ranges(body.clone(), 16);
        let dir = std::env::temp_dir().join(format!("zylra-idm-noclobber-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let dest = dir.join("payload.bin");
        std::fs::write(&dest, b"existing bytes must survive").unwrap();
        let probe = manual_probe(&url, body.len() as u64);
        let outcome = download(
            IdmRequest {
                dest: dest.clone(),
                probe,
                connections: 4,
                rate: rate_handle(None),
                proxy: String::new(),
                expected_sha256: None,
                resume: Vec::new(),
                cancel: Arc::new(AtomicBool::new(false)),
                warn: None,
            },
            |_| {},
        )
        .await
        .unwrap();
        let expected_path = dir.join("payload (1).bin");
        match outcome {
            IdmOutcome::Completed { path, bytes, .. } => {
                assert_eq!(path, expected_path);
                assert_eq!(bytes, body.len() as u64);
            }
            other => panic!("unexpected outcome: {other:?}"),
        }
        assert_eq!(
            std::fs::read(&dest).unwrap(),
            b"existing bytes must survive"
        );
        assert_eq!(std::fs::read(&expected_path).unwrap(), body);
        assert!(!segment_store_path(&dest).exists());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn client_read_timeout_allows_slow_drip_and_rejects_stall() {
        let drip_listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let drip_addr = drip_listener.local_addr().unwrap();
        std::thread::spawn(move || {
            if let Ok((mut stream, _)) = drip_listener.accept() {
                let _ = read_request(&mut stream);
                let header = "HTTP/1.1 200 OK\r\nContent-Length: 12\r\nConnection: close\r\n\r\n";
                if stream.write_all(header.as_bytes()).is_err() {
                    return;
                }
                for index in 0..12u8 {
                    std::thread::sleep(Duration::from_millis(40));
                    if stream.write_all(&[index]).is_err() {
                        return;
                    }
                }
            }
        });
        let stall_listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let stall_addr = stall_listener.local_addr().unwrap();
        std::thread::spawn(move || {
            if let Ok((mut stream, _)) = stall_listener.accept() {
                let _ = read_request(&mut stream);
                let header = "HTTP/1.1 200 OK\r\nContent-Length: 10\r\nConnection: close\r\n\r\n";
                let _ = stream.write_all(header.as_bytes());
                std::thread::sleep(Duration::from_millis(1500));
            }
        });

        let client =
            build_client_with_timeouts(None, Duration::from_secs(2), Duration::from_millis(250))
                .unwrap();
        let drip_response = client
            .get(format!("http://{drip_addr}/drip.bin"))
            .send()
            .await
            .unwrap();
        let drip_body = drip_response.bytes().await.unwrap();
        assert_eq!(drip_body.len(), 12);

        let started = Instant::now();
        let stalled: Result<usize, String> = async {
            let response = client
                .get(format!("http://{stall_addr}/stall.bin"))
                .send()
                .await
                .map_err(|error| error.to_string())?;
            let body = response.bytes().await.map_err(|error| error.to_string())?;
            Ok(body.len())
        }
        .await;
        let elapsed = started.elapsed();
        assert!(stalled.is_err(), "stalled body unexpectedly completed");
        assert!(
            elapsed >= Duration::from_millis(100),
            "stalled request failed too early: {elapsed:?}"
        );
        assert!(
            elapsed < Duration::from_secs(2),
            "read timeout did not bound the stalled request: {elapsed:?}"
        );
        // The production client still builds with its own longer timeouts.
        assert!(build_client().is_ok());
    }

    #[tokio::test]
    async fn overloaded_429_retry_after_is_honored_then_completes() {
        let body: Vec<u8> = (0..(3 * 1024 * 1024))
            .map(|index| (index % 251) as u8)
            .collect();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let served = Arc::new(body.clone());
        let throttle = Arc::new(AtomicU32::new(0));
        let throttle_server = throttle.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let data = served.clone();
                let throttle = throttle_server.clone();
                std::thread::spawn(move || {
                    let mut stream = stream;
                    let text = read_request(&mut stream);
                    let seen = throttle.fetch_add(1, Ordering::Relaxed);
                    if seen < 2 {
                        let header = "HTTP/1.1 429 Too Many Requests\r\nRetry-After: 1\r\nContent-Length: 0\r\nConnection: close\r\n\r\n";
                        let _ = stream.write_all(header.as_bytes());
                        return;
                    }
                    send_body_response(&mut stream, &data, &text, None, None);
                });
            }
        });
        let dir = std::env::temp_dir().join(format!("zylra-idm-429-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let dest = dir.join("throttled.bin");
        let url = format!("http://{address}/throttled.bin");
        let digest = sha256_hex(&body);
        let started = Instant::now();
        let outcome = download(
            IdmRequest {
                dest: dest.clone(),
                probe: manual_probe(&url, body.len() as u64),
                connections: 4,
                rate: rate_handle(None),
                proxy: String::new(),
                expected_sha256: Some(digest.clone()),
                resume: Vec::new(),
                cancel: Arc::new(AtomicBool::new(false)),
                warn: None,
            },
            |_| {},
        )
        .await
        .unwrap();
        let elapsed = started.elapsed();
        assert!(
            elapsed >= Duration::from_millis(800),
            "Retry-After was not honored: {elapsed:?}"
        );
        match outcome {
            IdmOutcome::Completed {
                path,
                bytes,
                sha256,
                ..
            } => {
                assert_eq!(path, dest);
                assert_eq!(bytes, body.len() as u64);
                assert_eq!(sha256.as_deref(), Some(digest.as_str()));
            }
            other => panic!("unexpected outcome: {other:?}"),
        }
        assert_eq!(std::fs::read(&dest).unwrap(), body);
        assert!(throttle.load(Ordering::Relaxed) >= 2);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn transient_reset_responses_are_retried_until_success() {
        let body: Vec<u8> = (0..(3 * 1024 * 1024))
            .map(|index| (index % 241) as u8)
            .collect();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let served = Arc::new(body.clone());
        let requests = Arc::new(AtomicU32::new(0));
        let request_counter = requests.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let data = served.clone();
                let requests = request_counter.clone();
                std::thread::spawn(move || {
                    let mut stream = stream;
                    let text = read_request(&mut stream);
                    let seen = requests.fetch_add(1, Ordering::Relaxed);
                    let truncate = if seen < 2 { Some(64 * 1024) } else { None };
                    send_body_response(&mut stream, &data, &text, truncate, None);
                });
            }
        });
        let dir = std::env::temp_dir().join(format!("zylra-idm-reset-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let dest = dir.join("reset.bin");
        let url = format!("http://{address}/reset.bin");
        let digest = sha256_hex(&body);
        let outcome = download(
            IdmRequest {
                dest: dest.clone(),
                probe: manual_probe(&url, body.len() as u64),
                connections: 4,
                rate: rate_handle(None),
                proxy: String::new(),
                expected_sha256: Some(digest.clone()),
                resume: Vec::new(),
                cancel: Arc::new(AtomicBool::new(false)),
                warn: None,
            },
            |_| {},
        )
        .await
        .unwrap();
        match outcome {
            IdmOutcome::Completed {
                path,
                bytes,
                sha256,
                ..
            } => {
                assert_eq!(path, dest);
                assert_eq!(bytes, body.len() as u64);
                assert_eq!(sha256.as_deref(), Some(digest.as_str()));
            }
            other => panic!("unexpected outcome: {other:?}"),
        }
        assert_eq!(std::fs::read(&dest).unwrap(), body);
        assert!(requests.load(Ordering::Relaxed) >= 5);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn connection_cap_throttles_workers_and_remembers_host_limit() {
        let body: Vec<u8> = (0..(12 * 1024 * 1024))
            .map(|index| (index % 251) as u8)
            .collect();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let served = Arc::new(body.clone());
        let active = Arc::new(AtomicU32::new(0));
        let peak = Arc::new(AtomicU32::new(0));
        let active_server = active.clone();
        let peak_server = peak.clone();
        let requests = Arc::new(AtomicU32::new(0));
        let request_counter = requests.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let data = served.clone();
                let active = active_server.clone();
                let peak = peak_server.clone();
                let requests = request_counter.clone();
                std::thread::spawn(move || {
                    let mut stream = stream;
                    let text = read_request(&mut stream);
                    requests.fetch_add(1, Ordering::Relaxed);
                    let now_active = active.fetch_add(1, Ordering::Relaxed) + 1;
                    peak.fetch_max(now_active, Ordering::Relaxed);
                    if now_active > 4 {
                        active.fetch_sub(1, Ordering::Relaxed);
                        // Close the excess connection without a response.
                        return;
                    }
                    std::thread::sleep(Duration::from_millis(60));
                    send_body_response(&mut stream, &data, &text, None, None);
                    std::thread::sleep(Duration::from_millis(60));
                    active.fetch_sub(1, Ordering::Relaxed);
                });
            }
        });
        let dir = std::env::temp_dir().join(format!("zylra-idm-cap-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let dest = dir.join("capped.bin");
        let url = format!("http://{address}/capped.bin");
        let digest = sha256_hex(&body);
        let outcome = download(
            IdmRequest {
                dest: dest.clone(),
                probe: manual_probe(&url, body.len() as u64),
                connections: 12,
                rate: rate_handle(None),
                proxy: String::new(),
                expected_sha256: Some(digest.clone()),
                resume: Vec::new(),
                cancel: Arc::new(AtomicBool::new(false)),
                warn: None,
            },
            |_| {},
        )
        .await
        .unwrap();
        match outcome {
            IdmOutcome::Completed {
                path,
                bytes,
                sha256,
                ..
            } => {
                assert_eq!(path, dest);
                assert_eq!(bytes, body.len() as u64);
                assert_eq!(sha256.as_deref(), Some(digest.as_str()));
            }
            other => panic!("unexpected outcome: {other:?}"),
        }
        assert_eq!(std::fs::read(&dest).unwrap(), body);
        assert!(peak.load(Ordering::Relaxed) > 4);
        assert!(requests.load(Ordering::Relaxed) > 12);
        let remembered = remembered_host_limit(&url);
        assert!(
            matches!(remembered, Some(limit) if limit <= 4),
            "expected a remembered limit <= 4, got {remembered:?}"
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn fatal_404_on_single_stream_is_not_retried() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let hits = Arc::new(AtomicU32::new(0));
        let hit_counter = hits.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let hits = hit_counter.clone();
                std::thread::spawn(move || {
                    let mut stream = stream;
                    let _ = read_request(&mut stream);
                    hits.fetch_add(1, Ordering::Relaxed);
                    let header =
                        "HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n";
                    let _ = stream.write_all(header.as_bytes());
                });
            }
        });
        let dir = std::env::temp_dir().join(format!("zylra-idm-404-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let dest = dir.join("missing.bin");
        let url = format!("http://{address}/missing.bin");
        let error = download(
            IdmRequest {
                dest: dest.clone(),
                probe: manual_probe(&url, 128 * 1024),
                connections: 1,
                rate: rate_handle(None),
                proxy: String::new(),
                expected_sha256: None,
                resume: Vec::new(),
                cancel: Arc::new(AtomicBool::new(false)),
                warn: None,
            },
            |_| {},
        )
        .await
        .expect_err("HTTP 404 must fail");
        assert!(error.contains("404"), "unexpected error: {error}");
        assert_eq!(hits.load(Ordering::Relaxed), 1, "404 must not be retried");
        assert!(!dest.exists());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn fatal_404_on_segmented_job_is_not_retried() {
        let body: Vec<u8> = (0..(3 * 1024 * 1024))
            .map(|index| (index % 239) as u8)
            .collect();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let hits = Arc::new(AtomicU32::new(0));
        let hit_counter = hits.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let hits = hit_counter.clone();
                std::thread::spawn(move || {
                    let mut stream = stream;
                    let _ = read_request(&mut stream);
                    hits.fetch_add(1, Ordering::Relaxed);
                    let header =
                        "HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n";
                    let _ = stream.write_all(header.as_bytes());
                });
            }
        });
        let dir = std::env::temp_dir().join(format!("zylra-idm-404seg-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let dest = dir.join("missing-seg.bin");
        let url = format!("http://{address}/missing-seg.bin");
        let error = download(
            IdmRequest {
                dest: dest.clone(),
                probe: manual_probe(&url, body.len() as u64),
                connections: 2,
                rate: rate_handle(None),
                proxy: String::new(),
                expected_sha256: None,
                resume: Vec::new(),
                cancel: Arc::new(AtomicBool::new(false)),
                warn: None,
            },
            |_| {},
        )
        .await
        .expect_err("HTTP 404 must fail");
        assert!(error.contains("404"), "unexpected error: {error}");
        let seen = hits.load(Ordering::Relaxed);
        assert!(seen >= 1 && seen <= 2, "segmented 404 was retried: {seen}");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn backoff_jitter_stays_within_cap() {
        let cap = Duration::from_secs(30);
        assert_eq!(backoff_hi(0, 1000, cap), Duration::from_millis(1000));
        assert_eq!(backoff_hi(1, 1000, cap), Duration::from_millis(2000));
        assert_eq!(backoff_hi(3, 1000, cap), Duration::from_millis(8000));
        assert_eq!(backoff_hi(10, 1000, cap), cap);
        assert_eq!(backoff_hi(0, 400, cap), Duration::from_millis(400));
        assert_eq!(backoff_hi(1, 400, cap), Duration::from_millis(800));
        let hi = backoff_hi(2, 400, cap);
        for seed in 0..512u64 {
            let delay = full_jitter(hi, seed);
            assert!(delay <= hi, "jitter {delay:?} exceeded {hi:?}");
        }
        assert_eq!(full_jitter(Duration::ZERO, 99), Duration::ZERO);
        assert_eq!(full_jitter(hi, 42), full_jitter(hi, 42));
        let varied = (0..32u64)
            .map(|seed| full_jitter(hi, seed))
            .collect::<std::collections::HashSet<_>>();
        assert!(varied.len() > 1, "jitter did not vary across seeds");
        for attempt in 0..8u32 {
            assert!(jittered_backoff(attempt, 1000, cap) <= cap);
        }
    }
}
