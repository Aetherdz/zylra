//! Sanitizing remote text, display-width truncation, names and unit formats.
//!
//! Everything that comes from a remote server (titles, file names, errors,
//! URLs) is untrusted: it may contain terminal escape sequences or bidi
//! controls designed to spoof what the user sees. [`sanitize`] removes every
//! control character plus the bidi override/embedding controls before any of
//! it is printed.

use serde_json::Value;
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

/// Removes every control character (C0, DEL and C1, per
/// [`char::is_control`], which includes ESC, CR, LF and TAB) and the bidi
/// controls U+202A..=U+202E and U+2066..=U+2069. Printable unicode (accents,
/// CJK, emoji, ...) is kept intact.
pub fn sanitize(text: &str) -> String {
    text.chars()
        .filter(|ch| {
            !ch.is_control()
                && !('\u{202a}'..='\u{202e}').contains(ch)
                && !('\u{2066}'..='\u{2069}').contains(ch)
        })
        .collect()
}

/// Width in terminal columns. Control characters count as 0.
pub fn display_width(text: &str) -> usize {
    text.chars()
        .map(|ch| UnicodeWidthChar::width(ch).unwrap_or(0))
        .sum()
}

/// Truncates to at most `max_width` terminal columns (never splitting a
/// multi-byte character). When the text is cut, the last column is an
/// ellipsis (`…`, width 1), so the result is exactly `max_width` columns
/// wide unless a wide character did not fit in the remaining budget.
pub fn truncate_width(text: &str, max_width: usize) -> String {
    if max_width == 0 {
        return String::new();
    }
    if UnicodeWidthStr::width(text) <= max_width {
        return text.to_string();
    }
    // One column is reserved for the ellipsis.
    let budget = max_width - 1;
    let mut used = 0usize;
    let mut out = String::new();
    for ch in text.chars() {
        let w = UnicodeWidthChar::width(ch).unwrap_or(0);
        if used + w > budget {
            break;
        }
        used += w;
        out.push(ch);
    }
    out.push('…');
    out
}

/// Collapses a remote string to a single printable line: CR/LF/TAB become
/// spaces, other controls are removed, and the result is trimmed.
fn clean_one_line(text: &str) -> String {
    let mapped: String = text
        .chars()
        .map(|ch| match ch {
            '\n' | '\r' | '\t' => ' ',
            other => other,
        })
        .collect();
    sanitize(&mapped).trim().to_string()
}

/// Display name for a queue item (already sanitized): `title`, else the file
/// name from `filePath`, else the last URL segment, else `(unnamed)`.
pub fn item_name(item: &Value) -> String {
    if let Some(title) = item.get("title").and_then(Value::as_str) {
        let cleaned = clean_one_line(title);
        if !cleaned.is_empty() {
            return cleaned;
        }
    }
    if let Some(path) = item.get("filePath").and_then(Value::as_str) {
        if let Some(name) = file_name_from_path(path) {
            let cleaned = clean_one_line(&name);
            if !cleaned.is_empty() {
                return cleaned;
            }
        }
    }
    if let Some(url) = item.get("url").and_then(Value::as_str) {
        let segment = last_url_segment(url);
        let cleaned = clean_one_line(&segment);
        if !cleaned.is_empty() {
            return cleaned;
        }
    }
    "(unnamed)".to_string()
}

/// Last non-empty component of a path, accepting both `/` and `\`
/// separators (`C:\downloads\file.zip` -> `file.zip`, `/a/b/` -> `b`).
pub fn file_name_from_path(path: &str) -> Option<String> {
    path.rsplit(['/', '\\'])
        .find(|component| !component.is_empty())
        .map(str::to_string)
}

/// Last non-empty path segment of a URL (`https://e/a/b.zip?x=1` -> `b.zip`,
/// `https://e.com/a/` -> `a`). When the path has no segment the host is used
/// (`https://example.com/` -> `example.com`). Unparseable input falls back
/// to the last `/`-separated chunk of the raw string. The result is
/// sanitized.
pub fn last_url_segment(url: &str) -> String {
    // Strip controls/bidi before parsing: otherwise the URL parser
    // percent-encodes them (for example ESC becomes "%1B") instead of
    // dropping them from the displayed name.
    let cleaned = sanitize(url.trim());
    let trimmed = cleaned.as_str();
    if trimmed.is_empty() {
        return String::new();
    }
    if let Ok(parsed) = url::Url::parse(trimmed) {
        if let Some(segments) = parsed.path_segments() {
            if let Some(last) = segments.rev().find(|segment| !segment.is_empty()) {
                return sanitize(last);
            }
        }
        if let Some(host) = parsed.host_str() {
            if !host.is_empty() {
                return sanitize(host);
            }
        }
        return sanitize(trimmed);
    }
    let without_trailing = trimmed.trim_end_matches('/');
    let last = without_trailing
        .rsplit('/')
        .next()
        .unwrap_or(without_trailing);
    sanitize(if last.is_empty() { trimmed } else { last })
}

const BYTE_UNITS: [&str; 6] = ["B", "KB", "MB", "GB", "TB", "PB"];

/// Human-readable byte count, 1024-based: `0 B`, `512 B`, `1.5 KB`,
/// `12.4 MB`, `3.2 GB`. Values below 1024 print as a plain integer; larger
/// values print with one decimal.
pub fn format_bytes(bytes: u64) -> String {
    if bytes < 1024 {
        return format!("{bytes} B");
    }
    let mut value = bytes as f64;
    let mut unit = 0usize;
    while value >= 1024.0 && unit < BYTE_UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    // Rounding to one decimal must not produce "1024.0 KB": a value such
    // as 1023.999 KB rounds up to 1024.0 and must carry into the next unit.
    let mut shown = format!("{value:.1}");
    if shown == "1024.0" && unit < BYTE_UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
        shown = format!("{value:.1}");
    }
    format!("{shown} {}", BYTE_UNITS[unit])
}

/// Human speed from a bytes-per-second count, for example `12.4 MB/s`.
pub fn format_speed_bps(bps: u64) -> String {
    format!("{}/s", format_bytes(bps))
}

/// `speedBps` when above 0 (formatted), else the app's `speed` string
/// (sanitized), else empty.
pub fn item_speed(item: &Value) -> String {
    if let Some(bps) = item
        .get("speedBps")
        .and_then(|value| value.as_u64().or_else(|| value.as_f64().map(|f| f as u64)))
    {
        if bps > 0 {
            return format_speed_bps(bps);
        }
    }
    match item.get("speed").and_then(Value::as_str) {
        Some(text) => sanitize(text).trim().to_string(),
        None => String::new(),
    }
}

/// Sanitized `eta` string from the item, or empty.
pub fn item_eta(item: &Value) -> String {
    match item.get("eta").and_then(Value::as_str) {
        Some(text) => sanitize(text).trim().to_string(),
        None => String::new(),
    }
}

/// Optional progress helper: the item's `progress` (or `percent`) number,
/// clamped to 0..=100, when present and finite.
#[allow(dead_code)]
pub fn percent(item: &Value) -> Option<f64> {
    for key in ["progress", "percent"] {
        if let Some(value) = item.get(key).and_then(Value::as_f64) {
            if value.is_finite() {
                return Some(value.clamp(0.0, 100.0));
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn sanitize_removes_controls_and_bidi_keeps_unicode() {
        // ESC (start of an ANSI forgery), C0, DEL and C1 controls are gone;
        // the inert remainder of the escape sequence is just visible text.
        let evil = "a\u{1b}[31mred\u{7}\u{0}\u{1f}\u{7f}\u{85}\u{9f}b";
        let cleaned = sanitize(evil);
        assert!(!cleaned.chars().any(char::is_control), "{cleaned:?}");
        assert_eq!(cleaned, "a[31mredb");

        for ch in [
            '\u{202a}', '\u{202b}', '\u{202c}', '\u{202d}', '\u{202e}', '\u{2066}', '\u{2067}',
            '\u{2068}', '\u{2069}',
        ] {
            let text = format!("x{ch}y");
            assert_eq!(sanitize(&text), "xy", "U+{:04X} must be removed", ch as u32);
        }

        let normal = "café — 你好世界 🎉 résumé";
        assert_eq!(sanitize(normal), normal);
        assert_eq!(sanitize(""), "");
        assert_eq!(sanitize("plain-ascii_123.txt"), "plain-ascii_123.txt");
    }

    #[test]
    fn width_counts_columns_not_bytes_or_chars() {
        assert_eq!(display_width("hello"), 5);
        assert_eq!(display_width(""), 0);
        assert_eq!(display_width("你好"), 4, "CJK chars are double-width");
        assert_eq!(display_width("a你b"), 4);
        assert_eq!(display_width("e\u{301}"), 1, "combining mark is zero-width");
        assert_eq!(UnicodeWidthStr::width("你好"), display_width("你好"));
    }

    #[test]
    fn truncate_width_never_splits_and_adds_ellipsis() {
        assert_eq!(truncate_width("short", 10), "short");
        assert_eq!(truncate_width("exact", 5), "exact");
        assert_eq!(truncate_width("", 5), "");
        assert_eq!(truncate_width("anything", 0), "");

        let cut = truncate_width("hello world", 5);
        assert_eq!(cut, "hell…");
        assert_eq!(display_width(&cut), 5);

        // CJK: each char is 2 columns; "你好…" is 5, "世" would not fit.
        let cut = truncate_width("你好世界", 5);
        assert_eq!(cut, "你好…");
        assert_eq!(display_width(&cut), 5);

        // Budget of 0 for content, only the ellipsis fits.
        assert_eq!(truncate_width("hello", 1), "…");
        // Width 2 with a wide first char: wide char (2) + ellipsis (1) > 2,
        // so only the ellipsis is emitted (never split the char).
        let cut = truncate_width("你好世界", 2);
        assert_eq!(cut, "…");
        assert!(display_width(&cut) <= 2);

        // Multi-byte accented chars are never split into invalid UTF-8.
        let cut = truncate_width("café résumé naïve", 6);
        assert_eq!(display_width(&cut), 6);
        assert_eq!(cut, "café …");
    }

    #[test]
    fn format_bytes_and_speed() {
        assert_eq!(format_bytes(0), "0 B");
        assert_eq!(format_bytes(512), "512 B");
        assert_eq!(format_bytes(1023), "1023 B");
        assert_eq!(format_bytes(1024), "1.0 KB");
        assert_eq!(format_bytes(1536), "1.5 KB");
        assert_eq!(format_bytes(1024 * 1024), "1.0 MB");
        assert_eq!(format_bytes(1_240_000), "1.2 MB");
        assert_eq!(format_speed_bps(1536), "1.5 KB/s");
        assert_eq!(format_speed_bps(0), "0 B/s");
    }

    #[test]
    fn item_name_fallbacks() {
        let item = json!({
            "title": "  My File  ", "filePath": "/dl/other.bin",
            "url": "https://e.com/a.zip"
        });
        assert_eq!(item_name(&item), "My File");

        // Title that is only controls/whitespace falls through.
        let item = json!({
            "title": "\u{1b}\u{7}  ", "filePath": "/dl/report.pdf",
            "url": "https://e.com/a.zip"
        });
        assert_eq!(item_name(&item), "report.pdf");

        let item = json!({
            "title": "", "filePath": "C:\\downloads\\setup.exe",
            "url": "https://e.com/a.zip"
        });
        assert_eq!(item_name(&item), "setup.exe");

        let item = json!({ "url": "https://e.com/downloads/ubuntu.iso?x=1" });
        assert_eq!(item_name(&item), "ubuntu.iso");

        let item = json!({ "title": "line1\nline2\ttabbed" });
        assert_eq!(item_name(&item), "line1 line2 tabbed");

        let item = json!({ "title": "evil\u{1b}[2Jname" });
        let name = item_name(&item);
        assert!(!name.chars().any(char::is_control), "{name:?}");
        assert_eq!(name, "evil[2Jname");

        assert_eq!(item_name(&json!({})), "(unnamed)");
        assert_eq!(item_name(&json!({ "title": "", "url": "" })), "(unnamed)");
        assert_eq!(item_name(&Value::Null), "(unnamed)");
    }

    #[test]
    fn file_name_from_path_handles_both_separators() {
        assert_eq!(file_name_from_path("/a/b/c.txt").as_deref(), Some("c.txt"));
        assert_eq!(
            file_name_from_path("C:\\x\\y.txt").as_deref(),
            Some("y.txt")
        );
        assert_eq!(file_name_from_path("/a/b/").as_deref(), Some("b"));
        assert_eq!(file_name_from_path("file.txt").as_deref(), Some("file.txt"));
        assert_eq!(file_name_from_path(""), None);
        assert_eq!(file_name_from_path("/"), None);
        assert_eq!(file_name_from_path("\\\\"), None);
    }

    #[test]
    fn last_url_segment_cases() {
        assert_eq!(last_url_segment("https://e.com/a/b.zip"), "b.zip");
        assert_eq!(last_url_segment("https://e.com/a/b.zip?dl=1"), "b.zip");
        assert_eq!(last_url_segment("https://e.com/a/"), "a");
        assert_eq!(last_url_segment("https://example.com/"), "example.com");
        assert_eq!(last_url_segment("https://example.com"), "example.com");
        assert_eq!(last_url_segment(""), "");
        assert_eq!(last_url_segment("not a url at all"), "not a url at all");
        // Sanitized: ESC in a segment is removed.
        assert_eq!(
            last_url_segment("https://e.com/a\u{1b}[31mb.zip"),
            "a[31mb.zip"
        );
    }

    #[test]
    fn item_speed_and_eta() {
        let item = json!({ "speedBps": 1536, "speed": "ignored" });
        assert_eq!(item_speed(&item), "1.5 KB/s");

        let item = json!({ "speedBps": 0, "speed": " 12 MB/s\u{7} " });
        assert_eq!(item_speed(&item), "12 MB/s");

        let item = json!({ "speed": "3 MB/s" });
        assert_eq!(item_speed(&item), "3 MB/s");

        assert_eq!(item_speed(&json!({})), "");
        assert_eq!(item_speed(&json!({ "speedBps": 0 })), "");

        assert_eq!(item_eta(&json!({ "eta": "03:12" })), "03:12");
        assert_eq!(item_eta(&json!({ "eta": "x\u{1b}y" })), "xy");
        assert_eq!(item_eta(&json!({})), "");
    }
}
