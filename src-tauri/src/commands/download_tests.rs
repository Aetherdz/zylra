use super::download::{
    build_direct_client, effective_download_proxy, effective_download_rate, is_link_expired_error,
    mirror_probe_compatible,
};
use crate::idm_engine::{self, IdmOutcome, IdmRequest};
use crate::models::SegmentRecord;
use std::io::{Read, Write};
use std::net::{Shutdown, SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

#[test]
fn row_proxy_wins_over_settings_proxy() {
    let result = effective_download_proxy("http://127.0.0.1:1101", "http://127.0.0.1:2202")
        .expect("valid row proxy");
    let parsed = url::Url::parse(&result).unwrap();
    assert_eq!(parsed.scheme(), "http");
    assert_eq!(parsed.host_str(), Some("127.0.0.1"));
    assert_eq!(parsed.port(), Some(1101));

    // Even an invalid settings proxy must not override a valid row proxy.
    let result =
        effective_download_proxy("socks5://127.0.0.1:1080", "not a url").expect("valid row proxy");
    let parsed = url::Url::parse(&result).unwrap();
    assert_eq!(parsed.scheme(), "socks5");
    assert_eq!(parsed.port(), Some(1080));
}

#[test]
fn empty_row_proxy_falls_back_to_settings_proxy() {
    let result =
        effective_download_proxy("   ", " http://127.0.0.1:2202 ").expect("valid settings proxy");
    let parsed = url::Url::parse(&result).unwrap();
    assert_eq!(parsed.host_str(), Some("127.0.0.1"));
    assert_eq!(parsed.port(), Some(2202));
}

#[test]
fn empty_proxies_mean_no_proxy() {
    assert_eq!(effective_download_proxy("", "").unwrap(), "");
    assert_eq!(effective_download_proxy(" \t\n", "  ").unwrap(), "");
}

#[test]
fn invalid_proxy_is_an_error() {
    for bad in [
        "ftp://127.0.0.1:21",
        "not a url",
        "socks5://",
        "http://127.0.0.1:8080\r\nX-Test: 1",
    ] {
        let row_error = effective_download_proxy(bad, "http://127.0.0.1:2202")
            .expect_err("invalid row proxy must fail, never fall back to settings or direct");
        assert!(!row_error.is_empty());
        let settings_error = effective_download_proxy("", bad)
            .expect_err("invalid settings proxy must fail, never connect directly");
        assert!(!settings_error.is_empty());
        assert!(effective_download_proxy(bad, "").is_err());
    }
}

#[test]
fn empty_row_rate_reuses_global_handle() {
    let global = idm_engine::rate_handle(Some(500_000));
    let rate = effective_download_rate(&global, "").expect("empty row limit uses global");
    assert!(Arc::ptr_eq(&rate, &global));
    let whitespace = effective_download_rate(&global, "  ").expect("blank row limit uses global");
    assert!(Arc::ptr_eq(&whitespace, &global));
}

#[test]
fn row_rate_combines_with_global_rate_cap() {
    let global = idm_engine::rate_handle(None);
    let rate = effective_download_rate(&global, "1M").unwrap();
    assert_eq!(rate.load(Ordering::Relaxed), 1_000_000);
    assert!(!Arc::ptr_eq(&rate, &global));

    let global = idm_engine::rate_handle(Some(500_000));
    let rate = effective_download_rate(&global, "2M").unwrap();
    assert_eq!(rate.load(Ordering::Relaxed), 500_000);

    let global = idm_engine::rate_handle(Some(2_000_000));
    let rate = effective_download_rate(&global, "500K").unwrap();
    assert_eq!(rate.load(Ordering::Relaxed), 500_000);
    assert_eq!(
        global.load(Ordering::Relaxed),
        2_000_000,
        "the shared global handle must not be mutated"
    );

    // A later global change also caps an existing per-row handle.
    global.store(250_000, Ordering::Relaxed);
    assert_eq!(rate.load(Ordering::Relaxed), 250_000);
    global.store(0, Ordering::Relaxed);
    assert_eq!(rate.load(Ordering::Relaxed), 500_000);
}

#[test]
fn invalid_row_rate_is_an_error() {
    let global = idm_engine::rate_handle(None);
    for bad in ["fast", "10X", "0", "-5M"] {
        assert!(
            effective_download_rate(&global, bad).is_err(),
            "expected {bad:?} to be rejected"
        );
    }
}

fn read_request_line(stream: &mut TcpStream) -> Option<String> {
    let mut request = Vec::new();
    let mut buffer = [0_u8; 2048];
    loop {
        match stream.read(&mut buffer) {
            Ok(0) => break,
            Ok(read) => {
                request.extend_from_slice(&buffer[..read]);
                if request.windows(4).any(|window| window == b"\r\n\r\n")
                    || request.len() > 64 * 1024
                {
                    break;
                }
            }
            Err(_) => break,
        }
    }
    if request.is_empty() {
        return None;
    }
    let text = String::from_utf8_lossy(&request);
    text.lines().next().map(|line| line.trim().to_string())
}

fn read_request_head(stream: &mut TcpStream) -> Option<String> {
    let mut request = Vec::new();
    let mut buffer = [0_u8; 2048];
    loop {
        match stream.read(&mut buffer) {
            Ok(0) => break,
            Ok(read) => {
                request.extend_from_slice(&buffer[..read]);
                if request.windows(4).any(|window| window == b"\r\n\r\n")
                    || request.len() > 64 * 1024
                {
                    break;
                }
            }
            Err(_) => break,
        }
    }
    if request.is_empty() {
        return None;
    }
    Some(String::from_utf8_lossy(&request).into_owned())
}

fn parse_range_header(head: &str) -> Option<(u64, u64)> {
    head.lines().find_map(|line| {
        let (name, value) = line.split_once(':')?;
        if !name.trim().eq_ignore_ascii_case("range") {
            return None;
        }
        let range = value.trim().strip_prefix("bytes=")?;
        let (start, end) = range.split_once('-')?;
        Some((
            start.trim().parse::<u64>().ok()?,
            end.trim().parse::<u64>().ok()?,
        ))
    })
}

/// Minimal range-capable origin used by the mid-transfer 403 failover test.
/// After `allow_data_requests` successful non-probe range replies it answers
/// `403 Forbidden`; `max_chunk` caps each successful 206 reply so the engine
/// must send follow-up range requests (the point where a link can expire).
struct RangeServer {
    addr: SocketAddr,
    requests: Arc<Mutex<Vec<String>>>,
    denied: Arc<AtomicUsize>,
    served_bytes: Arc<AtomicU64>,
    data_ranges: Arc<Mutex<Vec<(u64, u64)>>>,
    stop: Arc<AtomicBool>,
    accept: Option<JoinHandle<()>>,
    handlers: Arc<Mutex<Vec<JoinHandle<()>>>>,
}

impl RangeServer {
    fn start(
        body: Vec<u8>,
        etag: &str,
        allow_data_requests: usize,
        max_chunk: Option<usize>,
    ) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        listener.set_nonblocking(true).unwrap();
        let requests = Arc::new(Mutex::new(Vec::new()));
        let denied = Arc::new(AtomicUsize::new(0));
        let served_bytes = Arc::new(AtomicU64::new(0));
        let data_ranges = Arc::new(Mutex::new(Vec::new()));
        let stop = Arc::new(AtomicBool::new(false));
        let handlers: Arc<Mutex<Vec<JoinHandle<()>>>> = Arc::new(Mutex::new(Vec::new()));
        let data_requests = Arc::new(AtomicUsize::new(0));
        let body = Arc::new(body);
        let etag = etag.to_string();
        let loop_requests = requests.clone();
        let loop_denied = denied.clone();
        let loop_served_bytes = served_bytes.clone();
        let loop_data_ranges = data_ranges.clone();
        let loop_stop = stop.clone();
        let loop_handlers = handlers.clone();
        let loop_data_requests = data_requests;
        let accept = std::thread::spawn(move || {
            while !loop_stop.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((mut stream, _)) => {
                        let body = body.clone();
                        let etag = etag.clone();
                        let requests = loop_requests.clone();
                        let denied = loop_denied.clone();
                        let served_bytes = loop_served_bytes.clone();
                        let data_ranges = loop_data_ranges.clone();
                        let data_requests = loop_data_requests.clone();
                        let handle = std::thread::spawn(move || {
                            let _ = stream.set_nonblocking(false);
                            let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
                            let _ = stream.set_write_timeout(Some(Duration::from_secs(5)));
                            let Some(head) = read_request_head(&mut stream) else {
                                return;
                            };
                            if let Some(line) = head.lines().next() {
                                if let Ok(mut requests) = requests.lock() {
                                    requests.push(line.trim().to_string());
                                }
                            }
                            let total = body.len() as u64;
                            let Some((start, requested_end)) = parse_range_header(&head) else {
                                let header = format!(
                                    "HTTP/1.1 200 OK\r\nContent-Length: {total}\r\nContent-Type: application/octet-stream\r\nAccept-Ranges: bytes\r\nETag: {etag}\r\nConnection: close\r\n\r\n"
                                );
                                if stream.write_all(header.as_bytes()).is_ok() {
                                    let _ = stream.write_all(&body);
                                }
                                let _ = stream.shutdown(Shutdown::Both);
                                return;
                            };
                            let is_probe = start == 0 && requested_end == 0;
                            if !is_probe
                                && data_requests.fetch_add(1, Ordering::Relaxed)
                                    >= allow_data_requests
                            {
                                denied.fetch_add(1, Ordering::Relaxed);
                                let _ = stream.write_all(
                                    b"HTTP/1.1 403 Forbidden\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                                );
                                let _ = stream.shutdown(Shutdown::Both);
                                return;
                            }
                            let mut end = requested_end.min(total.saturating_sub(1));
                            if let Some(cap) = max_chunk {
                                if !is_probe {
                                    end = end.min(start.saturating_add(cap as u64 - 1));
                                }
                            }
                            if start >= total || end < start {
                                let _ = stream.write_all(
                                    b"HTTP/1.1 416 Range Not Satisfiable\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                                );
                                let _ = stream.shutdown(Shutdown::Both);
                                return;
                            }
                            let slice = &body[start as usize..=end as usize];
                            if !is_probe {
                                if let Ok(mut ranges) = data_ranges.lock() {
                                    ranges.push((start, end));
                                }
                                served_bytes.fetch_add(slice.len() as u64, Ordering::Relaxed);
                            }
                            let header = format!(
                                "HTTP/1.1 206 Partial Content\r\nContent-Range: bytes {start}-{end}/{total}\r\nContent-Length: {}\r\nContent-Type: application/octet-stream\r\nAccept-Ranges: bytes\r\nETag: {etag}\r\nConnection: close\r\n\r\n",
                                slice.len()
                            );
                            if stream.write_all(header.as_bytes()).is_ok() {
                                let _ = stream.write_all(slice);
                            }
                            let _ = stream.shutdown(Shutdown::Both);
                        });
                        if let Ok(mut handlers) = loop_handlers.lock() {
                            handlers.push(handle);
                        }
                    }
                    Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(Duration::from_millis(2));
                    }
                    Err(_) => break,
                }
            }
        });
        Self {
            addr,
            requests,
            denied,
            served_bytes,
            data_ranges,
            stop,
            accept: Some(accept),
            handlers,
        }
    }

    fn request_lines(&self) -> Vec<String> {
        self.requests.lock().unwrap().clone()
    }

    fn denied_count(&self) -> usize {
        self.denied.load(Ordering::Relaxed)
    }

    fn served_bytes(&self) -> u64 {
        self.served_bytes.load(Ordering::Relaxed)
    }

    fn data_ranges(&self) -> Vec<(u64, u64)> {
        self.data_ranges.lock().unwrap().clone()
    }
}

impl Drop for RangeServer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(accept) = self.accept.take() {
            let _ = accept.join();
        }
        if let Ok(mut handlers) = self.handlers.lock() {
            for handle in handlers.drain(..) {
                let _ = handle.join();
            }
        }
    }
}

/// Minimal plain HTTP forward proxy used by the integration test. With a body
/// it answers every request with `200 OK` and that deterministic payload,
/// ignoring any `Range` header; without a body it records the request and
/// answers `502`, so an accidental request to the wrong proxy is visible.
struct MockProxy {
    addr: SocketAddr,
    requests: Arc<Mutex<Vec<String>>>,
    stop: Arc<AtomicBool>,
    accept: Option<JoinHandle<()>>,
    handlers: Arc<Mutex<Vec<JoinHandle<()>>>>,
}

impl MockProxy {
    fn start(body: Option<Vec<u8>>) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        listener.set_nonblocking(true).unwrap();
        let requests = Arc::new(Mutex::new(Vec::new()));
        let stop = Arc::new(AtomicBool::new(false));
        let handlers: Arc<Mutex<Vec<JoinHandle<()>>>> = Arc::new(Mutex::new(Vec::new()));
        let body = body.map(Arc::new);
        let loop_requests = requests.clone();
        let loop_stop = stop.clone();
        let loop_handlers = handlers.clone();
        let accept = std::thread::spawn(move || {
            while !loop_stop.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((mut stream, _)) => {
                        let requests = loop_requests.clone();
                        let body = body.clone();
                        let handle = std::thread::spawn(move || {
                            let _ = stream.set_nonblocking(false);
                            let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
                            let _ = stream.set_write_timeout(Some(Duration::from_secs(5)));
                            if let Some(line) = read_request_line(&mut stream) {
                                if let Ok(mut requests) = requests.lock() {
                                    requests.push(line);
                                }
                            }
                            match body.as_deref() {
                                Some(body) => {
                                    let header = format!(
                                        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nContent-Type: application/octet-stream\r\nConnection: close\r\n\r\n",
                                        body.len()
                                    );
                                    if stream.write_all(header.as_bytes()).is_ok() {
                                        let _ = stream.write_all(body);
                                    }
                                }
                                None => {
                                    let _ = stream.write_all(
                                        b"HTTP/1.1 502 Bad Gateway\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                                    );
                                }
                            }
                            let _ = stream.shutdown(Shutdown::Both);
                        });
                        if let Ok(mut handlers) = loop_handlers.lock() {
                            handlers.push(handle);
                        }
                    }
                    Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(Duration::from_millis(2));
                    }
                    Err(_) => break,
                }
            }
        });
        Self {
            addr,
            requests,
            stop,
            accept: Some(accept),
            handlers,
        }
    }

    fn request_lines(&self) -> Vec<String> {
        self.requests.lock().unwrap().clone()
    }
}

impl Drop for MockProxy {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(accept) = self.accept.take() {
            let _ = accept.join();
        }
        if let Ok(mut handlers) = self.handlers.lock() {
            for handle in handlers.drain(..) {
                let _ = handle.join();
            }
        }
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn direct_download_uses_row_proxy_and_row_rate_limit() {
    // 205_000 bytes at 256_000 B/s is about 0.8 s, far slower than a direct
    // loopback transfer, so the elapsed-time check proves the row limit ran.
    let body: Vec<u8> = (0..205_000).map(|index| (index % 251) as u8).collect();
    let row_proxy = MockProxy::start(Some(body.clone()));
    let settings_proxy = MockProxy::start(None);
    let effective_proxy = effective_download_proxy(
        &format!("http://{}", row_proxy.addr),
        &format!("http://{}", settings_proxy.addr),
    )
    .expect("row proxy is valid");
    let client = build_direct_client(&effective_proxy, None, 1).expect("proxy client");
    let global_rate = idm_engine::rate_handle(None);
    let rate = effective_download_rate(&global_rate, "256K").expect("row rate is valid");
    assert_eq!(rate.load(Ordering::Relaxed), 256_000);

    // `.invalid` never resolves; reaching the origin is only possible through
    // the configured proxy. The mock ignores `Range`, so this is a plain 200
    // single-stream transfer.
    let url = "http://origin.invalid/file.bin";
    let probe = idm_engine::probe_direct_url_with_context(&client, url, None)
        .await
        .expect("probe through row proxy");
    assert_eq!(probe.content_length, Some(body.len() as u64));
    assert!(!probe.accepts_ranges);

    let dir = std::env::temp_dir().join(format!("zylra-download-proxy-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let dest = dir.join("file.bin");

    let started = Instant::now();
    let outcome = idm_engine::download_started_with_client(
        IdmRequest {
            dest: dest.clone(),
            probe,
            connections: 1,
            rate,
            proxy: effective_proxy,
            expected_checksum: None,
            resume: vec![],
            cancel: Arc::new(AtomicBool::new(false)),
            warn: None,
            context: None,
        },
        None,
        Some(client),
        |_| {},
    )
    .await
    .expect("download through row proxy");
    let elapsed = started.elapsed();

    match outcome {
        IdmOutcome::Completed { path, bytes, .. } => {
            assert_eq!(bytes, body.len() as u64);
            assert_eq!(path, dest);
        }
        other => panic!("unexpected outcome: {other:?}"),
    }
    assert_eq!(std::fs::read(&dest).unwrap(), body);
    assert!(
        elapsed >= Duration::from_millis(500),
        "download finished in {elapsed:?}; the 256K row rate limit was not enforced"
    );

    let row_lines = row_proxy.request_lines();
    assert!(
        row_lines.len() >= 2,
        "expected probe and transfer requests on the row proxy, saw {row_lines:?}"
    );
    for line in &row_lines {
        assert!(
            line.starts_with("GET http://origin.invalid/file.bin"),
            "unexpected request line on row proxy: {line:?}"
        );
    }
    let settings_lines = settings_proxy.request_lines();
    assert!(
        settings_lines.is_empty(),
        "settings proxy must not receive requests when a row proxy is set: {settings_lines:?}"
    );

    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn mid_transfer_403_switches_to_mirror_and_keeps_progress() {
    let body: Vec<u8> = (0..(1024 * 1024))
        .map(|index| (index % 251) as u8)
        .collect();
    let etag = "\"zylra-mirror-v1\"";
    // Primary serves two capped 64 KiB range replies, then revokes the link
    // with 403; the mirror serves the same file (same size and ETag).
    let primary = RangeServer::start(body.clone(), etag, 2, Some(64 * 1024));
    let mirror = RangeServer::start(body.clone(), etag, usize::MAX, None);

    let primary_url = format!("http://{}/file.bin", primary.addr);
    let mirror_url = format!("http://{}/file.bin", mirror.addr);
    let client = idm_engine::build_download_client(None, 2).expect("HTTP client");
    let primary_probe = idm_engine::probe_direct_url_with_context(&client, &primary_url, None)
        .await
        .expect("primary probe");
    assert_eq!(primary_probe.content_length, Some(body.len() as u64));
    assert!(primary_probe.accepts_ranges);
    assert_eq!(primary_probe.etag, etag);

    let dir =
        std::env::temp_dir().join(format!("zylra-download-403-mirror-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let dest = dir.join("file.bin");

    let samples: Arc<Mutex<Vec<idm_engine::IdmProgress>>> = Arc::new(Mutex::new(Vec::new()));
    let samples_log = samples.clone();
    let error = idm_engine::download_started_with_client(
        IdmRequest {
            dest: dest.clone(),
            probe: primary_probe.clone(),
            connections: 2,
            rate: idm_engine::rate_handle(None),
            proxy: String::new(),
            expected_checksum: None,
            resume: Vec::new(),
            cancel: Arc::new(AtomicBool::new(false)),
            warn: None,
            context: None,
        },
        None,
        Some(client.clone()),
        move |progress| {
            if let Ok(mut samples) = samples_log.lock() {
                samples.push(progress);
            }
        },
    )
    .await
    .expect_err("mid-transfer 403 must end the primary attempt");
    assert!(
        error.contains("403"),
        "expected a 403 engine error, got {error:?}"
    );
    assert!(
        is_link_expired_error(&error),
        "403 error must be classified for mirror failover: {error:?}"
    );
    assert_eq!(crate::errors::classify(&error).0, "download.link_expired");
    assert!(
        primary.denied_count() > 0,
        "primary must actually answer 403 mid-transfer"
    );
    assert!(
        !dest.exists(),
        "failed primary attempt must not publish the final file"
    );

    let last = samples
        .lock()
        .unwrap()
        .last()
        .cloned()
        .expect("engine must report progress before returning");
    let resume: Vec<SegmentRecord> = last
        .segments
        .iter()
        .map(|segment| SegmentRecord {
            index: segment.index,
            start: segment.start,
            end: segment.end,
            downloaded: segment.downloaded,
        })
        .collect();
    let kept: u64 = resume.iter().map(|segment| segment.downloaded).sum();
    assert!(
        kept > 0,
        "expected durable progress before the 403: {:?}",
        last.segments
    );
    let kept_prefixes: Vec<(u64, u64)> = resume
        .iter()
        .filter(|segment| segment.downloaded > 0)
        .map(|segment| (segment.start, segment.start + segment.downloaded))
        .collect();

    let mirror_probe = idm_engine::probe_direct_url_with_context(&client, &mirror_url, None)
        .await
        .expect("mirror probe");
    assert!(mirror_probe_compatible(
        primary_probe.content_length.unwrap_or(0),
        &primary_probe.etag,
        &primary_probe.last_modified,
        &mirror_probe,
    ));

    let mirror_before = mirror.served_bytes();
    let outcome = idm_engine::download_started_with_client(
        IdmRequest {
            dest: dest.clone(),
            probe: mirror_probe.clone(),
            connections: 2,
            rate: idm_engine::rate_handle(None),
            proxy: String::new(),
            expected_checksum: None,
            resume,
            cancel: Arc::new(AtomicBool::new(false)),
            warn: None,
            context: None,
        },
        None,
        Some(client),
        |_| {},
    )
    .await
    .expect("mirror attempt must finish");
    match outcome {
        IdmOutcome::Completed {
            path,
            bytes,
            resumed,
            ..
        } => {
            assert_eq!(path, dest);
            assert_eq!(bytes, body.len() as u64);
            assert!(resumed, "mirror attempt must resume the kept progress");
        }
        other => panic!("unexpected outcome: {other:?}"),
    }
    assert_eq!(std::fs::read(&dest).unwrap(), body);
    let mirror_served = mirror.served_bytes() - mirror_before;
    let remaining = body.len() as u64 - kept;
    // Work stealing can duplicate an in-flight tail request, so wire bytes may
    // exceed the needed remainder; what matters is that the mirror fetches at
    // least the missing bytes and never asks for a durable prefix again.
    assert!(
        mirror_served >= remaining,
        "mirror must fetch at least the bytes the primary did not deliver: \
         served {mirror_served}, remaining {remaining}"
    );
    for (range_start, range_end) in mirror.data_ranges() {
        for &(kept_start, kept_end) in &kept_prefixes {
            assert!(
                range_end < kept_start || range_start >= kept_end,
                "mirror re-requested durable bytes {kept_start}..={kept_end} \
                 with range {range_start}..={range_end}"
            );
        }
    }
    assert!(!primary.request_lines().is_empty());
    assert!(!mirror.request_lines().is_empty());
    let _ = std::fs::remove_dir_all(&dir);
}
