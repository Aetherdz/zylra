//! Small shared helpers used across modules.

use sha2::{Digest, Sha256};
use std::fs::File;
use std::io::Read;
use std::path::Path;

/// Random identifier used for batches and per-source groups. Time prefix keeps
/// it roughly sortable; the random suffix keeps concurrent adds distinct.
pub fn new_batch_id() -> String {
    let mut bytes = [0_u8; 6];
    let suffix = if getrandom::getrandom(&mut bytes).is_ok() {
        to_hex(&bytes)
    } else {
        format!("{:x}", std::process::id())
    };
    format!("b{:x}{}", crate::db::now_secs(), suffix)
}

/// Lowercase hexadecimal encoding of a byte slice.
pub fn to_hex(bytes: &[u8]) -> String {
    let mut text = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        text.push_str(&format!("{byte:02x}"));
    }
    text
}

/// SHA-256 of an in-memory buffer, lowercase hex.
pub fn sha256_hex(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    to_hex(&hasher.finalize())
}

/// Streaming SHA-256 of a file on disk, lowercase hex.
pub fn sha256_file(path: &Path) -> Result<String, String> {
    let mut file =
        File::open(path).map_err(|error| format!("cannot open file for hashing: {error}"))?;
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
    Ok(to_hex(&hasher.finalize()))
}

/// True when `value` is exactly 64 ASCII hex characters.
pub fn is_sha256_hex(value: &str) -> bool {
    value.len() == 64 && value.chars().all(|ch| ch.is_ascii_hexdigit())
}
