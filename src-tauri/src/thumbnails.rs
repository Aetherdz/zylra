use std::fs;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::sync::{Arc, Mutex, OnceLock};
use std::thread;
use std::time::{Duration, Instant};

use futures_util::StreamExt;
use reqwest::redirect::Policy;
use tauri::AppHandle;
use url::{Host, Url};

use crate::db::Db;
use crate::ytdlp;

/// Remote preview downloads are capped at 5 MB and 10 seconds total.
const MAX_THUMBNAIL_BYTES: u64 = 5 * 1024 * 1024;
/// A resized 320 px preview is normally ~15-40 KB; reject anything runaway.
const MAX_RESIZED_BYTES: u64 = 512 * 1024;
const FETCH_TIMEOUT: Duration = Duration::from_secs(10);
const RESIZE_TIMEOUT: Duration = Duration::from_secs(12);
const MAX_REDIRECTS: usize = 3;
const MAX_CONCURRENT: usize = 2;

/// Only HTTPS remote previews are ever fetched; local paths and data URLs are
/// already handled elsewhere and `http://` is rejected by the URL check.
pub fn needs_conversion(thumbnail_url: &str) -> bool {
    let trimmed = thumbnail_url.trim();
    trimmed
        .get(..8)
        .is_some_and(|prefix| prefix.eq_ignore_ascii_case("https://"))
}

fn is_public_ipv4(ip: Ipv4Addr) -> bool {
    let octets = ip.octets();
    let a = octets[0];
    if a == 0 || a == 10 || a == 127 || a >= 224 {
        return false;
    }
    // Carrier-grade NAT (100.64.0.0/10)
    if a == 100 && (64..=127).contains(&octets[1]) {
        return false;
    }
    // Link-local (169.254.0.0/16)
    if a == 169 && octets[1] == 254 {
        return false;
    }
    // Private (172.16.0.0/12, 192.168.0.0/16)
    if a == 172 && (16..=31).contains(&octets[1]) {
        return false;
    }
    if a == 192 && octets[1] == 168 {
        return false;
    }
    // IETF protocol assignments, TEST-NETs and benchmarking ranges
    if a == 192 && octets[1] == 0 && (octets[2] == 0 || octets[2] == 2) {
        return false;
    }
    if a == 198 && (octets[1] == 18 || octets[1] == 19) {
        return false;
    }
    if a == 198 && octets[1] == 51 && octets[2] == 100 {
        return false;
    }
    if a == 203 && octets[1] == 0 && octets[2] == 113 {
        return false;
    }
    true
}

fn is_public_ipv6(ip: Ipv6Addr) -> bool {
    if ip.is_loopback() || ip.is_unspecified() || ip.is_multicast() {
        return false;
    }
    if let Some(mapped) = ip.to_ipv4_mapped().or_else(|| ip.to_ipv4()) {
        return is_public_ipv4(mapped);
    }
    let segments = ip.segments();
    // Unique local (fc00::/7), link-local (fe80::/10), site-local (fec0::/10)
    if segments[0] & 0xfe00 == 0xfc00 {
        return false;
    }
    if segments[0] & 0xffc0 == 0xfe80 || segments[0] & 0xffc0 == 0xfec0 {
        return false;
    }
    // Documentation (2001:db8::/32)
    if segments[0] == 0x2001 && segments[1] == 0x0db8 {
        return false;
    }
    true
}

fn is_public_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => is_public_ipv4(v4),
        IpAddr::V6(v6) => is_public_ipv6(v6),
    }
}

/// Validates one hop of the fetch: HTTPS only, then resolves the host and
/// rejects any local, private, link-local, CGNAT, multicast or documentation
/// address. Returns the domain to pin and every resolved socket address.
async fn resolve_public_endpoint(url: &Url) -> Result<(Option<String>, Vec<SocketAddr>), String> {
    if url.scheme() != "https" {
        return Err("thumbnail URL must use HTTPS".to_string());
    }
    let port = url.port_or_known_default().unwrap_or(443);
    match url.host() {
        Some(Host::Domain(domain)) => {
            let addrs: Vec<SocketAddr> = tokio::net::lookup_host((domain, port))
                .await
                .map_err(|error| format!("cannot resolve thumbnail host: {error}"))?
                .collect();
            if addrs.is_empty() {
                return Err("thumbnail host resolved to no addresses".to_string());
            }
            if addrs.iter().any(|addr| !is_public_ip(addr.ip())) {
                return Err("thumbnail host resolves to a local or private address".to_string());
            }
            Ok((Some(domain.to_string()), addrs))
        }
        Some(Host::Ipv4(ip)) => {
            if !is_public_ipv4(ip) {
                return Err("thumbnail host is a local or private address".to_string());
            }
            Ok((None, vec![SocketAddr::new(IpAddr::V4(ip), port)]))
        }
        Some(Host::Ipv6(ip)) => {
            if !is_public_ipv6(ip) {
                return Err("thumbnail host is a local or private address".to_string());
            }
            Ok((None, vec![SocketAddr::new(IpAddr::V6(ip), port)]))
        }
        None => Err("thumbnail URL has no host".to_string()),
    }
}

fn build_client(
    proxy: &str,
    timeout: Duration,
    domain: Option<&str>,
    addrs: &[SocketAddr],
) -> Result<reqwest::Client, String> {
    let mut builder = reqwest::Client::builder()
        .redirect(Policy::none())
        .timeout(timeout)
        .connect_timeout(timeout);
    if let Some(domain) = domain {
        builder = builder.resolve_to_addrs(domain, addrs);
    }
    let proxy = proxy.trim();
    if proxy.is_empty() {
        builder = builder.no_proxy();
    } else {
        let parsed = reqwest::Proxy::all(proxy)
            .map_err(|error| format!("invalid thumbnail proxy: {error}"))?;
        builder = builder.proxy(parsed);
    }
    builder
        .build()
        .map_err(|error| format!("cannot build thumbnail client: {error}"))
}

/// Downloads one remote preview over HTTPS through the user's proxy, following
/// at most three redirects, re-validating every hop and enforcing the response
/// size cap and total deadline.
pub(crate) async fn fetch_remote_image(raw_url: &str, proxy: &str) -> Result<Vec<u8>, String> {
    let deadline = Instant::now() + FETCH_TIMEOUT;
    let mut current =
        Url::parse(raw_url.trim()).map_err(|error| format!("invalid thumbnail URL: {error}"))?;
    for attempt in 0..=MAX_REDIRECTS {
        let (domain, addrs) = resolve_public_endpoint(&current).await?;
        let remaining = deadline
            .checked_duration_since(Instant::now())
            .filter(|left| !left.is_zero())
            .ok_or_else(|| "thumbnail fetch timed out".to_string())?;
        let client = build_client(proxy, remaining, domain.as_deref(), &addrs)?;
        let response = client
            .get(current.clone())
            .send()
            .await
            .map_err(|error| format!("thumbnail request failed: {error}"))?;
        let status = response.status();
        if status.is_redirection() {
            if attempt == MAX_REDIRECTS {
                return Err("too many thumbnail redirects".to_string());
            }
            let location = response
                .headers()
                .get(reqwest::header::LOCATION)
                .and_then(|value| value.to_str().ok())
                .ok_or_else(|| "thumbnail redirect has no location".to_string())?;
            current = current
                .join(location)
                .map_err(|error| format!("invalid thumbnail redirect: {error}"))?;
            continue;
        }
        if !status.is_success() {
            return Err(format!("thumbnail request returned HTTP {status}"));
        }
        if let Some(length) = response.content_length() {
            if length > MAX_THUMBNAIL_BYTES {
                return Err("thumbnail response exceeds 5 MB".to_string());
            }
        }
        let mut stream = response.bytes_stream();
        let mut bytes = Vec::new();
        while let Some(chunk) = stream.next().await {
            let chunk =
                chunk.map_err(|error| format!("cannot read thumbnail response: {error}"))?;
            if bytes.len() as u64 + chunk.len() as u64 > MAX_THUMBNAIL_BYTES {
                return Err("thumbnail response exceeds 5 MB".to_string());
            }
            bytes.extend_from_slice(&chunk);
        }
        if bytes.is_empty() {
            return Err("empty thumbnail response".to_string());
        }
        return Ok(bytes);
    }
    Err("too many thumbnail redirects".to_string())
}

fn resize_thumbnail(app_data_dir: &Path, source: &Path, destination: &Path) -> Result<(), String> {
    let ffmpeg =
        ytdlp::resolve_ffmpeg(app_data_dir).ok_or_else(|| "ffmpeg is not available".to_string())?;
    let temp_output = destination.with_extension("tmp.jpg");
    let _ = fs::remove_file(&temp_output);
    let args: Vec<String> = vec![
        "-hide_banner".to_string(),
        "-loglevel".to_string(),
        "error".to_string(),
        "-y".to_string(),
        "-i".to_string(),
        source.to_string_lossy().into_owned(),
        "-frames:v".to_string(),
        "1".to_string(),
        "-vf".to_string(),
        ytdlp::THUMBNAIL_SCALE_FILTER.to_string(),
        "-q:v".to_string(),
        "6".to_string(),
        temp_output.to_string_lossy().into_owned(),
    ];
    let produced = ytdlp::run_with_timeout(&ffmpeg, &args, RESIZE_TIMEOUT)
        .is_some_and(|output| output.status.success());
    let valid = produced
        && fs::metadata(&temp_output)
            .map(|meta| meta.is_file() && meta.len() > 0 && meta.len() <= MAX_RESIZED_BYTES)
            .unwrap_or(false);
    if !valid {
        let _ = fs::remove_file(&temp_output);
        return Err("cannot resize thumbnail".to_string());
    }
    let _ = fs::remove_file(destination);
    fs::rename(&temp_output, destination).map_err(|error| {
        let _ = fs::remove_file(&temp_output);
        format!("cannot store thumbnail: {error}")
    })
}

#[derive(Clone, Copy)]
enum Target {
    Queue(i64),
    History(i64),
}

struct Job {
    key: String,
    app: AppHandle,
    db: Arc<Db>,
    app_data_dir: PathBuf,
    source_url: String,
    proxy: String,
    target: Target,
}

#[derive(Default)]
struct SchedulerState {
    active: std::collections::HashSet<String>,
    done: std::collections::HashSet<String>,
}

struct Scheduler {
    sender: mpsc::Sender<Job>,
    state: Arc<Mutex<SchedulerState>>,
}

/// Two worker threads shared by every queued conversion. Keys are deduplicated
/// so repeated list refreshes never enqueue the same owner twice and a failed
/// conversion is not retried until the next app start.
fn scheduler() -> &'static Scheduler {
    static SCHEDULER: OnceLock<Scheduler> = OnceLock::new();
    SCHEDULER.get_or_init(|| {
        let (sender, receiver) = mpsc::channel::<Job>();
        let receiver = Arc::new(Mutex::new(receiver));
        let state = Arc::new(Mutex::new(SchedulerState::default()));
        for index in 0..MAX_CONCURRENT {
            let receiver = Arc::clone(&receiver);
            let state = Arc::clone(&state);
            let _ = thread::Builder::new()
                .name(format!("zylra-thumbnail-{index}"))
                .spawn(move || loop {
                    let job = {
                        let guard = match receiver.lock() {
                            Ok(guard) => guard,
                            Err(_) => break,
                        };
                        guard.recv()
                    };
                    let Ok(job) = job else {
                        break;
                    };
                    let key = job.key.clone();
                    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                        process_job(&job);
                    }));
                    if let Ok(mut state) = state.lock() {
                        state.active.remove(&key);
                        state.done.insert(key);
                    }
                });
        }
        Scheduler { sender, state }
    })
}

fn enqueue(job: Job) {
    let scheduler = scheduler();
    let mut state = match scheduler.state.lock() {
        Ok(state) => state,
        Err(_) => return,
    };
    if state.done.contains(&job.key) || state.active.contains(&job.key) {
        return;
    }
    let key = job.key.clone();
    state.active.insert(key.clone());
    if scheduler.sender.send(job).is_err() {
        state.active.remove(&key);
    }
}

pub fn schedule_queue(
    app: &AppHandle,
    db: &Arc<Db>,
    app_data_dir: &Path,
    proxy: &str,
    queue_id: i64,
    source_url: &str,
) {
    if !needs_conversion(source_url) {
        return;
    }
    enqueue(Job {
        key: format!("q{queue_id}"),
        app: app.clone(),
        db: Arc::clone(db),
        app_data_dir: app_data_dir.to_path_buf(),
        source_url: source_url.trim().to_string(),
        proxy: proxy.trim().to_string(),
        target: Target::Queue(queue_id),
    });
}

pub fn schedule_history(
    app: &AppHandle,
    db: &Arc<Db>,
    app_data_dir: &Path,
    proxy: &str,
    history_id: i64,
    source_url: &str,
) {
    if !needs_conversion(source_url) {
        return;
    }
    enqueue(Job {
        key: format!("h{history_id}"),
        app: app.clone(),
        db: Arc::clone(db),
        app_data_dir: app_data_dir.to_path_buf(),
        source_url: source_url.trim().to_string(),
        proxy: proxy.trim().to_string(),
        target: Target::History(history_id),
    });
}

fn process_job(job: &Job) {
    let Ok(bytes) = tauri::async_runtime::block_on(fetch_remote_image(&job.source_url, &job.proxy))
    else {
        return;
    };
    let thumbnails_dir = job.app_data_dir.join("thumbnails");
    if fs::create_dir_all(&thumbnails_dir).is_err() {
        return;
    }
    let (stem, destination) = match job.target {
        Target::Queue(id) => (format!("q{id}"), thumbnails_dir.join(format!("q{id}.jpg"))),
        Target::History(id) => (format!("h{id}"), thumbnails_dir.join(format!("h{id}.jpg"))),
    };
    let source = thumbnails_dir.join(format!("{stem}.src"));
    if fs::write(&source, &bytes).is_err() {
        return;
    }
    let resized = resize_thumbnail(&job.app_data_dir, &source, &destination);
    let _ = fs::remove_file(&source);
    if resized.is_err() {
        return;
    }
    let stored = destination.to_string_lossy().into_owned();
    let updated = match job.target {
        Target::Queue(id) => job.db.set_completed_thumbnail(id, &stored),
        Target::History(id) => job.db.set_history_thumbnail(id, &stored),
    };
    match updated {
        Ok(count) if count > 0 => {
            crate::emit::emit_main_empty(&job.app, "queue-changed");
            crate::emit::emit_main_empty(&job.app, "history-changed");
        }
        _ => {
            // The owner disappeared while the image was being produced.
            let _ = fs::remove_file(&destination);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    async fn endpoint(raw: &str) -> Result<(Option<String>, Vec<SocketAddr>), String> {
        let url = Url::parse(raw).map_err(|error| error.to_string())?;
        resolve_public_endpoint(&url).await
    }

    #[tokio::test]
    async fn rejects_non_https_and_local_or_private_hosts() {
        for rejected in [
            "http://93.184.216.34/thumb.jpg",
            "file:///etc/passwd",
            "https://127.0.0.1/thumb.jpg",
            "https://10.0.0.5/thumb.jpg",
            "https://172.16.4.2/thumb.jpg",
            "https://192.168.1.20/thumb.jpg",
            "https://169.254.169.254/latest/meta-data/",
            "https://100.64.0.1/thumb.jpg",
            "https://224.0.0.1/thumb.jpg",
            "https://[::1]/thumb.jpg",
            "https://[fc00::1]/thumb.jpg",
            "https://[fe80::1]/thumb.jpg",
            "https://[::ffff:127.0.0.1]/thumb.jpg",
        ] {
            assert!(
                endpoint(rejected).await.is_err(),
                "should reject {rejected}"
            );
        }
        let (domain, addrs) = endpoint("https://93.184.216.34/thumb.jpg").await.unwrap();
        assert!(domain.is_none());
        assert_eq!(addrs.len(), 1);
        assert_eq!(addrs[0].port(), 443);
    }

    #[test]
    fn classifies_public_and_private_addresses() {
        for public in [
            "8.8.8.8",
            "1.1.1.1",
            "93.184.216.34",
            "2606:4700:4700::1111",
        ] {
            assert!(
                is_public_ip(public.parse().unwrap()),
                "should allow {public}"
            );
        }
        for private in [
            "0.0.0.0",
            "127.0.0.1",
            "10.1.2.3",
            "172.31.255.255",
            "192.168.0.1",
            "169.254.1.1",
            "100.64.0.1",
            "100.127.255.255",
            "192.0.2.1",
            "198.18.0.1",
            "255.255.255.255",
            "::",
            "::1",
            "::ffff:10.0.0.1",
            "fc00::1",
            "fd12::1",
            "fe80::1",
            "2001:db8::1",
        ] {
            assert!(
                !is_public_ip(private.parse().unwrap()),
                "should reject {private}"
            );
        }
    }

    #[test]
    fn only_https_remote_urls_are_scheduled() {
        assert!(needs_conversion("https://i.ytimg.com/vi/x/hq.jpg"));
        assert!(needs_conversion("HTTPS://i.ytimg.com/vi/x/hq.jpg"));
        assert!(!needs_conversion("http://i.ytimg.com/vi/x/hq.jpg"));
        assert!(!needs_conversion("data:image/jpeg;base64,AAAA"));
        assert!(!needs_conversion(
            "/home/user/.local/share/zylra/thumbnails/q1.jpg"
        ));
        assert!(!needs_conversion(""));
    }
}
