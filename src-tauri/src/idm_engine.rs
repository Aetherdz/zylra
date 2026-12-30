//! IDM-style multi-segment download engine.
//!
//! The engine probes a direct HTTP(S) URL, splits the payload into range chunks,
//! downloads the chunks over parallel connections (dynamic work distribution),
//! persists per-segment progress, supports resumable part files, an instant
//! token-bucket style rate limit and optional SHA-256 verification.

use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex as StdMutex, OnceLock};
use std::time::{Duration, Instant};

use futures_util::StreamExt;
use reqwest::header::{
    CONTENT_DISPOSITION, CONTENT_LENGTH, CONTENT_RANGE, CONTENT_TYPE, COOKIE, ETAG, LAST_MODIFIED,
    RANGE, REFERER, USER_AGENT,
};
use reqwest::{Client, StatusCode};
use serde::{Deserialize, Serialize};
#[cfg(test)]
use sha2::{Digest, Sha256};
use tokio::sync::{mpsc, Mutex, Notify, OwnedSemaphorePermit, Semaphore};

use crate::checksum::{self, ExpectedChecksum};
use crate::errors;
use crate::models::{SegmentRecord, SegmentTelemetry};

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

/// An already-open response from the initial `Range: bytes=0-` probe. The
/// transfer consumes this stream as its first segment (or single stream)
/// instead of opening a second connection and re-fetching byte zero.
pub struct OpeningResponse {
    pub response: reqwest::Response,
    pub ranged: bool,
    pub total: u64,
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
        /// Verified digest when the request carried an expected checksum.
        checksum: Option<String>,
        resumed: bool,
    },
    Paused {
        segments: Vec<SegmentRecord>,
    },
}

/// Receives non-fatal engine warnings by code (for example `resume.unverified`).
pub type WarnHandle = Arc<dyn Fn(&str) + Send + Sync>;

pub struct IdmRequest {
    pub dest: PathBuf,
    pub probe: ProbeResult,
    pub connections: u32,
    pub rate: RateHandle,
    pub proxy: String,
    pub expected_checksum: Option<ExpectedChecksum>,
    pub resume: Vec<SegmentRecord>,
    pub cancel: Arc<AtomicBool>,
    pub warn: Option<WarnHandle>,
    /// Browser-captured request context, kept memory-only. Never logged.
    pub context: Option<crate::models::RequestContext>,
}

/// A bytes-per-second budget with a pacing clock shared by every connection
/// and job that uses the same handle. `0` means unlimited.
///
/// A child budget carries a per-download cap and also draws from its parent's
/// clock, so a per-row limit can never escape the global budget.
#[derive(Debug)]
pub struct RateLimit {
    limit: AtomicU64,
    clock: StdMutex<Instant>,
    parent: Option<Arc<RateLimit>>,
}

/// A shared handle to a rate budget. `0` means unlimited.
pub type RateHandle = Arc<RateLimit>;

/// How often an interruptible wait re-checks pause/abort flags and live rate
/// changes. Small enough that pausing or changing the limit feels immediate.
const CANCEL_POLL_INTERVAL: Duration = Duration::from_millis(25);

fn wait_interrupted(cancel: Option<&AtomicBool>, abort: Option<&AtomicBool>) -> bool {
    cancel.is_some_and(|flag| flag.load(Ordering::Relaxed))
        || abort.is_some_and(|flag| flag.load(Ordering::Relaxed))
}

fn duration_for_bytes(bytes: u64, rate: u64) -> Duration {
    let seconds = bytes / rate;
    let remainder = bytes % rate;
    let nanos = ((remainder as u128 * 1_000_000_000) / rate as u128) as u32;
    Duration::new(seconds, nanos)
}

fn scale_duration(duration: Duration, old_rate: u64, new_rate: u64) -> Duration {
    if old_rate == 0 || new_rate == 0 {
        return Duration::ZERO;
    }
    let seconds = duration.as_secs_f64() * (old_rate as f64) / (new_rate as f64);
    Duration::try_from_secs_f64(seconds).unwrap_or(Duration::MAX)
}

struct RateSlot<'a> {
    node: &'a RateLimit,
    deadline: Instant,
    rate: u64,
}

impl RateLimit {
    fn new(limit_bps: u64) -> Self {
        Self {
            limit: AtomicU64::new(limit_bps),
            clock: StdMutex::new(Instant::now()),
            parent: None,
        }
    }

    fn child(parent: &RateHandle, cap_bps: u64) -> Self {
        Self {
            limit: AtomicU64::new(cap_bps),
            clock: StdMutex::new(Instant::now()),
            parent: Some(parent.clone()),
        }
    }

    /// Effective bytes-per-second limit, where zero on either side means
    /// unlimited and the stricter of the two budgets wins.
    pub fn load(&self, ordering: Ordering) -> u64 {
        let own = self.limit.load(ordering);
        match &self.parent {
            None => own,
            Some(parent) => {
                let inherited = parent.load(ordering);
                if own == 0 {
                    inherited
                } else if inherited == 0 {
                    own
                } else {
                    own.min(inherited)
                }
            }
        }
    }

    pub fn store(&self, value: u64, ordering: Ordering) {
        let mut clock = self
            .clock
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let previous = self.limit.swap(value, ordering);
        if previous == value {
            return;
        }
        // Rescale the backlog clock with the rate change so waiters (and the
        // next reservations) do not keep the old, much longer delay.
        let now = Instant::now();
        if *clock > now {
            if previous == 0 || value == 0 {
                *clock = now;
            } else {
                let remaining = *clock - now;
                *clock = now + scale_duration(remaining, previous, value);
            }
        }
    }

    #[allow(dead_code)]
    async fn reserve(&self, bytes: u64) -> Option<Instant> {
        self.reserve_with_rate(bytes).await.map(|(slot, _)| slot)
    }

    async fn reserve_with_rate(&self, bytes: u64) -> Option<(Instant, u64)> {
        let mut clock = self
            .clock
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let rate = self.limit.load(Ordering::Relaxed);
        if rate == 0 {
            return None;
        }
        let duration = duration_for_bytes(bytes, rate);
        let now = Instant::now();
        let base = if *clock > now { *clock } else { now };
        let next = base + duration;
        *clock = next;
        Some((next, rate))
    }

    /// Reserves a pacing slot for `bytes` on this budget and every parent
    /// budget, then waits until the latest reserved slot has elapsed.
    pub async fn consume(&self, bytes: u64) {
        let _ = self.consume_interruptible(bytes, None, None).await;
    }

    /// Like [`consume`](Self::consume), but returns `false` promptly when the
    /// wait is interrupted by pause (`cancel`) or `abort`, and adapts the
    /// remaining wait when the live limit changes while waiting.
    pub async fn consume_interruptible(
        &self,
        bytes: u64,
        cancel: Option<&AtomicBool>,
        abort: Option<&AtomicBool>,
    ) -> bool {
        if bytes == 0 {
            return true;
        }
        if wait_interrupted(cancel, abort) {
            return false;
        }
        let mut slots: Vec<RateSlot<'_>> = Vec::new();
        let mut node = self;
        loop {
            if let Some((deadline, rate)) = node.reserve_with_rate(bytes).await {
                slots.push(RateSlot {
                    node,
                    deadline,
                    rate,
                });
            }
            match &node.parent {
                Some(parent) => node = parent.as_ref(),
                None => break,
            }
        }
        if slots.is_empty() {
            return true;
        }
        loop {
            if wait_interrupted(cancel, abort) {
                return false;
            }
            let now = Instant::now();
            let mut wake_at: Option<Instant> = None;
            for slot in &mut slots {
                let current = slot.node.limit.load(Ordering::Relaxed);
                if current == 0 {
                    slot.deadline = now;
                    slot.rate = 0;
                    continue;
                }
                if current != slot.rate {
                    if slot.rate == 0 {
                        slot.deadline = now + duration_for_bytes(bytes, current);
                    } else if slot.deadline > now {
                        let remaining = slot.deadline - now;
                        slot.deadline = now + scale_duration(remaining, slot.rate, current);
                    } else {
                        slot.deadline = now;
                    }
                    slot.rate = current;
                }
                if slot.deadline > now {
                    wake_at = Some(wake_at.map_or(slot.deadline, |current_wake| {
                        current_wake.max(slot.deadline)
                    }));
                }
            }
            let Some(wake_at) = wake_at else {
                return true;
            };
            let remaining = wake_at - now;
            tokio::time::sleep(remaining.min(CANCEL_POLL_INTERVAL)).await;
        }
    }
}

pub fn rate_handle(rate_bps: Option<u64>) -> RateHandle {
    Arc::new(RateLimit::new(rate_bps.unwrap_or(0)))
}

/// Creates a per-download cap that still shares and enforces the parent
/// budget. The parent handle is never mutated.
pub fn capped_rate_handle(parent: &RateHandle, cap_bps: u64) -> RateHandle {
    Arc::new(RateLimit::child(parent, cap_bps))
}

#[allow(dead_code)]
pub fn build_client() -> Result<Client, String> {
    build_client_with_proxy(None)
}

/// Keeps at most as many idle sockets per host as the download actually opens.
fn idle_pool_budget(connections: u32) -> usize {
    (connections as usize).clamp(1, crate::validate::MAX_CONNECTIONS as usize)
}

fn client_cache_key(
    proxy: Option<&str>,
    connect: Duration,
    read: Duration,
    idle_per_host: usize,
) -> String {
    format!(
        "{}|{}|{}|{}",
        proxy.map(str::trim).unwrap_or(""),
        connect.as_millis(),
        read.as_millis(),
        idle_per_host
    )
}

/// Builds a client, routing every request through `proxy` when it is not empty.
/// Supported schemes are `http`, `https`, `socks5` and `socks5h`.
pub fn build_client_with_proxy(proxy: Option<&str>) -> Result<Client, String> {
    build_client_with_timeouts(proxy, Duration::from_secs(10), Duration::from_secs(30))
}

/// Client for a segmented download with `connections` workers: the idle pool is
/// sized to the worker count instead of a fixed 32 sockets per host.
pub fn build_download_client(proxy: Option<&str>, connections: u32) -> Result<Client, String> {
    build_pooled_client(
        proxy,
        Duration::from_secs(10),
        Duration::from_secs(30),
        idle_pool_budget(connections),
    )
}

/// Builds a client with an explicit connect/read timeout pair. Callers that
/// test timeout handling get their own pooled client instead of mixing with
/// the production defaults.
pub fn build_client_with_timeouts(
    proxy: Option<&str>,
    connect: Duration,
    read: Duration,
) -> Result<Client, String> {
    build_pooled_client(proxy, connect, read, 1)
}

fn build_pooled_client(
    proxy: Option<&str>,
    connect: Duration,
    read: Duration,
    idle_per_host: usize,
) -> Result<Client, String> {
    let key = client_cache_key(proxy, connect, read, idle_per_host);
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
        .pool_max_idle_per_host(idle_per_host)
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
        if guard.len() >= 16 {
            guard.clear();
        }
        guard.insert(key, client.clone());
    }
    Ok(client)
}

/// Builds a dedicated, NON-pooled client for captured browser contexts.
/// No cookie, Referer or UA is installed as a default header: every request
/// must go through [`apply_request_context`] so headers are attached only when
/// the target origin matches the URL the context was captured for. A
/// cross-origin redirect still strips Cookie and Authorization in reqwest.
pub fn build_context_client(
    proxy: Option<&str>,
    context: &crate::models::RequestContext,
    connections: u32,
) -> Result<Client, String> {
    let fields = [
        ("referrer", context.referrer.as_str()),
        ("user agent", context.user_agent.as_str()),
        ("cookie", context.cookie.as_str()),
    ];
    for (name, value) in fields {
        if value
            .chars()
            .any(|ch| ch == '\r' || ch == '\n' || ch == '\0' || ch.is_control())
        {
            return Err(format!("captured {name} contains control characters"));
        }
    }
    let mut builder = Client::builder()
        .connect_timeout(Duration::from_secs(10))
        .read_timeout(Duration::from_secs(30))
        .user_agent(concat!("Zylra/", env!("CARGO_PKG_VERSION")))
        .pool_max_idle_per_host(idle_pool_budget(connections))
        .pool_idle_timeout(Duration::from_secs(90))
        .tcp_nodelay(true)
        .redirect(reqwest::redirect::Policy::limited(10));
    if let Some(raw) = proxy.map(str::trim).filter(|value| !value.is_empty()) {
        let parsed = reqwest::Proxy::all(raw)
            .map_err(|error| format!("proxy configuration is not valid: {error}"))?;
        builder = builder.proxy(parsed);
    }
    builder
        .build()
        .map_err(|error| format!("cannot build HTTP client: {error}"))
}

fn origin_of(url: &str) -> Option<String> {
    let parsed = url::Url::parse(url).ok()?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return None;
    }
    Some(parsed.origin().ascii_serialization())
}

/// True when both URLs are HTTP(S) and share scheme, host and effective port.
pub(crate) fn same_origin(left: &str, right: &str) -> bool {
    match (origin_of(left), origin_of(right)) {
        (Some(left), Some(right)) => left == right,
        _ => false,
    }
}

/// Attaches captured Referer/User-Agent/Cookie only when `url` is on the same
/// origin as the captured URL. Mirrors, replacement links and cross-domain
/// redirect targets on another origin therefore never receive the cookies.
pub(crate) fn apply_request_context(
    builder: reqwest::RequestBuilder,
    context: Option<&crate::models::RequestContext>,
    url: &str,
) -> reqwest::RequestBuilder {
    let Some(context) = context else {
        return builder;
    };
    if !same_origin(&context.captured_url, url) {
        return builder;
    }
    let mut builder = builder;
    for (name, value) in [
        (REFERER, context.referrer.trim()),
        (USER_AGENT, context.user_agent.trim()),
        (COOKIE, context.cookie.trim()),
    ] {
        if value.is_empty() {
            continue;
        }
        if let Ok(parsed) = reqwest::header::HeaderValue::from_str(value) {
            builder = builder.header(name, parsed);
        }
    }
    builder
}

/// True for HTML document MIME types, which must never be saved as a file.
pub fn is_html_content_type(content_type: &str) -> bool {
    let mime = content_type.trim().to_ascii_lowercase();
    let mime = mime.split(';').next().unwrap_or("").trim();
    mime == "text/html" || mime == "application/xhtml+xml"
}

fn html_page_error() -> String {
    errors::raise(
        "download.html_page",
        "the server returned an HTML page instead of a file",
    )
}

fn header_value(response: &reqwest::Response, name: reqwest::header::HeaderName) -> String {
    response
        .headers()
        .get(name)
        .map(|value| String::from_utf8_lossy(value.as_bytes()).into_owned())
        .unwrap_or_default()
        .trim()
        .to_string()
}

fn parse_total_from_content_range(value: &str) -> Option<u64> {
    value.rsplit('/').next()?.trim().parse::<u64>().ok()
}

pub(crate) fn percent_decode(raw: &str) -> String {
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

/// Splits a header parameter list on `;` while leaving quoted text intact.
fn split_disposition_params(value: &str) -> Vec<String> {
    let mut params: Vec<String> = Vec::new();
    let mut current = String::new();
    let mut in_quotes = false;
    let mut escaped = false;
    for ch in value.chars() {
        if escaped {
            current.push(ch);
            escaped = false;
            continue;
        }
        if ch == '\\' && in_quotes {
            current.push(ch);
            escaped = true;
            continue;
        }
        if ch == '"' {
            in_quotes = !in_quotes;
            current.push(ch);
            continue;
        }
        if ch == ';' && !in_quotes {
            params.push(std::mem::take(&mut current));
            continue;
        }
        current.push(ch);
    }
    params.push(current);
    params
}

/// Unwraps a possibly quoted parameter value and resolves `\\` / `\"`.
fn unquote_disposition_value(raw: &str) -> String {
    let trimmed = raw.trim();
    let Some(stripped) = trimmed.strip_prefix('"') else {
        return trimmed.trim_matches('"').to_string();
    };
    let mut output = String::with_capacity(stripped.len());
    let mut chars = stripped.chars();
    while let Some(ch) = chars.next() {
        match ch {
            '\\' => {
                if let Some(next) = chars.next() {
                    output.push(next);
                } else {
                    output.push('\\');
                }
            }
            '"' => break,
            _ => output.push(ch),
        }
    }
    output
}

/// Decodes the RFC 5987 `charset'lang'value` form; bare values stay lenient.
fn decode_extended_disposition_value(raw: &str) -> String {
    let unquoted = raw.trim().trim_matches('"');
    let mut parts = unquoted.splitn(3, '\'');
    let _charset = parts.next();
    let encoded = match (parts.next(), parts.next()) {
        (Some(_language), Some(value)) => value,
        _ => unquoted,
    };
    percent_decode(encoded).trim().to_string()
}

pub fn filename_from_disposition(value: &str) -> Option<String> {
    let mut extended: Option<String> = None;
    let mut plain: Option<String> = None;
    for part in split_disposition_params(value) {
        let part = part.trim();
        let Some((name, raw)) = part.split_once('=') else {
            continue;
        };
        let name = name.trim();
        if name.eq_ignore_ascii_case("filename*") {
            if extended.is_none() {
                let decoded = decode_extended_disposition_value(raw);
                if !decoded.is_empty() {
                    extended = Some(decoded);
                }
            }
        } else if name.eq_ignore_ascii_case("filename") && plain.is_none() {
            let decoded = unquote_disposition_value(raw).trim().to_string();
            if !decoded.is_empty() {
                plain = Some(decoded);
            }
        }
    }
    // RFC 6266 prefers the extended parameter even when it follows filename=.
    extended.or(plain)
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

pub(crate) fn safe_filename(raw: &str) -> String {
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

fn probe_from_response(
    response: &reqwest::Response,
    url: &str,
    parsed_https: bool,
    ranged: bool,
    content_length: Option<u64>,
) -> ProbeResult {
    let final_url = response.url().to_string();
    let requires_https = response.url().scheme() == "https" || parsed_https;
    let content_type = header_value(response, CONTENT_TYPE);
    let etag = header_value(response, ETAG);
    let last_modified = header_value(response, LAST_MODIFIED);
    let disposition = header_value(response, CONTENT_DISPOSITION);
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
    let mut accepts_ranges = ranged && content_length.is_some();
    if content_length.is_none() {
        // A chunked reply has no length; segments cannot be planned without it.
        accepts_ranges = false;
    }
    ProbeResult {
        url: url.to_string(),
        final_url,
        content_length,
        accepts_ranges,
        etag,
        last_modified,
        content_type,
        file_name: safe_filename(&file_name),
        requires_https,
    }
}

/// One GET with a one-byte range for metadata-only probes (the preview UI):
/// the server answers with the same headers a HEAD would send, and a host that
/// mishandles HEAD still works.
pub async fn probe_direct_url(client: &Client, url: &str) -> Result<ProbeResult, String> {
    probe_direct_url_with_context(client, url, None).await
}

/// Like [`probe_direct_url`], attaching captured context headers only when the
/// probed URL is on the context's captured origin.
pub(crate) async fn probe_direct_url_with_context(
    client: &Client,
    url: &str,
    context: Option<&crate::models::RequestContext>,
) -> Result<ProbeResult, String> {
    let parsed = url::Url::parse(url).map_err(|_| "download URL is not valid".to_string())?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return Err("download URL must use HTTP or HTTPS".to_string());
    }

    let response = apply_request_context(client.get(url), context, url)
        .header(RANGE, "bytes=0-0")
        .timeout(PROBE_TIMEOUT)
        .send()
        .await
        .map_err(|error| format!("URL probe failed: {error}"))?;

    let status = response.status();
    if !status.is_success() {
        return Err(format!("URL probe failed with HTTP status {status}"));
    }

    let ranged = status == StatusCode::PARTIAL_CONTENT;
    let content_length = if ranged {
        parse_total_from_content_range(&header_value(&response, CONTENT_RANGE))
    } else {
        header_value(&response, CONTENT_LENGTH)
            .parse::<u64>()
            .ok()
            .filter(|value| *value > 0)
    };
    let probe = probe_from_response(
        &response,
        url,
        parsed.scheme() == "https",
        ranged,
        content_length,
    );

    if ranged {
        // Drain the one-byte range reply so the pooled connection stays reusable
        // for the following requests.
        let _ = response.bytes().await;
    }
    Ok(probe)
}

/// Opens the transfer itself with `Range: bytes=0-`. A 206 response is both
/// the probe and the opening bytes of segment zero; the server may cap that
/// range to a prefix, and the rest is fetched with normal range requests. A
/// 200 response is kept as the single-stream body. The caller must pass the
/// returned opening stream to [`download_started`] so its bytes are never
/// discarded.
#[allow(dead_code)]
pub async fn open_probe(
    client: &Client,
    url: &str,
) -> Result<(ProbeResult, Option<OpeningResponse>), String> {
    open_probe_with_context(client, url, None).await
}

/// Like [`open_probe`], attaching captured headers only on the captured origin.
pub(crate) async fn open_probe_with_context(
    client: &Client,
    url: &str,
    context: Option<&crate::models::RequestContext>,
) -> Result<(ProbeResult, Option<OpeningResponse>), String> {
    let parsed = url::Url::parse(url).map_err(|_| "download URL is not valid".to_string())?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return Err("download URL must use HTTP or HTTPS".to_string());
    }

    // No wall-clock cap here: this response IS the download, not a metadata
    // probe. A host that takes a few seconds to answer would otherwise abort
    // and force the transfer to start over from byte zero. The client's
    // connect/read timeouts guard a stalled socket instead.
    let response = apply_request_context(client.get(url), context, url)
        .header(RANGE, "bytes=0-")
        .send()
        .await
        .map_err(|error| format!("URL probe failed: {error}"))?;

    let status = response.status();
    if !status.is_success() {
        return Err(format!("URL probe failed with HTTP status {status}"));
    }

    let ranged = status == StatusCode::PARTIAL_CONTENT;
    let content_length = if ranged {
        let (start, _end, total) = parse_content_range(&header_value(&response, CONTENT_RANGE))
            .ok_or_else(|| "URL probe returned an invalid Content-Range".to_string())?;
        if start != 0 {
            return Err("URL probe returned an invalid Content-Range".to_string());
        }
        // Servers may cap a range reply to a prefix smaller than the file (or
        // smaller than `bytes=0-`). The opening response still carries usable
        // bytes 0..=end; the engine fetches the rest with normal range
        // requests instead of dropping to a single-stream download.
        Some(total)
    } else {
        header_value(&response, CONTENT_LENGTH)
            .parse::<u64>()
            .ok()
            .filter(|value| *value > 0)
    };
    let probe = probe_from_response(
        &response,
        url,
        parsed.scheme() == "https",
        ranged,
        content_length,
    );
    let opening = OpeningResponse {
        response,
        ranged,
        total: content_length.unwrap_or(0),
    };
    Ok((probe, Some(opening)))
}

/// Retries an opening request when it fails for a reason that can be
/// transient (network error, 408, 429, 5xx). A single failed probe must not
/// collapse a range-capable transfer into a permanent single stream.
pub(crate) async fn open_probe_with_retry(
    client: &Client,
    url: &str,
    context: Option<&crate::models::RequestContext>,
) -> Result<(ProbeResult, Option<OpeningResponse>), String> {
    let mut attempt = 0_u32;
    loop {
        match open_probe_with_context(client, url, context).await {
            Ok(result) => return Ok(result),
            Err(error) if attempt < 2 && opening_error_retryable(&error) => {
                attempt += 1;
                tokio::time::sleep(Duration::from_millis(250 * u64::from(attempt))).await;
            }
            Err(error) => return Err(error),
        }
    }
}

fn opening_error_retryable(message: &str) -> bool {
    if let Some(rest) = message.split("HTTP status ").nth(1) {
        let code = rest
            .split_whitespace()
            .next()
            .and_then(|value| value.parse::<u16>().ok());
        return matches!(code, Some(408 | 429 | 500..=599));
    }
    message.starts_with("URL probe failed:")
}

/// Opens a transfer probe for a download that is about to start. Cached
/// preview metadata is only a fallback when the opening request fails
/// transiently; a slow host still falls back to a single-stream transfer.
pub async fn open_or_start(client: &Client, url: &str) -> (ProbeResult, Option<OpeningResponse>) {
    match open_probe_with_retry(client, url, None).await {
        Ok((probe, opening)) => {
            remember_probe(&probe);
            (probe, opening)
        }
        Err(_) => {
            let probe = cached_probe(url).unwrap_or_else(|| minimal_probe(url));
            (probe, None)
        }
    }
}

/// Probe for a transfer that is about to start: cached answer first, and never
/// a hard failure for a slow host. A real HTTP error still surfaces from the
/// download itself, with the same message the user needs.
#[allow(dead_code)]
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
/// A 256 KiB floor lets medium files (2–16 MiB) use the requested connection
/// count instead of being capped by the old 1 MiB minimum chunk.
pub fn plan_segments(total: u64, connections: u32) -> Vec<PlannedSegment> {
    const MIN_SEGMENT_BYTES: u64 = 256 * 1024;
    if total == 0 || connections <= 1 || total <= MIN_SEGMENT_BYTES {
        return vec![PlannedSegment {
            index: 0,
            start: 0,
            end: total.saturating_sub(1),
        }];
    }
    let workers = connections.max(2) as u64;
    let mut chunk = total / (workers * 2);
    if chunk < MIN_SEGMENT_BYTES {
        chunk = MIN_SEGMENT_BYTES;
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
}

impl RateLimiter {
    pub fn new(rate: RateHandle) -> Self {
        Self { rate }
    }

    /// Reserves a pacing slot on the handle's shared clock and waits for it.
    /// Because every connection and job using the handle draws from the same
    /// clock, the aggregate speed converges on the configured rate instead of
    /// multiplying by the connection or job count.
    #[allow(dead_code)]
    pub async fn consume(&self, bytes: u64) {
        self.rate.consume(bytes).await;
    }

    /// Cancellable variant of [`consume`](Self::consume). Returns `false` when
    /// pause or abort interrupted the wait before the slot elapsed.
    pub async fn consume_interruptible(
        &self,
        bytes: u64,
        cancel: &AtomicBool,
        abort: Option<&AtomicBool>,
    ) -> bool {
        self.rate
            .consume_interruptible(bytes, Some(cancel), abort)
            .await
    }
}

const MIN_STEAL_BYTES: u64 = 256 * 1024;

struct SegmentBounds {
    end: u64,
    /// Bytes accepted from the network and enqueued for the writer.
    received: u64,
    /// Bytes the writer finished writing to the file (page cache).
    written: u64,
    /// Bytes that were synced to disk in a completed checkpoint. Only this
    /// counter is persisted or reported.
    durable: u64,
    reserved: u64,
}

struct LiveSegment {
    index: u32,
    start: u64,
    bounds: std::sync::Mutex<SegmentBounds>,
    active: AtomicBool,
    /// Consecutive failed attempts without progress, shared across workers so
    /// re-queuing a segment never resets the backoff escalation.
    attempts: AtomicU32,
}

impl LiveSegment {
    fn new(index: u32, start: u64, end: u64, downloaded: u64) -> Self {
        Self {
            index,
            start,
            bounds: std::sync::Mutex::new(SegmentBounds {
                end,
                received: downloaded,
                written: downloaded,
                durable: downloaded,
                reserved: downloaded,
            }),
            active: AtomicBool::new(false),
            attempts: AtomicU32::new(0),
        }
    }

    fn record(&self) -> SegmentRecord {
        let b = self.bounds.lock().unwrap();
        SegmentRecord {
            index: self.index,
            start: self.start,
            end: b.end,
            downloaded: b.durable,
        }
    }

    fn telemetry(&self) -> SegmentTelemetry {
        let b = self.bounds.lock().unwrap();
        SegmentTelemetry {
            index: self.index,
            start: self.start,
            end: b.end,
            downloaded: b.durable,
            active: self.active.load(Ordering::Relaxed),
        }
    }

    /// Stream position: bytes already received and queued for writing.
    fn progress_pair(&self) -> (u64, u64) {
        let b = self.bounds.lock().unwrap();
        let len = if b.end >= self.start {
            b.end - self.start + 1
        } else {
            0
        };
        (b.received, len)
    }

    fn durable_pair(&self) -> (u64, u64) {
        let b = self.bounds.lock().unwrap();
        let len = if b.end >= self.start {
            b.end - self.start + 1
        } else {
            0
        };
        (b.durable, len)
    }

    fn snapshot_written(&self) -> u64 {
        let b = self.bounds.lock().unwrap();
        if b.end == u64::MAX {
            return b.written;
        }
        let len = if b.end >= self.start {
            b.end - self.start + 1
        } else {
            0
        };
        b.written.min(len)
    }

    fn mark_written(&self, bytes: u64) {
        if let Ok(mut b) = self.bounds.lock() {
            let next = b.written.saturating_add(bytes);
            b.written = if b.end == u64::MAX {
                next
            } else {
                let len = if b.end >= self.start {
                    b.end - self.start + 1
                } else {
                    0
                };
                next.min(len)
            };
        }
    }

    fn commit_durable(&self, durable: u64) {
        if let Ok(mut b) = self.bounds.lock() {
            if b.end == u64::MAX {
                b.durable = b.durable.max(durable);
            } else {
                let len = if b.end >= self.start {
                    b.end - self.start + 1
                } else {
                    0
                };
                b.durable = b.durable.max(durable.min(len));
            }
        }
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

/// Marks the opening `bytes=0-` stream as occupying one `worker_limit` slot for
/// as long as the task holding it is alive.
struct OpeningSlot(Arc<Shared>);

impl OpeningSlot {
    fn activate(shared: Arc<Shared>) -> Self {
        shared.opening_active.store(true, Ordering::Relaxed);
        Self(shared)
    }
}

impl Drop for OpeningSlot {
    fn drop(&mut self) {
        self.0.opening_active.store(false, Ordering::Relaxed);
        self.0.limit_notify.notify_waiters();
    }
}

struct Shared {
    total: AtomicU64,
    /// Durable (synced) bytes across all segments. Progress callbacks and
    /// resume records only ever observe this counter.
    downloaded: AtomicU64,
    /// Bytes handed to the OS writer, updated as soon as data arrives instead
    /// of once per checkpoint. Used only for throughput reporting so the
    /// 250 ms reporter never shows zero then bursts after a 2 s sync.
    transferred: AtomicU64,
    active: AtomicU64,
    segments: std::sync::Mutex<Vec<Arc<LiveSegment>>>,
    cancel: Arc<AtomicBool>,
    done: AtomicBool,
    done_notify: Notify,
    abort: AtomicBool,
    worker_limit: AtomicUsize,
    /// True while the opening `bytes=0-` stream occupies one connection slot.
    /// It counts against `worker_limit` so the opener never pushes a job one
    /// connection past its limit or a remembered host cap.
    opening_active: AtomicBool,
    /// Upper bound for `worker_limit`: the requested connections or a remembered
    /// host limit, raised only when an extra-connection probe succeeds.
    ceiling: AtomicUsize,
    limit_notify: Notify,
    overload_seq: AtomicU64,
    writer_error: StdMutex<Option<String>>,
}

impl Shared {
    /// Number of regular worker slots currently allowed. The opening stream is
    /// one of the `worker_limit` connections while it is running.
    fn worker_slot_limit(&self) -> usize {
        let limit = self.worker_limit.load(Ordering::Relaxed).max(1);
        if self.opening_active.load(Ordering::Relaxed) {
            limit.saturating_sub(1)
        } else {
            limit
        }
    }

    /// Lowers the connection limit by one step after an overload or refusal.
    /// Only the first overload of an epoch adjusts, so a burst of concurrent
    /// refusals from one ramp step lowers the limit once instead of once per
    /// worker. Returns the new limit, or `None` when another worker already
    /// adjusted the limit for this epoch.
    fn note_overload(&self, epoch: u64) -> Option<usize> {
        if self
            .overload_seq
            .compare_exchange(
                epoch,
                epoch.wrapping_add(1),
                Ordering::Relaxed,
                Ordering::Relaxed,
            )
            .is_err()
        {
            return None;
        }
        let mut current = self.worker_limit.load(Ordering::Relaxed).max(1);
        loop {
            let next = current.saturating_sub(1).max(1);
            match self.worker_limit.compare_exchange_weak(
                current,
                next,
                Ordering::Relaxed,
                Ordering::Relaxed,
            ) {
                Ok(_) => {
                    self.ceiling.fetch_min(next, Ordering::Relaxed);
                    self.limit_notify.notify_waiters();
                    return Some(next);
                }
                Err(actual) => current = actual.max(1),
            }
        }
    }

    /// Streamed bytes on every segment except `index`. Used to tell a
    /// connection-limit refusal (other connections are progressing) from a real
    /// authorization failure.
    fn progress_except(&self, index: usize) -> u64 {
        let segments = self.segments.lock().unwrap();
        segments
            .iter()
            .enumerate()
            .filter(|(position, _)| *position != index)
            .map(|(_, segment)| segment.progress_pair().0)
            .sum()
    }

    fn has_pending_work(&self) -> bool {
        let Ok(segments) = self.segments.lock() else {
            return false;
        };
        segments.iter().any(|segment| {
            let (received, length) = segment.progress_pair();
            received < length
        })
    }

    fn set_writer_error(&self, message: String) {
        self.abort.store(true, Ordering::Relaxed);
        if let Ok(mut slot) = self.writer_error.lock() {
            if slot.is_none() {
                *slot = Some(message);
            }
        }
    }

    fn writer_error(&self) -> Option<String> {
        self.writer_error.lock().ok().and_then(|slot| slot.clone())
    }

    fn reset_segment_attempts(&self, index: usize) {
        if let Ok(segments) = self.segments.lock() {
            if let Some(segment) = segments.get(index) {
                segment.attempts.store(0, Ordering::Relaxed);
            }
        }
    }

    fn bump_segment_attempt(&self, index: usize) -> u32 {
        let Ok(segments) = self.segments.lock() else {
            return 1;
        };
        segments
            .get(index)
            .map(|segment| segment.attempts.fetch_add(1, Ordering::Relaxed) + 1)
            .unwrap_or(1)
    }

    fn mark_written(&self, index: usize, bytes: u64) {
        if let Ok(segments) = self.segments.lock() {
            if let Some(segment) = segments.get(index) {
                segment.mark_written(bytes);
                self.transferred.fetch_add(bytes, Ordering::Relaxed);
            }
        }
    }

    fn snapshot_written(&self) -> Vec<(usize, u64)> {
        let segments = self.segments.lock().unwrap();
        segments
            .iter()
            .enumerate()
            .map(|(position, segment)| (position, segment.snapshot_written()))
            .collect()
    }

    fn commit_durable(&self, snapshot: &[(usize, u64)]) -> u64 {
        let segments = self.segments.lock().unwrap();
        for (index, durable) in snapshot {
            if let Some(segment) = segments.get(*index) {
                segment.commit_durable(*durable);
            }
        }
        let total: u64 = segments
            .iter()
            .map(|segment| segment.bounds.lock().map(|b| b.durable).unwrap_or(0))
            .sum();
        self.downloaded.store(total, Ordering::Relaxed);
        total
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

#[derive(Debug)]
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
    Refused {
        message: String,
    },
    ValidatorChanged {
        etag: String,
        last_modified: String,
        /// New total size when the reply also changed the payload length.
        content_length: Option<u64>,
    },
}

const MAX_RETRY_AFTER: Duration = Duration::from_secs(60);
const MAX_BACKOFF: Duration = Duration::from_secs(30);
const WHOLE_JOB_RETRIES: u32 = 5;
/// Per-segment failures without progress before handing the error to the
/// whole-job retry loop; prevents an endless tight retry of a stalled server.
const MAX_SEGMENT_TRANSIENT_ATTEMPTS: u32 = 3;
const MAX_SEGMENT_OVERLOAD_ATTEMPTS: u32 = 6;
/// A transient overload or connection refusal must not cap a host for the rest
/// of the day; the learned limit expires after ten minutes of inactivity and
/// each successful job can probe it upward again.
const HOST_LIMIT_TTL: Duration = Duration::from_secs(10 * 60);
const HOST_LIMIT_CAP: usize = 256;
const START_CONNECTIONS: usize = 4;
const EXTRA_PROBE_INITIAL_SECS: u64 = 20;
const PROBE_EXTRA_MAX: Duration = Duration::from_secs(5 * 60);
const PROBE_EXTRA_INITIAL: Duration = Duration::from_secs(EXTRA_PROBE_INITIAL_SECS);
/// One added connection per step. Production uses 150 ms so a 12-connection
/// job reaches full speed in about 1.2 s instead of waiting four seconds,
/// while a server that pushes back still gets one step at a time to refuse.
#[cfg(test)]
const RAMP_INTERVAL: Duration = Duration::from_millis(25);
#[cfg(not(test))]
const RAMP_INTERVAL: Duration = Duration::from_millis(150);
#[cfg(test)]
const RAMP_POLL: Duration = Duration::from_millis(2);
#[cfg(not(test))]
const RAMP_POLL: Duration = Duration::from_millis(100);
#[cfg(test)]
const PROBE_CONFIRM: Duration = Duration::from_millis(20);
#[cfg(not(test))]
const PROBE_CONFIRM: Duration = Duration::from_millis(1500);

/// Connections spawned and the starting limit/ceiling. A job starts at four
/// connections and ramps up to the requested count, never above a remembered
/// host limit.
fn initial_connection_plan(
    requested: usize,
    segments: usize,
    remembered: Option<usize>,
) -> (usize, usize, usize) {
    let workers = requested.max(2).min(segments).max(1);
    let ceiling = match remembered {
        Some(limit) => workers.min(limit.max(1)),
        None => workers,
    };
    let start = ceiling.clamp(1, START_CONNECTIONS);
    (workers, start, ceiling)
}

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
    // ENOSPC (28) on Unix; Windows reports ERROR_DISK_FULL (112) or
    // ERROR_HANDLE_DISK_FULL (39). ErrorKind::StorageFull needs Rust 1.83 and
    // this crate targets 1.77.
    matches!(error.raw_os_error(), Some(28) | Some(112) | Some(39))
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

#[derive(Clone, Copy)]
struct HostLimitState {
    limit: usize,
    at: Instant,
    probe_delay: Duration,
    next_probe: Instant,
}

fn host_limits() -> &'static StdMutex<HashMap<String, HostLimitState>> {
    static MAP: OnceLock<StdMutex<HashMap<String, HostLimitState>>> = OnceLock::new();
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
    if let Some(entry) = map.get(&key).copied() {
        if now.duration_since(entry.at) < HOST_LIMIT_TTL {
            return Some(entry.limit.max(1));
        }
    }
    map.remove(&key);
    None
}

fn host_probe_due(url: &str) -> bool {
    let Some(key) = host_limit_key(url) else {
        return false;
    };
    let Ok(map) = host_limits().lock() else {
        return false;
    };
    let now = Instant::now();
    map.get(&key).is_some_and(|entry| {
        now.duration_since(entry.at) < HOST_LIMIT_TTL && now >= entry.next_probe
    })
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
        map.retain(|_, entry| now.duration_since(entry.at) < HOST_LIMIT_TTL);
        if map.len() >= HOST_LIMIT_CAP {
            map.clear();
        }
    }
    let limit = limit.max(1);
    match map.get_mut(&key) {
        Some(entry) if now.duration_since(entry.at) < HOST_LIMIT_TTL => {
            entry.limit = entry.limit.min(limit).max(1);
            entry.at = now;
            entry.probe_delay = (entry.probe_delay * 2).min(PROBE_EXTRA_MAX);
            entry.next_probe = now + entry.probe_delay;
        }
        _ => {
            map.insert(
                key,
                HostLimitState {
                    limit,
                    at: now,
                    probe_delay: PROBE_EXTRA_INITIAL,
                    next_probe: now + PROBE_EXTRA_INITIAL,
                },
            );
        }
    }
}

/// Records that an extra-connection probe succeeded. The remembered limit is
/// raised to the probed count and the probe delay returns to its initial value.
fn confirm_host_limit(url: &str, limit: usize) {
    let Some(key) = host_limit_key(url) else {
        return;
    };
    let Ok(mut map) = host_limits().lock() else {
        return;
    };
    let now = Instant::now();
    let limit = limit.max(1);
    if let Some(entry) = map.get_mut(&key) {
        if now.duration_since(entry.at) < HOST_LIMIT_TTL {
            entry.limit = limit;
            entry.at = now;
            entry.probe_delay = PROBE_EXTRA_INITIAL;
            entry.next_probe = now + entry.probe_delay;
            return;
        }
        map.remove(&key);
    }
    map.insert(
        key,
        HostLimitState {
            limit,
            at: now,
            probe_delay: PROBE_EXTRA_INITIAL,
            next_probe: now + PROBE_EXTRA_INITIAL,
        },
    );
}

#[cfg(test)]
fn forget_host_limit(url: &str) {
    if let Some(key) = host_limit_key(url) {
        if let Ok(mut map) = host_limits().lock() {
            map.remove(&key);
        }
    }
}

/// Ramps the active worker count one connection per healthy interval up to the
/// ceiling. When a remembered host limit caps the ceiling, one extra connection
/// is probed after the host's backoff delay; success remembers the probed limit
/// and returns the delay to its initial value, refusal doubles the delay up to
/// five minutes.
fn spawn_ramp(shared: Arc<Shared>, url: String, max_workers: usize) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        let mut probe_pending: Option<(usize, u64)> = None;
        loop {
            if shared.abort.load(Ordering::Relaxed) || shared.cancel.load(Ordering::Relaxed) {
                break;
            }
            if let Some((target, seq)) = probe_pending {
                if shared.overload_seq.load(Ordering::Relaxed) != seq {
                    probe_pending = None;
                } else if shared.worker_limit.load(Ordering::Relaxed) >= target {
                    tokio::time::sleep(PROBE_CONFIRM).await;
                    if shared.overload_seq.load(Ordering::Relaxed) == seq
                        && shared.worker_limit.load(Ordering::Relaxed) >= target
                        && !shared.abort.load(Ordering::Relaxed)
                    {
                        confirm_host_limit(&url, target);
                        shared.ceiling.store(target, Ordering::Relaxed);
                        shared.limit_notify.notify_waiters();
                    }
                    probe_pending = None;
                    continue;
                }
            }
            let ceiling_now = shared.ceiling.load(Ordering::Relaxed).clamp(1, max_workers);
            if shared.worker_limit.load(Ordering::Relaxed).max(1) < ceiling_now {
                let mut current = shared.worker_limit.load(Ordering::Relaxed).max(1);
                let mut raised = false;
                while current < ceiling_now {
                    match shared.worker_limit.compare_exchange_weak(
                        current,
                        current + 1,
                        Ordering::Relaxed,
                        Ordering::Relaxed,
                    ) {
                        Ok(_) => {
                            raised = true;
                            break;
                        }
                        Err(actual) => current = actual.max(1),
                    }
                }
                if raised {
                    shared.limit_notify.notify_waiters();
                    // An overload during the interval wakes the ramp early so
                    // the lowered ceiling is visible before the next raise.
                    tokio::select! {
                        _ = tokio::time::sleep(RAMP_INTERVAL) => {}
                        _ = shared.limit_notify.notified() => {}
                    }
                } else {
                    tokio::time::sleep(RAMP_POLL).await;
                }
                continue;
            }
            if ceiling_now < max_workers && host_probe_due(&url) && shared.has_pending_work() {
                let target = ceiling_now + 1;
                let seq = shared.overload_seq.load(Ordering::Relaxed);
                let current = shared.worker_limit.load(Ordering::Relaxed).max(1);
                if shared
                    .worker_limit
                    .compare_exchange(current, target, Ordering::Relaxed, Ordering::Relaxed)
                    .is_ok()
                {
                    shared.ceiling.store(target, Ordering::Relaxed);
                    shared.limit_notify.notify_waiters();
                    probe_pending = Some((target, seq));
                    tokio::time::sleep(RAMP_INTERVAL).await;
                    continue;
                }
            }
            tokio::time::sleep(RAMP_POLL).await;
        }
    })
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
            b.reserved = b.received;
        }
    }
}

async fn part_size(path: &Path) -> u64 {
    tokio::fs::metadata(path)
        .await
        .map(|meta| meta.len())
        .unwrap_or(0)
}

/// A strong ETag is usable in `If-Range`; weak validators are not.
fn strong_etag_value(etag: &str) -> Option<String> {
    let trimmed = etag.trim();
    if trimmed.is_empty() || trimmed.starts_with("W/") || trimmed.starts_with("w/") {
        return None;
    }
    Some(trimmed.to_string())
}

/// Picks the validator for `If-Range`: a strong ETag when the server sent one,
/// otherwise Last-Modified, otherwise nothing.
fn if_range_value(etag: &str, last_modified: &str) -> Option<String> {
    if let Some(strong) = strong_etag_value(etag) {
        return Some(strong);
    }
    let lm = last_modified.trim();
    if lm.is_empty() {
        None
    } else {
        Some(lm.to_string())
    }
}

fn validator_changed(
    expected_etag: &str,
    expected_lm: &str,
    response_etag: &str,
    response_lm: &str,
) -> bool {
    let expected_etag = expected_etag.trim();
    let response_etag = response_etag.trim();
    let etag_changed = !expected_etag.is_empty()
        && !response_etag.is_empty()
        && !expected_etag.eq_ignore_ascii_case(response_etag);
    let expected_lm = expected_lm.trim();
    let response_lm = response_lm.trim();
    let lm_changed = !expected_lm.is_empty()
        && !response_lm.is_empty()
        && !expected_lm.eq_ignore_ascii_case(response_lm);
    etag_changed || lm_changed
}

/// Strict `Content-Range: bytes start-end/total` parser. Anything else is
/// rejected instead of trusting an ambiguous range.
fn parse_content_range(value: &str) -> Option<(u64, u64, u64)> {
    let rest = value.trim().strip_prefix("bytes ")?;
    let (range, total) = rest.split_once('/')?;
    let total: u64 = total.trim().parse().ok()?;
    let (start, end) = range.trim().split_once('-')?;
    let start: u64 = start.trim().parse().ok()?;
    let end: u64 = end.trim().parse().ok()?;
    if total == 0 || end < start || end >= total {
        return None;
    }
    Some((start, end, total))
}

const WRITE_QUEUE_BYTES: usize = 8 * 1024 * 1024;
const WRITE_FRAGMENT_BYTES: usize = 1024 * 1024;
const RESUME_TAIL_BYTES: u64 = 64 * 1024;
#[cfg(test)]
const CHECKPOINT_INTERVAL: Duration = Duration::from_millis(100);
#[cfg(not(test))]
const CHECKPOINT_INTERVAL: Duration = Duration::from_secs(2);

#[cfg(unix)]
fn write_all_at(file: &std::fs::File, mut data: &[u8], mut offset: u64) -> std::io::Result<()> {
    use std::os::unix::fs::FileExt;
    while !data.is_empty() {
        let written = file.write_at(data, offset)?;
        if written == 0 {
            return Err(std::io::Error::new(
                std::io::ErrorKind::WriteZero,
                "positional write returned zero bytes",
            ));
        }
        offset += written as u64;
        data = &data[written..];
    }
    Ok(())
}

#[cfg(windows)]
fn write_all_at(file: &std::fs::File, mut data: &[u8], mut offset: u64) -> std::io::Result<()> {
    use std::os::windows::fs::FileExt;
    while !data.is_empty() {
        let written = file.seek_write(data, offset)?;
        if written == 0 {
            return Err(std::io::Error::new(
                std::io::ErrorKind::WriteZero,
                "positional write returned zero bytes",
            ));
        }
        offset += written as u64;
        data = &data[written..];
    }
    Ok(())
}

enum WriterMsg {
    Data {
        index: Option<usize>,
        offset: u64,
        data: Vec<u8>,
        _permit: OwnedSemaphorePermit,
    },
    Shutdown,
}

#[derive(Clone)]
struct Writer {
    tx: mpsc::Sender<WriterMsg>,
    permits: Arc<Semaphore>,
}

impl Writer {
    /// Queues `data` for positional writing at `offset`, splitting it into
    /// fragments so the byte budget bounds memory per job. Backpressure comes
    /// from the semaphore: workers cannot queue more than 8 MiB ahead of disk.
    async fn write(
        &self,
        shared: &Shared,
        index: Option<usize>,
        offset: u64,
        data: Vec<u8>,
    ) -> Result<(), ChunkError> {
        let mut data = data;
        let mut offset = offset;
        while !data.is_empty() {
            let take = data.len().min(WRITE_FRAGMENT_BYTES);
            let rest = if take < data.len() {
                data.split_off(take)
            } else {
                Vec::new()
            };
            let fragment = std::mem::replace(&mut data, rest);
            let permit = self
                .permits
                .clone()
                .acquire_many_owned(fragment.len() as u32)
                .await
                .map_err(|_| ChunkError::Fatal("download writer stopped".to_string()))?;
            let message = WriterMsg::Data {
                index,
                offset,
                data: fragment,
                _permit: permit,
            };
            if self.tx.send(message).await.is_err() {
                let error = shared
                    .writer_error()
                    .unwrap_or_else(|| "download writer stopped unexpectedly".to_string());
                return Err(ChunkError::Fatal(error));
            }
            offset += take as u64;
        }
        Ok(())
    }
}

async fn checkpoint_writer(file: &Arc<std::fs::File>, shared: &Shared) -> Result<(), String> {
    // Snapshot after the preceding write finished, sync, then publish the
    // snapshot as durable. Bytes are never reported before they are synced.
    let snapshot = shared.snapshot_written();
    let sync_file = file.clone();
    tokio::task::spawn_blocking(move || sync_file.sync_data())
        .await
        .map_err(|error| format!("download sync task failed: {error}"))?
        .map_err(|error| format!("cannot sync download data: {error}"))?;
    shared.commit_durable(&snapshot);
    Ok(())
}

async fn reap_checkpoint(
    task: &mut Option<tokio::task::JoinHandle<Result<(), String>>>,
) -> Result<(), String> {
    let Some(handle) = task.as_mut() else {
        return Ok(());
    };
    if !handle.is_finished() {
        return Ok(());
    }
    let handle = task.take().expect("finished checkpoint task must exist");
    handle
        .await
        .map_err(|error| format!("download sync task failed: {error}"))?
}

fn spawn_checkpoint(
    file: &Arc<std::fs::File>,
    shared: &Arc<Shared>,
) -> tokio::task::JoinHandle<Result<(), String>> {
    // Snapshot here, in the writer task, after the previous write completed.
    // The sync itself runs in the background so network intake never stalls
    // behind a whole-file fdatasync every two seconds.
    let snapshot = shared.snapshot_written();
    let file = file.clone();
    let shared = shared.clone();
    tokio::spawn(async move {
        let sync_file = file.clone();
        tokio::task::spawn_blocking(move || sync_file.sync_data())
            .await
            .map_err(|error| format!("download sync task failed: {error}"))?
            .map_err(|error| format!("cannot sync download data: {error}"))?;
        shared.commit_durable(&snapshot);
        Ok(())
    })
}

async fn run_writer(
    mut rx: mpsc::Receiver<WriterMsg>,
    file: Arc<std::fs::File>,
    shared: Arc<Shared>,
) {
    let mut ticker = tokio::time::interval(CHECKPOINT_INTERVAL);
    ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    ticker.tick().await;
    let mut checkpoint: Option<tokio::task::JoinHandle<Result<(), String>>> = None;
    loop {
        if let Err(message) = reap_checkpoint(&mut checkpoint).await {
            shared.set_writer_error(message);
            return;
        }
        tokio::select! {
            message = rx.recv() => {
                let first = match message {
                    Some(WriterMsg::Data { index, offset, data, _permit }) => {
                        (index, offset, data, _permit)
                    }
                    Some(WriterMsg::Shutdown) | None => break,
                };
                let mut batch: Vec<(Option<usize>, u64, Vec<u8>, OwnedSemaphorePermit)> =
                    vec![first];
                let mut batch_bytes = batch[0].2.len();
                let mut shutdown_after_batch = false;
                while batch_bytes < WRITE_FRAGMENT_BYTES {
                    match rx.try_recv() {
                        Ok(WriterMsg::Data {
                            index,
                            offset,
                            data,
                            _permit,
                        }) => {
                            batch_bytes += data.len();
                            batch.push((index, offset, data, _permit));
                        }
                        Ok(WriterMsg::Shutdown) => {
                            shutdown_after_batch = true;
                            break;
                        }
                        Err(_) => break,
                    }
                }
                let positions: Vec<(usize, u64)> = batch
                    .iter()
                    .filter_map(|(index, _, data, _)| index.map(|position| (position, data.len() as u64)))
                    .collect();
                let writer_file = file.clone();
                let result = tokio::task::spawn_blocking(move || {
                    for (_, offset, data, _) in &batch {
                        write_all_at(&writer_file, data, *offset)?;
                    }
                    Ok::<(), std::io::Error>(())
                })
                .await;
                match result {
                    Ok(Ok(())) => {
                        for (position, len) in positions {
                            shared.mark_written(position, len);
                        }
                    }
                    Ok(Err(error)) => {
                        shared.set_writer_error(format!("cannot write download: {error}"));
                        return;
                    }
                    Err(error) => {
                        shared.set_writer_error(format!("download write task failed: {error}"));
                        return;
                    }
                }
                if shutdown_after_batch {
                    break;
                }
            }
            _ = ticker.tick() => {
                if checkpoint.is_none() {
                    checkpoint = Some(spawn_checkpoint(&file, &shared));
                }
            }
        }
    }
    if let Err(message) = reap_checkpoint(&mut checkpoint).await {
        shared.set_writer_error(message);
        return;
    }
    if let Some(handle) = checkpoint.take() {
        match handle.await {
            Ok(Ok(())) => {}
            Ok(Err(message)) => {
                shared.set_writer_error(message);
                return;
            }
            Err(error) => {
                shared.set_writer_error(format!("download sync task failed: {error}"));
                return;
            }
        }
    }
    if let Err(message) = checkpoint_writer(&file, &shared).await {
        shared.set_writer_error(message);
    }
}

fn spawn_writer(file: std::fs::File, shared: Arc<Shared>) -> (Writer, tokio::task::JoinHandle<()>) {
    let (tx, rx) = mpsc::channel::<WriterMsg>(256);
    let permits = Arc::new(Semaphore::new(WRITE_QUEUE_BYTES));
    let handle = tokio::spawn(run_writer(rx, Arc::new(file), shared));
    (Writer { tx, permits }, handle)
}

async fn finish_writer(
    writer: Writer,
    handle: tokio::task::JoinHandle<()>,
    shared: &Shared,
) -> Result<(), String> {
    let _ = writer.tx.send(WriterMsg::Shutdown).await;
    drop(writer);
    handle
        .await
        .map_err(|error| format!("download writer task failed: {error}"))?;
    if let Some(message) = shared.writer_error() {
        return Err(message);
    }
    Ok(())
}

async fn fetch_resume_tail(
    client: &Client,
    url: &str,
    start: u64,
    end: u64,
    total: u64,
    cancel: &AtomicBool,
    context: Option<&crate::models::RequestContext>,
) -> Result<Option<Vec<u8>>, ChunkError> {
    if cancel.load(Ordering::Relaxed) {
        return Err(ChunkError::Cancelled);
    }
    let response = apply_request_context(client.get(url), context, url)
        .header(RANGE, format!("bytes={start}-{end}"))
        .send()
        .await
        .map_err(|error| ChunkError::Transient {
            message: format!("resume check request failed: {error}"),
            retry_after: None,
        })?;
    let status = response.status();
    if status == StatusCode::OK {
        return Ok(None);
    }
    if status == StatusCode::RANGE_NOT_SATISFIABLE {
        return Ok(None);
    }
    if status != StatusCode::PARTIAL_CONTENT {
        let retry_after = retry_after_from_headers(response.headers());
        if status == StatusCode::TOO_MANY_REQUESTS || status.is_server_error() {
            return Err(ChunkError::Transient {
                message: format!("resume check failed with HTTP {status}"),
                retry_after,
            });
        }
        return Err(ChunkError::Fatal(format!(
            "resume check failed with HTTP {status}"
        )));
    }
    let parsed = parse_content_range(&header_value(&response, CONTENT_RANGE)).ok_or_else(|| {
        ChunkError::Fatal("resume check received an invalid Content-Range".to_string())
    })?;
    let expected_total_ok = total == 0 || parsed.2 == total;
    if parsed.0 != start || parsed.1 != end || !expected_total_ok {
        return Ok(None);
    }
    let expected_len = end - start + 1;
    let bytes = response
        .bytes()
        .await
        .map_err(|error| ChunkError::Transient {
            message: format!("resume check stream failed: {error}"),
            retry_after: None,
        })?;
    if bytes.len() as u64 != expected_len {
        return Ok(None);
    }
    Ok(Some(bytes.to_vec()))
}

fn read_local_range(path: &Path, offset: u64, len: u64) -> std::io::Result<Vec<u8>> {
    use std::io::{Read, Seek, SeekFrom};
    let mut file = std::fs::File::open(path)?;
    file.seek(SeekFrom::Start(offset))?;
    let mut buffer = vec![0_u8; len as usize];
    file.read_exact(&mut buffer)?;
    Ok(buffer)
}

async fn verify_local_tail(
    path: PathBuf,
    offset: u64,
    len: u64,
    bytes: &[u8],
) -> Result<bool, ChunkError> {
    let local = tokio::task::spawn_blocking(move || read_local_range(&path, offset, len))
        .await
        .map_err(|error| ChunkError::Fatal(format!("resume check task failed: {error}")))?;
    match local {
        Ok(buffer) => Ok(buffer == bytes),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(ChunkError::Fatal(format!(
            "cannot read partial data for resume check: {error}"
        ))),
    }
}

async fn verify_segment_tails(
    client: &Client,
    url: &str,
    store: &Path,
    records: &[SegmentRecord],
    total: u64,
    cancel: &AtomicBool,
    context: Option<&crate::models::RequestContext>,
) -> Result<bool, ChunkError> {
    for record in records {
        let length = record.end.saturating_sub(record.start) + 1;
        let existing = record.downloaded.min(length);
        if existing == 0 {
            continue;
        }
        let compare = existing.min(RESUME_TAIL_BYTES);
        let start = record.start + existing - compare;
        let end = record.start + existing - 1;
        match fetch_resume_tail(client, url, start, end, total, cancel, context).await? {
            Some(bytes) => {
                if !verify_local_tail(store.to_path_buf(), start, compare, &bytes).await? {
                    return Ok(false);
                }
            }
            None => return Ok(false),
        }
    }
    Ok(true)
}

async fn verify_single_tail(
    client: &Client,
    url: &str,
    part: &Path,
    existing: u64,
    total: u64,
    cancel: &AtomicBool,
    context: Option<&crate::models::RequestContext>,
) -> Result<bool, ChunkError> {
    let compare = existing.min(RESUME_TAIL_BYTES);
    let start = existing - compare;
    let end = existing - 1;
    match fetch_resume_tail(client, url, start, end, total, cancel, context).await? {
        Some(bytes) => verify_local_tail(part.to_path_buf(), start, compare, &bytes).await,
        None => Ok(false),
    }
}

fn warn_resume_unverified(req: &IdmRequest, warned: &AtomicBool) {
    if !warned.swap(true, Ordering::Relaxed) {
        if let Some(warn) = &req.warn {
            warn("resume.unverified");
        }
    }
}

#[derive(Clone, Copy)]
struct ChunkSource<'a> {
    client: &'a Client,
    url: &'a str,
    etag: &'a str,
    last_modified: &'a str,
    html_guard: bool,
    context: Option<&'a crate::models::RequestContext>,
}

/// Connect errors and other transport failures are transient network
/// conditions; they must never be mistaken for server overload and lower or
/// persist a host connection limit. Call sites pass connect failures through
/// this constructor instead of `ChunkError::Overloaded`.
fn transport_failure(message: String) -> ChunkError {
    ChunkError::Transient {
        message,
        retry_after: None,
    }
}

async fn download_chunk(
    source: &ChunkSource<'_>,
    shared: &Shared,
    writer: &Writer,
    index: usize,
    rate: &RateLimiter,
) -> Result<(), ChunkError> {
    let ChunkSource {
        client,
        url,
        etag,
        last_modified,
        html_guard,
        context,
    } = *source;
    let segment = {
        let segments = shared.segments.lock().unwrap();
        segments[index].clone()
    };
    let expected_total = shared.total.load(Ordering::Relaxed);
    loop {
        let (existing, length, end) = {
            let mut b = segment.bounds.lock().unwrap();
            b.reserved = b.received;
            let len = if b.end >= segment.start {
                b.end - segment.start + 1
            } else {
                0
            };
            (b.received.min(len), len, b.end)
        };
        if length == 0 || existing >= length {
            return Ok(());
        }
        if shared.cancel.load(Ordering::Relaxed) {
            return Err(ChunkError::Cancelled);
        }
        if shared.abort.load(Ordering::Relaxed) {
            return Ok(());
        }

        let start = segment.start + existing;
        let mut request = apply_request_context(client.get(url), context, url)
            .header(RANGE, format!("bytes={start}-{end}"));
        // If-Range goes on every request, including the first request of a
        // segment, so a changed remote file is never stitched onto old parts.
        if let Some(validator) = if_range_value(etag, last_modified) {
            request = request.header(reqwest::header::IF_RANGE, validator);
        }
        let response = match request.send().await {
            Ok(response) => response,
            Err(error) => {
                let message = format!("segment request failed: {error}");
                return Err(transport_failure(message));
            }
        };

        let status = response.status();
        if status == StatusCode::FORBIDDEN {
            return Err(ChunkError::Refused {
                message: format!("segment failed with HTTP {status}"),
            });
        }
        if status == StatusCode::RANGE_NOT_SATISFIABLE {
            let (done, len) = segment.progress_pair();
            if done >= len {
                return Ok(());
            }
            return Err(ChunkError::RangeRejected);
        }
        if status == StatusCode::OK {
            if html_guard && is_html_content_type(&header_value(&response, CONTENT_TYPE)) {
                return Err(ChunkError::Fatal(html_page_error()));
            }
            let response_etag = header_value(&response, ETAG);
            let response_lm = header_value(&response, LAST_MODIFIED);
            let declared = header_value(&response, CONTENT_LENGTH)
                .trim()
                .parse::<u64>()
                .ok();
            let size_changed = declared.is_some_and(|length| length != expected_total);
            if validator_changed(etag, last_modified, &response_etag, &response_lm) || size_changed
            {
                return Err(ChunkError::ValidatorChanged {
                    etag: if response_etag.is_empty() {
                        etag.to_string()
                    } else {
                        response_etag
                    },
                    last_modified: if response_lm.is_empty() {
                        last_modified.to_string()
                    } else {
                        response_lm
                    },
                    content_length: declared,
                });
            }
            return Err(ChunkError::RangeUnsupported);
        }
        if !status.is_success() {
            return Err(classify_status(
                status,
                Some(response.headers()),
                "segment failed",
            ));
        }

        let response_etag = header_value(&response, ETAG);
        let response_lm = header_value(&response, LAST_MODIFIED);
        if validator_changed(etag, last_modified, &response_etag, &response_lm) {
            return Err(ChunkError::ValidatorChanged {
                etag: if response_etag.is_empty() {
                    etag.to_string()
                } else {
                    response_etag
                },
                last_modified: if response_lm.is_empty() {
                    last_modified.to_string()
                } else {
                    response_lm
                },
                content_length: parse_content_range(&header_value(&response, CONTENT_RANGE))
                    .map(|(_, _, total)| total),
            });
        }
        if status != StatusCode::PARTIAL_CONTENT {
            return Err(ChunkError::Fatal(format!(
                "segment {} received unexpected HTTP {status}",
                segment.index
            )));
        }
        let (range_end, response_length) =
            match parse_content_range(&header_value(&response, CONTENT_RANGE)) {
                Some((range_start, range_end, range_total))
                    if range_start == start
                        && range_end >= range_start
                        && range_end <= end
                        && range_total == expected_total =>
                {
                    (range_end, range_end - range_start + 1)
                }
                _ => {
                    return Err(ChunkError::Fatal(format!(
                        "segment {} received an invalid Content-Range",
                        segment.index
                    )));
                }
            };

        pump_response(
            response,
            &segment,
            shared,
            writer,
            index,
            rate,
            html_guard,
            Some(response_length),
        )
        .await?;

        let (received, current_length) = segment.progress_pair();
        if received >= current_length {
            return Ok(());
        }
        // Some CDNs answer a larger range request with a valid shorter prefix.
        // Keep requesting from the durable offset while the prefix made progress
        // instead of treating a capped reply as an incomplete transfer.
        if range_end < end && received > existing {
            continue;
        }
        return Err(ChunkError::Transient {
            message: format!(
                "segment {} ended early ({received}/{current_length} bytes)",
                segment.index
            ),
            retry_after: None,
        });
    }
}

/// Streams a response body into one live segment at its reserved position.
/// Shared by normal range requests and the opening `bytes=0-` probe response.
#[allow(clippy::too_many_arguments)]
async fn pump_response(
    response: reqwest::Response,
    segment: &Arc<LiveSegment>,
    shared: &Shared,
    writer: &Writer,
    index: usize,
    rate: &RateLimiter,
    html_guard: bool,
    byte_cap: Option<u64>,
) -> Result<(), ChunkError> {
    if html_guard && is_html_content_type(&header_value(&response, CONTENT_TYPE)) {
        return Err(ChunkError::Fatal(html_page_error()));
    }
    let guard = ActiveGuard::new(shared, segment.clone());
    let mut stream = response.bytes_stream();
    let mut pumped = 0_u64;
    loop {
        if shared.cancel.load(Ordering::Relaxed) {
            return Err(ChunkError::Cancelled);
        }
        if shared.abort.load(Ordering::Relaxed) {
            break;
        }
        let item = match tokio::time::timeout(CANCEL_POLL_INTERVAL, stream.next()).await {
            Ok(item) => item,
            Err(_) => continue,
        };
        let Some(item) = item else {
            break;
        };
        if shared.cancel.load(Ordering::Relaxed) {
            return Err(ChunkError::Cancelled);
        }
        if shared.abort.load(Ordering::Relaxed) {
            break;
        }
        let bytes = match item {
            Ok(bytes) => bytes,
            Err(error) => {
                return Err(ChunkError::Transient {
                    message: format!("segment stream failed: {error}"),
                    retry_after: None,
                });
            }
        };
        if bytes.is_empty() {
            continue;
        }
        let cap_left = match byte_cap {
            Some(cap) => {
                let left = cap.saturating_sub(pumped);
                if left == 0 {
                    break;
                }
                left
            }
            None => u64::MAX,
        };
        let usable = (bytes.len() as u64).min(cap_left) as usize;
        let (take, offset) = {
            let mut b = segment.bounds.lock().unwrap();
            let avail = (b.end + 1).saturating_sub(segment.start + b.received);
            let take = (usable as u64).min(avail) as usize;
            if take > 0 {
                b.reserved = b.received + take as u64;
            }
            (take, segment.start + b.received)
        };
        if take == 0 {
            break;
        }
        writer
            .write(shared, Some(index), offset, bytes[..take].to_vec())
            .await?;
        {
            let mut b = segment.bounds.lock().unwrap();
            b.received += take as u64;
            b.reserved = b.received;
        }
        pumped = pumped.saturating_add(take as u64);
        if !rate
            .consume_interruptible(take as u64, &shared.cancel, Some(&shared.abort))
            .await
        {
            if shared.cancel.load(Ordering::Relaxed) {
                return Err(ChunkError::Cancelled);
            }
            break;
        }
        if take < bytes.len() || byte_cap.is_some_and(|cap| pumped >= cap) {
            break;
        }
    }
    drop(guard);
    Ok(())
}

enum CopyPublishError {
    Exists,
    Other(String),
}

fn numbered_candidate(dest: &Path, number: u32) -> PathBuf {
    let parent = dest.parent().unwrap_or_else(|| Path::new("."));
    let stem = dest
        .file_stem()
        .map(|value| value.to_os_string())
        .unwrap_or_else(|| std::ffi::OsString::from("download"));
    let ext = dest.extension().map(|value| value.to_os_string());
    let mut name = stem;
    name.push(format!(" ({number})"));
    if let Some(ext) = &ext {
        name.push(".");
        name.push(ext);
    }
    parent.join(name)
}

async fn finish_publish(part: &Path, published: PathBuf, action: &str) -> Result<PathBuf, String> {
    tokio::fs::remove_file(part)
        .await
        .map_err(|error| format!("cannot remove scratch file after {action}: {error}"))?;
    Ok(published)
}

/// Copies `part` into `candidate` only if the latter does not exist yet.
/// `create_new` makes the existence check atomic, so a concurrent writer can
/// never be overwritten. A partially copied destination is removed on failure.
async fn copy_publish_exclusive(part: &Path, candidate: &Path) -> Result<(), CopyPublishError> {
    let mut target = match tokio::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(candidate)
        .await
    {
        Ok(file) => file,
        Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {
            return Err(CopyPublishError::Exists)
        }
        Err(error) => {
            return Err(CopyPublishError::Other(format!(
                "cannot publish download at {} without overwriting existing files: {error}",
                candidate.display()
            )))
        }
    };
    let copied = async {
        let mut source = tokio::fs::File::open(part)
            .await
            .map_err(|error| format!("cannot read scratch file while publishing: {error}"))?;
        tokio::io::copy(&mut source, &mut target)
            .await
            .map_err(|error| format!("cannot copy download to {}: {error}", candidate.display()))?;
        target
            .sync_all()
            .await
            .map_err(|error| format!("cannot sync download at {}: {error}", candidate.display()))
    }
    .await;
    drop(target);
    if let Err(message) = copied {
        let _ = tokio::fs::remove_file(candidate).await;
        return Err(CopyPublishError::Other(message));
    }
    Ok(())
}

async fn publish_no_clobber(part: &Path, dest: &Path) -> Result<PathBuf, String> {
    publish_no_clobber_using(part, dest, true).await
}

/// Publishes `part` at `dest` without overwriting an existing file. Hard links
/// are preferred because they are atomic and free, but exFAT/FAT32 volumes
/// reject them; there we fall back to an exclusive copy (`create_new`) so a
/// download still completes instead of failing finalization.
async fn publish_no_clobber_using(
    part: &Path,
    dest: &Path,
    allow_hard_link: bool,
) -> Result<PathBuf, String> {
    let mut hard_link = allow_hard_link;
    let mut number: u32 = 0;
    loop {
        let candidate = if number == 0 {
            dest.to_path_buf()
        } else {
            numbered_candidate(dest, number)
        };
        loop {
            if hard_link {
                match tokio::fs::hard_link(part, &candidate).await {
                    Ok(()) => return finish_publish(part, candidate, "linking").await,
                    Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => break,
                    Err(_) => {
                        // Hard links are unavailable on this filesystem; retry
                        // the same candidate through the exclusive-copy path.
                        hard_link = false;
                        continue;
                    }
                }
            }
            match copy_publish_exclusive(part, &candidate).await {
                Ok(()) => return finish_publish(part, candidate, "copying").await,
                Err(CopyPublishError::Exists) => break,
                Err(CopyPublishError::Other(message)) => return Err(message),
            }
        }
        number += 1;
        if number > 1000 {
            return Err("cannot choose a free file name: too many existing copies".to_string());
        }
    }
}

async fn finalize(
    dest: &Path,
    part: &Path,
    expected: Option<&ExpectedChecksum>,
) -> Result<(PathBuf, u64, Option<String>), String> {
    let size = part_size(part).await;
    let digest = if let Some(expected) = expected {
        let path = part.to_path_buf();
        let expected = expected.clone();
        let actual = tokio::task::spawn_blocking(move || checksum::verify_file(&path, &expected))
            .await
            .map_err(|error| format!("checksum task failed: {error}"))?;
        let actual = match actual {
            Ok(digest) => digest,
            Err(error) => {
                if errors::parse(&error).is_some_and(|(code, _)| code == "checksum.mismatch") {
                    // Never publish bytes that failed verification.
                    let _ = tokio::fs::remove_file(part).await;
                }
                // Read/I/O failures keep the scratch file so a retry can write
                // to it or verify it again.
                return Err(errors::tag(error));
            }
        };
        Some(actual)
    } else {
        None
    };

    let published = publish_no_clobber(part, dest).await?;
    Ok((published, size, digest))
}

async fn open_single_stream_response(
    client: &Client,
    req: &mut IdmRequest,
    existing: &mut u64,
    restarted_from_zero: &mut bool,
    part: &Path,
    html_guard: bool,
) -> Result<reqwest::Response, ChunkError> {
    loop {
        if req.cancel.load(Ordering::Relaxed) {
            return Err(ChunkError::Cancelled);
        }
        let target_url = req.probe.final_url.as_str();
        let mut request =
            apply_request_context(client.get(target_url), req.context.as_ref(), target_url);
        if *existing > 0 {
            request = request.header(RANGE, format!("bytes={existing}-"));
            if let Some(validator) = if_range_value(&req.probe.etag, &req.probe.last_modified) {
                request = request.header(reqwest::header::IF_RANGE, validator);
            }
        }
        let response = request.send().await.map_err(|error| {
            let message = format!("download request failed: {error}");
            transport_failure(message)
        })?;
        let status = response.status();
        if !status.is_success() {
            if status == StatusCode::RANGE_NOT_SATISFIABLE {
                let _ = tokio::fs::remove_file(part).await;
                req.resume.clear();
                if *existing > 0 && !*restarted_from_zero {
                    *existing = 0;
                    *restarted_from_zero = true;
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
        if html_guard && is_html_content_type(&header_value(&response, CONTENT_TYPE)) {
            return Err(ChunkError::Fatal(html_page_error()));
        }
        return Ok(response);
    }
}

async fn single_stream_attempt(
    client: &Client,
    req: &mut IdmRequest,
    progress: &Arc<dyn Fn(IdmProgress) + Send + Sync>,
    warned: &AtomicBool,
    opening: Option<OpeningResponse>,
) -> Result<IdmOutcome, ChunkError> {
    let dest = req.dest.clone();
    let part = single_part_path(&dest);
    let rate = RateLimiter::new(req.rate.clone());
    let known_total = req.probe.content_length.unwrap_or(0);
    // Resume only up to the offset persisted as durable. Bytes in `.part`
    // without a matching record may be unsynced (the process died before the
    // first checkpoint) or a stale file, so they are discarded instead of
    // being sent as the resume offset.
    let mut existing = 0_u64;
    let on_disk = part_size(&part).await;
    let mut discard_part = false;
    if let Some(record) = req.resume.first() {
        let matches_plan = req.resume.len() == 1
            && record.start == 0
            && record.index == 0
            && (known_total == 0 || record.end.saturating_add(1) == known_total);
        let durable = record.downloaded;
        let durable_ok = matches_plan
            && durable > 0
            && durable <= on_disk
            && (known_total == 0 || durable <= known_total);
        if durable_ok {
            if durable < on_disk {
                match tokio::fs::OpenOptions::new().write(true).open(&part).await {
                    Ok(file) => match file.set_len(durable).await {
                        Ok(()) => existing = durable,
                        Err(_) => discard_part = true,
                    },
                    Err(_) => discard_part = true,
                }
            } else {
                existing = durable;
            }
        } else {
            discard_part = true;
        }
    } else if on_disk > 0 {
        discard_part = true;
    }
    if discard_part {
        let _ = tokio::fs::remove_file(&part).await;
        req.resume.clear();
        existing = 0;
    }
    if known_total > 0 && existing >= known_total {
        let _ = tokio::fs::remove_file(&part).await;
        req.resume.clear();
        existing = 0;
    }
    // With no strong ETag and no Last-Modified there is no If-Range guard.
    // Compare the local tail against the server before trusting any bytes.
    if existing > 0 && if_range_value(&req.probe.etag, &req.probe.last_modified).is_none() {
        match verify_single_tail(
            client,
            &req.probe.final_url,
            &part,
            existing,
            known_total,
            &req.cancel,
            req.context.as_ref(),
        )
        .await
        {
            Ok(true) => warn_resume_unverified(req, warned),
            Ok(false) => {
                let _ = tokio::fs::remove_file(&part).await;
                req.resume.clear();
                existing = 0;
            }
            Err(error) => return Err(error),
        }
    }

    // A stale `.part` makes the resumed Range unsatisfiable (HTTP 416).
    // Delete the partial file and fetch once from zero instead of looping on
    // the same rejected range; a second rejection is a real server error.
    let mut restarted_from_zero = false;
    let opening = if existing == 0 { opening } else { None };
    let response = match opening {
        Some(open) => {
            let status = open.response.status();
            if status != StatusCode::OK && status != StatusCode::PARTIAL_CONTENT {
                return Err(ChunkError::Fatal(format!(
                    "download received unexpected HTTP {status}"
                )));
            }
            req.resume.clear();
            open.response
        }
        None => {
            open_single_stream_response(
                client,
                req,
                &mut existing,
                &mut restarted_from_zero,
                &part,
                req.context.is_some(),
            )
            .await?
        }
    };
    let status = response.status();
    if status != StatusCode::OK && status != StatusCode::PARTIAL_CONTENT {
        return Err(ChunkError::Fatal(format!(
            "download received unexpected HTTP {status}"
        )));
    }
    if req.context.is_some() && is_html_content_type(&header_value(&response, CONTENT_TYPE)) {
        return Err(ChunkError::Fatal(html_page_error()));
    }
    let response_etag = header_value(&response, ETAG);
    let response_lm = header_value(&response, LAST_MODIFIED);
    let expected_etag = req.probe.etag.clone();
    let expected_lm = req.probe.last_modified.clone();
    let changed = validator_changed(&expected_etag, &expected_lm, &response_etag, &response_lm);

    let mut response_limit: Option<u64> = None;
    let (total, resumed);
    if status == StatusCode::PARTIAL_CONTENT {
        let (range_start, range_end, range_total) =
            parse_content_range(&header_value(&response, CONTENT_RANGE)).ok_or_else(|| {
                ChunkError::Fatal("download received an invalid Content-Range".to_string())
            })?;
        // A server may cap a range reply to a valid shorter prefix. Accept it
        // and stop at its end; the outer retry loop resumes from the durable
        // offset with a new range request.
        if range_start != existing || range_end + 1 > range_total {
            return Err(ChunkError::Fatal(
                "download received an invalid Content-Range".to_string(),
            ));
        }
        response_limit = Some(range_end + 1);
        if changed && existing > 0 {
            return Err(ChunkError::ValidatorChanged {
                etag: if response_etag.trim().is_empty() {
                    expected_etag
                } else {
                    response_etag
                },
                last_modified: if response_lm.trim().is_empty() {
                    expected_lm
                } else {
                    response_lm
                },
                content_length: Some(range_total),
            });
        }
        if known_total > 0 && range_total != known_total && existing > 0 {
            req.probe.content_length = Some(range_total);
            return Err(ChunkError::ValidatorChanged {
                etag: if response_etag.trim().is_empty() {
                    expected_etag
                } else {
                    response_etag
                },
                last_modified: if response_lm.trim().is_empty() {
                    expected_lm
                } else {
                    response_lm
                },
                content_length: Some(range_total),
            });
        }
        if !response_etag.trim().is_empty() {
            req.probe.etag = response_etag;
        }
        if !response_lm.trim().is_empty() {
            req.probe.last_modified = response_lm;
        }
        req.probe.content_length = Some(range_total);
        total = range_total;
        resumed = existing > 0;
    } else {
        // 200 OK carries the whole payload: restart from zero and accept the
        // validators that came with the full response.
        let declared = header_value(&response, CONTENT_LENGTH)
            .trim()
            .parse::<u64>()
            .ok();
        // Without a Content-Length the payload size is unknown. Never fall back
        // to the stale size from an earlier probe: a changed, longer stream
        // would be cut at the old length and reported complete. Restart from
        // zero and finish only on a clean end of stream.
        total = declared.unwrap_or(0);
        if !response_etag.trim().is_empty() {
            req.probe.etag = response_etag;
        }
        if !response_lm.trim().is_empty() {
            req.probe.last_modified = response_lm;
        }
        req.probe.content_length = declared;
        resumed = false;
    }
    if !resumed {
        req.resume.clear();
    }

    let file = tokio::fs::OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(!resumed)
        .open(&part)
        .await
        .map_err(|error| local_write_error("cannot open partial file", &error))?
        .into_std()
        .await;
    let downloaded = if resumed { existing } else { 0 };
    let segment_end = if total > 0 { total - 1 } else { u64::MAX };
    let segment = Arc::new(LiveSegment::new(0, 0, segment_end, downloaded));
    segment.active.store(true, Ordering::Relaxed);
    let shared_arc = Arc::new(Shared {
        total: AtomicU64::new(total),
        downloaded: AtomicU64::new(downloaded),
        transferred: AtomicU64::new(downloaded),
        active: AtomicU64::new(1),
        segments: std::sync::Mutex::new(vec![segment.clone()]),
        cancel: req.cancel.clone(),
        done: AtomicBool::new(false),
        done_notify: Notify::new(),
        abort: AtomicBool::new(false),
        worker_limit: AtomicUsize::new(1),
        opening_active: AtomicBool::new(false),
        ceiling: AtomicUsize::new(1),
        limit_notify: Notify::new(),
        overload_seq: AtomicU64::new(0),
        writer_error: StdMutex::new(None),
    });
    let (writer, writer_handle) = spawn_writer(file, shared_arc.clone());
    let reporter = spawn_reporter(shared_arc.clone(), progress.clone());

    let mut stream = response.bytes_stream();
    let mut paused = false;
    let mut failure: Option<ChunkError> = None;
    let mut offset = downloaded;
    loop {
        if req.cancel.load(Ordering::Relaxed) {
            paused = true;
            break;
        }
        if shared_arc.abort.load(Ordering::Relaxed) {
            break;
        }
        let item = match tokio::time::timeout(CANCEL_POLL_INTERVAL, stream.next()).await {
            Ok(item) => item,
            Err(_) => continue,
        };
        let Some(item) = item else {
            break;
        };
        if req.cancel.load(Ordering::Relaxed) {
            paused = true;
            break;
        }
        if shared_arc.abort.load(Ordering::Relaxed) {
            break;
        }
        let bytes = match item {
            Ok(bytes) => bytes,
            Err(error) => {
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
        let limit = response_limit.unwrap_or(total);
        let remaining = if limit > 0 {
            limit.saturating_sub(offset)
        } else {
            u64::MAX
        };
        if remaining == 0 {
            break;
        }
        let take = (bytes.len() as u64).min(remaining) as usize;
        if let Err(error) = writer
            .write(&shared_arc, Some(0), offset, bytes[..take].to_vec())
            .await
        {
            failure = Some(error);
            break;
        }
        offset += take as u64;
        if let Ok(mut b) = segment.bounds.lock() {
            b.received = offset;
            b.reserved = offset;
        }
        if !rate
            .consume_interruptible(take as u64, &req.cancel, Some(&shared_arc.abort))
            .await
        {
            if req.cancel.load(Ordering::Relaxed) {
                paused = true;
            }
            break;
        }
        if take < bytes.len() {
            break;
        }
    }
    drop(stream);

    let writer_result = finish_writer(writer, writer_handle, &shared_arc).await;
    shared_arc.done.store(true, Ordering::Relaxed);
    shared_arc.done_notify.notify_one();
    let _ = reporter.await;
    let durable = shared_arc.downloaded.load(Ordering::Relaxed);
    let record = SegmentRecord {
        index: 0,
        start: 0,
        end: total.saturating_sub(1),
        downloaded: durable,
    };
    if let Err(message) = writer_result {
        return Err(ChunkError::Fatal(message));
    }
    req.resume = vec![record.clone()];
    if let Some(error) = failure {
        return Err(error);
    }
    if paused {
        return Ok(IdmOutcome::Paused {
            segments: vec![record],
        });
    }
    if total > 0 && durable != total {
        return Err(ChunkError::Transient {
            message: format!("download ended early ({durable}/{total} bytes); partial file kept"),
            retry_after: None,
        });
    }

    let (path, bytes, digest) = finalize(&dest, &part, req.expected_checksum.as_ref())
        .await
        .map_err(ChunkError::Fatal)?;
    Ok(IdmOutcome::Completed {
        path,
        bytes,
        checksum: digest,
        resumed,
    })
}

async fn single_stream(
    client: Client,
    mut req: IdmRequest,
    progress: Arc<dyn Fn(IdmProgress) + Send + Sync>,
    warned: &AtomicBool,
    mut opening: Option<OpeningResponse>,
) -> Result<IdmOutcome, String> {
    if req.cancel.load(Ordering::Relaxed) {
        return Ok(IdmOutcome::Paused {
            segments: req.resume.clone(),
        });
    }
    let part = single_part_path(&req.dest);
    let mut retries: u32 = 0;
    let mut validator_restart = false;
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
        let failure =
            match single_stream_attempt(&client, &mut req, &progress, warned, opening.take()).await
            {
                Ok(outcome) => return Ok(outcome),
                Err(ChunkError::ValidatorChanged {
                    etag,
                    last_modified,
                    content_length,
                }) => {
                    if validator_restart {
                        return Err(
                            "remote file changed during download; restart the download".to_string()
                        );
                    }
                    validator_restart = true;
                    let _ = tokio::fs::remove_file(&part).await;
                    req.resume.clear();
                    if !etag.trim().is_empty() {
                        req.probe.etag = etag;
                    }
                    if !last_modified.trim().is_empty() {
                        req.probe.last_modified = last_modified;
                    }
                    if let Some(new_total) = content_length.filter(|total| *total > 0) {
                        req.probe.content_length = Some(new_total);
                    }
                    retries = 0;
                    continue;
                }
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
                        "download failed: server does not support the requested transfer"
                            .to_string(),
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
                Err(ChunkError::Refused { message }) => return Err(message),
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
        // Publish the totals as soon as the transfer headers are known so the
        // UI can leave the indeterminate "preparing" state immediately
        // instead of waiting for the first periodic tick.
        progress(IdmProgress {
            downloaded_bytes: shared.downloaded.load(Ordering::Relaxed),
            total_bytes: shared.total.load(Ordering::Relaxed),
            speed_bps: 0,
            connections_active: shared.active.load(Ordering::Relaxed) as u32,
            segments: shared.telemetry(),
        });
        let mut samples: VecDeque<(Instant, u64)> = VecDeque::new();
        samples.push_back((Instant::now(), shared.transferred.load(Ordering::Relaxed)));
        loop {
            // Waking on completion removes the up-to-250 ms reporter tail
            // that dominated small files; periodic ticks stay at 250 ms.
            tokio::select! {
                _ = tokio::time::sleep(Duration::from_millis(250)) => {}
                _ = shared.done_notify.notified() => break,
            }
            let downloaded = shared.downloaded.load(Ordering::Relaxed);
            let transferred = shared.transferred.load(Ordering::Relaxed);
            let now = Instant::now();
            samples.push_back((now, transferred));
            // Smooth throughput over a 4-second sliding window so periodic
            // writes and short stalls do not show as spikes.
            while samples.len() > 1
                && now.duration_since(samples.front().unwrap().0) >= Duration::from_secs(4)
            {
                samples.pop_front();
            }
            let speed = match samples.front() {
                Some((oldest_at, oldest_bytes)) => {
                    let elapsed = now.duration_since(*oldest_at).as_secs_f64();
                    if elapsed > 0.0 {
                        ((transferred.saturating_sub(*oldest_bytes)) as f64 / elapsed) as u64
                    } else {
                        0
                    }
                }
                None => 0,
            };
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
#[allow(dead_code)]
pub async fn download<F>(req: IdmRequest, progress: F) -> Result<IdmOutcome, String>
where
    F: Fn(IdmProgress) + Send + Sync + 'static,
{
    download_started(req, None, progress).await
}

/// Like [`download`], but consumes the response opened by [`open_probe`] as
/// the first segment or single-stream body instead of issuing a second request
/// for byte zero.
pub async fn download_started<F>(
    req: IdmRequest,
    opening: Option<OpeningResponse>,
    progress: F,
) -> Result<IdmOutcome, String>
where
    F: Fn(IdmProgress) + Send + Sync + 'static,
{
    download_started_with_client(req, opening, None, progress).await
}

/// Like [`download_started`], but reuses an already-built client (including a
/// captured-context client) when one is supplied. The opener, segment workers
/// and mirror retries then share the pooled sockets the probe already warmed.
pub(crate) async fn download_started_with_client<F>(
    mut req: IdmRequest,
    mut opening: Option<OpeningResponse>,
    client: Option<Client>,
    progress: F,
) -> Result<IdmOutcome, String>
where
    F: Fn(IdmProgress) + Send + Sync + 'static,
{
    let progress: Arc<dyn Fn(IdmProgress) + Send + Sync> = Arc::new(progress);
    let warned_once = AtomicBool::new(false);
    if req.cancel.load(Ordering::Relaxed) {
        return Ok(IdmOutcome::Paused {
            segments: req.resume.clone(),
        });
    }
    let html_guard = req.context.is_some();
    if html_guard && is_html_content_type(&req.probe.content_type) {
        return Err(html_page_error());
    }
    let client = match client {
        Some(client) => client,
        None => {
            let proxy = if req.proxy.trim().is_empty() {
                None
            } else {
                Some(req.proxy.as_str())
            };
            match req.context.as_ref() {
                Some(context) => build_context_client(proxy, context, req.connections)?,
                None => build_download_client(proxy, req.connections)?,
            }
        }
    };
    let mut total = req.probe.content_length.unwrap_or(0);

    if !req.probe.accepts_ranges || total == 0 || req.connections <= 1 {
        return single_stream(client, req, progress, &warned_once, opening).await;
    }

    let mut restart_from_zero = false;
    let mut range_restart_used = false;
    let mut validator_restart_used = false;
    let mut whole_attempt: u32 = 0;
    let mut range_unsupported_streak: u32 = 0;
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
        let mut trusted_resume = resume_valid && store_size == total;
        if trusted_resume {
            for record in &attempt_resume {
                resume_progress.insert(record.index, record.downloaded);
            }
            // Without a strong validator there is no If-Range guard. Compare
            // the tail of every resumable segment against the server first.
            let check_records: Vec<SegmentRecord> = segments
                .iter()
                .filter_map(|segment| {
                    let length = segment.end.saturating_sub(segment.start) + 1;
                    let downloaded = resume_progress
                        .get(&segment.index)
                        .copied()
                        .unwrap_or(0)
                        .min(length);
                    (downloaded > 0).then_some(SegmentRecord {
                        index: segment.index,
                        start: segment.start,
                        end: segment.end,
                        downloaded,
                    })
                })
                .collect();
            if !check_records.is_empty()
                && if_range_value(&req.probe.etag, &req.probe.last_modified).is_none()
            {
                let verified = match verify_segment_tails(
                    &client,
                    &req.probe.final_url,
                    &store,
                    &check_records,
                    total,
                    &req.cancel,
                    req.context.as_ref(),
                )
                .await
                {
                    Ok(verified) => verified,
                    Err(ChunkError::Cancelled) => {
                        return Ok(IdmOutcome::Paused {
                            segments: req.resume.clone(),
                        });
                    }
                    Err(ChunkError::RangeRejected) | Err(ChunkError::RangeUnsupported) => false,
                    Err(ChunkError::ValidatorChanged { .. }) => false,
                    Err(ChunkError::Fatal(message)) => return Err(message),
                    Err(ChunkError::Transient { message, .. })
                    | Err(ChunkError::Overloaded { message, .. })
                    | Err(ChunkError::Refused { message }) => return Err(message),
                };
                if verified {
                    warn_resume_unverified(&req, &warned_once);
                } else {
                    trusted_resume = false;
                    resume_progress.clear();
                }
            }
        }
        // Keep a trusted scratch file intact; replace only untrusted or
        // missing bytes with a fresh sparse file of the expected length.
        let scratch = if trusted_resume {
            tokio::fs::OpenOptions::new()
                .create(true)
                .truncate(false)
                .write(true)
                .open(&store)
                .await
                .map_err(|error| format!("cannot open scratch file: {error}"))?
        } else {
            let scratch = tokio::fs::File::create(&store)
                .await
                .map_err(|error| format!("cannot create scratch file: {error}"))?;
            scratch
                .set_len(total)
                .await
                .map_err(|error| format!("cannot preallocate scratch file: {error}"))?;
            scratch
        };
        let scratch = scratch.into_std().await;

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
        let remembered = remembered_host_limit(&req.probe.final_url);
        let (worker_count, start_limit, ceiling) =
            initial_connection_plan(requested_workers, initial_len, remembered);
        let shared = Arc::new(Shared {
            total: AtomicU64::new(total),
            downloaded: AtomicU64::new(initial_downloaded),
            transferred: AtomicU64::new(initial_downloaded),
            active: AtomicU64::new(0),
            segments: std::sync::Mutex::new(live),
            cancel: req.cancel.clone(),
            done: AtomicBool::new(false),
            done_notify: Notify::new(),
            abort: AtomicBool::new(false),
            worker_limit: AtomicUsize::new(start_limit),
            opening_active: AtomicBool::new(false),
            ceiling: AtomicUsize::new(ceiling),
            limit_notify: Notify::new(),
            overload_seq: AtomicU64::new(0),
            writer_error: StdMutex::new(None),
        });
        let (writer, writer_handle) = spawn_writer(scratch, shared.clone());
        let reporter = spawn_reporter(shared.clone(), progress.clone());
        let ramp_handle = spawn_ramp(shared.clone(), req.probe.final_url.clone(), worker_count);

        let opening_ready = if initial_downloaded == 0 {
            opening
                .take()
                .filter(|open| open.ranged && open.total == total)
        } else {
            None
        };
        let queue_items: Vec<usize> = if opening_ready.is_some() {
            (1..initial_len).collect()
        } else {
            (0..initial_len).collect()
        };
        let queue = Arc::new(Mutex::new(VecDeque::from_iter(queue_items)));
        let mut handles = Vec::new();
        let rate = RateLimiter::new(req.rate.clone());
        if let Some(open) = opening_ready {
            let shared = shared.clone();
            let writer = writer.clone();
            let queue = queue.clone();
            let rate = rate.clone();
            let expected_etag = req.probe.etag.clone();
            let expected_lm = req.probe.last_modified.clone();
            let opening_slot = OpeningSlot::activate(shared.clone());
            handles.push(tokio::spawn(async move {
                let _opening_slot = opening_slot;
                if html_guard && is_html_content_type(&header_value(&open.response, CONTENT_TYPE)) {
                    return Err(ChunkError::Fatal(html_page_error()));
                }
                let response = open.response;
                let status = response.status();
                let parsed_range = (status == StatusCode::PARTIAL_CONTENT)
                    .then(|| parse_content_range(&header_value(&response, CONTENT_RANGE)))
                    .flatten();
                // The opening reply may cover all of segment zero or a capped
                // prefix (bytes 0..=end). Either way its bytes are written as
                // segment zero; a capped prefix is completed from its offset.
                let open_len = match parsed_range {
                    Some((0, end, range_total)) if range_total == total => Some(end + 1),
                    _ => None,
                };
                let Some(open_len) = open_len else {
                    queue.lock().await.push_front(0);
                    return Ok(());
                };
                let response_etag = header_value(&response, ETAG);
                let response_lm = header_value(&response, LAST_MODIFIED);
                if validator_changed(&expected_etag, &expected_lm, &response_etag, &response_lm) {
                    queue.lock().await.push_front(0);
                    return Ok(());
                }
                let segment = {
                    let segments = shared.segments.lock().unwrap();
                    segments[0].clone()
                };
                let result = pump_response(
                    response,
                    &segment,
                    &shared,
                    &writer,
                    0,
                    &rate,
                    html_guard,
                    Some(open_len),
                )
                .await;
                let (received, length) = segment.progress_pair();
                if received >= length {
                    return Ok(());
                }
                match result {
                    Err(ChunkError::Cancelled) => Err(ChunkError::Cancelled),
                    Err(ChunkError::Fatal(message)) => {
                        shared.abort.store(true, Ordering::Relaxed);
                        Err(ChunkError::Fatal(message))
                    }
                    _ => {
                        queue.lock().await.push_front(0);
                        Ok(())
                    }
                }
            }));
        }
        for worker_id in 0..worker_count {
            let client = client.clone();
            let url = req.probe.final_url.clone();
            let etag = req.probe.etag.clone();
            let last_modified = req.probe.last_modified.clone();
            let context = req.context.clone();
            let shared = shared.clone();
            let writer = writer.clone();
            let queue = queue.clone();
            let rate = rate.clone();
            handles.push(tokio::spawn(async move {
                let source = ChunkSource {
                    client: &client,
                    url: &url,
                    etag: &etag,
                    last_modified: &last_modified,
                    html_guard,
                    context: context.as_ref(),
                };
                'worker: loop {
                    // Wait for the ramp before taking work; a lowered limit
                    // pauses higher workers instead of discarding them.
                    loop {
                        if shared.abort.load(Ordering::Relaxed)
                            || shared.cancel.load(Ordering::Relaxed)
                        {
                            break 'worker;
                        }
                        if worker_id < shared.worker_slot_limit() {
                            break;
                        }
                        if !shared.has_pending_work() {
                            break 'worker;
                        }
                        let _ =
                            tokio::time::timeout(RAMP_POLL, shared.limit_notify.notified()).await;
                    }
                    let next_index = { queue.lock().await.pop_front() };
                    let index = match next_index {
                        Some(idx) => idx,
                        None => match shared.steal_work(MIN_STEAL_BYTES) {
                            Some(idx) => idx,
                            None => {
                                // Another worker may be retrying or paused with
                                // unfinished work; stay available instead of
                                // exiting and stranding that segment.
                                if shared.has_pending_work() {
                                    tokio::time::sleep(RAMP_POLL).await;
                                    continue 'worker;
                                }
                                break 'worker;
                            }
                        },
                    };
                    loop {
                        if shared.abort.load(Ordering::Relaxed)
                            || shared.cancel.load(Ordering::Relaxed)
                        {
                            break 'worker;
                        }
                        if worker_id >= shared.worker_slot_limit() {
                            queue.lock().await.push_front(index);
                            continue 'worker;
                        }
                        let before = segment_downloaded(&shared, index);
                        let others_before = shared.progress_except(index);
                        let epoch = shared.overload_seq.load(Ordering::Relaxed);
                        let overload_retry =
                            match download_chunk(&source, &shared, &writer, index, &rate).await {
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
                                Err(ChunkError::ValidatorChanged {
                                    etag,
                                    last_modified,
                                    content_length,
                                }) => {
                                    shared.abort.store(true, Ordering::Relaxed);
                                    return Err(ChunkError::ValidatorChanged {
                                        etag,
                                        last_modified,
                                        content_length,
                                    });
                                }
                                Err(ChunkError::Refused { message }) => {
                                    // A 403 is a connection-limit refusal only when
                                    // another segment is still progressing; alone
                                    // it is an authorization failure.
                                    if shared.progress_except(index) > others_before {
                                        Some((None, message))
                                    } else {
                                        shared.abort.store(true, Ordering::Relaxed);
                                        return Err(ChunkError::Fatal(message));
                                    }
                                }
                                Err(ChunkError::Overloaded {
                                    message,
                                    retry_after,
                                }) => Some((retry_after, message)),
                                Err(ChunkError::Transient {
                                    message,
                                    retry_after,
                                }) => {
                                    let after = segment_downloaded(&shared, index);
                                    if after > before {
                                        shared.reset_segment_attempts(index);
                                    }
                                    let attempts = shared.bump_segment_attempt(index);
                                    if attempts >= MAX_SEGMENT_TRANSIENT_ATTEMPTS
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
                                            attempts.saturating_sub(1),
                                            400,
                                            MAX_BACKOFF,
                                        ),
                                    };
                                    if !sleep_cancel_aware(
                                        &shared.cancel,
                                        Some(&shared.abort),
                                        delay,
                                    )
                                    .await
                                    {
                                        return Ok(());
                                    }
                                    continue;
                                }
                            };
                        if let Some((retry_after, message)) = overload_retry {
                            let after = segment_downloaded(&shared, index);
                            if after > before {
                                shared.reset_segment_attempts(index);
                            }
                            let attempts = shared.bump_segment_attempt(index);
                            if let Some(new_limit) = shared.note_overload(epoch) {
                                remember_host_limit(&url, new_limit);
                            }
                            if attempts >= MAX_SEGMENT_OVERLOAD_ATTEMPTS
                                || shared.cancel.load(Ordering::Relaxed)
                                || shared.abort.load(Ordering::Relaxed)
                            {
                                if shared.cancel.load(Ordering::Relaxed)
                                    || shared.abort.load(Ordering::Relaxed)
                                {
                                    return Ok(());
                                }
                                shared.abort.store(true, Ordering::Relaxed);
                                return Err(ChunkError::Overloaded {
                                    message,
                                    retry_after,
                                });
                            }
                            queue.lock().await.push_front(index);
                            let delay = match retry_after {
                                Some(delay) => delay.min(MAX_RETRY_AFTER),
                                None => {
                                    jittered_backoff(attempts.saturating_sub(1), 400, MAX_BACKOFF)
                                }
                            };
                            if !sleep_cancel_aware(&shared.cancel, Some(&shared.abort), delay).await
                            {
                                return Ok(());
                            }
                            break;
                        }
                    }
                }
                Ok(())
            }));
        }

        let mut fatal_message: Option<String> = None;
        let mut transient_error: Option<(String, Option<Duration>)> = None;
        let mut validator_change: Option<(String, String, Option<u64>)> = None;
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
                Ok(Err(ChunkError::ValidatorChanged {
                    etag,
                    last_modified,
                    content_length,
                })) => {
                    if validator_change.is_none() {
                        validator_change = Some((etag, last_modified, content_length));
                    }
                }
                Ok(Err(ChunkError::Fatal(message))) => {
                    if fatal_message.is_none() {
                        fatal_message = Some(message);
                    }
                }
                Ok(Err(ChunkError::Transient {
                    message,
                    retry_after,
                }))
                | Ok(Err(ChunkError::Overloaded {
                    message,
                    retry_after,
                })) => {
                    if transient_error.is_none() {
                        transient_error = Some((message, retry_after));
                    }
                }
                Ok(Err(ChunkError::Refused { message })) => {
                    if fatal_message.is_none() {
                        fatal_message = Some(message);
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
        ramp_handle.abort();

        // Sync everything the workers queued and publish final durable offsets
        // before deciding on the outcome or stopping the progress reporter.
        let writer_result = finish_writer(writer, writer_handle, &shared).await;
        shared.done.store(true, Ordering::Relaxed);
        shared.done_notify.notify_one();
        let _ = reporter.await;
        writer_result?;

        let cancelled = shared.cancel.load(Ordering::Relaxed);
        if cancelled {
            return Ok(IdmOutcome::Paused {
                segments: shared.records(),
            });
        }
        if let Some((etag, last_modified, content_length)) = validator_change {
            if validator_restart_used {
                return Err("remote file changed during download; restart the download".to_string());
            }
            validator_restart_used = true;
            let mut stale = shared.records();
            stale.extend_from_slice(&req.resume);
            cleanup_segment_parts(&req.dest, &stale).await;
            resume_cursor.clear();
            restart_from_zero = true;
            range_restart_used = false;
            if !etag.trim().is_empty() {
                req.probe.etag = etag;
            }
            if !last_modified.trim().is_empty() {
                req.probe.last_modified = last_modified;
            }
            if let Some(new_total) = content_length.filter(|size| *size > 0) {
                if new_total != total {
                    total = new_total;
                    req.probe.content_length = Some(new_total);
                }
            }
            continue;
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
            // A stray 200 reply to a Range request is a bad node, not proof
            // that the server lacks range support. Keep durable progress and
            // retry on fresh connections; fall back to a single stream only
            // when the reply repeats with no progress (and therefore no 206).
            let progressed = shared.downloaded.load(Ordering::Relaxed) > initial_downloaded;
            if progressed {
                range_unsupported_streak = 0;
            }
            range_unsupported_streak += 1;
            if range_unsupported_streak < 2 {
                resume_cursor = shared.records();
                restart_from_zero = false;
                continue;
            }
            let mut stale = shared.records();
            stale.extend_from_slice(&req.resume);
            cleanup_segment_parts(&req.dest, &stale).await;
            return single_stream(client, req, progress, &warned_once, None).await;
        }
        if let Some(message) = fatal_message {
            return Err(message);
        }
        if let Some((message, retry_after)) = transient_error {
            if shared.downloaded.load(Ordering::Relaxed) > initial_downloaded {
                whole_attempt = 0;
            }
            if whole_attempt >= WHOLE_JOB_RETRIES {
                return Err(message);
            }
            let delay = match retry_after {
                Some(delay) => delay.min(MAX_RETRY_AFTER),
                None => jittered_backoff(whole_attempt, 1000, MAX_BACKOFF),
            };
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
            let (downloaded, length) = segment.durable_pair();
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

        let (path, bytes, digest) =
            finalize(&req.dest, &store, req.expected_checksum.as_ref()).await?;
        return Ok(IdmOutcome::Completed {
            path,
            bytes,
            checksum: digest,
            resumed: initial_downloaded > 0,
        });
    }
}

#[cfg(test)]
mod tests {
    type RangeLog = Arc<StdMutex<Vec<Option<(usize, usize)>>>>;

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
        // A 4 MiB file can now use all 12 requested connections instead of
        // being limited to four 1 MiB chunks.
        assert!(plan_segments(4 * 1024 * 1024, 12).len() >= 12);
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
    fn disposition_parser_prefers_extended_and_respects_quotes() {
        assert_eq!(
            filename_from_disposition(
                "attachment; filename=\"fallback.pdf\"; filename*=UTF-8''real%20name.pdf"
            )
            .as_deref(),
            Some("real name.pdf")
        );
        assert_eq!(
            filename_from_disposition("attachment; filename=\"semi;colon.txt\"").as_deref(),
            Some("semi;colon.txt")
        );
        assert_eq!(
            filename_from_disposition("attachment; filename*=UTF-8'en'spaced%20name.txt")
                .as_deref(),
            Some("spaced name.txt")
        );
        assert_eq!(
            filename_from_disposition("attachment; FILENAME=\"a\\\"b.txt\"").as_deref(),
            Some("a\"b.txt")
        );
        assert_eq!(
            filename_from_disposition("attachment; filename*=UTF-8''; filename=\"fallback.txt\"")
                .as_deref(),
            Some("fallback.txt")
        );
        assert_eq!(filename_from_disposition("inline"), None);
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

    fn request_headers(text: &str) -> String {
        text.lines()
            .skip(1)
            .take_while(|line| !line.trim().is_empty())
            .map(|line| line.to_ascii_lowercase())
            .collect::<Vec<_>>()
            .join("\n")
    }

    fn serve_once_echo_headers(host: &str) -> (String, std::thread::JoinHandle<String>) {
        let listener = TcpListener::bind((host, 0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        let handle = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut request = Vec::new();
            let mut buffer = [0_u8; 4096];
            loop {
                let read = stream.read(&mut buffer).unwrap_or(0);
                if read == 0 {
                    break;
                }
                request.extend_from_slice(&buffer[..read]);
                if request.windows(4).any(|window| window == b"\r\n\r\n") {
                    break;
                }
            }
            let headers = request_headers(&String::from_utf8_lossy(&request));
            let body = headers.as_bytes();
            let response = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            let _ = stream.write_all(response.as_bytes());
            let _ = stream.write_all(body);
            headers
        });
        (format!("http://{host}:{port}/file.bin"), handle)
    }

    fn context_for_test() -> crate::models::RequestContext {
        context_for_url("https://site.example/file.bin")
    }

    fn context_for_url(url: &str) -> crate::models::RequestContext {
        crate::models::RequestContext {
            referrer: "https://site.example/page?x=1".to_string(),
            user_agent: "ZylraCaptureTest/1.0".to_string(),
            cookie: "session=abc123; theme=dark".to_string(),
            captured_url: url.to_string(),
        }
    }

    #[test]
    fn is_html_content_type_recognizes_html_documents() {
        assert!(is_html_content_type("text/html; charset=utf-8"));
        assert!(is_html_content_type("  TEXT/HTML "));
        assert!(is_html_content_type("application/xhtml+xml"));
        assert!(!is_html_content_type("application/octet-stream"));
        assert!(!is_html_content_type("text/plain"));
        assert!(!is_html_content_type(""));
    }

    #[test]
    fn idle_pool_budget_matches_connections() {
        assert_eq!(idle_pool_budget(0), 1);
        assert_eq!(idle_pool_budget(1), 1);
        assert_eq!(idle_pool_budget(4), 4);
        assert_eq!(idle_pool_budget(16), 16);
        assert_eq!(idle_pool_budget(32), 32);
        assert_eq!(idle_pool_budget(64), 32);
    }

    #[test]
    fn client_cache_key_includes_connections() {
        let fast = Duration::from_secs(10);
        let read = Duration::from_secs(30);
        assert_ne!(
            client_cache_key(None, fast, read, idle_pool_budget(1)),
            client_cache_key(None, fast, read, idle_pool_budget(4))
        );
        assert!(build_download_client(None, 4).is_ok());
        assert!(build_download_client(None, 4).is_ok());
    }

    #[test]
    fn control_chars_in_context_are_rejected() {
        let base = context_for_test();
        let bad_referrer = crate::models::RequestContext {
            referrer: "https://site.example/\r\nX-Evil: 1".to_string(),
            ..base.clone()
        };
        assert!(build_context_client(None, &bad_referrer, 4).is_err());
        let bad_agent = crate::models::RequestContext {
            user_agent: "agent\0evil".to_string(),
            ..base.clone()
        };
        assert!(build_context_client(None, &bad_agent, 4).is_err());
        let bad_cookie = crate::models::RequestContext {
            cookie: "a=1\r\nb=2".to_string(),
            ..base.clone()
        };
        assert!(build_context_client(None, &bad_cookie, 4).is_err());
        assert!(build_context_client(None, &base, 4).is_ok());
    }

    #[tokio::test]
    async fn context_client_sends_referrer_user_agent_and_cookie() {
        let (url, handle) = serve_once_echo_headers("127.0.0.1");
        let context = context_for_url(&url);
        let client = build_context_client(None, &context, 4).unwrap();
        let body = apply_request_context(client.get(&url), Some(&context), &url)
            .send()
            .await
            .unwrap()
            .text()
            .await
            .unwrap();
        let echoed = handle.join().unwrap();
        assert_eq!(body, echoed);
        assert!(echoed.contains("referer: https://site.example/page?x=1"));
        assert!(echoed.contains("user-agent: zylracapturetest/1.0"));
        assert!(echoed.contains("cookie: session=abc123; theme=dark"));
    }

    #[tokio::test]
    async fn captured_context_headers_never_reach_another_origin() {
        let (origin_a, handle_a) = serve_once_echo_headers("127.0.0.1");
        let (origin_b, handle_b) = serve_once_echo_headers("127.0.0.1");
        let context = context_for_url(&origin_a);
        let client = build_context_client(None, &context, 4).unwrap();

        let first = apply_request_context(client.get(&origin_a), Some(&context), &origin_a)
            .send()
            .await
            .unwrap()
            .text()
            .await
            .unwrap();
        let second = apply_request_context(client.get(&origin_b), Some(&context), &origin_b)
            .send()
            .await
            .unwrap()
            .text()
            .await
            .unwrap();
        handle_a.join().unwrap();
        handle_b.join().unwrap();
        assert!(first.contains("cookie: session=abc123; theme=dark"));
        assert!(
            !second.contains("cookie:"),
            "cookie leaked to a second origin: {second}"
        );
        assert!(
            !second.contains("zylracapturetest/1.0"),
            "captured user agent leaked to a second origin: {second}"
        );
        assert!(
            !second.contains("site.example/page"),
            "captured referrer leaked to a second origin: {second}"
        );
    }

    #[tokio::test]
    async fn cross_host_redirect_strips_sensitive_headers_but_same_host_keeps_them() {
        // Cross-host: 127.0.0.1 -> localhost, using the same port.
        let (target_url, target_handle) = serve_once_echo_headers("localhost");
        let target_port = target_url
            .split(':')
            .next_back()
            .and_then(|value| value.split('/').next())
            .unwrap()
            .to_string();
        let first = TcpListener::bind("127.0.0.1:0").unwrap();
        let first_port = first.local_addr().unwrap().port();
        let location = format!("http://localhost:{target_port}/target");
        let first_handle = std::thread::spawn(move || {
            let (mut stream, _) = first.accept().unwrap();
            let mut request = Vec::new();
            let mut buffer = [0_u8; 2048];
            loop {
                let read = stream.read(&mut buffer).unwrap_or(0);
                if read == 0 {
                    break;
                }
                request.extend_from_slice(&buffer[..read]);
                if request.windows(4).any(|window| window == b"\r\n\r\n") {
                    break;
                }
            }
            let response = format!(
                "HTTP/1.1 302 Found\r\nLocation: {location}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
            );
            let _ = stream.write_all(response.as_bytes());
            request_headers(&String::from_utf8_lossy(&request))
        });
        let initial_url = format!("http://127.0.0.1:{first_port}/start");
        let context = context_for_url(&initial_url);
        let client = build_context_client(None, &context, 4).unwrap();
        let body = apply_request_context(client.get(&initial_url), Some(&context), &initial_url)
            .header(reqwest::header::AUTHORIZATION, "Bearer secret-token")
            .send()
            .await
            .unwrap()
            .text()
            .await
            .unwrap();
        let initial = first_handle.join().unwrap();
        let redirected = target_handle.join().unwrap();
        assert!(initial.contains("cookie: session=abc123"));
        assert!(initial.contains("authorization: bearer secret-token"));
        assert_eq!(body, redirected);
        assert!(
            !redirected.contains("cookie:"),
            "cookie leaked: {redirected}"
        );
        assert!(
            !redirected.contains("authorization:"),
            "authorization leaked: {redirected}"
        );

        // Same-origin (same host and port) redirect preserves Cookie and Authorization.
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let same_origin = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut buffer = [0_u8; 2048];
            let _ = stream.read(&mut buffer);
            let response = format!(
                "HTTP/1.1 302 Found\r\nLocation: http://127.0.0.1:{port}/target\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
            );
            let _ = stream.write_all(response.as_bytes());
            drop(stream);
            let (mut stream, _) = listener.accept().unwrap();
            let mut request = Vec::new();
            let mut buffer = [0_u8; 2048];
            loop {
                let read = stream.read(&mut buffer).unwrap_or(0);
                if read == 0 {
                    break;
                }
                request.extend_from_slice(&buffer[..read]);
                if request.windows(4).any(|window| window == b"\r\n\r\n") {
                    break;
                }
            }
            let headers = request_headers(&String::from_utf8_lossy(&request));
            let response = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                headers.len(),
                headers
            );
            let _ = stream.write_all(response.as_bytes());
            headers
        });
        let same_url = format!("http://127.0.0.1:{port}/start");
        let context = context_for_url(&same_url);
        let client = build_context_client(None, &context, 4).unwrap();
        let body = apply_request_context(client.get(&same_url), Some(&context), &same_url)
            .header(reqwest::header::AUTHORIZATION, "Bearer same-host")
            .send()
            .await
            .unwrap()
            .text()
            .await
            .unwrap();
        let same_origin = same_origin.join().unwrap();
        assert_eq!(body, same_origin);
        assert!(same_origin.contains("cookie: session=abc123"));
        assert!(same_origin.contains("authorization: bearer same-host"));
    }

    #[tokio::test]
    async fn download_started_rejects_html_probe_for_context_job() {
        let dir =
            std::env::temp_dir().join(format!("zylra-idm-html-context-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let probe = ProbeResult {
            url: "https://site.example/login".to_string(),
            final_url: "https://site.example/login".to_string(),
            content_length: Some(1024),
            accepts_ranges: true,
            etag: String::new(),
            last_modified: String::new(),
            content_type: "text/html; charset=utf-8".to_string(),
            file_name: "login.html".to_string(),
            requires_https: true,
        };
        let error = download(
            IdmRequest {
                dest: dir.join("login.html"),
                probe,
                connections: 4,
                rate: rate_handle(None),
                proxy: String::new(),
                expected_checksum: None,
                resume: Vec::new(),
                cancel: Arc::new(AtomicBool::new(false)),
                context: Some(context_for_test()),
                warn: None,
            },
            |_| {},
        )
        .await
        .unwrap_err();
        assert!(
            error.starts_with("download.html_page:"),
            "unexpected error: {error}"
        );
        assert!(!dir.join("login.html").exists());
        let _ = std::fs::remove_dir_all(dir);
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

    /// Accepts one request, sends headers and `prefix` body bytes, then holds
    /// the connection open without sending the rest of the declared payload.
    fn serve_stalled_body(total: usize, prefix: usize, ranged: bool, stall: Duration) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        std::thread::spawn(move || {
            let Ok((mut stream, _)) = listener.accept() else {
                return;
            };
            let _ = read_request(&mut stream);
            let header = if ranged {
                format!(
                    "HTTP/1.1 206 Partial Content\r\nContent-Length: {total}\r\nContent-Range: bytes 0-{}/{total}\r\nAccept-Ranges: bytes\r\nConnection: close\r\n\r\n",
                    total - 1
                )
            } else {
                format!("HTTP/1.1 200 OK\r\nContent-Length: {total}\r\nConnection: close\r\n\r\n")
            };
            if stream.write_all(header.as_bytes()).is_err() {
                return;
            }
            let sent = vec![0x5a_u8; prefix.min(total)];
            if stream.write_all(&sent).is_err() {
                return;
            }
            std::thread::sleep(stall);
        });
        format!("http://{address}/stalled.bin")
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
                expected_checksum: Some(ExpectedChecksum {
                    algorithm: checksum::ChecksumAlgorithm::Sha256,
                    digest: digest.clone(),
                }),
                resume: Vec::new(),
                cancel: Arc::new(AtomicBool::new(false)),
                context: None,
                warn: None,
            },
            |_| {},
        )
        .await
        .unwrap();
        match outcome {
            IdmOutcome::Completed {
                bytes, checksum, ..
            } => {
                assert_eq!(bytes, body.len() as u64);
                assert_eq!(checksum.as_deref(), Some(digest.as_str()));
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
    async fn checksum_verification_supports_md5_and_removes_mismatched_files() {
        let body: Vec<u8> = (0..(1024 * 1024))
            .map(|index| (index % 233) as u8)
            .collect();
        let (url, _accepts) = serve_ranges(body.clone(), 60);
        let dir = std::env::temp_dir().join(format!("zylra-idm-md5-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let client = build_client().unwrap();
        let probe = probe_direct_url(&client, &url).await.unwrap();

        let good_dest = dir.join("good.bin");
        let good_digest = checksum::hash_bytes(checksum::ChecksumAlgorithm::Md5, &body);
        let outcome = download(
            IdmRequest {
                dest: good_dest.clone(),
                probe: probe.clone(),
                connections: 4,
                rate: rate_handle(None),
                proxy: String::new(),
                expected_checksum: Some(ExpectedChecksum {
                    algorithm: checksum::ChecksumAlgorithm::Md5,
                    digest: good_digest.clone(),
                }),
                resume: Vec::new(),
                cancel: Arc::new(AtomicBool::new(false)),
                context: None,
                warn: None,
            },
            |_| {},
        )
        .await
        .unwrap();
        match outcome {
            IdmOutcome::Completed {
                checksum, bytes, ..
            } => {
                assert_eq!(bytes, body.len() as u64);
                assert_eq!(checksum.as_deref(), Some(good_digest.as_str()));
            }
            other => panic!("unexpected outcome: {other:?}"),
        }
        assert_eq!(std::fs::read(&good_dest).unwrap(), body);

        let bad_dest = dir.join("bad.bin");
        let error = download(
            IdmRequest {
                dest: bad_dest.clone(),
                probe,
                connections: 4,
                rate: rate_handle(None),
                proxy: String::new(),
                expected_checksum: Some(ExpectedChecksum {
                    algorithm: checksum::ChecksumAlgorithm::Md5,
                    digest: "00000000000000000000000000000000".to_string(),
                }),
                resume: Vec::new(),
                cancel: Arc::new(AtomicBool::new(false)),
                context: None,
                warn: None,
            },
            |_| {},
        )
        .await
        .unwrap_err();
        assert!(
            error.starts_with("checksum.mismatch:"),
            "unexpected error: {error}"
        );
        assert!(!bad_dest.exists());
        assert!(!segment_store_path(&bad_dest).exists());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn checksum_read_error_keeps_scratch_file_for_retry() {
        let dir =
            std::env::temp_dir().join(format!("zylra-idm-checksum-read-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let dest = dir.join("payload.bin");
        let part = dir.join("payload.part");
        // A broken symlink makes opening the scratch file fail regardless of
        // the uid running the tests.
        std::os::unix::fs::symlink(dir.join("missing-target"), &part).unwrap();
        let expected = ExpectedChecksum {
            algorithm: checksum::ChecksumAlgorithm::Sha256,
            digest: "0".repeat(64),
        };
        let error = finalize(&dest, &part, Some(&expected))
            .await
            .expect_err("unreadable scratch file must fail verification");
        assert!(
            error.contains("cannot read file for checksum"),
            "unexpected error: {error}"
        );
        assert!(
            std::fs::symlink_metadata(&part).is_ok(),
            "a read error must keep the partial file for retry"
        );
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
    async fn global_rate_limit_is_shared_across_jobs() {
        let shared = rate_handle(Some(1024 * 1024));
        let first = RateLimiter::new(shared.clone());
        let second = RateLimiter::new(shared);
        let start = Instant::now();
        let (a, b) = tokio::join!(
            async {
                for _ in 0..8 {
                    first.consume(64 * 1024).await;
                }
            },
            async {
                for _ in 0..8 {
                    second.consume(64 * 1024).await;
                }
            }
        );
        let _ = (a, b);
        let elapsed = start.elapsed().as_secs_f64();
        // Two independent jobs share the same 1 MiB/s global budget, so 1 MiB
        // between them must take about a second instead of 0.5 seconds each.
        assert!(
            elapsed >= 0.9,
            "global rate multiplied across jobs: {elapsed}s"
        );
        assert!(
            elapsed < 2.0,
            "global rate too slow across jobs: {elapsed}s"
        );
    }

    #[tokio::test]
    async fn row_rate_children_share_the_global_budget() {
        let global = rate_handle(Some(1024 * 1024));
        // Each row allows 2 MiB/s on its own, but both remain bound by the
        // shared 1 MiB/s global budget.
        let first = capped_rate_handle(&global, 2 * 1024 * 1024);
        let second = capped_rate_handle(&global, 2 * 1024 * 1024);
        assert_eq!(first.load(Ordering::Relaxed), 1024 * 1024);
        assert_eq!(second.load(Ordering::Relaxed), 1024 * 1024);
        let first = RateLimiter::new(first);
        let second = RateLimiter::new(second);
        let start = Instant::now();
        let (a, b) = tokio::join!(
            async {
                for _ in 0..8 {
                    first.consume(64 * 1024).await;
                }
            },
            async {
                for _ in 0..8 {
                    second.consume(64 * 1024).await;
                }
            }
        );
        let _ = (a, b);
        let elapsed = start.elapsed().as_secs_f64();
        assert!(
            elapsed >= 0.9,
            "per-row limits multiplied the global budget: {elapsed}s"
        );
        assert!(
            elapsed < 2.0,
            "global budget child pacing too slow: {elapsed}s"
        );
    }

    #[tokio::test]
    async fn very_low_rate_reservation_is_not_capped() {
        let rate = RateLimit::new(1);
        let started = Instant::now();
        let slot = rate
            .reserve(40)
            .await
            .expect("limited budget must reserve a slot");
        let wait = slot.duration_since(started);
        assert!(
            wait >= Duration::from_secs(39),
            "reservation was capped at {wait:?}"
        );
    }

    #[tokio::test]
    async fn rate_wait_honors_abort_flag() {
        let limiter = RateLimiter::new(rate_handle(Some(1)));
        let cancel = Arc::new(AtomicBool::new(false));
        let abort = Arc::new(AtomicBool::new(false));
        let trigger = abort.clone();
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(100)).await;
            trigger.store(true, Ordering::Relaxed);
        });
        let started = Instant::now();
        let completed = tokio::time::timeout(
            Duration::from_secs(2),
            limiter.consume_interruptible(40, &cancel, Some(&abort)),
        )
        .await
        .expect("rate wait ignored abort");
        assert!(!completed);
        assert!(started.elapsed() < Duration::from_secs(1));
    }

    #[tokio::test]
    async fn paused_during_rate_wait_returns_promptly() {
        let body: Vec<u8> = (0..(256 * 1024)).map(|index| (index % 251) as u8).collect();
        let total = body.len() as u64;
        let (url, _accepts) = serve_ranges(body, 8);
        let dir = std::env::temp_dir().join(format!("zylra-idm-rate-pause-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let dest = dir.join("payload.bin");
        let cancel = Arc::new(AtomicBool::new(false));
        let trigger = cancel.clone();
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(100)).await;
            trigger.store(true, Ordering::Relaxed);
        });
        let probe = manual_probe(&url, total);
        let started = Instant::now();
        let outcome = tokio::time::timeout(
            Duration::from_secs(2),
            download(
                IdmRequest {
                    dest: dest.clone(),
                    probe,
                    connections: 4,
                    rate: rate_handle(Some(1024)),
                    proxy: String::new(),
                    expected_checksum: None,
                    resume: Vec::new(),
                    cancel,
                    context: None,
                    warn: None,
                },
                |_| {},
            ),
        )
        .await
        .expect("download stayed stuck in the rate-limit sleep after pause")
        .unwrap();
        assert!(
            matches!(outcome, IdmOutcome::Paused { .. }),
            "unexpected outcome: {outcome:?}"
        );
        assert!(
            started.elapsed() < Duration::from_secs(1),
            "pause took too long: {:?}",
            started.elapsed()
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn rate_limit_store_wakes_waiting_download() {
        let body: Vec<u8> = (0..(64 * 1024)).map(|index| (index % 241) as u8).collect();
        let total = body.len() as u64;
        let (url, _accepts) = serve_ranges(body.clone(), 8);
        let rate = rate_handle(Some(512));
        let trigger = rate.clone();
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(100)).await;
            trigger.store(0, Ordering::Relaxed);
        });
        let dir = std::env::temp_dir().join(format!("zylra-idm-rate-store-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let dest = dir.join("payload.bin");
        let probe = manual_probe(&url, total);
        let started = Instant::now();
        let outcome = tokio::time::timeout(
            Duration::from_secs(2),
            download(
                IdmRequest {
                    dest: dest.clone(),
                    probe,
                    connections: 4,
                    rate,
                    proxy: String::new(),
                    expected_checksum: None,
                    resume: Vec::new(),
                    cancel: Arc::new(AtomicBool::new(false)),
                    context: None,
                    warn: None,
                },
                |_| {},
            ),
        )
        .await
        .expect("download stayed stuck after the rate limit was lifted")
        .unwrap();
        match outcome {
            IdmOutcome::Completed { bytes, .. } => assert_eq!(bytes, total),
            other => panic!("unexpected outcome: {other:?}"),
        }
        assert!(
            started.elapsed() < Duration::from_secs(1),
            "rate-limit change took too long: {:?}",
            started.elapsed()
        );
        assert_eq!(std::fs::read(&dest).unwrap(), body);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn raised_rate_limit_speeds_waiting_download() {
        let body: Vec<u8> = (0..(64 * 1024)).map(|index| (index % 239) as u8).collect();
        let total = body.len() as u64;
        let (url, _accepts) = serve_ranges(body.clone(), 8);
        let rate = rate_handle(Some(512));
        let trigger = rate.clone();
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(100)).await;
            trigger.store(1024 * 1024, Ordering::Relaxed);
        });
        let dir = std::env::temp_dir().join(format!("zylra-idm-rate-raise-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let dest = dir.join("payload.bin");
        let probe = manual_probe(&url, total);
        let started = Instant::now();
        let outcome = tokio::time::timeout(
            Duration::from_secs(2),
            download(
                IdmRequest {
                    dest: dest.clone(),
                    probe,
                    connections: 4,
                    rate,
                    proxy: String::new(),
                    expected_checksum: None,
                    resume: Vec::new(),
                    cancel: Arc::new(AtomicBool::new(false)),
                    context: None,
                    warn: None,
                },
                |_| {},
            ),
        )
        .await
        .expect("download did not shorten its wait after the rate limit was raised")
        .unwrap();
        match outcome {
            IdmOutcome::Completed { bytes, .. } => assert_eq!(bytes, total),
            other => panic!("unexpected outcome: {other:?}"),
        }
        assert!(
            started.elapsed() < Duration::from_secs(1),
            "raised rate limit took too long: {:?}",
            started.elapsed()
        );
        assert_eq!(std::fs::read(&dest).unwrap(), body);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn stalled_segmented_body_read_pauses_promptly() {
        let total = 64 * 1024;
        let url = serve_stalled_body(total, 1024, true, Duration::from_secs(5));
        let dir =
            std::env::temp_dir().join(format!("zylra-idm-stall-segmented-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let dest = dir.join("payload.bin");
        let probe = manual_probe(&url, total as u64);
        let cancel = Arc::new(AtomicBool::new(false));
        let trigger = cancel.clone();
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(100)).await;
            trigger.store(true, Ordering::Relaxed);
        });
        let started = Instant::now();
        let outcome = tokio::time::timeout(
            Duration::from_secs(2),
            download(
                IdmRequest {
                    dest: dest.clone(),
                    probe,
                    connections: 4,
                    rate: rate_handle(None),
                    proxy: String::new(),
                    expected_checksum: None,
                    resume: Vec::new(),
                    cancel,
                    context: None,
                    warn: None,
                },
                |_| {},
            ),
        )
        .await
        .expect("stalled segmented body read ignored pause")
        .unwrap();
        assert!(
            matches!(outcome, IdmOutcome::Paused { .. }),
            "unexpected outcome: {outcome:?}"
        );
        assert!(started.elapsed() < Duration::from_secs(1));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn stalled_single_stream_body_read_pauses_promptly() {
        let total = 64 * 1024;
        let url = serve_stalled_body(total, 1024, false, Duration::from_secs(5));
        let dir =
            std::env::temp_dir().join(format!("zylra-idm-stall-single-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let dest = dir.join("payload.bin");
        let mut probe = manual_probe(&url, total as u64);
        probe.accepts_ranges = false;
        let cancel = Arc::new(AtomicBool::new(false));
        let trigger = cancel.clone();
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(100)).await;
            trigger.store(true, Ordering::Relaxed);
        });
        let started = Instant::now();
        let outcome = tokio::time::timeout(
            Duration::from_secs(2),
            download(
                IdmRequest {
                    dest: dest.clone(),
                    probe,
                    connections: 4,
                    rate: rate_handle(None),
                    proxy: String::new(),
                    expected_checksum: None,
                    resume: Vec::new(),
                    cancel,
                    context: None,
                    warn: None,
                },
                |_| {},
            ),
        )
        .await
        .expect("stalled single-stream body read ignored pause")
        .unwrap();
        assert!(
            matches!(outcome, IdmOutcome::Paused { .. }),
            "unexpected outcome: {outcome:?}"
        );
        assert!(started.elapsed() < Duration::from_secs(1));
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
        let cancel = Arc::new(AtomicBool::new(false));
        let cancel_on_progress = cancel.clone();
        let outcome = download(
            IdmRequest {
                dest: dest.clone(),
                probe,
                connections: 4,
                rate: rate_handle(Some(1024 * 1024)),
                proxy: String::new(),
                expected_checksum: None,
                resume: Vec::new(),
                cancel,
                context: None,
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
                expected_checksum: None,
                resume: Vec::new(),
                cancel: Arc::new(AtomicBool::new(true)),
                context: None,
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
                expected_checksum: None,
                resume: Vec::new(),
                cancel: Arc::new(AtomicBool::new(false)),
                context: None,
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
    async fn probe_keeps_raw_utf8_content_disposition_filename() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        std::thread::spawn(move || {
            for stream in listener.incoming().take(4) {
                let Ok(mut stream) = stream else { break };
                let text = read_request(&mut stream);
                assert!(text.to_ascii_lowercase().contains("range: bytes=0-0"));
                let _ = stream.write_all(
                    "HTTP/1.1 206 Partial Content\r\nContent-Range: bytes 0-0/1\r\n\
                     Content-Length: 1\r\nAccept-Ranges: bytes\r\n\
                     Content-Disposition: attachment; filename=\"ملف.txt\"\r\n\r\nX"
                        .as_bytes(),
                );
            }
        });

        let client = build_client().unwrap();
        let probe = probe_direct_url(&client, &format!("http://{addr}/file.bin"))
            .await
            .unwrap();
        assert_eq!(probe.file_name, "ملف.txt");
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

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn slow_header_opening_response_completes_without_second_request() {
        let body: Arc<Vec<u8>> =
            Arc::new((0..(64 * 1024)).map(|index| (index % 251) as u8).collect());
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let hits = Arc::new(AtomicU32::new(0));
        let hits_handle = hits.clone();
        let payload = body.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { break };
                let payload = payload.clone();
                let hits_handle = hits_handle.clone();
                std::thread::spawn(move || {
                    let _ = read_request(&mut stream);
                    hits_handle.fetch_add(1, Ordering::SeqCst);
                    // Respond later than the old six-second probe cap but well
                    // inside the client's read timeout.
                    std::thread::sleep(Duration::from_millis(6200));
                    let header = format!(
                        "HTTP/1.1 206 Partial Content\r\nContent-Length: {}\r\nContent-Range: bytes 0-{}/{}\r\nAccept-Ranges: bytes\r\nETag: \"slow-v1\"\r\nConnection: close\r\n\r\n",
                        payload.len(),
                        payload.len() - 1,
                        payload.len()
                    );
                    if stream.write_all(header.as_bytes()).is_err() {
                        return;
                    }
                    let _ = stream.write_all(&payload);
                });
            }
        });

        let url = format!("http://{address}/slow.bin?case=slow-open");
        let client = build_client().unwrap();
        let started = Instant::now();
        let (probe, opening) = open_or_start(&client, &url).await;
        assert!(
            opening.is_some(),
            "a host with slow headers must keep its opening response"
        );
        assert!(probe.accepts_ranges);
        assert_eq!(probe.content_length, Some(body.len() as u64));
        assert!(started.elapsed() >= Duration::from_millis(6000));

        let dir = std::env::temp_dir().join(format!("zylra-idm-slow-open-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let dest = dir.join("slow.bin");
        let outcome = download_started_with_client(
            IdmRequest {
                dest: dest.clone(),
                probe,
                connections: 4,
                rate: rate_handle(None),
                proxy: String::new(),
                expected_checksum: None,
                resume: Vec::new(),
                cancel: Arc::new(AtomicBool::new(false)),
                context: None,
                warn: None,
            },
            opening,
            Some(client.clone()),
            |_| {},
        )
        .await
        .unwrap();
        match outcome {
            IdmOutcome::Completed { bytes, .. } => assert_eq!(bytes, body.len() as u64),
            other => panic!("unexpected outcome: {other:?}"),
        }
        assert_eq!(std::fs::read(&dest).unwrap(), *body);
        assert_eq!(
            hits.load(Ordering::SeqCst),
            1,
            "a slow header response must not force a restart from byte zero"
        );
        let _ = std::fs::remove_dir_all(dir);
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
                expected_checksum: None,
                resume: Vec::new(),
                cancel: Arc::new(AtomicBool::new(false)),
                context: None,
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
                expected_checksum: None,
                resume: Vec::new(),
                cancel: Arc::new(AtomicBool::new(false)),
                context: None,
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
                expected_checksum: None,
                resume: Vec::new(),
                cancel: Arc::new(AtomicBool::new(false)),
                context: None,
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
    async fn stray_200_retries_on_another_connection_and_keeps_progress() {
        let body: Arc<Vec<u8>> = Arc::new(
            (0..(2 * 1024 * 1024))
                .map(|index| (index % 229) as u8)
                .collect(),
        );
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let payload = body.clone();
        let stray_used = Arc::new(AtomicBool::new(false));
        let stray_log = stray_used.clone();
        let ranges: RangeLog = Arc::new(StdMutex::new(Vec::new()));
        let ranges_log = ranges.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming().take(64).flatten() {
                let data = payload.clone();
                let stray_used = stray_log.clone();
                let ranges = ranges_log.clone();
                std::thread::spawn(move || {
                    let mut stream = stream;
                    let text = read_request(&mut stream);
                    let range = request_range(&text);
                    ranges.lock().unwrap().push(range);
                    if let Some((0, _)) = range {
                        if !stray_used.swap(true, Ordering::Relaxed) {
                            // One bad node answers a Range request with a full
                            // 200 after its peers already delivered progress.
                            std::thread::sleep(Duration::from_millis(150));
                            let header = format!(
                                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nETag: \"v1\"\r\nConnection: close\r\n\r\n",
                                data.len()
                            );
                            if stream.write_all(header.as_bytes()).is_ok() {
                                let _ = stream.write_all(&data);
                            }
                            return;
                        }
                    }
                    send_body_response(&mut stream, &data, &text, None, None);
                });
            }
        });
        let dir = std::env::temp_dir().join(format!("zylra-idm-stray200-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let dest = dir.join("stray.bin");
        let url = format!("http://{address}/stray.bin");
        let mut probe = manual_probe(&url, body.len() as u64);
        probe.etag = "\"v1\"".to_string();
        let outcome = download(
            IdmRequest {
                dest: dest.clone(),
                probe,
                connections: 4,
                rate: rate_handle(None),
                proxy: String::new(),
                expected_checksum: None,
                resume: Vec::new(),
                cancel: Arc::new(AtomicBool::new(false)),
                context: None,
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
        assert_eq!(std::fs::read(&dest).unwrap(), *body);
        let ranges = ranges.lock().unwrap().clone();
        assert!(
            ranges.len() >= 5,
            "expected initial range requests plus a retry: {ranges:?}"
        );
        assert!(
            ranges.iter().all(Option::is_some),
            "a stray 200 must not fall back to a plain single-stream request: {ranges:?}"
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn size_change_on_200_restarts_segmented_plan_with_new_total() {
        let old_total = 1024 * 1024usize;
        let new_total = 3 * 512 * 1024usize;
        let body: Arc<Vec<u8>> = Arc::new(
            (0..new_total)
                .map(|index| ((index * 5) % 239) as u8)
                .collect(),
        );
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let payload = body.clone();
        let first = Arc::new(AtomicBool::new(true));
        let first_log = first.clone();
        let ranges: RangeLog = Arc::new(StdMutex::new(Vec::new()));
        let ranges_log = ranges.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming().take(64).flatten() {
                let data = payload.clone();
                let first = first_log.clone();
                let ranges = ranges_log.clone();
                std::thread::spawn(move || {
                    let mut stream = stream;
                    let text = read_request(&mut stream);
                    let range = request_range(&text);
                    ranges.lock().unwrap().push(range);
                    if first.swap(false, Ordering::Relaxed) {
                        let header = format!(
                            "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                            data.len()
                        );
                        if stream.write_all(header.as_bytes()).is_ok() {
                            let _ = stream.write_all(&data);
                        }
                        return;
                    }
                    send_body_response(&mut stream, &data, &text, None, None);
                });
            }
        });
        let dir = std::env::temp_dir().join(format!("zylra-idm-size200-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let dest = dir.join("resized.bin");
        let url = format!("http://{address}/resized.bin");
        let outcome = download(
            IdmRequest {
                dest: dest.clone(),
                probe: manual_probe(&url, old_total as u64),
                connections: 4,
                rate: rate_handle(None),
                proxy: String::new(),
                expected_checksum: None,
                resume: Vec::new(),
                cancel: Arc::new(AtomicBool::new(false)),
                context: None,
                warn: None,
            },
            |_| {},
        )
        .await
        .unwrap();
        match outcome {
            IdmOutcome::Completed { bytes, .. } => assert_eq!(bytes, new_total as u64),
            other => panic!("unexpected outcome: {other:?}"),
        }
        assert_eq!(std::fs::read(&dest).unwrap(), *body);
        let ranges = ranges.lock().unwrap().clone();
        assert!(
            ranges.iter().all(Option::is_some),
            "a size change must restart the segmented plan, not fall back: {ranges:?}"
        );
        assert!(
            ranges
                .iter()
                .any(|range| matches!(range, Some((_, end)) if end + 1 == new_total)),
            "restarted plan must target the new total: {ranges:?}"
        );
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
        let stale = b"stale partial bytes";
        std::fs::write(&part, stale).unwrap();
        let mut probe = minimal_probe(&url);
        probe.final_url = url.clone();
        probe.content_length = Some(body.len() as u64);
        probe.etag = "\"v1\"".to_string();
        let outcome = download(
            IdmRequest {
                dest: dest.clone(),
                probe,
                connections: 1,
                rate: rate_handle(None),
                proxy: String::new(),
                expected_checksum: None,
                resume: vec![SegmentRecord {
                    index: 0,
                    start: 0,
                    end: body.len() as u64 - 1,
                    downloaded: stale.len() as u64,
                }],
                cancel: Arc::new(AtomicBool::new(false)),
                context: None,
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
    async fn single_stream_chunked_200_without_length_restarts_from_zero() {
        let body: Vec<u8> = (0..(300 * 1024)).map(|index| (index % 197) as u8).collect();
        let old_part = vec![0xAA_u8; 200 * 1024];
        let payload = body.clone();
        let requests: Arc<StdMutex<Vec<String>>> = Arc::new(StdMutex::new(Vec::new()));
        let requests_log = requests.clone();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        std::thread::spawn(move || {
            for stream in listener.incoming().take(4).flatten() {
                let data = payload.clone();
                let requests = requests_log.clone();
                std::thread::spawn(move || {
                    let mut stream = stream;
                    let text = read_request(&mut stream);
                    requests.lock().unwrap().push(text);
                    let header = "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\nETag: \"v2\"\r\nContent-Type: application/octet-stream\r\nConnection: close\r\n\r\n";
                    if stream.write_all(header.as_bytes()).is_err() {
                        return;
                    }
                    for chunk in data.chunks(64 * 1024) {
                        let size = format!("{:x}\r\n", chunk.len());
                        if stream.write_all(size.as_bytes()).is_err()
                            || stream.write_all(chunk).is_err()
                            || stream.write_all(b"\r\n").is_err()
                        {
                            return;
                        }
                    }
                    let _ = stream.write_all(b"0\r\n\r\n");
                });
            }
        });
        let url = format!("http://{address}/changed.bin");
        let dir =
            std::env::temp_dir().join(format!("zylra-idm-chunked-200-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let dest = dir.join("changed.bin");
        let part = single_part_path(&dest);
        std::fs::write(&part, &old_part).unwrap();
        let mut probe = manual_probe(&url, old_part.len() as u64);
        probe.accepts_ranges = false;
        probe.etag = "\"v1\"".to_string();
        let outcome = download(
            IdmRequest {
                dest: dest.clone(),
                probe,
                connections: 1,
                rate: rate_handle(None),
                proxy: String::new(),
                expected_checksum: None,
                resume: vec![SegmentRecord {
                    index: 0,
                    start: 0,
                    end: old_part.len() as u64 - 1,
                    downloaded: old_part.len() as u64,
                }],
                cancel: Arc::new(AtomicBool::new(false)),
                context: None,
                warn: None,
            },
            |_| {},
        )
        .await
        .expect("a chunked 200 without Content-Length must finish cleanly");
        match outcome {
            IdmOutcome::Completed { bytes, resumed, .. } => {
                assert_eq!(
                    bytes,
                    body.len() as u64,
                    "a changed longer chunked reply must not be truncated to the old size"
                );
                assert!(!resumed, "a 200 reply restarts from zero");
            }
            other => panic!("unexpected outcome: {other:?}"),
        }
        assert_eq!(std::fs::read(&dest).unwrap(), body);
        assert!(!part.exists());
        let requests = requests.lock().unwrap().clone();
        assert_eq!(
            requests.len(),
            1,
            "expected one single-stream request: {requests:?}"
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
        let stale = b"stale partial bytes";
        std::fs::write(&part, stale).unwrap();
        let mut probe = minimal_probe(&url);
        probe.final_url = url.clone();
        probe.content_length = Some(body.len() as u64);
        probe.etag = "\"v1\"".to_string();
        let error = download(
            IdmRequest {
                dest: dest.clone(),
                probe,
                connections: 1,
                rate: rate_handle(None),
                proxy: String::new(),
                expected_checksum: None,
                resume: vec![SegmentRecord {
                    index: 0,
                    start: 0,
                    end: body.len() as u64 - 1,
                    downloaded: stale.len() as u64,
                }],
                cancel: Arc::new(AtomicBool::new(false)),
                context: None,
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
        assert!(plan_segments(body.len() as u64, 4).len() > 1);
        // The first non-zero range is rejected once; the job must recover by
        // clearing the partial plan and restarting from zero.
        let url = serve_ranges_rejecting_nonzero(body.clone(), Some(1));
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
                expected_checksum: None,
                resume: Vec::new(),
                cancel: Arc::new(AtomicBool::new(false)),
                context: None,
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
                expected_checksum: None,
                resume: Vec::new(),
                cancel: Arc::new(AtomicBool::new(false)),
                context: None,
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
                expected_checksum: None,
                resume: Vec::new(),
                cancel: Arc::new(AtomicBool::new(false)),
                context: None,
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
    async fn publish_falls_back_to_exclusive_copy_without_hard_links() {
        let dir =
            std::env::temp_dir().join(format!("zylra-idm-copy-publish-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let part = dir.join("payload.part");
        let dest = dir.join("payload.bin");
        std::fs::write(&part, b"fresh payload").unwrap();
        let published = publish_no_clobber_using(&part, &dest, false).await.unwrap();
        assert_eq!(published, dest);
        assert_eq!(std::fs::read(&dest).unwrap(), b"fresh payload");
        assert!(!part.exists(), "scratch file must be removed after copying");

        std::fs::write(&part, b"second payload").unwrap();
        let published = publish_no_clobber_using(&part, &dest, false).await.unwrap();
        assert_eq!(published, dir.join("payload (1).bin"));
        assert_eq!(std::fs::read(&dest).unwrap(), b"fresh payload");
        assert_eq!(std::fs::read(&published).unwrap(), b"second payload");
        assert!(!part.exists());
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
                expected_checksum: Some(ExpectedChecksum {
                    algorithm: checksum::ChecksumAlgorithm::Sha256,
                    digest: digest.clone(),
                }),
                resume: Vec::new(),
                cancel: Arc::new(AtomicBool::new(false)),
                context: None,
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
                checksum,
                ..
            } => {
                assert_eq!(path, dest);
                assert_eq!(bytes, body.len() as u64);
                assert_eq!(checksum.as_deref(), Some(digest.as_str()));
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
                expected_checksum: Some(ExpectedChecksum {
                    algorithm: checksum::ChecksumAlgorithm::Sha256,
                    digest: digest.clone(),
                }),
                resume: Vec::new(),
                cancel: Arc::new(AtomicBool::new(false)),
                context: None,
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
                checksum,
                ..
            } => {
                assert_eq!(path, dest);
                assert_eq!(bytes, body.len() as u64);
                assert_eq!(checksum.as_deref(), Some(digest.as_str()));
            }
            other => panic!("unexpected outcome: {other:?}"),
        }
        assert_eq!(std::fs::read(&dest).unwrap(), body);
        assert!(requests.load(Ordering::Relaxed) >= 5);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn transient_whole_job_retries_reset_while_other_segments_progress() {
        let body: Vec<u8> = (0..(2 * 1024 * 1024))
            .map(|index| (index % 227) as u8)
            .collect();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let served = Arc::new(body.clone());
        let segment_zero_failures = Arc::new(AtomicU32::new(0));
        let failures = segment_zero_failures.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming().take(512).flatten() {
                let data = served.clone();
                let failures = failures.clone();
                std::thread::spawn(move || {
                    let mut stream = stream;
                    let text = read_request(&mut stream);
                    let Some((start, end)) = request_range(&text) else {
                        return;
                    };
                    let total = data.len();
                    let start = start.min(total - 1);
                    let end = end.min(total - 1);
                    if start == 0 {
                        let seen = failures.fetch_add(1, Ordering::Relaxed);
                        if seen < 18 {
                            // Six whole-job attempts of three segment failures:
                            // the old whole-job budget ended the download here.
                            std::thread::sleep(Duration::from_millis(80));
                            let header = "HTTP/1.1 500 Internal Server Error\r\nRetry-After: 0\r\nContent-Length: 0\r\nConnection: close\r\n\r\n";
                            let _ = stream.write_all(header.as_bytes());
                            return;
                        }
                    }
                    if start > 0 && failures.load(Ordering::Relaxed) < 18 {
                        // Advance another segment a small prefix per attempt so
                        // each retry observes durable progress.
                        std::thread::sleep(Duration::from_millis(50));
                        let capped_end = (start + 4096 - 1).min(end);
                        let chunk = &data[start..=capped_end];
                        let header = format!(
                            "HTTP/1.1 206 Partial Content\r\nContent-Length: {}\r\nContent-Range: bytes {start}-{capped_end}/{total}\r\nAccept-Ranges: bytes\r\nConnection: close\r\n\r\n",
                            chunk.len()
                        );
                        let _ = stream.write_all(header.as_bytes());
                        let _ = stream.write_all(chunk);
                        return;
                    }
                    send_body_response(&mut stream, &data, &text, None, None);
                });
            }
        });
        let dir =
            std::env::temp_dir().join(format!("zylra-idm-progress-retry-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let dest = dir.join("retry.bin");
        let url = format!("http://{address}/retry.bin");
        let future = download(
            IdmRequest {
                dest: dest.clone(),
                probe: manual_probe(&url, body.len() as u64),
                connections: 2,
                rate: rate_handle(None),
                proxy: String::new(),
                expected_checksum: None,
                resume: Vec::new(),
                cancel: Arc::new(AtomicBool::new(false)),
                context: None,
                warn: None,
            },
            |_| {},
        );
        let outcome = tokio::time::timeout(Duration::from_secs(20), future)
            .await
            .expect("download should finish after resetting the whole-job budget")
            .unwrap();
        match outcome {
            IdmOutcome::Completed { bytes, .. } => assert_eq!(bytes, body.len() as u64),
            other => panic!("unexpected outcome: {other:?}"),
        }
        assert_eq!(std::fs::read(&dest).unwrap(), body);
        assert!(
            segment_zero_failures.load(Ordering::Relaxed) >= 18,
            "test must exercise more than five whole-job attempts"
        );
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
                        let header = "HTTP/1.1 503 Service Unavailable\r\nContent-Length: 0\r\nConnection: close\r\n\r\n";
                        let _ = stream.write_all(header.as_bytes());
                        return;
                    }
                    std::thread::sleep(Duration::from_millis(60));
                    send_body_response(&mut stream, &data, &text, None, None);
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
                expected_checksum: Some(ExpectedChecksum {
                    algorithm: checksum::ChecksumAlgorithm::Sha256,
                    digest: digest.clone(),
                }),
                resume: Vec::new(),
                cancel: Arc::new(AtomicBool::new(false)),
                context: None,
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
                checksum,
                ..
            } => {
                assert_eq!(path, dest);
                assert_eq!(bytes, body.len() as u64);
                assert_eq!(checksum.as_deref(), Some(digest.as_str()));
            }
            other => panic!("unexpected outcome: {other:?}"),
        }
        assert_eq!(std::fs::read(&dest).unwrap(), body);
        assert!(peak.load(Ordering::Relaxed) > 4);
        assert!(requests.load(Ordering::Relaxed) > 12);
        let remembered = remembered_host_limit(&url);
        assert!(
            matches!(remembered, Some(limit) if (1..=4).contains(&limit)),
            "the learned host cap must be remembered and never exceed the observed cap of four, got {remembered:?}"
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
                expected_checksum: None,
                resume: Vec::new(),
                cancel: Arc::new(AtomicBool::new(false)),
                context: None,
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
                expected_checksum: None,
                resume: Vec::new(),
                cancel: Arc::new(AtomicBool::new(false)),
                context: None,
                warn: None,
            },
            |_| {},
        )
        .await
        .expect_err("HTTP 404 must fail");
        assert!(error.contains("404"), "unexpected error: {error}");
        let seen = hits.load(Ordering::Relaxed);
        assert!((1..=2).contains(&seen), "segmented 404 was retried: {seen}");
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

    fn request_header(text: &str, name: &str) -> Option<String> {
        text.lines().find_map(|line| {
            let (key, value) = line.split_once(':')?;
            if key.trim().eq_ignore_ascii_case(name) {
                Some(value.trim().to_string())
            } else {
                None
            }
        })
    }

    #[test]
    fn content_range_and_if_range_validators_are_strict() {
        assert_eq!(parse_content_range("bytes 0-9/10"), Some((0, 9, 10)));
        assert_eq!(parse_content_range("bytes 5-4/10"), None);
        assert_eq!(parse_content_range("bytes 0-10/10"), None);
        assert_eq!(parse_content_range("bytes 0-9/0"), None);
        assert_eq!(parse_content_range("bytes 0-9/*"), None);
        assert_eq!(parse_content_range("items 0-9/10"), None);
        assert_eq!(parse_content_range("bytes /10"), None);
        assert_eq!(
            if_range_value("\"v1\"", "Wed, 01 Jan 2025 00:00:00 GMT").as_deref(),
            Some("\"v1\"")
        );
        assert_eq!(
            if_range_value("W/\"v1\"", "Wed, 01 Jan 2025 00:00:00 GMT").as_deref(),
            Some("Wed, 01 Jan 2025 00:00:00 GMT")
        );
        assert_eq!(if_range_value("", "  "), None);
        assert!(validator_changed("\"a\"", "", "\"b\"", ""));
        assert!(validator_changed("", "Wed, 01", "", "Thu, 02"));
        assert!(!validator_changed("\"a\"", "", "\"a\"", ""));
        assert!(!validator_changed("\"a\"", "", "", ""));
    }

    #[tokio::test]
    async fn segmented_requests_carry_if_range_on_every_request() {
        let body: Arc<Vec<u8>> = Arc::new(
            (0..(2 * 1024 * 1024))
                .map(|index| (index % 229) as u8)
                .collect(),
        );
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let seen: Arc<StdMutex<Vec<Option<String>>>> = Arc::new(StdMutex::new(Vec::new()));
        let payload = body.clone();
        let seen_log = seen.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let data = payload.clone();
                let seen = seen_log.clone();
                std::thread::spawn(move || {
                    let mut stream = stream;
                    let text = read_request(&mut stream);
                    seen.lock().unwrap().push(request_header(&text, "If-Range"));
                    let total = data.len();
                    let Some((start, end)) = request_range(&text) else {
                        let header = format!(
                            "HTTP/1.1 200 OK\r\nContent-Length: {total}\r\nETag: \"v1\"\r\nConnection: close\r\n\r\n"
                        );
                        let _ = stream.write_all(header.as_bytes());
                        let _ = stream.write_all(&data);
                        return;
                    };
                    let start = start.min(total - 1);
                    let end = end.min(total - 1);
                    let chunk = &data[start..=end];
                    let header = format!(
                        "HTTP/1.1 206 Partial Content\r\nContent-Length: {}\r\nContent-Range: bytes {start}-{end}/{total}\r\nETag: \"v1\"\r\nLast-Modified: Wed, 01 Jan 2025 00:00:00 GMT\r\nConnection: close\r\n\r\n",
                        chunk.len()
                    );
                    if stream.write_all(header.as_bytes()).is_ok() {
                        let _ = stream.write_all(chunk);
                    }
                });
            }
        });
        let dir = std::env::temp_dir().join(format!("zylra-idm-ifrange-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let dest = dir.join("ifrange.bin");
        let url = format!("http://{address}/ifrange.bin");
        let mut probe = manual_probe(&url, body.len() as u64);
        probe.etag = "\"v1\"".to_string();
        probe.last_modified = "Wed, 01 Jan 2025 00:00:00 GMT".to_string();
        let outcome = download(
            IdmRequest {
                dest: dest.clone(),
                probe,
                connections: 4,
                rate: rate_handle(None),
                proxy: String::new(),
                expected_checksum: None,
                resume: Vec::new(),
                cancel: Arc::new(AtomicBool::new(false)),
                context: None,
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
        assert_eq!(std::fs::read(&dest).unwrap(), *body);
        let requests = seen.lock().unwrap().clone();
        assert!(!requests.is_empty());
        assert!(
            requests
                .iter()
                .all(|value| value.as_deref() == Some("\"v1\"")),
            "every request must carry If-Range strong ETag: {requests:?}"
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn single_stream_resume_sends_last_modified_if_range() {
        let body: Vec<u8> = (0..300_000).map(|index| (index % 197) as u8).collect();
        let half = 150_000usize;
        let lm = "Wed, 01 Jan 2025 00:00:00 GMT";
        let payload = body.clone();
        let seen: Arc<StdMutex<Vec<String>>> = Arc::new(StdMutex::new(Vec::new()));
        let seen_log = seen.clone();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        std::thread::spawn(move || {
            for stream in listener.incoming().take(4).flatten() {
                let data = payload.clone();
                let seen = seen_log.clone();
                std::thread::spawn(move || {
                    let mut stream = stream;
                    let text = read_request(&mut stream);
                    seen.lock().unwrap().push(text.clone());
                    let total = data.len();
                    let Some((start, end)) = request_range(&text) else {
                        let header = format!(
                            "HTTP/1.1 200 OK\r\nContent-Length: {total}\r\nLast-Modified: {lm}\r\nConnection: close\r\n\r\n"
                        );
                        let _ = stream.write_all(header.as_bytes());
                        let _ = stream.write_all(&data);
                        return;
                    };
                    let start = start.min(total - 1);
                    let end = end.min(total - 1);
                    let chunk = &data[start..=end];
                    let header = format!(
                        "HTTP/1.1 206 Partial Content\r\nContent-Length: {}\r\nContent-Range: bytes {start}-{end}/{total}\r\nLast-Modified: {lm}\r\nConnection: close\r\n\r\n",
                        chunk.len()
                    );
                    if stream.write_all(header.as_bytes()).is_ok() {
                        let _ = stream.write_all(chunk);
                    }
                });
            }
        });
        let dir = std::env::temp_dir().join(format!("zylra-idm-lm-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let dest = dir.join("resume.bin");
        let part = single_part_path(&dest);
        std::fs::write(&part, &body[..half]).unwrap();
        let url = format!("http://{address}/resume.bin");
        let mut probe = manual_probe(&url, body.len() as u64);
        probe.last_modified = lm.to_string();
        let outcome = download(
            IdmRequest {
                dest: dest.clone(),
                probe,
                connections: 1,
                rate: rate_handle(None),
                proxy: String::new(),
                expected_checksum: None,
                resume: vec![SegmentRecord {
                    index: 0,
                    start: 0,
                    end: body.len() as u64 - 1,
                    downloaded: half as u64,
                }],
                cancel: Arc::new(AtomicBool::new(false)),
                context: None,
                warn: None,
            },
            |_| {},
        )
        .await
        .unwrap();
        match outcome {
            IdmOutcome::Completed { resumed, bytes, .. } => {
                assert!(resumed);
                assert_eq!(bytes, body.len() as u64);
            }
            other => panic!("unexpected outcome: {other:?}"),
        }
        assert_eq!(std::fs::read(&dest).unwrap(), body);
        let requests = seen.lock().unwrap().clone();
        assert_eq!(requests.len(), 1, "resume should be a single request");
        assert_eq!(request_range(&requests[0]), Some((half, usize::MAX)));
        assert_eq!(
            request_header(&requests[0], "If-Range").as_deref(),
            Some(lm)
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn single_stream_no_validator_compares_tail_and_warns() {
        let body: Vec<u8> = (0..300_000).map(|index| (index % 181) as u8).collect();
        let half = 150_000usize;
        let payload = body.clone();
        let ranges: RangeLog = Arc::new(StdMutex::new(Vec::new()));
        let ranges_log = ranges.clone();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        std::thread::spawn(move || {
            for stream in listener.incoming().take(8).flatten() {
                let data = payload.clone();
                let ranges = ranges_log.clone();
                std::thread::spawn(move || {
                    let mut stream = stream;
                    let text = read_request(&mut stream);
                    ranges.lock().unwrap().push(request_range(&text));
                    let total = data.len();
                    if let Some((start, end)) = request_range(&text) {
                        let start = start.min(total - 1);
                        let end = end.min(total - 1);
                        let chunk = &data[start..=end];
                        let header = format!(
                            "HTTP/1.1 206 Partial Content\r\nContent-Length: {}\r\nContent-Range: bytes {start}-{end}/{total}\r\nConnection: close\r\n\r\n",
                            chunk.len()
                        );
                        if stream.write_all(header.as_bytes()).is_ok() {
                            let _ = stream.write_all(chunk);
                        }
                    } else {
                        let header = format!(
                            "HTTP/1.1 200 OK\r\nContent-Length: {total}\r\nConnection: close\r\n\r\n"
                        );
                        let _ = stream.write_all(header.as_bytes());
                        let _ = stream.write_all(&data);
                    }
                });
            }
        });
        let dir = std::env::temp_dir().join(format!("zylra-idm-noval-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let dest = dir.join("verified.bin");
        let part = single_part_path(&dest);
        std::fs::write(&part, &body[..half]).unwrap();
        let url = format!("http://{address}/verified.bin");
        let probe = manual_probe(&url, body.len() as u64);
        let warnings: Arc<StdMutex<Vec<String>>> = Arc::new(StdMutex::new(Vec::new()));
        let warnings_log = warnings.clone();
        let outcome = download(
            IdmRequest {
                dest: dest.clone(),
                probe,
                connections: 1,
                rate: rate_handle(None),
                proxy: String::new(),
                expected_checksum: None,
                resume: vec![SegmentRecord {
                    index: 0,
                    start: 0,
                    end: body.len() as u64 - 1,
                    downloaded: half as u64,
                }],
                cancel: Arc::new(AtomicBool::new(false)),
                context: None,
                warn: Some(Arc::new(move |code: &str| {
                    warnings_log.lock().unwrap().push(code.to_string());
                })),
            },
            |_| {},
        )
        .await
        .unwrap();
        match outcome {
            IdmOutcome::Completed { resumed, .. } => assert!(resumed),
            other => panic!("unexpected outcome: {other:?}"),
        }
        assert_eq!(std::fs::read(&dest).unwrap(), body);
        assert_eq!(
            warnings.lock().unwrap().as_slice(),
            ["resume.unverified"],
            "verified resume without a validator must warn once"
        );
        let seen = ranges.lock().unwrap().clone();
        assert_eq!(
            seen,
            vec![Some((half - 64 * 1024, half - 1)), Some((half, usize::MAX))]
        );
        let _ = std::fs::remove_dir_all(dir);

        // A mismatch discards the old bytes, does not warn, and fetches fresh.
        let dir = std::env::temp_dir().join(format!("zylra-idm-noval-bad-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let dest = dir.join("mismatch.bin");
        let part = single_part_path(&dest);
        std::fs::write(&part, vec![0_u8; half]).unwrap();
        let warnings: Arc<StdMutex<Vec<String>>> = Arc::new(StdMutex::new(Vec::new()));
        let warnings_log = warnings.clone();
        let outcome = download(
            IdmRequest {
                dest: dest.clone(),
                probe: manual_probe(&url, body.len() as u64),
                connections: 1,
                rate: rate_handle(None),
                proxy: String::new(),
                expected_checksum: None,
                resume: vec![SegmentRecord {
                    index: 0,
                    start: 0,
                    end: body.len() as u64 - 1,
                    downloaded: half as u64,
                }],
                cancel: Arc::new(AtomicBool::new(false)),
                context: None,
                warn: Some(Arc::new(move |code: &str| {
                    warnings_log.lock().unwrap().push(code.to_string());
                })),
            },
            |_| {},
        )
        .await
        .unwrap();
        match outcome {
            IdmOutcome::Completed { resumed, .. } => assert!(!resumed),
            other => panic!("unexpected outcome: {other:?}"),
        }
        assert_eq!(std::fs::read(&dest).unwrap(), body);
        assert!(warnings.lock().unwrap().is_empty());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn single_stream_validator_change_restarts_once() {
        let v1: Vec<u8> = (0..(128 * 1024)).map(|index| (index % 211) as u8).collect();
        let v2: Vec<u8> = (0..(128 * 1024))
            .map(|index| ((index * 3) % 241) as u8)
            .collect();
        let half = 64 * 1024usize;
        let body_v2 = v2.clone();
        let seen: Arc<StdMutex<Vec<String>>> = Arc::new(StdMutex::new(Vec::new()));
        let seen_log = seen.clone();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        std::thread::spawn(move || {
            for stream in listener.incoming().take(8).flatten() {
                let data = body_v2.clone();
                let seen = seen_log.clone();
                std::thread::spawn(move || {
                    let mut stream = stream;
                    let text = read_request(&mut stream);
                    seen.lock().unwrap().push(text.clone());
                    let total = data.len();
                    if let Some((start, end)) = request_range(&text) {
                        let start = start.min(total - 1);
                        let end = end.min(total - 1);
                        let chunk = &data[start..=end];
                        let header = format!(
                            "HTTP/1.1 206 Partial Content\r\nContent-Length: {}\r\nContent-Range: bytes {start}-{end}/{total}\r\nETag: \"v2\"\r\nConnection: close\r\n\r\n",
                            chunk.len()
                        );
                        if stream.write_all(header.as_bytes()).is_ok() {
                            let _ = stream.write_all(chunk);
                        }
                    } else {
                        let header = format!(
                            "HTTP/1.1 200 OK\r\nContent-Length: {total}\r\nETag: \"v2\"\r\nConnection: close\r\n\r\n"
                        );
                        let _ = stream.write_all(header.as_bytes());
                        let _ = stream.write_all(&data);
                    }
                });
            }
        });
        let dir = std::env::temp_dir().join(format!("zylra-idm-vchange-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let dest = dir.join("changed.bin");
        let part = single_part_path(&dest);
        std::fs::write(&part, &v1[..half]).unwrap();
        let url = format!("http://{address}/changed.bin");
        let mut probe = manual_probe(&url, v1.len() as u64);
        probe.etag = "\"v1\"".to_string();
        let outcome = download(
            IdmRequest {
                dest: dest.clone(),
                probe,
                connections: 1,
                rate: rate_handle(None),
                proxy: String::new(),
                expected_checksum: None,
                resume: vec![SegmentRecord {
                    index: 0,
                    start: 0,
                    end: v1.len() as u64 - 1,
                    downloaded: half as u64,
                }],
                cancel: Arc::new(AtomicBool::new(false)),
                context: None,
                warn: None,
            },
            |_| {},
        )
        .await
        .unwrap();
        match outcome {
            IdmOutcome::Completed { resumed, bytes, .. } => {
                assert!(!resumed);
                assert_eq!(bytes, v2.len() as u64);
            }
            other => panic!("unexpected outcome: {other:?}"),
        }
        assert_eq!(std::fs::read(&dest).unwrap(), v2);
        let requests = seen.lock().unwrap().clone();
        assert_eq!(requests.len(), 2, "validator change must restart once");
        assert_eq!(
            request_header(&requests[0], "If-Range").as_deref(),
            Some("\"v1\"")
        );
        assert_eq!(request_range(&requests[1]), None);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn segmented_validator_change_restarts_once() {
        let size = 3 * 1024 * 1024usize;
        let body_v2: Arc<Vec<u8>> =
            Arc::new((0..size).map(|index| ((index * 7) % 251) as u8).collect());
        let seen: Arc<StdMutex<Vec<Option<String>>>> = Arc::new(StdMutex::new(Vec::new()));
        let seen_log = seen.clone();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let payload = body_v2.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming().take(128).flatten() {
                let data = payload.clone();
                let seen = seen_log.clone();
                std::thread::spawn(move || {
                    let mut stream = stream;
                    let text = read_request(&mut stream);
                    let if_range = request_header(&text, "If-Range");
                    seen.lock().unwrap().push(if_range.clone());
                    let total = data.len();
                    let Some((start, end)) = request_range(&text) else {
                        let header = format!(
                            "HTTP/1.1 200 OK\r\nContent-Length: {total}\r\nETag: \"v2\"\r\nConnection: close\r\n\r\n"
                        );
                        let _ = stream.write_all(header.as_bytes());
                        let _ = stream.write_all(&data);
                        return;
                    };
                    let start = start.min(total - 1);
                    let end = end.min(total - 1);
                    let chunk = &data[start..=end];
                    let header = format!(
                        "HTTP/1.1 206 Partial Content\r\nContent-Length: {}\r\nContent-Range: bytes {start}-{end}/{total}\r\nETag: \"v2\"\r\nConnection: close\r\n\r\n",
                        chunk.len()
                    );
                    if stream.write_all(header.as_bytes()).is_ok() {
                        let _ = stream.write_all(chunk);
                    }
                });
            }
        });
        let dir = std::env::temp_dir().join(format!("zylra-idm-vseg-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let dest = dir.join("changed-seg.bin");
        let url = format!("http://{address}/changed-seg.bin");
        let mut probe = manual_probe(&url, size as u64);
        probe.etag = "\"v1\"".to_string();
        let outcome = download(
            IdmRequest {
                dest: dest.clone(),
                probe,
                connections: 4,
                rate: rate_handle(None),
                proxy: String::new(),
                expected_checksum: None,
                resume: Vec::new(),
                cancel: Arc::new(AtomicBool::new(false)),
                context: None,
                warn: None,
            },
            |_| {},
        )
        .await
        .unwrap();
        match outcome {
            IdmOutcome::Completed { bytes, .. } => assert_eq!(bytes, size as u64),
            other => panic!("unexpected outcome: {other:?}"),
        }
        assert_eq!(std::fs::read(&dest).unwrap(), *body_v2);
        let requests = seen.lock().unwrap().clone();
        assert!(
            requests
                .iter()
                .any(|value| value.as_deref() == Some("\"v1\"")),
            "first attempt must use the stale validator"
        );
        assert!(
            requests
                .iter()
                .any(|value| value.as_deref() == Some("\"v2\"")),
            "retry must use the new validator"
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn durable_offsets_publish_only_after_commit() {
        let segment = Arc::new(LiveSegment::new(0, 0, 1023, 0));
        segment.active.store(true, Ordering::Relaxed);
        let shared = Shared {
            total: AtomicU64::new(1024),
            downloaded: AtomicU64::new(0),
            transferred: AtomicU64::new(0),
            active: AtomicU64::new(0),
            segments: std::sync::Mutex::new(vec![segment.clone()]),
            cancel: Arc::new(AtomicBool::new(false)),
            done: AtomicBool::new(false),
            done_notify: Notify::new(),
            abort: AtomicBool::new(false),
            worker_limit: AtomicUsize::new(1),
            opening_active: AtomicBool::new(false),
            ceiling: AtomicUsize::new(1),
            limit_notify: Notify::new(),
            overload_seq: AtomicU64::new(0),
            writer_error: StdMutex::new(None),
        };
        shared.mark_written(0, 300);
        assert_eq!(shared.downloaded.load(Ordering::Relaxed), 0);
        assert_eq!(shared.records()[0].downloaded, 0);
        let snapshot = shared.snapshot_written();
        assert_eq!(snapshot, vec![(0, 300)]);
        assert_eq!(shared.downloaded.load(Ordering::Relaxed), 0);
        assert_eq!(shared.commit_durable(&snapshot), 300);
        assert_eq!(shared.downloaded.load(Ordering::Relaxed), 300);
        assert_eq!(shared.records()[0].downloaded, 300);
        // A later write is not visible until the next sync commits it.
        shared.mark_written(0, 200);
        assert_eq!(shared.downloaded.load(Ordering::Relaxed), 300);
        assert_eq!(shared.records()[0].downloaded, 300);
    }

    #[tokio::test]
    async fn writer_publishes_durable_bytes_on_shutdown_and_fails_honestly() {
        let dir = std::env::temp_dir().join(format!("zylra-idm-writer-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let file_path = dir.join("scratch.bin");
        let file = std::fs::OpenOptions::new()
            .create(true)
            .write(true)
            .truncate(true)
            .open(&file_path)
            .unwrap();
        file.set_len(128 * 1024).unwrap();
        let segment = Arc::new(LiveSegment::new(
            0,
            0,
            file.metadata().unwrap().len() - 1,
            0,
        ));
        segment.active.store(true, Ordering::Relaxed);
        let shared = Arc::new(Shared {
            total: AtomicU64::new(file.metadata().unwrap().len()),
            downloaded: AtomicU64::new(0),
            transferred: AtomicU64::new(0),
            active: AtomicU64::new(0),
            segments: std::sync::Mutex::new(vec![segment]),
            cancel: Arc::new(AtomicBool::new(false)),
            done: AtomicBool::new(false),
            done_notify: Notify::new(),
            abort: AtomicBool::new(false),
            worker_limit: AtomicUsize::new(1),
            opening_active: AtomicBool::new(false),
            ceiling: AtomicUsize::new(1),
            limit_notify: Notify::new(),
            overload_seq: AtomicU64::new(0),
            writer_error: StdMutex::new(None),
        });
        let (writer, handle) = spawn_writer(file, shared.clone());
        let first = vec![0xAB_u8; 4096];
        let second = vec![0xCD_u8; 4096];
        writer
            .write(&shared, Some(0), 7000, first.clone())
            .await
            .unwrap();
        writer
            .write(&shared, Some(0), 0, second.clone())
            .await
            .unwrap();
        finish_writer(writer, handle, &shared).await.unwrap();
        assert_eq!(
            shared.downloaded.load(Ordering::Relaxed),
            (first.len() + second.len()) as u64
        );
        let written = std::fs::read(&file_path).unwrap();
        assert_eq!(&written[7000..7000 + first.len()], first.as_slice());
        assert_eq!(&written[..second.len()], second.as_slice());

        // A write failure must never advance the durable counters.
        let read_only = std::fs::OpenOptions::new()
            .read(true)
            .open(&file_path)
            .unwrap();
        let segment = Arc::new(LiveSegment::new(0, 0, 1023, 0));
        let shared = Arc::new(Shared {
            total: AtomicU64::new(1024),
            downloaded: AtomicU64::new(0),
            transferred: AtomicU64::new(0),
            active: AtomicU64::new(0),
            segments: std::sync::Mutex::new(vec![segment]),
            cancel: Arc::new(AtomicBool::new(false)),
            done: AtomicBool::new(false),
            done_notify: Notify::new(),
            abort: AtomicBool::new(false),
            worker_limit: AtomicUsize::new(1),
            opening_active: AtomicBool::new(false),
            ceiling: AtomicUsize::new(1),
            limit_notify: Notify::new(),
            overload_seq: AtomicU64::new(0),
            writer_error: StdMutex::new(None),
        });
        let (writer, handle) = spawn_writer(read_only, shared.clone());
        let _ = writer.write(&shared, Some(0), 0, vec![1_u8; 512]).await;
        let result = finish_writer(writer, handle, &shared).await;
        assert!(result.is_err(), "writing to a read-only handle must fail");
        assert_eq!(shared.downloaded.load(Ordering::Relaxed), 0);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn single_stream_discards_unsynced_tail_and_unrecorded_part() {
        let body: Vec<u8> = (0..300_000).map(|index| (index % 173) as u8).collect();
        let half = 150_000usize;
        let payload = body.clone();
        let seen: Arc<StdMutex<Vec<String>>> = Arc::new(StdMutex::new(Vec::new()));
        let seen_log = seen.clone();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        std::thread::spawn(move || {
            for stream in listener.incoming().take(8).flatten() {
                let data = payload.clone();
                let seen = seen_log.clone();
                std::thread::spawn(move || {
                    let mut stream = stream;
                    let text = read_request(&mut stream);
                    seen.lock().unwrap().push(text.clone());
                    let total = data.len();
                    if let Some((start, end)) = request_range(&text) {
                        let start = start.min(total - 1);
                        let end = end.min(total - 1);
                        let chunk = &data[start..=end];
                        let header = format!(
                            "HTTP/1.1 206 Partial Content\r\nContent-Length: {}\r\nContent-Range: bytes {start}-{end}/{total}\r\nETag: \"v1\"\r\nConnection: close\r\n\r\n",
                            chunk.len()
                        );
                        if stream.write_all(header.as_bytes()).is_ok() {
                            let _ = stream.write_all(chunk);
                        }
                    } else {
                        let header = format!(
                            "HTTP/1.1 200 OK\r\nContent-Length: {total}\r\nETag: \"v1\"\r\nConnection: close\r\n\r\n"
                        );
                        let _ = stream.write_all(header.as_bytes());
                        let _ = stream.write_all(&data);
                    }
                });
            }
        });
        let url = format!("http://{address}/unsynced.bin");

        // Unsynced trailing bytes after the persisted durable offset are cut
        // and the resume starts exactly at that offset.
        let dir = std::env::temp_dir().join(format!("zylra-idm-unsynced-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let dest = dir.join("trim.bin");
        let part = single_part_path(&dest);
        let mut on_disk = body[..half].to_vec();
        on_disk.extend_from_slice(&[0xEE_u8; 4096]);
        std::fs::write(&part, &on_disk).unwrap();
        let mut probe = manual_probe(&url, body.len() as u64);
        probe.etag = "\"v1\"".to_string();
        let outcome = download(
            IdmRequest {
                dest: dest.clone(),
                probe,
                connections: 1,
                rate: rate_handle(None),
                proxy: String::new(),
                expected_checksum: None,
                resume: vec![SegmentRecord {
                    index: 0,
                    start: 0,
                    end: body.len() as u64 - 1,
                    downloaded: half as u64,
                }],
                cancel: Arc::new(AtomicBool::new(false)),
                context: None,
                warn: None,
            },
            |_| {},
        )
        .await
        .unwrap();
        match outcome {
            IdmOutcome::Completed { resumed, .. } => assert!(resumed),
            other => panic!("unexpected outcome: {other:?}"),
        }
        assert_eq!(std::fs::read(&dest).unwrap(), body);
        let requests = seen.lock().unwrap().clone();
        assert_eq!(request_range(&requests[0]), Some((half, usize::MAX)));
        let _ = std::fs::remove_dir_all(dir);

        // Without a persisted durable record the .part bytes are discarded,
        // even when they are already the full remote length.
        let dir = std::env::temp_dir().join(format!("zylra-idm-unrecorded-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let dest = dir.join("fake.bin");
        let part = single_part_path(&dest);
        std::fs::write(&part, vec![0xAB_u8; body.len()]).unwrap();
        let mut probe = manual_probe(&url, body.len() as u64);
        probe.etag = "\"v1\"".to_string();
        seen.lock().unwrap().clear();
        let outcome = download(
            IdmRequest {
                dest: dest.clone(),
                probe,
                connections: 1,
                rate: rate_handle(None),
                proxy: String::new(),
                expected_checksum: None,
                resume: Vec::new(),
                cancel: Arc::new(AtomicBool::new(false)),
                context: None,
                warn: None,
            },
            |_| {},
        )
        .await
        .unwrap();
        match outcome {
            IdmOutcome::Completed { resumed, .. } => assert!(!resumed),
            other => panic!("unexpected outcome: {other:?}"),
        }
        assert_eq!(std::fs::read(&dest).unwrap(), body);
        let requests = seen.lock().unwrap().clone();
        assert_eq!(
            requests.len(),
            1,
            "a fake full-length part must not trigger a resume request: {requests:?}"
        );
        assert_eq!(request_range(&requests[0]), None);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn segmented_ignores_fake_full_length_scratch_without_records() {
        let body: Arc<Vec<u8>> = Arc::new(
            (0..(2 * 1024 * 1024))
                .map(|index| (index % 199) as u8)
                .collect(),
        );
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let payload = body.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming().take(64).flatten() {
                let data = payload.clone();
                std::thread::spawn(move || {
                    let mut stream = stream;
                    let text = read_request(&mut stream);
                    let total = data.len();
                    let Some((start, end)) = request_range(&text) else {
                        let header = format!(
                            "HTTP/1.1 200 OK\r\nContent-Length: {total}\r\nConnection: close\r\n\r\n"
                        );
                        let _ = stream.write_all(header.as_bytes());
                        let _ = stream.write_all(&data);
                        return;
                    };
                    let start = start.min(total - 1);
                    let end = end.min(total - 1);
                    let chunk = &data[start..=end];
                    let header = format!(
                        "HTTP/1.1 206 Partial Content\r\nContent-Length: {}\r\nContent-Range: bytes {start}-{end}/{total}\r\nConnection: close\r\n\r\n",
                        chunk.len()
                    );
                    if stream.write_all(header.as_bytes()).is_ok() {
                        let _ = stream.write_all(chunk);
                    }
                });
            }
        });
        let dir = std::env::temp_dir().join(format!("zylra-idm-fakeseg-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let dest = dir.join("fake-seg.bin");
        let store = segment_store_path(&dest);
        // A full-length scratch file with garbage and no durable records must
        // never be mistaken for completed or resumable data.
        std::fs::write(&store, vec![0xCD_u8; body.len()]).unwrap();
        let url = format!("http://{address}/fake.bin");
        let outcome = download(
            IdmRequest {
                dest: dest.clone(),
                probe: manual_probe(&url, body.len() as u64),
                connections: 4,
                rate: rate_handle(None),
                proxy: String::new(),
                expected_checksum: None,
                resume: Vec::new(),
                cancel: Arc::new(AtomicBool::new(false)),
                context: None,
                warn: None,
            },
            |_| {},
        )
        .await
        .unwrap();
        match outcome {
            IdmOutcome::Completed { resumed, bytes, .. } => {
                assert!(!resumed);
                assert_eq!(bytes, body.len() as u64);
            }
            other => panic!("unexpected outcome: {other:?}"),
        }
        assert_eq!(std::fs::read(&dest).unwrap(), *body);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn connection_ramp_plan_and_host_limit_backoff() {
        assert_eq!(initial_connection_plan(12, 16, None), (12, 4, 12));
        assert_eq!(initial_connection_plan(2, 16, None), (2, 2, 2));
        assert_eq!(initial_connection_plan(12, 16, Some(2)), (12, 2, 2));
        assert_eq!(initial_connection_plan(12, 3, Some(8)), (3, 3, 3));
        assert_eq!(initial_connection_plan(12, 16, Some(8)), (12, 4, 8));
        assert_eq!(HOST_LIMIT_TTL, Duration::from_secs(10 * 60));
        assert_eq!(EXTRA_PROBE_INITIAL_SECS, 20);
        assert_eq!(PROBE_EXTRA_MAX, Duration::from_secs(5 * 60));

        let due_url = "http://ramp-due.invalid/file";
        forget_host_limit(due_url);
        remember_host_limit(due_url, 2);
        assert!(!host_probe_due(due_url));
        let key = host_limit_key(due_url).unwrap();
        host_limits()
            .lock()
            .unwrap()
            .get_mut(&key)
            .unwrap()
            .next_probe = Instant::now() - Duration::from_millis(1);
        assert!(host_probe_due(due_url));
        forget_host_limit(due_url);

        let url = "http://ramp-backoff.invalid/file";
        let key = host_limit_key(url).unwrap();
        forget_host_limit(url);
        remember_host_limit(url, 6);
        let first = *host_limits().lock().unwrap().get(&key).unwrap();
        assert_eq!(first.limit, 6);
        assert_eq!(first.probe_delay, PROBE_EXTRA_INITIAL);
        remember_host_limit(url, 4);
        let second = *host_limits().lock().unwrap().get(&key).unwrap();
        assert_eq!(second.limit, 4);
        assert_eq!(
            second.probe_delay,
            (PROBE_EXTRA_INITIAL * 2).min(PROBE_EXTRA_MAX)
        );
        for _ in 0..12 {
            remember_host_limit(url, 3);
        }
        let capped = *host_limits().lock().unwrap().get(&key).unwrap();
        assert_eq!(capped.limit, 3);
        assert_eq!(capped.probe_delay, PROBE_EXTRA_MAX);
        assert!(!host_probe_due(url));
        host_limits()
            .lock()
            .unwrap()
            .get_mut(&key)
            .unwrap()
            .next_probe = Instant::now() - Duration::from_millis(1);
        assert!(host_probe_due(url));
        confirm_host_limit(url, 5);
        let confirmed = *host_limits().lock().unwrap().get(&key).unwrap();
        assert_eq!(confirmed.limit, 5);
        assert_eq!(confirmed.probe_delay, PROBE_EXTRA_INITIAL);
        assert!(!host_probe_due(url));
        forget_host_limit(url);
        assert!(remembered_host_limit(url).is_none());
    }

    #[tokio::test]
    async fn ramp_starts_at_four_and_peaks_above_four() {
        let body: Arc<Vec<u8>> = Arc::new(
            (0..(8 * 1024 * 1024))
                .map(|index| (index % 229) as u8)
                .collect(),
        );
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let active = Arc::new(AtomicU32::new(0));
        let peak = Arc::new(AtomicU32::new(0));
        let requests = Arc::new(AtomicU32::new(0));
        let active_log = active.clone();
        let peak_log = peak.clone();
        let requests_log = requests.clone();
        let payload = body.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming().take(64).flatten() {
                let data = payload.clone();
                let active = active_log.clone();
                let peak = peak_log.clone();
                let requests = requests_log.clone();
                std::thread::spawn(move || {
                    let mut stream = stream;
                    let text = read_request(&mut stream);
                    requests.fetch_add(1, Ordering::Relaxed);
                    let now_active = active.fetch_add(1, Ordering::Relaxed) + 1;
                    peak.fetch_max(now_active, Ordering::Relaxed);
                    std::thread::sleep(Duration::from_millis(150));
                    send_body_response(&mut stream, &data, &text, None, None);
                    active.fetch_sub(1, Ordering::Relaxed);
                });
            }
        });
        let dir = std::env::temp_dir().join(format!("zylra-idm-ramp-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let dest = dir.join("ramped.bin");
        let url = format!("http://{address}/ramped.bin");
        forget_host_limit(&url);
        let outcome = download(
            IdmRequest {
                dest: dest.clone(),
                probe: manual_probe(&url, body.len() as u64),
                connections: 8,
                rate: rate_handle(None),
                proxy: String::new(),
                expected_checksum: None,
                resume: Vec::new(),
                cancel: Arc::new(AtomicBool::new(false)),
                context: None,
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
        assert_eq!(std::fs::read(&dest).unwrap(), *body);
        let peak = peak.load(Ordering::Relaxed);
        assert!(
            peak > 4 && peak <= 8,
            "engine must start at four and ramp up to the requested eight, peak={peak}"
        );
        assert!(requests.load(Ordering::Relaxed) >= 8);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn forbidden_with_other_progress_is_retried_as_refusal() {
        let body: Arc<Vec<u8>> = Arc::new(
            (0..(4 * 1024 * 1024))
                .map(|index| (index % 233) as u8)
                .collect(),
        );
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let requests = Arc::new(AtomicU32::new(0));
        let forbidden = Arc::new(AtomicU32::new(0));
        let requests_log = requests.clone();
        let forbidden_log = forbidden.clone();
        let payload = body.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming().take(64).flatten() {
                let data = payload.clone();
                let requests = requests_log.clone();
                let forbidden = forbidden_log.clone();
                std::thread::spawn(move || {
                    let mut stream = stream;
                    let text = read_request(&mut stream);
                    let count = requests.fetch_add(1, Ordering::Relaxed) + 1;
                    if count == 2 {
                        std::thread::sleep(Duration::from_millis(80));
                        forbidden.fetch_add(1, Ordering::Relaxed);
                        let header =
                            "HTTP/1.1 403 Forbidden\r\nContent-Length: 0\r\nConnection: close\r\n\r\n";
                        let _ = stream.write_all(header.as_bytes());
                        return;
                    }
                    send_body_response(&mut stream, &data, &text, None, None);
                });
            }
        });
        let dir = std::env::temp_dir().join(format!("zylra-idm-403ok-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let dest = dir.join("refused.bin");
        let url = format!("http://{address}/refused.bin");
        forget_host_limit(&url);
        let outcome = download(
            IdmRequest {
                dest: dest.clone(),
                probe: manual_probe(&url, body.len() as u64),
                connections: 2,
                rate: rate_handle(None),
                proxy: String::new(),
                expected_checksum: None,
                resume: Vec::new(),
                cancel: Arc::new(AtomicBool::new(false)),
                context: None,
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
        assert_eq!(std::fs::read(&dest).unwrap(), *body);
        assert_eq!(forbidden.load(Ordering::Relaxed), 1);
        assert!(
            requests.load(Ordering::Relaxed) > 4,
            "the refused segment must be retried after requeueing"
        );
        forget_host_limit(&url);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn forbidden_without_progress_is_fatal() {
        let body: Arc<Vec<u8>> = Arc::new(
            (0..(3 * 1024 * 1024))
                .map(|index| (index % 227) as u8)
                .collect(),
        );
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let hits = Arc::new(AtomicU32::new(0));
        let hits_log = hits.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming().take(64).flatten() {
                let hits = hits_log.clone();
                std::thread::spawn(move || {
                    let mut stream = stream;
                    let _ = read_request(&mut stream);
                    hits.fetch_add(1, Ordering::Relaxed);
                    let header =
                        "HTTP/1.1 403 Forbidden\r\nContent-Length: 0\r\nConnection: close\r\n\r\n";
                    let _ = stream.write_all(header.as_bytes());
                });
            }
        });
        let dir = std::env::temp_dir().join(format!("zylra-idm-403no-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let dest = dir.join("denied.bin");
        let url = format!("http://{address}/denied.bin");
        forget_host_limit(&url);
        let error = download(
            IdmRequest {
                dest: dest.clone(),
                probe: manual_probe(&url, body.len() as u64),
                connections: 2,
                rate: rate_handle(None),
                proxy: String::new(),
                expected_checksum: None,
                resume: Vec::new(),
                cancel: Arc::new(AtomicBool::new(false)),
                context: None,
                warn: None,
            },
            |_| {},
        )
        .await
        .expect_err("403 without any progressing segment must fail");
        assert!(error.contains("403"), "unexpected error: {error}");
        assert!(
            hits.load(Ordering::Relaxed) <= 2,
            "403 must not be retried: hits={}",
            hits.load(Ordering::Relaxed)
        );
        assert!(remembered_host_limit(&url).is_none());
        assert!(!dest.exists());
        let _ = std::fs::remove_dir_all(dir);
    }

    fn seed_due_host_limit(url: &str, limit: usize) {
        let key = host_limit_key(url).unwrap();
        let now = Instant::now();
        host_limits().lock().unwrap().insert(
            key,
            HostLimitState {
                limit,
                at: now,
                probe_delay: PROBE_EXTRA_INITIAL,
                next_probe: now,
            },
        );
    }

    #[tokio::test]
    async fn probe_raises_host_limit_by_one_after_delay() {
        let body: Arc<Vec<u8>> = Arc::new(
            (0..(8 * 1024 * 1024))
                .map(|index| (index % 241) as u8)
                .collect(),
        );
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let active = Arc::new(AtomicU32::new(0));
        let peak = Arc::new(AtomicU32::new(0));
        let active_log = active.clone();
        let peak_log = peak.clone();
        let payload = body.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming().take(64).flatten() {
                let data = payload.clone();
                let active = active_log.clone();
                let peak = peak_log.clone();
                std::thread::spawn(move || {
                    let mut stream = stream;
                    let text = read_request(&mut stream);
                    let now_active = active.fetch_add(1, Ordering::Relaxed) + 1;
                    peak.fetch_max(now_active, Ordering::Relaxed);
                    std::thread::sleep(Duration::from_millis(150));
                    send_body_response(&mut stream, &data, &text, None, None);
                    active.fetch_sub(1, Ordering::Relaxed);
                });
            }
        });
        let dir = std::env::temp_dir().join(format!("zylra-idm-probeok-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let dest = dir.join("probed.bin");
        let url = format!("http://{address}/probed.bin");
        // A remembered limit of four caps the ceiling at four; the due probe
        // opens a fifth connection, which succeeds and raises the limit to five.
        seed_due_host_limit(&url, 4);
        let outcome = download(
            IdmRequest {
                dest: dest.clone(),
                probe: manual_probe(&url, body.len() as u64),
                connections: 8,
                rate: rate_handle(None),
                proxy: String::new(),
                expected_checksum: None,
                resume: Vec::new(),
                cancel: Arc::new(AtomicBool::new(false)),
                context: None,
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
        assert_eq!(std::fs::read(&dest).unwrap(), *body);
        let peak = peak.load(Ordering::Relaxed);
        assert!(
            peak >= 5,
            "the due probe must open one extra connection, peak={peak}"
        );
        assert_eq!(
            remembered_host_limit(&url),
            Some(5),
            "a successful probe must remember the probed limit"
        );
        let key = host_limit_key(&url).unwrap();
        let entry = *host_limits().lock().unwrap().get(&key).unwrap();
        assert_eq!(entry.probe_delay, PROBE_EXTRA_INITIAL);
        forget_host_limit(&url);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn failed_probe_doubles_host_probe_delay() {
        let body: Arc<Vec<u8>> = Arc::new(
            (0..(6 * 1024 * 1024))
                .map(|index| (index % 239) as u8)
                .collect(),
        );
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let active = Arc::new(AtomicU32::new(0));
        let active_log = active.clone();
        let payload = body.clone();
        // The four worker connections are held open until the extra probe
        // arrives, so the server deterministically sees a fifth concurrent
        // connection and refuses it even on a fast localhost transfer.
        let gate = Arc::new((StdMutex::new(false), std::sync::Condvar::new()));
        let gate_log = gate.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming().take(64).flatten() {
                let data = payload.clone();
                let active = active_log.clone();
                let gate = gate_log.clone();
                std::thread::spawn(move || {
                    let mut stream = stream;
                    let text = read_request(&mut stream);
                    let now_active = active.fetch_add(1, Ordering::Relaxed) + 1;
                    if now_active > 4 {
                        active.fetch_sub(1, Ordering::Relaxed);
                        let header = "HTTP/1.1 503 Service Unavailable\r\nContent-Length: 0\r\nConnection: close\r\n\r\n";
                        let _ = stream.write_all(header.as_bytes());
                        let (lock, cvar) = &*gate;
                        *lock.lock().unwrap() = true;
                        cvar.notify_all();
                        return;
                    }
                    let (lock, cvar) = &*gate;
                    let mut released = lock.lock().unwrap();
                    let deadline = Instant::now() + Duration::from_secs(5);
                    while !*released {
                        let Some(left) = deadline.checked_duration_since(Instant::now()) else {
                            // Never hang the test if the engine finishes early.
                            break;
                        };
                        let (next, timeout) = cvar.wait_timeout(released, left).unwrap();
                        released = next;
                        if timeout.timed_out() {
                            break;
                        }
                    }
                    drop(released);
                    std::thread::sleep(Duration::from_millis(60));
                    send_body_response(&mut stream, &data, &text, None, None);
                    active.fetch_sub(1, Ordering::Relaxed);
                });
            }
        });
        let dir = std::env::temp_dir().join(format!("zylra-idm-probefail-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let dest = dir.join("probe-refused.bin");
        let url = format!("http://{address}/probe-refused.bin");
        seed_due_host_limit(&url, 4);
        let outcome = download(
            IdmRequest {
                dest: dest.clone(),
                probe: manual_probe(&url, body.len() as u64),
                connections: 8,
                rate: rate_handle(None),
                proxy: String::new(),
                expected_checksum: None,
                resume: Vec::new(),
                cancel: Arc::new(AtomicBool::new(false)),
                context: None,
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
        assert_eq!(std::fs::read(&dest).unwrap(), *body);
        assert_eq!(remembered_host_limit(&url), Some(4));
        let key = host_limit_key(&url).unwrap();
        let entry = *host_limits().lock().unwrap().get(&key).unwrap();
        assert_eq!(
            entry.probe_delay,
            (PROBE_EXTRA_INITIAL * 2).min(PROBE_EXTRA_MAX),
            "a refused probe must double the host probe delay"
        );
        forget_host_limit(&url);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn capped_opening_probe_streams_with_ranges_and_reuses_prefix() {
        const CAP: usize = 256 * 1024;
        let body: Arc<Vec<u8>> = Arc::new(
            (0..(4 * 1024 * 1024))
                .map(|index| (index % 247) as u8)
                .collect(),
        );
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let log: Arc<StdMutex<Vec<(usize, usize)>>> = Arc::new(StdMutex::new(Vec::new()));
        let log_handle = log.clone();
        let payload = body.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming().take(256).flatten() {
                let data = payload.clone();
                let log = log_handle.clone();
                std::thread::spawn(move || {
                    let mut stream = stream;
                    let text = read_request(&mut stream);
                    let Some((mut start, mut end)) = request_range(&text) else {
                        return;
                    };
                    let total = data.len();
                    start = start.min(total - 1);
                    end = end.min(total - 1).min(start + CAP - 1);
                    log.lock().unwrap().push((start, end));
                    let chunk = &data[start..=end];
                    let header = format!(
                        "HTTP/1.1 206 Partial Content\r\nContent-Length: {}\r\nContent-Range: bytes {start}-{end}/{total}\r\nAccept-Ranges: bytes\r\nETag: \"cap-v1\"\r\nConnection: close\r\n\r\n",
                        chunk.len()
                    );
                    if stream.write_all(header.as_bytes()).is_ok() {
                        let _ = stream.write_all(chunk);
                    }
                });
            }
        });

        let url = format!("http://{address}/capped.bin");
        let client = build_client().unwrap();
        let (probe, opening) = open_probe(&client, &url).await.unwrap();
        assert_eq!(probe.content_length, Some(body.len() as u64));
        assert!(probe.accepts_ranges);
        assert!(
            opening.is_some(),
            "a capped 206 opening reply must still be reused"
        );
        let dir =
            std::env::temp_dir().join(format!("zylra-idm-capped-open-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let dest = dir.join("capped.bin");
        let outcome = download_started(
            IdmRequest {
                dest: dest.clone(),
                probe,
                connections: 4,
                rate: rate_handle(None),
                proxy: String::new(),
                expected_checksum: None,
                resume: Vec::new(),
                cancel: Arc::new(AtomicBool::new(false)),
                context: None,
                warn: None,
            },
            opening,
            |_| {},
        )
        .await
        .unwrap();
        match outcome {
            IdmOutcome::Completed { bytes, .. } => assert_eq!(bytes, body.len() as u64),
            other => panic!("unexpected outcome: {other:?}"),
        }
        assert_eq!(std::fs::read(&dest).unwrap(), *body);
        let logged = log.lock().unwrap().clone();
        assert!(!logged.is_empty());
        assert_eq!(logged[0].0, 0, "first request must be the opening probe");
        assert!(
            logged.iter().skip(1).all(|(start, _)| *start != 0),
            "byte zero must not be requested again after the opening prefix: {logged:?}"
        );
        assert!(
            logged.iter().skip(1).any(|(start, _)| *start == CAP),
            "segment zero must continue after the capped opening prefix: {logged:?}"
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn opening_stream_counts_against_connection_limit() {
        let body: Arc<Vec<u8>> = Arc::new(
            (0..(2 * 1024 * 1024))
                .map(|index| (index % 239) as u8)
                .collect(),
        );
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let active = Arc::new(AtomicU32::new(0));
        let peak = Arc::new(AtomicU32::new(0));
        let active_log = active.clone();
        let peak_log = peak.clone();
        let payload = body.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming().take(64).flatten() {
                let data = payload.clone();
                let active = active_log.clone();
                let peak = peak_log.clone();
                std::thread::spawn(move || {
                    let mut stream = stream;
                    let text = read_request(&mut stream);
                    let total = data.len();
                    let (status, start, end) = match request_range(&text) {
                        Some((start, end)) => {
                            let start = start.min(total - 1);
                            let end = end.min(total - 1).max(start);
                            ("206 Partial Content", start, end)
                        }
                        None => ("200 OK", 0, total - 1),
                    };
                    let now = active.fetch_add(1, Ordering::SeqCst) + 1;
                    peak.fetch_max(now, Ordering::SeqCst);
                    let chunk = &data[start..=end];
                    let mut header = format!(
                        "HTTP/1.1 {status}\r\nContent-Length: {}\r\nAccept-Ranges: bytes\r\nConnection: close\r\n",
                        chunk.len()
                    );
                    if status.starts_with("206") {
                        header.push_str(&format!("Content-Range: bytes {start}-{end}/{total}\r\n"));
                    }
                    header.push_str("\r\n");
                    if stream.write_all(header.as_bytes()).is_ok() {
                        // Keep the opening response in flight long enough for
                        // both workers to race for their first request.
                        std::thread::sleep(Duration::from_millis(200));
                        active.fetch_sub(1, Ordering::SeqCst);
                        let _ = stream.write_all(chunk);
                    } else {
                        active.fetch_sub(1, Ordering::SeqCst);
                    }
                });
            }
        });

        let url = format!("http://{address}/limited.bin");
        let client = build_client().unwrap();
        let (probe, opening) = open_probe(&client, &url).await.unwrap();
        assert_eq!(probe.content_length, Some(body.len() as u64));
        let dir =
            std::env::temp_dir().join(format!("zylra-idm-opening-limit-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let dest = dir.join("limited.bin");
        let outcome = download_started(
            IdmRequest {
                dest: dest.clone(),
                probe,
                connections: 2,
                rate: rate_handle(None),
                proxy: String::new(),
                expected_checksum: None,
                resume: Vec::new(),
                cancel: Arc::new(AtomicBool::new(false)),
                context: None,
                warn: None,
            },
            opening,
            |_| {},
        )
        .await
        .unwrap();
        match outcome {
            IdmOutcome::Completed { bytes, .. } => assert_eq!(bytes, body.len() as u64),
            other => panic!("unexpected outcome: {other:?}"),
        }
        assert_eq!(std::fs::read(&dest).unwrap(), *body);
        let observed_peak = peak.load(Ordering::SeqCst);
        assert!(
            observed_peak <= 2,
            "the opening stream must occupy one of the two connection slots, peak={observed_peak}"
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn single_stream_accepts_capped_range_and_resumes() {
        const CAP: usize = 300 * 1024;
        let body: Arc<Vec<u8>> =
            Arc::new((0..(512 * 1024)).map(|index| (index % 241) as u8).collect());
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let log: Arc<StdMutex<Vec<(usize, usize)>>> = Arc::new(StdMutex::new(Vec::new()));
        let log_handle = log.clone();
        let payload = body.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming().take(16).flatten() {
                let data = payload.clone();
                let log = log_handle.clone();
                std::thread::spawn(move || {
                    let mut stream = stream;
                    let text = read_request(&mut stream);
                    let total = data.len();
                    let (status, start, mut end) = match request_range(&text) {
                        Some((start, end)) => {
                            let start = start.min(total - 1);
                            let end = end.min(total - 1).max(start);
                            ("206 Partial Content", start, end)
                        }
                        None => ("200 OK", 0, total - 1),
                    };
                    log.lock().unwrap().push((start, end));
                    if status.starts_with("206") {
                        end = end.min(start + CAP - 1);
                    }
                    let chunk = &data[start..=end];
                    let mut header = format!(
                        "HTTP/1.1 {status}\r\nContent-Length: {}\r\nAccept-Ranges: bytes\r\nETag: \"v1\"\r\nConnection: close\r\n",
                        chunk.len()
                    );
                    if status.starts_with("206") {
                        header.push_str(&format!("Content-Range: bytes {start}-{end}/{total}\r\n"));
                    }
                    header.push_str("\r\n");
                    if stream.write_all(header.as_bytes()).is_ok() {
                        let _ = stream.write_all(chunk);
                    }
                });
            }
        });

        let url = format!("http://{address}/capped-single.bin");
        let client = build_client().unwrap();
        let (probe, opening) = open_probe(&client, &url).await.unwrap();
        assert_eq!(probe.content_length, Some(body.len() as u64));
        let dir =
            std::env::temp_dir().join(format!("zylra-idm-capped-single-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let dest = dir.join("capped-single.bin");
        let outcome = download_started(
            IdmRequest {
                dest: dest.clone(),
                probe,
                connections: 1,
                rate: rate_handle(None),
                proxy: String::new(),
                expected_checksum: None,
                resume: Vec::new(),
                cancel: Arc::new(AtomicBool::new(false)),
                context: None,
                warn: None,
            },
            opening,
            |_| {},
        )
        .await
        .unwrap();
        match outcome {
            IdmOutcome::Completed { bytes, resumed, .. } => {
                assert_eq!(bytes, body.len() as u64);
                assert!(
                    resumed,
                    "the capped reply must resume from its durable offset"
                );
            }
            other => panic!("unexpected outcome: {other:?}"),
        }
        assert_eq!(std::fs::read(&dest).unwrap(), *body);
        let logged = log.lock().unwrap().clone();
        assert!(
            logged.len() >= 2,
            "single stream must request the rest after a capped reply: {logged:?}"
        );
        assert_eq!(logged[0].0, 0);
        assert_eq!(
            logged[1].0, CAP,
            "the follow-up request must resume at the durable offset: {logged:?}"
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn opening_probe_response_continues_as_first_segment() {
        let body: Arc<Vec<u8>> = Arc::new(
            (0..(3 * 1024 * 1024))
                .map(|index| (index % 251) as u8)
                .collect(),
        );
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let log: Arc<StdMutex<Vec<String>>> = Arc::new(StdMutex::new(Vec::new()));
        let log_handle = log.clone();
        let payload = body.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { break };
                let text = read_request(&mut stream);
                let request_line = text.lines().next().unwrap_or("").to_string();
                let range = text
                    .lines()
                    .find(|line| line.trim().to_ascii_lowercase().starts_with("range:"))
                    .map(|line| line.trim().to_string())
                    .unwrap_or_default();
                log_handle
                    .lock()
                    .unwrap()
                    .push(format!("{request_line} | {range}"));
                let total = payload.len();
                let range_value = text.lines().find_map(|line| {
                    line.trim()
                        .to_ascii_lowercase()
                        .strip_prefix("range:")
                        .map(|value| value.trim().to_string())
                });
                let (start, end) = match range_value
                    .as_deref()
                    .and_then(|value| value.strip_prefix("bytes="))
                {
                    Some(spec) => {
                        let (start_raw, end_raw) = spec.split_once('-').unwrap_or(("0", ""));
                        let start = start_raw.parse::<usize>().unwrap_or(0).min(total - 1);
                        let end = if end_raw.is_empty() {
                            total - 1
                        } else {
                            end_raw.parse::<usize>().unwrap_or(total - 1).min(total - 1)
                        };
                        (start, end)
                    }
                    None => (0, total - 1),
                };
                let chunk = &payload[start..=end];
                let header = format!(
                    "HTTP/1.1 206 Partial Content\r\nContent-Length: {}\r\nContent-Range: bytes {start}-{end}/{total}\r\nAccept-Ranges: bytes\r\nConnection: close\r\n\r\n",
                    chunk.len()
                );
                let _ = stream.write_all(header.as_bytes());
                let _ = stream.write_all(chunk);
            }
        });

        let url = format!("http://{address}/opening.bin");
        let client = build_client().unwrap();
        let (probe, opening) = open_probe(&client, &url).await.unwrap();
        assert!(probe.accepts_ranges);
        assert_eq!(probe.content_length, Some(body.len() as u64));
        assert!(opening.is_some());
        let dir = std::env::temp_dir().join(format!("zylra-idm-open-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let dest = dir.join("opening.bin");
        let outcome = download_started(
            IdmRequest {
                dest: dest.clone(),
                probe,
                connections: 4,
                rate: rate_handle(None),
                proxy: String::new(),
                expected_checksum: None,
                resume: Vec::new(),
                cancel: Arc::new(AtomicBool::new(false)),
                context: None,
                warn: None,
            },
            opening,
            |_| {},
        )
        .await
        .unwrap();
        match outcome {
            IdmOutcome::Completed { bytes, .. } => assert_eq!(bytes, body.len() as u64),
            other => panic!("unexpected outcome: {other:?}"),
        }
        assert_eq!(std::fs::read(&dest).unwrap(), *body);
        let logged = log.lock().unwrap().clone();
        assert!(
            logged[0].contains("bytes=0-"),
            "first request must be the opening probe: {}",
            logged[0]
        );
        assert!(
            logged.len() >= 2,
            "segments must still run in parallel: {logged:?}"
        );
        for line in &logged[1..] {
            let range = line.split("| ").nth(1).unwrap_or("");
            let starts_at_zero = range
                .strip_prefix("Range: bytes=")
                .is_some_and(|spec| spec.starts_with('0'));
            assert!(
                !starts_at_zero,
                "byte zero must not be requested twice: {line}"
            );
        }
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn opening_probe_serves_single_stream_without_another_request() {
        let body: Arc<Vec<u8>> =
            Arc::new((0..(512 * 1024)).map(|index| (index % 241) as u8).collect());
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let hits = Arc::new(AtomicU32::new(0));
        let hits_handle = hits.clone();
        let payload = body.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { break };
                let _text = read_request(&mut stream);
                hits_handle.fetch_add(1, Ordering::SeqCst);
                let header = format!(
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    payload.len()
                );
                let _ = stream.write_all(header.as_bytes());
                let _ = stream.write_all(&payload);
            }
        });

        let url = format!("http://{address}/single.bin");
        let client = build_client().unwrap();
        let (probe, opening) = open_probe(&client, &url).await.unwrap();
        assert!(!probe.accepts_ranges);
        assert_eq!(probe.content_length, Some(body.len() as u64));
        let dir =
            std::env::temp_dir().join(format!("zylra-idm-open-single-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let dest = dir.join("single.bin");
        let outcome = download_started(
            IdmRequest {
                dest: dest.clone(),
                probe,
                connections: 4,
                rate: rate_handle(None),
                proxy: String::new(),
                expected_checksum: None,
                resume: Vec::new(),
                cancel: Arc::new(AtomicBool::new(false)),
                context: None,
                warn: None,
            },
            opening,
            |_| {},
        )
        .await
        .unwrap();
        assert!(matches!(outcome, IdmOutcome::Completed { .. }));
        assert_eq!(std::fs::read(&dest).unwrap(), *body);
        assert_eq!(
            hits.load(Ordering::SeqCst),
            1,
            "a no-ranges server must serve the whole download from the opening response"
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn opening_error_classification_retries_only_transient_failures() {
        assert!(opening_error_retryable(
            "URL probe failed: operation timed out"
        ));
        assert!(opening_error_retryable(
            "URL probe failed with HTTP status 503 Service Unavailable"
        ));
        assert!(opening_error_retryable(
            "URL probe failed with HTTP status 429 Too Many Requests"
        ));
        assert!(!opening_error_retryable(
            "URL probe failed with HTTP status 404 Not Found"
        ));
        assert!(!opening_error_retryable(
            "URL probe returned an invalid Content-Range"
        ));
    }

    #[tokio::test]
    async fn transient_opening_failure_is_retried_before_falling_back() {
        let body: Arc<Vec<u8>> =
            Arc::new((0..(512 * 1024)).map(|index| (index % 239) as u8).collect());
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let hits = Arc::new(AtomicU32::new(0));
        let counter = hits.clone();
        let payload = body.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { break };
                let text = read_request(&mut stream);
                let attempt = counter.fetch_add(1, Ordering::SeqCst) + 1;
                if attempt == 1 {
                    let _ = stream.write_all(
                        b"HTTP/1.1 503 Service Unavailable\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                    );
                    continue;
                }
                let total = payload.len();
                let header = format!(
                    "HTTP/1.1 206 Partial Content\r\nContent-Length: {total}\r\nContent-Range: bytes 0-{}/{total}\r\nAccept-Ranges: bytes\r\nETag: \"v1\"\r\nConnection: close\r\n\r\n",
                    total - 1
                );
                if request_range(&text).is_some() && stream.write_all(header.as_bytes()).is_ok() {
                    let _ = stream.write_all(&payload);
                }
            }
        });

        let url = format!("http://{address}/retry-open.bin");
        let client = build_client().unwrap();
        let (probe, opening) = open_probe_with_retry(&client, &url, None)
            .await
            .expect("a transient 503 must be retried");
        assert!(probe.accepts_ranges);
        assert_eq!(probe.content_length, Some(body.len() as u64));
        assert!(opening.is_some());
        assert_eq!(hits.load(Ordering::SeqCst), 2);
    }

    #[tokio::test]
    async fn permanent_opening_failure_is_not_retried() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let hits = Arc::new(AtomicU32::new(0));
        let counter = hits.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { break };
                let _ = read_request(&mut stream);
                counter.fetch_add(1, Ordering::SeqCst);
                let _ = stream.write_all(
                    b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                );
            }
        });

        let url = format!("http://{address}/missing.bin");
        let client = build_client().unwrap();
        let error = match open_probe_with_retry(&client, &url, None).await {
            Ok(_) => panic!("a 404 must not be retried"),
            Err(error) => error,
        };
        assert!(error.contains("404"), "unexpected error: {error}");
        assert_eq!(hits.load(Ordering::SeqCst), 1);
    }

    #[tokio::test]
    async fn html_mid_transfer_keeps_loaded_partial_and_never_publishes() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        std::thread::spawn(move || {
            for stream in listener.incoming().take(16).flatten() {
                let mut stream = stream;
                let text = read_request(&mut stream);
                let (start, end) = request_range(&text).unwrap_or((0, 4095));
                let end = end.min(4095);
                let body = "<html><body>login</body></html>";
                let header = format!(
                    "HTTP/1.1 206 Partial Content\r\nContent-Type: text/html; charset=utf-8\r\nContent-Range: bytes {start}-{end}/4096\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                );
                let _ = stream.write_all(header.as_bytes());
                let _ = stream.write_all(body.as_bytes());
            }
        });
        let total = 4096_u64;
        let loaded = 1024_usize;
        let dir =
            std::env::temp_dir().join(format!("zylra-idm-html-partial-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let dest = dir.join("protected.bin");
        let store = segment_store_path(&dest);
        let mut partial = vec![0_u8; total as usize];
        for (index, byte) in partial[..loaded].iter_mut().enumerate() {
            *byte = (index % 251) as u8;
        }
        std::fs::write(&store, &partial).unwrap();
        let url = format!("http://{address}/protected.bin");
        let mut probe = manual_probe(&url, total);
        probe.content_type = "application/octet-stream".to_string();
        probe.etag = "\"v1\"".to_string();
        let context = context_for_url(&url);
        let error = download(
            IdmRequest {
                dest: dest.clone(),
                probe,
                connections: 4,
                rate: rate_handle(None),
                proxy: String::new(),
                expected_checksum: None,
                resume: vec![SegmentRecord {
                    index: 0,
                    start: 0,
                    end: total - 1,
                    downloaded: loaded as u64,
                }],
                cancel: Arc::new(AtomicBool::new(false)),
                context: Some(context),
                warn: None,
            },
            |_| {},
        )
        .await
        .expect_err("an HTML reply mid-transfer must fail the download");
        assert!(
            error.starts_with("download.html_page:"),
            "unexpected error: {error}"
        );
        assert!(!dest.exists(), "the login page must never be published");
        let kept = std::fs::read(&store).expect("partial scratch must be preserved");
        assert_eq!(kept.len(), total as usize);
        assert_eq!(&kept[..loaded], &partial[..loaded]);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn chunk_requests_only_carry_captured_headers_on_the_captured_origin() {
        let body: Arc<Vec<u8>> = Arc::new((0..4096).map(|index| (index % 191) as u8).collect());
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let seen = Arc::new(StdMutex::new(Vec::<String>::new()));
        let seen_log = seen.clone();
        let payload = body.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming().take(16).flatten() {
                let data = payload.clone();
                let log = seen_log.clone();
                std::thread::spawn(move || {
                    let mut stream = stream;
                    let text = read_request(&mut stream);
                    log.lock().unwrap().push(text.clone());
                    send_body_response(&mut stream, &data, &text, None, None);
                });
            }
        });
        let url = format!("http://{address}/protected.bin");
        let run = |context: crate::models::RequestContext, name: &str| {
            let dest = std::env::temp_dir()
                .join(format!("zylra-idm-origin-{name}-{}", std::process::id()))
                .join("file.bin");
            let _ = std::fs::remove_dir_all(dest.parent().unwrap());
            std::fs::create_dir_all(dest.parent().unwrap()).unwrap();
            let probe = manual_probe(&url, body.len() as u64);
            let context = Some(context);
            async move {
                let outcome = download(
                    IdmRequest {
                        dest: dest.clone(),
                        probe,
                        connections: 4,
                        rate: rate_handle(None),
                        proxy: String::new(),
                        expected_checksum: None,
                        resume: Vec::new(),
                        cancel: Arc::new(AtomicBool::new(false)),
                        context,
                        warn: None,
                    },
                    |_| {},
                )
                .await
                .unwrap();
                assert!(matches!(outcome, IdmOutcome::Completed { .. }));
                let _ = std::fs::remove_dir_all(dest.parent().unwrap());
            }
        };

        run(context_for_url(&url), "same").await;
        let same = seen.lock().unwrap().clone();
        assert!(!same.is_empty());
        for request in &same {
            let lower = request.to_ascii_lowercase();
            assert!(
                lower.contains("cookie: session=abc123; theme=dark"),
                "captured cookie missing on captured origin: {request}"
            );
            assert!(lower.contains("referer: https://site.example/page?x=1"));
            assert!(lower.contains("user-agent: zylracapturetest/1.0"));
        }

        seen.lock().unwrap().clear();
        let mut other = context_for_url("https://other.example/file.bin");
        other.cookie = "session=abc123; theme=dark".to_string();
        run(other, "other").await;
        let second = seen.lock().unwrap().clone();
        assert!(!second.is_empty());
        for request in &second {
            let lower = request.to_ascii_lowercase();
            assert!(
                !lower.contains("cookie:"),
                "cookie leaked to another origin: {request}"
            );
            assert!(
                !lower.contains("zylracapturetest/1.0"),
                "captured user agent leaked to another origin: {request}"
            );
            assert!(
                !lower.contains("site.example/page"),
                "captured referrer leaked to another origin: {request}"
            );
        }
    }

    #[tokio::test]
    async fn reporter_speed_uses_arrived_bytes_without_inflating_durable_progress() {
        let segment = Arc::new(LiveSegment::new(0, 0, 999_999, 0));
        segment.active.store(true, Ordering::Relaxed);
        let shared = Arc::new(Shared {
            total: AtomicU64::new(1_000_000),
            downloaded: AtomicU64::new(0),
            transferred: AtomicU64::new(0),
            active: AtomicU64::new(1),
            segments: std::sync::Mutex::new(vec![segment]),
            cancel: Arc::new(AtomicBool::new(false)),
            done: AtomicBool::new(false),
            done_notify: Notify::new(),
            abort: AtomicBool::new(false),
            worker_limit: AtomicUsize::new(1),
            opening_active: AtomicBool::new(false),
            ceiling: AtomicUsize::new(1),
            limit_notify: Notify::new(),
            overload_seq: AtomicU64::new(0),
            writer_error: StdMutex::new(None),
        });
        let samples: Arc<StdMutex<Vec<IdmProgress>>> = Arc::new(StdMutex::new(Vec::new()));
        let collected = samples.clone();
        let reporter = spawn_reporter(
            shared.clone(),
            Arc::new(move |progress| collected.lock().unwrap().push(progress)),
        );
        for _ in 0..6 {
            tokio::time::sleep(Duration::from_millis(60)).await;
            shared.mark_written(0, 4096);
        }
        tokio::time::sleep(Duration::from_millis(350)).await;
        shared.done.store(true, Ordering::Relaxed);
        shared.done_notify.notify_one();
        reporter.await.unwrap();
        let samples = samples.lock().unwrap().clone();
        assert!(
            samples.iter().any(|sample| sample.speed_bps > 0),
            "reporter must report throughput before a durable checkpoint: {samples:?}"
        );
        assert!(
            samples.iter().all(|sample| sample.downloaded_bytes == 0),
            "speed must come from the arrival counter, not fabricated durable progress"
        );
    }

    #[tokio::test]
    async fn reporter_speeds_are_smoothed_over_a_sliding_window() {
        let segment = Arc::new(LiveSegment::new(0, 0, u64::MAX, 0));
        segment.active.store(true, Ordering::Relaxed);
        let shared = Arc::new(Shared {
            total: AtomicU64::new(0),
            downloaded: AtomicU64::new(0),
            transferred: AtomicU64::new(0),
            active: AtomicU64::new(1),
            segments: std::sync::Mutex::new(vec![segment]),
            cancel: Arc::new(AtomicBool::new(false)),
            done: AtomicBool::new(false),
            done_notify: Notify::new(),
            abort: AtomicBool::new(false),
            worker_limit: AtomicUsize::new(1),
            opening_active: AtomicBool::new(false),
            ceiling: AtomicUsize::new(1),
            limit_notify: Notify::new(),
            overload_seq: AtomicU64::new(0),
            writer_error: StdMutex::new(None),
        });
        let samples: Arc<StdMutex<Vec<(Instant, IdmProgress)>>> =
            Arc::new(StdMutex::new(Vec::new()));
        let collected = samples.clone();
        let started = Instant::now();
        let reporter = spawn_reporter(
            shared.clone(),
            Arc::new(move |progress| {
                collected.lock().unwrap().push((Instant::now(), progress));
            }),
        );
        // Constant 256 KiB/s arrival: 32 KiB every 125 ms.
        for _ in 0..14 {
            tokio::time::sleep(Duration::from_millis(125)).await;
            shared.mark_written(0, 32 * 1024);
        }
        shared.done.store(true, Ordering::Relaxed);
        shared.done_notify.notify_one();
        reporter.await.unwrap();
        let samples = samples.lock().unwrap().clone();
        let after_warmup: Vec<u64> = samples
            .iter()
            .filter(|(at, _)| at.duration_since(started) >= Duration::from_millis(600))
            .map(|(_, progress)| progress.speed_bps)
            .filter(|speed| *speed > 0)
            .collect();
        assert!(
            !after_warmup.is_empty(),
            "reporter did not emit warmed-up speed samples: {samples:?}"
        );
        let target = 256.0 * 1024.0;
        for speed in after_warmup {
            let ratio = speed as f64 / target;
            assert!(
                (0.8..=1.2).contains(&ratio),
                "smoothed speed {speed} is more than 20% away from 256 KiB/s"
            );
        }
    }

    #[tokio::test]
    async fn connect_error_is_transient_not_overloaded() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        drop(listener);
        let client = build_client().unwrap();
        let error = client
            .get(format!("http://{address}/gone.bin"))
            .send()
            .await
            .expect_err("connecting to a closed port must fail");
        assert!(error.is_connect(), "expected connect error, got {error}");
        let classified = transport_failure(format!("download request failed: {error}"));
        assert!(
            matches!(classified, ChunkError::Transient { .. }),
            "connect errors must stay transient"
        );
        assert!(!matches!(classified, ChunkError::Overloaded { .. }));
    }

    #[tokio::test]
    async fn stalled_server_overload_retries_are_bounded() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let hits = Arc::new(AtomicU32::new(0));
        let hits_log = hits.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming().take(512).flatten() {
                let mut stream = stream;
                let _ = read_request(&mut stream);
                hits_log.fetch_add(1, Ordering::Relaxed);
                let header = "HTTP/1.1 503 Service Unavailable\r\nRetry-After: 0\r\nContent-Length: 0\r\nConnection: close\r\n\r\n";
                let _ = stream.write_all(header.as_bytes());
            }
        });
        let dir =
            std::env::temp_dir().join(format!("zylra-idm-bounded-503-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let dest = dir.join("stalled.bin");
        let url = format!("http://{address}/stalled.bin");
        let body = vec![0_u8; 3 * 1024 * 1024];
        let probe = manual_probe(&url, body.len() as u64);
        let outcome = tokio::time::timeout(
            Duration::from_secs(5),
            download(
                IdmRequest {
                    dest: dest.clone(),
                    probe,
                    connections: 4,
                    rate: rate_handle(None),
                    proxy: String::new(),
                    expected_checksum: None,
                    resume: Vec::new(),
                    cancel: Arc::new(AtomicBool::new(false)),
                    context: None,
                    warn: None,
                },
                |_| {},
            ),
        )
        .await
        .expect("an endlessly overloaded server must fail instead of retrying forever");
        let error = outcome.expect_err("503 responses must eventually fail");
        assert!(
            error.contains("503") || error.contains("overloaded"),
            "unexpected error: {error}"
        );
        assert!(!dest.exists());
        assert!(
            hits.load(Ordering::Relaxed) > 0 && hits.load(Ordering::Relaxed) <= 400,
            "retry count must be bounded, got {}",
            hits.load(Ordering::Relaxed)
        );
        let _ = std::fs::remove_dir_all(dir);
    }
}
