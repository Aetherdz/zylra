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

/// The same video reaches Zylra under several URLs: shared links add tracking
/// parameters, `youtu.be` is a shortcut for `youtube.com/watch`. The probe cache
/// is keyed on this form so the preview and the download agree on one entry.
pub fn probe_key(url: &str) -> String {
    let Ok(mut parsed) = url::Url::parse(url) else {
        return url.trim().to_string();
    };
    let host = parsed
        .host_str()
        .unwrap_or("")
        .trim_start_matches("www.")
        .to_ascii_lowercase();

    const TRACKING: &[&str] = &[
        "fbclid",
        "gclid",
        "dclid",
        "msclkid",
        "yclid",
        "_ga",
        "mc_cid",
        "mc_eid",
        "igshid",
        "spm",
        "ref",
        "ref_src",
        "ref_url",
        "feature",
        "si",
        "utm_source",
        "utm_medium",
        "utm_campaign",
        "utm_term",
        "utm_content",
        "utm_id",
    ];
    let mut pairs: Vec<(String, String)> = parsed
        .query_pairs()
        .filter(|(name, _)| !TRACKING.contains(&name.as_ref()))
        .map(|(name, value)| (name.into_owned(), value.into_owned()))
        .collect();

    if host == "youtu.be" {
        let video_id = parsed
            .path()
            .trim_start_matches('/')
            .split('/')
            .next()
            .unwrap_or("")
            .to_string();
        if !video_id.is_empty() {
            let _ = parsed.set_host(Some("youtube.com"));
            parsed.set_path("/watch");
            pairs.retain(|(name, _)| name != "v");
            pairs.insert(0, ("v".to_string(), video_id));
        }
    }

    if pairs.is_empty() {
        parsed.set_query(None);
    } else {
        let mut query = parsed.query_pairs_mut();
        query.clear().extend_pairs(
            pairs
                .iter()
                .map(|(name, value)| (name.as_str(), value.as_str())),
        );
    }
    parsed.set_fragment(None);
    if let Some(host) = parsed.host_str() {
        let without_www = host.trim_start_matches("www.").to_ascii_lowercase();
        if without_www != host {
            let _ = parsed.set_host(Some(&without_www));
        }
    }
    let mut key = parsed.to_string();
    if key.ends_with('/') && parsed.path() == "/" && parsed.query().is_none() {
        key.pop();
    }
    key
}

#[cfg(test)]
mod tests {
    use super::probe_key;

    #[test]
    fn probe_key_collapses_shared_links() {
        assert_eq!(
            probe_key("https://youtu.be/dQw4w9WgXcQ?si=abc123&t=42"),
            "https://youtube.com/watch?v=dQw4w9WgXcQ&t=42"
        );
        assert_eq!(
            probe_key("https://www.Example.com/a/file.zip?utm_source=x&fbclid=y"),
            "https://example.com/a/file.zip"
        );
        assert_eq!(probe_key("https://example.com"), "https://example.com");
        assert_eq!(
            probe_key("https://example.com/a.zip?b=2&a=1"),
            "https://example.com/a.zip?b=2&a=1"
        );
    }
}
