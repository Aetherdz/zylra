//! Human and JSON output for the classic commands, plus error reporting.
//!
//! Formats are ported unchanged from the original single-file CLI, except
//! that every remote-derived string (title, url, message, status, speed,
//! eta, filePath, error) is passed through [`crate::text::sanitize`]
//! (via `single_line`) before printing, so a hostile server cannot inject
//! terminal escapes or bidi spoofing into `list`/`status` output either.

use std::io::Write;

use serde_json::{json, Value};

use crate::error::{transport, CliError};
use crate::text::sanitize;

pub fn print_add_human<W: Write + ?Sized>(out: &mut W, result: &Value) -> std::io::Result<()> {
    let added = result.get("added").and_then(Value::as_u64).unwrap_or(0);
    let duplicates = result
        .get("duplicates")
        .and_then(Value::as_u64)
        .unwrap_or(0);
    let invalid = result.get("invalid").and_then(Value::as_u64).unwrap_or(0);
    writeln!(
        out,
        "Added {added} (duplicates: {duplicates}, invalid: {invalid})"
    )?;
    if let Some(results) = result.get("results").and_then(Value::as_array) {
        for entry in results {
            let status = entry
                .get("status")
                .and_then(Value::as_str)
                .unwrap_or("unknown");
            let url = entry.get("url").and_then(Value::as_str).unwrap_or("");
            let message = entry.get("message").and_then(Value::as_str).unwrap_or("");
            let id_part = entry
                .get("id")
                .and_then(Value::as_i64)
                .map(|id| format!(" (id {id})"))
                .unwrap_or_default();
            let url = single_line(url);
            let status = single_line(status);
            if message.is_empty() {
                writeln!(out, "  {status}: {url}{id_part}")?;
            } else {
                writeln!(out, "  {status}: {url}{id_part} - {}", single_line(message))?;
            }
        }
    }
    Ok(())
}

pub fn print_list_human<W: Write + ?Sized>(out: &mut W, result: &Value) -> std::io::Result<()> {
    writeln!(
        out,
        "{:<6} {:<12} {:<8} TITLE/URL",
        "ID", "STATUS", "PERCENT"
    )?;
    for item in list_items(result) {
        let id = item
            .get("id")
            .and_then(Value::as_i64)
            .map(|id| id.to_string())
            .unwrap_or_else(|| "-".to_string());
        let status = item.get("status").and_then(Value::as_str).unwrap_or("-");
        let percent = item_progress(item).unwrap_or_else(|| "-".to_string());
        let label = label_of(item);
        writeln!(
            out,
            "{:<6} {:<12} {:<8} {}",
            id,
            single_line(status),
            percent,
            label
        )?;
    }
    Ok(())
}

pub fn print_status_human<W: Write + ?Sized>(
    out: &mut W,
    id: i64,
    result: &Value,
) -> std::io::Result<()> {
    let Some(item) = status_item(result) else {
        return writeln!(out, "No download found with id {id}");
    };
    let id_text = field_text(item, "id").unwrap_or_else(|| id.to_string());
    writeln!(out, "ID: {}", single_line(&id_text))?;
    if let Some(status) = field_text(item, "status") {
        writeln!(out, "Status: {}", single_line(&status))?;
    }
    if let Some(progress) = item_progress(item) {
        writeln!(out, "Progress: {progress}")?;
    }
    if let Some(title) = field_text(item, "title") {
        writeln!(out, "Title: {}", single_line(&title))?;
    }
    if let Some(url) = field_text(item, "url") {
        writeln!(out, "URL: {}", single_line(&url))?;
    }
    if let Some(engine) = field_text(item, "engine") {
        writeln!(out, "Engine: {}", single_line(&engine))?;
    }
    if let Some(speed) = field_text(item, "speed") {
        writeln!(out, "Speed: {}", single_line(&speed))?;
    }
    if let Some(eta) = field_text(item, "eta") {
        writeln!(out, "ETA: {}", single_line(&eta))?;
    }
    if let Some(file_path) = field_text(item, "filePath") {
        writeln!(out, "File: {}", single_line(&file_path))?;
    }
    if let Some(error) = field_text(item, "error") {
        writeln!(out, "Error: {}", single_line(&error))?;
    }
    Ok(())
}

pub fn write_json<W: Write + ?Sized>(out: &mut W, value: &Value) -> Result<(), CliError> {
    let text = serde_json::to_string(value)
        .map_err(|error| transport(format!("cannot encode result as JSON: {error}")))?;
    writeln!(out, "{text}").map_err(|error| transport(format!("cannot write output: {error}")))
}

pub fn report_error<E: Write>(err: &mut E, error: &CliError, json: bool) {
    // The message may carry remote text (an RPC error string passed through
    // verbatim); strip controls/bidi before it reaches the terminal. Normal
    // messages are unaffected.
    let message = sanitize(&error.display_message());
    if json {
        let payload = json!({ "ok": false, "error": message });
        let _ = writeln!(err, "{payload}");
    } else {
        let _ = writeln!(err, "{message}");
    }
}

fn format_progress(value: f64) -> String {
    if !value.is_finite() {
        return "-".to_string();
    }
    let rounded = (value * 10.0).round() / 10.0;
    if (rounded.fract()).abs() < f64::EPSILON {
        format!("{rounded:.0}%")
    } else {
        format!("{rounded:.1}%")
    }
}

fn item_progress(item: &Value) -> Option<String> {
    for key in ["percent", "progress"] {
        if let Some(value) = item.get(key).and_then(Value::as_f64) {
            return Some(format_progress(value));
        }
    }
    None
}

fn field_text(value: &Value, key: &str) -> Option<String> {
    let field = value.get(key)?;
    match field {
        Value::Null => None,
        Value::String(text) => {
            if text.is_empty() {
                None
            } else {
                Some(text.clone())
            }
        }
        Value::Number(number) => Some(number.to_string()),
        Value::Bool(flag) => Some(flag.to_string()),
        _ => None,
    }
}

/// One printable line: CR/LF/TAB become spaces and every remaining control
/// or bidi character is removed by [`sanitize`].
fn single_line(text: &str) -> String {
    let mapped: String = text
        .chars()
        .map(|ch| match ch {
            '\n' | '\r' | '\t' => ' ',
            other => other,
        })
        .collect();
    sanitize(&mapped)
}

fn status_item(result: &Value) -> Option<&Value> {
    match result.get("item") {
        Some(Value::Null) | None => None,
        Some(other) => Some(other),
    }
}

fn list_items(result: &Value) -> &[Value] {
    if let Some(items) = result.get("items").and_then(Value::as_array) {
        return items;
    }
    if let Some(items) = result.as_array() {
        return items;
    }
    &[]
}

/// Title if it survives sanitizing non-empty, else the URL, else `-`.
fn label_of(item: &Value) -> String {
    for key in ["title", "url"] {
        if let Some(raw) = item.get(key).and_then(Value::as_str) {
            let cleaned = single_line(raw);
            if !cleaned.trim().is_empty() {
                return cleaned;
            }
        }
    }
    "-".to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn render_add(result: &Value) -> String {
        let mut out = Vec::new();
        print_add_human(&mut out, result).expect("print add");
        String::from_utf8(out).expect("utf8")
    }

    #[test]
    fn add_human_matches_legacy_format_and_sanitizes() {
        let result = json!({
            "added": 1, "duplicates": 0, "invalid": 1,
            "results": [
                {"url": "https://example.com/a", "status": "added", "message": "queued", "id": 12},
                {"url": "bad://url\u{1b}[31m", "status": "invalid", "message": "nope\nsecond line", "id": null}
            ]
        });
        let text = render_add(&result);
        assert!(
            text.contains("Added 1 (duplicates: 0, invalid: 1)"),
            "{text}"
        );
        assert!(
            text.contains("added: https://example.com/a (id 12) - queued"),
            "{text}"
        );
        assert!(
            !text.chars().any(char::is_control)
                || text.matches('\n').count() == text.lines().count(),
            "{text:?}"
        );
        assert!(!text.contains('\u{1b}'));
        // The embedded newline became a space, keeping one entry per line.
        assert!(
            text.contains("invalid: bad://url[31m - nope second line"),
            "{text}"
        );
        assert_eq!(text.lines().count(), 3);
    }

    #[test]
    fn list_human_sanitizes_remote_fields() {
        let result = json!({
            "items": [
                {"id": 7, "status": "downloading\u{202e}", "progress": 42.5,
                 "title": "Evil\u{1b}[2J File\nNext", "url": "https://e.com/f"},
                {"id": 8, "status": "queued", "url": "https://e.com/only-url"}
            ]
        });
        let mut out = Vec::new();
        print_list_human(&mut out, &result).expect("print list");
        let text = String::from_utf8(out).unwrap();
        assert!(text.contains("ID"), "{text}");
        assert!(text.contains("42.5%"), "{text}");
        assert!(!text.contains('\u{1b}'));
        assert!(!text.contains('\u{202e}'));
        assert!(text.contains("Evil[2J File Next"), "{text}");
        assert!(text.contains("https://e.com/only-url"), "{text}");
        assert_eq!(text.lines().count(), 3, "{text}");
    }

    #[test]
    fn status_human_sanitizes_every_field() {
        let result = json!({
            "item": {
                "id": 3, "status": "error", "progress": 10,
                "title": "Ti\u{7}tle", "url": "https://e.com/x\u{1b}y",
                "engine": "idm", "speed": "1 MB/s\u{85}", "eta": "01:00\nlater",
                "filePath": "/dl/a\u{202a}b.bin", "error": "boom\u{1b}[31m"
            }
        });
        let mut out = Vec::new();
        print_status_human(&mut out, 3, &result).expect("print status");
        let text = String::from_utf8(out).unwrap();
        for needle in [
            "ID: 3",
            "Status: error",
            "Progress: 10%",
            "Title: Title",
            "URL: https://e.com/xy",
            "Engine: idm",
            "Speed: 1 MB/s",
            "ETA: 01:00 later",
            "File: /dl/ab.bin",
            "Error: boom[31m",
        ] {
            assert!(text.contains(needle), "missing {needle:?} in:\n{text}");
        }
        assert!(!text.contains('\u{1b}'));
        assert!(!text.contains('\u{7}'));
        assert!(!text.contains('\u{85}'));
        assert!(!text.contains('\u{202a}'));

        // Null item keeps the legacy line.
        let mut out = Vec::new();
        print_status_human(&mut out, 44, &json!({ "item": null })).expect("print status");
        assert_eq!(
            String::from_utf8(out).unwrap(),
            "No download found with id 44\n"
        );
    }

    #[test]
    fn write_json_and_report_error_shapes() {
        let mut out = Vec::new();
        write_json(&mut out, &json!({ "a": 1 })).expect("json");
        assert_eq!(String::from_utf8(out).unwrap(), "{\"a\":1}\n");

        let mut err = Vec::new();
        report_error(
            &mut err,
            &CliError::Rpc("download.not_found: no such download".to_string()),
            true,
        );
        let value: Value = serde_json::from_slice(&err).expect("json error");
        assert_eq!(
            value,
            json!({ "ok": false, "error": "download.not_found: no such download" })
        );

        let mut err = Vec::new();
        report_error(&mut err, &CliError::Usage("bad arg".to_string()), false);
        let text = String::from_utf8(err).unwrap();
        assert_eq!(text, "cli.invalid_argument: bad arg\n");

        // Remote error text cannot smuggle escapes to the terminal.
        let mut err = Vec::new();
        report_error(
            &mut err,
            &CliError::Rpc("boom\u{1b}[2J\u{202e}".to_string()),
            false,
        );
        let text = String::from_utf8(err).unwrap();
        assert!(!text.contains('\u{1b}'), "{text:?}");
        assert!(text.contains("boom[2J"), "{text}");
    }
}
