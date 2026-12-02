//! IDM-style multi-segment download engine.
//!
//! The engine probes a direct HTTP(S) URL, splits the payload into range chunks,
//! downloads the chunks over parallel connections (dynamic work distribution),
//! persists per-segment progress, supports resumable part files, an instant
//! token-bucket style rate limit and optional SHA-256 verification.

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use futures_util::StreamExt;
use reqwest::header::{
    ACCEPT_RANGES, CONTENT_DISPOSITION, CONTENT_LENGTH, CONTENT_RANGE, CONTENT_TYPE, ETAG,
    LAST_MODIFIED, RANGE,
};
use reqwest::{Client, StatusCode};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tokio::io::AsyncWriteExt;
use tokio::sync::Mutex;

use crate::models::{DownloadTelemetry, SegmentRecord, SegmentTelemetry};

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
    pub expected_sha256: Option<String>,
    pub resume: Vec<SegmentRecord>,
    pub cancel: Arc<AtomicBool>,
}

/// An atomic bytes-per-second limit shared with the engine. `0` means unlimited.
pub type RateHandle = Arc<AtomicU64>;

#[allow(dead_code)]
pub fn rate_handle(rate_bps: Option<u64>) -> RateHandle {
    Arc::new(AtomicU64::new(rate_bps.unwrap_or(0)))
}

pub fn build_client() -> Result<Client, String> {
    Client::builder()
        .connect_timeout(Duration::from_secs(30))
        .timeout(Duration::from_secs(60 * 30))
        .user_agent(concat!("Zylra/", env!("CARGO_PKG_VERSION")))
        .redirect(reqwest::redirect::Policy::limited(10))
        .build()
        .map_err(|error| format!("cannot build HTTP client: {error}"))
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
    let bytes = raw.as_bytes();
    let mut output: Vec<u8> = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%' && index + 2 < bytes.len() {
            let hex = &raw[index + 1..index + 3];
            if let Ok(value) = u8::from_str_radix(hex, 16) {
                output.push(value);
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

pub async fn probe_direct_url(client: &Client, url: &str) -> Result<ProbeResult, String> {
    let parsed = url::Url::parse(url).map_err(|_| "download URL is not valid".to_string())?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return Err("download URL must use HTTP or HTTPS".to_string());
    }

    let mut content_length: Option<u64> = None;
    let mut accepts_ranges = false;
    let mut etag = String::new();
    let mut last_modified = String::new();
    let mut content_type = String::new();
    let mut disposition = String::new();
    let mut final_url = url.to_string();
    let mut requires_https = parsed.scheme() == "https";

    if let Ok(response) = client.head(url).send().await {
        if response.status().is_success() {
            final_url = response.url().to_string();
            requires_https = response.url().scheme() == "https" || parsed.scheme() == "https";
            content_length = header_value(&response, CONTENT_LENGTH)
                .parse::<u64>()
                .ok()
                .filter(|value| *value > 0);
            accepts_ranges = header_value(&response, ACCEPT_RANGES)
                .to_ascii_lowercase()
                .contains("bytes");
            etag = header_value(&response, ETAG);
            last_modified = header_value(&response, LAST_MODIFIED);
            content_type = header_value(&response, CONTENT_TYPE);
            disposition = header_value(&response, CONTENT_DISPOSITION);
        }
    }

    if content_length.is_none() || !accepts_ranges {
        let response = client
            .get(url)
            .header(RANGE, "bytes=0-0")
            .send()
            .await
            .map_err(|error| format!("URL probe failed: {error}"))?;
        let status = response.status();
        if !status.is_success() {
            return Err(format!("URL probe failed with HTTP status {status}"));
        }
        final_url = response.url().to_string();
        requires_https = response.url().scheme() == "https" || parsed.scheme() == "https";
        if content_type.is_empty() {
            content_type = header_value(&response, CONTENT_TYPE);
        }
        if etag.is_empty() {
            etag = header_value(&response, ETAG);
        }
        if last_modified.is_empty() {
            last_modified = header_value(&response, LAST_MODIFIED);
        }
        if disposition.is_empty() {
            disposition = header_value(&response, CONTENT_DISPOSITION);
        }
        if status == StatusCode::PARTIAL_CONTENT {
            accepts_ranges = true;
            content_length =
                parse_total_from_content_range(&header_value(&response, CONTENT_RANGE));
        } else {
            content_length = header_value(&response, CONTENT_LENGTH)
                .parse::<u64>()
                .ok()
                .filter(|value| *value > 0);
            accepts_ranges = header_value(&response, ACCEPT_RANGES)
                .to_ascii_lowercase()
                .contains("bytes");
        }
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

pub async fn cleanup_segment_parts(dest: &Path, segments: &[SegmentRecord]) {
    for segment in segments {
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
}

impl RateLimiter {
    pub fn new(rate: RateHandle) -> Self {
        Self { rate }
    }

    /// Simple average-rate throttle: sleeps for the time the chunk would take at
    /// the currently configured rate. Rate changes apply immediately.
    pub async fn consume(&self, bytes: u64) {
        let rate = self.rate.load(Ordering::Relaxed);
        if rate == 0 || bytes == 0 {
            return;
        }
        let seconds = bytes as f64 / rate as f64;
        if seconds > 0.0 {
            tokio::time::sleep(Duration::from_secs_f64(seconds.min(30.0))).await;
        }
    }
}

struct LiveSegment {
    index: u32,
    start: u64,
    end: u64,
    downloaded: AtomicU64,
    active: AtomicBool,
}

impl LiveSegment {
    fn record(&self) -> SegmentRecord {
        SegmentRecord {
            index: self.index,
            start: self.start,
            end: self.end,
            downloaded: self.downloaded.load(Ordering::Relaxed),
        }
    }

    fn telemetry(&self) -> SegmentTelemetry {
        SegmentTelemetry {
            index: self.index,
            start: self.start,
            end: self.end,
            downloaded: self.downloaded.load(Ordering::Relaxed),
            active: self.active.load(Ordering::Relaxed),
        }
    }

    fn length(&self) -> u64 {
        if self.end >= self.start {
            self.end - self.start + 1
        } else {
            0
        }
    }
}

struct Shared {
    total: AtomicU64,
    downloaded: AtomicU64,
    active: AtomicU64,
    segments: Vec<LiveSegment>,
    cancel: Arc<AtomicBool>,
    done: AtomicBool,
}

impl Shared {
    fn records(&self) -> Vec<SegmentRecord> {
        self.segments.iter().map(LiveSegment::record).collect()
    }

    fn telemetry(&self) -> Vec<SegmentTelemetry> {
        self.segments.iter().map(LiveSegment::telemetry).collect()
    }
}

enum ChunkError {
    Cancelled,
    RangeUnsupported,
    Message(String),
}

struct ActiveGuard<'a> {
    shared: &'a Shared,
    segment: &'a LiveSegment,
}

impl<'a> ActiveGuard<'a> {
    fn new(shared: &'a Shared, segment: &'a LiveSegment) -> Self {
        shared.active.fetch_add(1, Ordering::Relaxed);
        segment.active.store(true, Ordering::Relaxed);
        Self { shared, segment }
    }
}

impl Drop for ActiveGuard<'_> {
    fn drop(&mut self) {
        self.shared.active.fetch_sub(1, Ordering::Relaxed);
        self.segment.active.store(false, Ordering::Relaxed);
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
    dest: &Path,
    shared: &Shared,
    index: usize,
    rate: &RateLimiter,
) -> Result<(), ChunkError> {
    let segment = &shared.segments[index];
    let length = segment.length();
    if length == 0 {
        return Ok(());
    }
    let part = segmented_part_path(dest, segment.index);
    let existing = part_size(&part).await.min(length);
    if existing >= length {
        segment.downloaded.store(length, Ordering::Relaxed);
        return Ok(());
    }
    if shared.cancel.load(Ordering::Relaxed) {
        return Err(ChunkError::Cancelled);
    }

    let start = segment.start + existing;
    let response = client
        .get(url)
        .header(RANGE, format!("bytes={start}-{}", segment.end))
        .send()
        .await
        .map_err(|error| ChunkError::Message(format!("segment request failed: {error}")))?;

    let status = response.status();
    if status == StatusCode::RANGE_NOT_SATISFIABLE {
        if existing >= length {
            return Ok(());
        }
        return Err(ChunkError::Message(
            "server rejected a segment range".to_string(),
        ));
    }
    if status == StatusCode::OK {
        return Err(ChunkError::RangeUnsupported);
    }
    if !status.is_success() {
        return Err(ChunkError::Message(format!(
            "segment failed with HTTP status {status}"
        )));
    }

    let guard = ActiveGuard::new(shared, segment);
    let mut file = tokio::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&part)
        .await
        .map_err(|error| ChunkError::Message(format!("cannot open segment file: {error}")))?;
    segment.downloaded.store(existing, Ordering::Relaxed);

    let mut stream = response.bytes_stream();
    while let Some(item) = stream.next().await {
        if shared.cancel.load(Ordering::Relaxed) {
            let _ = file.flush().await;
            drop(guard);
            return Err(ChunkError::Cancelled);
        }
        let bytes =
            item.map_err(|error| ChunkError::Message(format!("segment stream failed: {error}")))?;
        if bytes.is_empty() {
            continue;
        }
        let written = bytes.len() as u64;
        file.write_all(&bytes)
            .await
            .map_err(|error| ChunkError::Message(format!("cannot write segment: {error}")))?;
        segment.downloaded.fetch_add(written, Ordering::Relaxed);
        shared.downloaded.fetch_add(written, Ordering::Relaxed);
        rate.consume(written).await;
    }
    file.flush()
        .await
        .map_err(|error| ChunkError::Message(format!("cannot flush segment: {error}")))?;
    drop(guard);

    let final_size = part_size(&part).await;
    if final_size < length {
        return Err(ChunkError::Message(format!(
            "segment {} ended early ({final_size}/{length} bytes)",
            segment.index
        )));
    }
    Ok(())
}

fn sha256_file(path: &Path) -> Result<String, String> {
    use std::io::Read;
    let mut file = std::fs::File::open(path)
        .map_err(|error| format!("cannot open file for hashing: {error}"))?;
    let mut hasher = Sha256::new();
    let mut buffer = [0_u8; 64 * 1024];
    loop {
        let read = file
            .read(&mut buffer)
            .map_err(|error| format!("cannot read file for hashing: {error}"))?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
    }
    let digest = hasher.finalize();
    let mut text = String::with_capacity(digest.len() * 2);
    for byte in digest {
        text.push_str(&format!("{byte:02x}"));
    }
    Ok(text)
}

async fn finalize(
    dest: &Path,
    part: &Path,
    expected_sha256: Option<&str>,
) -> Result<(u64, Option<String>), String> {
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

    if tokio::fs::metadata(dest).await.is_ok() {
        tokio::fs::remove_file(dest)
            .await
            .map_err(|error| format!("cannot replace existing destination: {error}"))?;
    }
    tokio::fs::rename(part, dest)
        .await
        .map_err(|error| format!("cannot move download into place: {error}"))?;
    Ok((size, digest))
}

async fn single_stream(
    client: Client,
    req: IdmRequest,
    progress: Arc<dyn Fn(IdmProgress) + Send + Sync>,
) -> Result<IdmOutcome, String> {
    let dest = req.dest.clone();
    let part = single_part_path(&dest);
    let rate = RateLimiter::new(req.rate.clone());
    let mut existing = part_size(&part).await;
    let known_total = req.probe.content_length.unwrap_or(0);
    if known_total > 0 && existing > known_total {
        let _ = tokio::fs::remove_file(&part).await;
        existing = 0;
    }

    let mut request = client.get(&req.probe.final_url);
    if existing > 0 {
        request = request.header(RANGE, format!("bytes={existing}-"));
    }
    let response = request
        .send()
        .await
        .map_err(|error| format!("download request failed: {error}"))?;
    let status = response.status();
    if !status.is_success() {
        return Err(format!("download failed with HTTP status {status}"));
    }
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

    let mut file = tokio::fs::OpenOptions::new()
        .create(true)
        .append(resumed)
        .truncate(!resumed)
        .open(&part)
        .await
        .map_err(|error| format!("cannot open partial file: {error}"))?;

    let segment = LiveSegment {
        index: 0,
        start: 0,
        end: total.saturating_sub(1),
        downloaded: AtomicU64::new(downloaded),
        active: AtomicBool::new(true),
    };
    let shared = Shared {
        total: AtomicU64::new(total),
        downloaded: AtomicU64::new(downloaded),
        active: AtomicU64::new(1),
        segments: vec![segment],
        cancel: req.cancel.clone(),
        done: AtomicBool::new(false),
    };
    let shared_arc = Arc::new(shared);
    let reporter = spawn_reporter(shared_arc.clone(), progress);

    let mut stream = response.bytes_stream();
    let mut paused = false;
    while let Some(item) = stream.next().await {
        if req.cancel.load(Ordering::Relaxed) {
            paused = true;
            break;
        }
        let bytes =
            item.map_err(|error| format!("download stream failed, partial file kept: {error}"))?;
        if bytes.is_empty() {
            continue;
        }
        let written = bytes.len() as u64;
        file.write_all(&bytes)
            .await
            .map_err(|error| format!("download interrupted, partial file kept: {error}"))?;
        downloaded += written;
        shared_arc.downloaded.store(downloaded, Ordering::Relaxed);
        shared_arc.segments[0]
            .downloaded
            .store(downloaded, Ordering::Relaxed);
        rate.consume(written).await;
    }
    file.flush()
        .await
        .map_err(|error| format!("cannot flush partial file: {error}"))?;
    drop(file);

    shared_arc.done.store(true, Ordering::Relaxed);
    let _ = reporter.await;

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
        return Err(format!(
            "download ended early ({downloaded}/{total} bytes); partial file kept"
        ));
    }

    let (bytes, sha) = finalize(&dest, &part, req.expected_sha256.as_deref()).await?;
    Ok(IdmOutcome::Completed {
        bytes,
        sha256: sha,
        resumed,
    })
}

fn spawn_reporter(
    shared: Arc<Shared>,
    progress: Arc<dyn Fn(IdmProgress) + Send + Sync>,
) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        let mut last_bytes = shared.downloaded.load(Ordering::Relaxed);
        let mut last_at = Instant::now();
        loop {
            tokio::time::sleep(Duration::from_millis(250)).await;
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
    let client = build_client()?;
    let total = req.probe.content_length.unwrap_or(0);

    if !req.probe.accepts_ranges || total == 0 || req.connections <= 1 {
        return single_stream(client, req, progress).await;
    }

    // Resume only when the stored plan still matches the remote size.
    let mut segments: Vec<PlannedSegment> = req
        .resume
        .iter()
        .map(|record| PlannedSegment {
            index: record.index,
            start: record.start,
            end: record.end,
        })
        .collect();
    let resume_valid = !segments.is_empty()
        && segments
            .iter()
            .map(|segment| segment.end.saturating_sub(segment.start) + 1)
            .sum::<u64>()
            == total;
    if !resume_valid {
        segments = plan_segments(total, req.connections);
    }

    // Determine per-segment resume offsets from the part files themselves.
    let mut initial_downloaded = 0_u64;
    let mut live: Vec<LiveSegment> = Vec::with_capacity(segments.len());
    for segment in &segments {
        let length = segment.end.saturating_sub(segment.start) + 1;
        let part = segmented_part_path(&req.dest, segment.index);
        let mut existing = part_size(&part).await.min(length);
        if existing >= length {
            existing = length;
        }
        initial_downloaded += existing;
        live.push(LiveSegment {
            index: segment.index,
            start: segment.start,
            end: segment.end,
            downloaded: AtomicU64::new(existing),
            active: AtomicBool::new(false),
        });
    }

    let shared = Arc::new(Shared {
        total: AtomicU64::new(total),
        downloaded: AtomicU64::new(initial_downloaded),
        active: AtomicU64::new(0),
        segments: live,
        cancel: req.cancel.clone(),
        done: AtomicBool::new(false),
    });
    let reporter = spawn_reporter(shared.clone(), progress);

    let queue = Arc::new(Mutex::new(VecDeque::from_iter(0..shared.segments.len())));
    let mut handles = Vec::new();
    let worker_count = (req.connections as usize).max(2).min(shared.segments.len());
    let rate = RateLimiter::new(req.rate.clone());
    for _ in 0..worker_count {
        let client = client.clone();
        let url = req.probe.final_url.clone();
        let dest = req.dest.clone();
        let shared = shared.clone();
        let queue = queue.clone();
        let rate = rate.clone();
        handles.push(tokio::spawn(async move {
            loop {
                let index = { queue.lock().await.pop_front() };
                let Some(index) = index else {
                    break;
                };
                if shared.cancel.load(Ordering::Relaxed) {
                    break;
                }
                match download_chunk(&client, &url, &dest, &shared, index, &rate).await {
                    Ok(()) => continue,
                    Err(error) => return Err(error),
                }
            }
            Ok(())
        }));
    }

    let mut first_error: Option<ChunkError> = None;
    for handle in handles {
        match handle.await {
            Ok(Ok(())) => {}
            Ok(Err(error)) => {
                if first_error.is_none() {
                    first_error = Some(error);
                }
            }
            Err(error) => {
                if first_error.is_none() {
                    first_error = Some(ChunkError::Message(format!(
                        "segment worker panicked: {error}"
                    )));
                }
            }
        }
    }

    shared.done.store(true, Ordering::Relaxed);
    let _ = reporter.await;

    let cancelled = shared.cancel.load(Ordering::Relaxed);

    if let Some(error) = first_error {
        if cancelled {
            return Ok(IdmOutcome::Paused {
                segments: shared.records(),
            });
        }
        match error {
            ChunkError::Cancelled => {
                return Ok(IdmOutcome::Paused {
                    segments: shared.records(),
                })
            }
            ChunkError::RangeUnsupported => {
                cleanup_segment_parts(&req.dest, &shared.records()).await;
                return single_stream(client, req, Arc::new(|_| {})).await;
            }
            ChunkError::Message(message) => return Err(message),
        }
    }

    if cancelled {
        return Ok(IdmOutcome::Paused {
            segments: shared.records(),
        });
    }

    // Every segment file must be complete before concatenation.
    for segment in &shared.segments {
        let length = segment.length();
        let part = segmented_part_path(&req.dest, segment.index);
        let size = part_size(&part).await;
        if size < length {
            return Err(format!(
                "segment {} is incomplete ({size}/{length} bytes)",
                segment.index
            ));
        }
    }

    let combined = single_part_path(&req.dest);
    let mut output = tokio::fs::File::create(&combined)
        .await
        .map_err(|error| format!("cannot create combined file: {error}"))?;
    for segment in &shared.segments {
        let part = segmented_part_path(&req.dest, segment.index);
        let mut input = tokio::fs::File::open(&part)
            .await
            .map_err(|error| format!("cannot open segment for merge: {error}"))?;
        tokio::io::copy(&mut input, &mut output)
            .await
            .map_err(|error| format!("cannot merge segments: {error}"))?;
    }
    output
        .flush()
        .await
        .map_err(|error| format!("cannot flush combined file: {error}"))?;
    drop(output);

    cleanup_segment_parts(&req.dest, &shared.records()).await;

    let (bytes, sha) = finalize(&req.dest, &combined, req.expected_sha256.as_deref()).await?;
    Ok(IdmOutcome::Completed {
        bytes,
        sha256: sha,
        resumed: initial_downloaded > 0,
    })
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
                expected_sha256: Some(digest.clone()),
                resume: Vec::new(),
                cancel: Arc::new(AtomicBool::new(false)),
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
        let _ = std::fs::remove_dir_all(dir);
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
        let cancel = Arc::new(AtomicBool::new(true));
        let outcome = download(
            IdmRequest {
                dest: dest.clone(),
                probe,
                connections: 4,
                rate: rate_handle(None),
                expected_sha256: None,
                resume: Vec::new(),
                cancel,
            },
            |_| {},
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
}
