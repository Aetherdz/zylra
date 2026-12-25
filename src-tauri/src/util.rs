//! Small shared helpers used across modules.

use futures_util::FutureExt;
use sha2::{Digest, Sha256};
use std::any::Any;
use std::fs::File;
use std::io::Read;
use std::panic::AssertUnwindSafe;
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

/// Text carried by a panic payload caught with `catch_unwind` or returned by
/// a panicked `spawn_blocking` task. Panics normally carry `&str` or `String`.
pub fn panic_message(payload: &(dyn Any + Send)) -> String {
    if let Some(message) = payload.downcast_ref::<&str>() {
        (*message).to_string()
    } else if let Some(message) = payload.downcast_ref::<String>() {
        message.clone()
    } else {
        "unknown panic".to_string()
    }
}

/// Error stored on a queue or archive row when its worker panicked, so the
/// item is reported as failed instead of staying stuck in a running state.
pub fn panic_error(task: &str, payload: Box<dyn Any + Send>) -> String {
    format!("{task} panicked: {}", panic_message(payload.as_ref()))
}

/// Error for a `spawn_blocking` task that returned no value. Tauri wraps the
/// runtime's `JoinError`; panics use the same message as `panic_error`, while
/// cancellation (runtime shutdown) is labelled separately.
pub fn join_error_message(task: &str, error: tauri::Error) -> String {
    match error {
        tauri::Error::JoinError(error) => {
            if error.is_panic() {
                panic_error(task, error.into_panic())
            } else if error.is_cancelled() {
                format!("{task} was cancelled")
            } else {
                format!("{task} failed: {error}")
            }
        }
        other => format!("{task} failed: {other}"),
    }
}

/// Runs one async worker body and turns a panic into an ordinary error value.
/// The caller's cleanup then still runs and the rest of the app keeps serving
/// other tasks; `panic = "unwind"` makes this isolation possible.
pub async fn isolate_async<T, F>(task: &str, future: F) -> Result<T, String>
where
    F: std::future::Future<Output = Result<T, String>>,
{
    match AssertUnwindSafe(future).catch_unwind().await {
        Ok(result) => result,
        Err(payload) => Err(panic_error(task, payload)),
    }
}

#[cfg(test)]
mod tests {
    use super::{isolate_async, join_error_message, panic_error, panic_message, probe_key};
    use std::any::Any;

    #[test]
    fn panic_helpers_preserve_payload_text() {
        let from_str = std::panic::catch_unwind(|| -> () { panic!("boom") }).unwrap_err();
        assert_eq!(
            panic_error("download task", from_str),
            "download task panicked: boom"
        );
        let from_string =
            std::panic::catch_unwind(|| -> () { panic!("{}", String::from("custom")) })
                .unwrap_err();
        assert_eq!(
            panic_error("archive task", from_string),
            "archive task panicked: custom"
        );
        let other: Box<dyn Any + Send> = Box::new(42_u32);
        assert_eq!(panic_message(other.as_ref()), "unknown panic");
    }

    #[tokio::test]
    async fn isolate_async_passes_results_and_catches_panics() {
        assert_eq!(
            isolate_async("task", async { Ok::<_, String>(7) }).await,
            Ok(7)
        );
        assert_eq!(
            isolate_async("task", async { Err::<(), _>("failed".to_string()) }).await,
            Err("failed".to_string())
        );
        assert_eq!(
            isolate_async("unit task", async {
                panic!("worker broke");
                #[allow(unreachable_code)]
                Ok::<(), String>(())
            })
            .await,
            Err("unit task panicked: worker broke".to_string())
        );
    }

    #[tokio::test]
    async fn join_error_message_reports_blocking_panics() {
        let error = tokio::task::spawn_blocking(|| -> () { panic!("blocking broke") })
            .await
            .unwrap_err();
        assert_eq!(
            join_error_message("archive task", tauri::Error::JoinError(error)),
            "archive task panicked: blocking broke"
        );
    }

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
