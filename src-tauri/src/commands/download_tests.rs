use super::download::{build_direct_client, effective_download_proxy, effective_download_rate};
use crate::idm_engine::{self, IdmOutcome, IdmRequest};
use std::io::{Read, Write};
use std::net::{Shutdown, SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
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
