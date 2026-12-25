//! Small rotating file log for the desktop app (std only, no new crates).
//!
//! `eprintln!` disappears in the Windows release build, so errors and startup
//! diagnostics are also written to `<app-data>/logs/zylra.log`. The file is
//! rotated by size (``zylra.log.1`` … ``zylra.log.N``) and every line is
//! redacted before it reaches disk: URLs lose their credentials, path and
//! query/fragment, and cookies, bearer tokens and token-like `key=value`
//! pairs are replaced with `<redacted>`. Logs never store signed links.

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

pub const LOG_DIR: &str = "logs";
pub const LOG_FILE: &str = "zylra.log";
pub const MAX_LOG_BYTES: u64 = 1024 * 1024;
pub const MAX_ROTATIONS: usize = 3;

static LOGGER: OnceLock<Mutex<FileLogger>> = OnceLock::new();

#[derive(Debug, Clone)]
pub struct FileLogger {
    dir: PathBuf,
    max_bytes: u64,
    max_rotations: usize,
}

impl FileLogger {
    pub fn new(dir: impl Into<PathBuf>, max_bytes: u64, max_rotations: usize) -> Self {
        Self {
            dir: dir.into(),
            max_bytes: max_bytes.max(1),
            max_rotations: max_rotations.min(32),
        }
    }

    pub fn path(&self) -> PathBuf {
        self.dir.join(LOG_FILE)
    }

    fn rotated_path(&self, index: usize) -> PathBuf {
        self.dir.join(format!("{LOG_FILE}.{index}"))
    }

    pub fn write_line(&self, level: &str, message: &str) -> std::io::Result<()> {
        fs::create_dir_all(&self.dir)?;
        let line = format!(
            "{} {:<5} {}\n",
            format_utc(now_secs()),
            level,
            redact(message).replace('\n', " | ")
        );
        self.rotate_if_needed(line.len() as u64)?;
        let path = self.path();
        let mut options = OpenOptions::new();
        options.create(true).append(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let mut file = options.open(&path)?;
        file.write_all(line.as_bytes())?;
        Ok(())
    }

    fn rotate_if_needed(&self, incoming: u64) -> std::io::Result<()> {
        let current = self.path();
        let size = fs::metadata(&current).map(|meta| meta.len()).unwrap_or(0);
        if size == 0 || size + incoming <= self.max_bytes {
            return Ok(());
        }
        if self.max_rotations == 0 {
            let _ = fs::remove_file(&current);
            return Ok(());
        }
        let _ = fs::remove_file(self.rotated_path(self.max_rotations));
        for index in (1..self.max_rotations).rev() {
            let from = self.rotated_path(index);
            let to = self.rotated_path(index + 1);
            if from.exists() {
                let _ = fs::rename(from, to);
            }
        }
        let _ = fs::rename(&current, self.rotated_path(1));
        Ok(())
    }

    /// Returns the last `lines` lines of the current log (already redacted),
    /// plus the path and current byte size.
    pub fn tail(&self, lines: usize) -> (String, u64) {
        let path = self.path();
        let size = fs::metadata(&path).map(|meta| meta.len()).unwrap_or(0);
        let body = fs::read_to_string(&path).unwrap_or_default();
        let collected: Vec<&str> = body.lines().rev().take(lines).collect();
        let mut output = String::new();
        for line in collected.into_iter().rev() {
            output.push_str(line);
            output.push('\n');
        }
        (output, size)
    }
}

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .unwrap_or(0)
}

/// Initializes the process-wide logger under `<app-data>/logs`. Calling it
/// again returns the already configured directory.
pub fn init(app_data_dir: &Path) -> PathBuf {
    let dir = app_data_dir.join(LOG_DIR);
    let _ = fs::create_dir_all(&dir);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(&dir, fs::Permissions::from_mode(0o700));
    }
    let logger = LOGGER
        .get_or_init(|| Mutex::new(FileLogger::new(dir.clone(), MAX_LOG_BYTES, MAX_ROTATIONS)));
    if let Ok(guard) = logger.lock() {
        guard.dir.clone()
    } else {
        dir
    }
}

pub fn log_path() -> Option<PathBuf> {
    let logger = LOGGER.get()?;
    let guard = logger.lock().ok()?;
    Some(guard.path())
}

pub fn write(level: &str, message: &str) {
    if let Some(logger) = LOGGER.get() {
        if let Ok(guard) = logger.lock() {
            let _ = guard.write_line(level, message);
            return;
        }
    }
    // Before `init`, keep the visible fallback but never emit raw secrets.
    eprintln!("{level} {}", redact(message));
}

pub fn info(message: &str) {
    write("INFO", message);
}

pub fn warn(message: &str) {
    write("WARN", message);
}

pub fn error(message: &str) {
    write("ERROR", message);
}

/// Last `lines` lines of the current log plus byte size, for diagnostics.
pub fn tail(lines: usize) -> (String, u64) {
    if let Some(logger) = LOGGER.get() {
        if let Ok(guard) = logger.lock() {
            return guard.tail(lines);
        }
    }
    (String::new(), 0)
}

/// Redacts URLs, cookies, bearer tokens and token-like `key=value` pairs.
pub fn redact(text: &str) -> String {
    let urls = redact_urls(text);
    let mut output = String::with_capacity(urls.len());
    for line in urls.split_inclusive('\n') {
        let body = line.strip_suffix('\n').unwrap_or(line);
        let lower = body.to_ascii_lowercase();
        if let Some(colon) = lower
            .find("cookie:")
            .or_else(|| lower.find("set-cookie:"))
            .and_then(|start| body[start..].find(':').map(|offset| start + offset))
        {
            output.push_str(&body[..=colon]);
            output.push_str(" <redacted>");
            if line.ends_with('\n') {
                output.push('\n');
            }
            continue;
        }
        let bearer = redact_bearer(body);
        output.push_str(&redact_key_values(&bearer));
        if line.ends_with('\n') {
            output.push('\n');
        }
    }
    output
}

fn starts_with_ignore_ascii(haystack: &str, needle: &str) -> bool {
    haystack.len() >= needle.len()
        && haystack.as_bytes()[..needle.len()].eq_ignore_ascii_case(needle.as_bytes())
}

fn redact_urls(text: &str) -> String {
    let mut output = String::with_capacity(text.len());
    let mut index = 0;
    while index < text.len() {
        let rest = &text[index..];
        if starts_with_ignore_ascii(rest, "http://") || starts_with_ignore_ascii(rest, "https://") {
            let prefix = if starts_with_ignore_ascii(rest, "https://") {
                8
            } else {
                7
            };
            let bytes = rest.as_bytes();
            let mut end = bytes.len();
            for (offset, byte) in bytes.iter().enumerate().skip(prefix) {
                if byte.is_ascii_whitespace()
                    || matches!(
                        *byte,
                        b'"' | b'\'' | b'<' | b'>' | b'`' | b'|' | b',' | b';' | b')' | b']'
                    )
                {
                    end = offset;
                    break;
                }
            }
            let raw = &rest[..end];
            output.push_str(&sanitize_url(raw));
            index += end;
            continue;
        }
        let ch = rest.chars().next().unwrap_or('\0');
        output.push(ch);
        index += ch.len_utf8();
    }
    output
}

fn sanitize_url(raw: &str) -> String {
    let Some(scheme_end) = raw.find("://") else {
        return "<redacted-url>".to_string();
    };
    let scheme = &raw[..scheme_end];
    let after_scheme = &raw[scheme_end + 3..];
    let authority_end = after_scheme
        .find(['/', '?', '#'])
        .unwrap_or(after_scheme.len());
    let authority = &after_scheme[..authority_end];
    // Drop any `user:password@` credentials while keeping the host.
    let host = authority.rsplit('@').next().unwrap_or(authority);
    let rest = &after_scheme[authority_end..];
    let mut output = format!("{scheme}://{host}");
    if !rest.is_empty() {
        output.push_str("/<redacted>");
    }
    output
}

fn redact_bearer(line: &str) -> String {
    let lower = line.to_ascii_lowercase();
    let mut output = String::with_capacity(line.len());
    let mut index = 0;
    while index < line.len() {
        let rest = &line[index..];
        if starts_with_ignore_ascii(rest, "bearer ") {
            let after = &lower[index + 7..];
            let trimmed = after.trim_start();
            let spaces = after.len() - trimmed.len();
            let token_len = trimmed
                .find(|ch: char| ch.is_whitespace() || matches!(ch, ',' | ';' | '"' | '\''))
                .unwrap_or(trimmed.len());
            output.push_str(&line[index..index + 7 + spaces]);
            if token_len > 0 {
                output.push_str("<redacted>");
                index += 7 + spaces + token_len;
            } else {
                index += 7 + spaces;
            }
            continue;
        }
        let ch = rest.chars().next().unwrap_or('\0');
        output.push(ch);
        index += ch.len_utf8();
    }
    output
}

const SECRET_KEYS: &[&str] = &[
    "access_token",
    "refresh_token",
    "id_token",
    "x-amz-security-token",
    "x-amz-signature",
    "x-amz-credential",
    "authorization",
    "bridge_token",
    "api_key",
    "apikey",
    "password",
    "passwd",
    "secret",
    "session",
    "signature",
    "token",
    "cookie",
    "sig",
    "key",
    "expires",
    "policy",
];

fn redact_key_values(line: &str) -> String {
    let lower = line.to_ascii_lowercase();
    let mut output = String::with_capacity(line.len());
    let mut index = 0;
    while index < line.len() {
        let boundary = index == 0
            || !line.as_bytes()[index - 1].is_ascii_alphanumeric()
                && line.as_bytes()[index - 1] != b'_';
        if boundary {
            if let Some((separator_index, separator_len)) = match_secret_key(&lower, index) {
                let mut cursor = separator_index + separator_len;
                while cursor < line.len()
                    && (line.as_bytes()[cursor] == b' ' || line.as_bytes()[cursor] == b'\t')
                {
                    cursor += 1;
                }
                let value_start = cursor;
                while cursor < line.len() {
                    let ch = line[cursor..].chars().next().unwrap_or('\0');
                    if ch.is_whitespace()
                        || matches!(
                            ch,
                            '&' | ';' | ',' | '"' | '\'' | '}' | ')' | ']' | '<' | '>'
                        )
                    {
                        break;
                    }
                    cursor += ch.len_utf8();
                }
                if cursor > value_start {
                    output.push_str(&line[index..value_start]);
                    output.push_str("<redacted>");
                    index = cursor;
                    continue;
                }
            }
        }
        let ch = line[index..].chars().next().unwrap_or('\0');
        output.push(ch);
        index += ch.len_utf8();
    }
    output
}

fn match_secret_key(lower: &str, index: usize) -> Option<(usize, usize)> {
    let bytes = lower.as_bytes();
    for key in SECRET_KEYS {
        let end = index + key.len();
        if end > bytes.len() || &bytes[index..end] != key.as_bytes() {
            continue;
        }
        let mut cursor = end;
        while cursor < bytes.len() && (bytes[cursor] == b' ' || bytes[cursor] == b'\t') {
            cursor += 1;
        }
        if cursor < bytes.len() && (bytes[cursor] == b'=' || bytes[cursor] == b':') {
            return Some((cursor, 1));
        }
    }
    None
}

/// Converts Unix seconds to `YYYY-MM-DDTHH:MM:SSZ` without an external crate.
pub fn format_utc(seconds: u64) -> String {
    let days = (seconds / 86_400) as i64;
    let secs = seconds % 86_400;
    let (year, month, day) = civil_from_days(days);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z",
        secs / 3600,
        (secs % 3600) / 60,
        secs % 60
    )
}

fn civil_from_days(days_since_epoch: i64) -> (i64, u32, u32) {
    let z = days_since_epoch + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (if m <= 2 { y + 1 } else { y }, m as u32, d as u32)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "zylra-log-{tag}-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn utc_format_matches_known_instants() {
        assert_eq!(format_utc(0), "1970-01-01T00:00:00Z");
        assert_eq!(format_utc(1_700_000_000), "2023-11-14T22:13:20Z");
        assert_eq!(format_utc(951_782_400), "2000-02-29T00:00:00Z");
    }

    #[test]
    fn urls_lose_credentials_path_query_and_fragment() {
        let text = "GET https://user:pass@example.com/signed/file.zip?X-Amz-Signature=abc&token=123 failed";
        let redacted = redact(text);
        assert_eq!(redacted, "GET https://example.com/<redacted> failed");
        assert!(!redacted.contains("pass"));
        assert!(!redacted.contains("abc"));
        assert!(!redacted.contains("signed"));
        assert_eq!(
            redact("http://127.0.0.1:47654/health"),
            "http://127.0.0.1:47654/<redacted>"
        );
        assert_eq!(redact("https://example.com"), "https://example.com");
    }

    #[test]
    fn cookies_bearers_and_token_pairs_are_redacted() {
        let text = "Cookie: session=abc; theme=dark\nAuthorization: Bearer eyJhbGciOi.xyz\nbridge_token=topsecret&theme=dark token=abc";
        let redacted = redact(text);
        assert!(!redacted.contains("abc"));
        assert!(!redacted.contains("eyJhbGciOi"));
        assert!(!redacted.contains("topsecret"));
        assert!(redacted.contains("Cookie: <redacted>"));
        assert!(redacted.contains("bridge_token=<redacted>"));
        assert!(redacted.contains("theme=dark"));
    }

    #[test]
    fn ordinary_messages_stay_readable() {
        let text = "download 4 finished in 3.2s";
        assert_eq!(redact(text), text);
    }

    #[test]
    fn logger_rotates_and_redacts_on_disk() {
        let dir = temp_dir("rotate");
        let logger = FileLogger::new(&dir, 180, 2);
        for index in 0..8 {
            logger
                .write_line("INFO", &format!("line {index} token=secret{index}"))
                .unwrap();
        }
        let current = fs::read_to_string(logger.path()).unwrap();
        assert!(current.contains("line 7"));
        assert!(!current.contains("secret"));
        assert!(dir.join("zylra.log.1").exists());
        assert!(!dir.join("zylra.log.3").exists());
        let (tail, size) = logger.tail(2);
        assert!(tail.contains("line 7"));
        assert!(size > 0);
        for entry in fs::read_dir(&dir).unwrap() {
            let entry = entry.unwrap();
            let meta = entry.metadata().unwrap();
            assert!(meta.len() <= 400, "{meta:?}");
            let body = fs::read_to_string(entry.path()).unwrap();
            assert!(!body.contains("secret"));
        }
        let _ = fs::remove_dir_all(dir);
    }
}
