// Real smoke test: local TCP server with HTTP Range support, .part resume.
use std::fs;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::PathBuf;
use std::sync::Arc;
use zylra_lib::downloader::{download_blocking, part_path, sha256_file};

fn main() -> Result<(), String> {
    let data: Arc<Vec<u8>> = Arc::new(
        (0..1_048_576u32)
            .map(|i| ((i * 7 + 13) % 251) as u8)
            .collect(),
    );
    let out_dir = PathBuf::from("/tmp/zylra-smoke-out");
    let _ = fs::remove_dir_all(&out_dir);
    fs::create_dir_all(&out_dir).map_err(|e| e.to_string())?;
    let source = out_dir.join("source.bin");
    fs::write(&source, &**data).map_err(|e| e.to_string())?;
    let listener = TcpListener::bind("127.0.0.1:0").map_err(|e| e.to_string())?;
    let port = listener.local_addr().map_err(|e| e.to_string())?.port();
    let data2 = Arc::clone(&data);
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { continue };
            let data = Arc::clone(&data2);
            let mut buf = [0u8; 4096];
            let Ok(n) = stream.read(&mut buf) else {
                continue;
            };
            let req = String::from_utf8_lossy(&buf[..n]).to_string();
            let mut start: usize = 0;
            let mut partial = false;
            for line in req.lines() {
                if let Some(v) = line.to_ascii_lowercase().strip_prefix("range: bytes=") {
                    if let Some(s) = v.split('-').next() {
                        if let Ok(p) = s.trim().parse::<usize>() {
                            start = p;
                            partial = true;
                        }
                    }
                }
            }
            let body = &data[start..];
            let header = if partial {
                format!("HTTP/1.1 206 Partial Content\r\nContent-Range: bytes {}-{}/ {}\r\nContent-Length: {}\r\nAccept-Ranges: bytes\r\nConnection: close\r\n\r\n", start, data.len() - 1, data.len(), body.len())
            } else {
                format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\nAccept-Ranges: bytes\r\nConnection: close\r\n\r\n", body.len())
            };
            let _ = stream.write_all(header.as_bytes());
            let _ = stream.write_all(body);
        }
    });
    let dest = out_dir.join("file.bin");
    let part = part_path(&dest);
    fs::write(&part, &data[..262_144]).map_err(|e| e.to_string())?;
    println!(
        "SMOKE part_before_bytes={}",
        fs::metadata(&part).map_err(|e| e.to_string())?.len()
    );
    let url = format!("http://127.0.0.1:{port}/file.bin");
    let outcome = download_blocking(&url, &dest, None, false)?;
    println!("SMOKE resumed={} bytes={}", outcome.resumed, outcome.bytes);
    println!(
        "SMOKE dest_exists={} part_exists={}",
        dest.exists(),
        part.exists()
    );
    let got = fs::read(&dest).map_err(|e| e.to_string())?;
    if got != *data {
        return Err("downloaded bytes do not match source".into());
    }
    let sha = sha256_file(&dest)?;
    println!("SMOKE sha256={sha}");
    println!("SMOKE_OK");
    Ok(())
}
