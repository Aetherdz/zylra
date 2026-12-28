//! `zy ext [--browser NAME]` extension setup flow.
//!
//! Exit-code choices (the spec leaves them open):
//! - `0` when the extension is connected, or when the user skipped the wait
//!   with Ctrl+C.
//! - `1` when no supported browser was found / the folder could not be
//!   unpacked, or the extension is still not connected after five minutes.
//! - `3` (via `CliError::exit_code`) when the app is not running and cannot
//!   be started.
//! - `4` when the app is too old (`unknown method`) or the RPC call failed.

use std::io::Write;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use serde_json::{json, Value};

use crate::args::GlobalOpts;
use crate::error::{CliError, EXIT_FAILED, EXIT_OK, EXIT_RPC};
use crate::rpc::{self, RpcClient};
use crate::text::sanitize;

/// Message shown when the app does not know the extension RPC methods.
pub const NEEDS_UPDATE: &str = "Zylra needs updating to manage the browser extension.";
/// Message shown when `ext_setup` returned no extension folder.
pub const NO_BROWSER: &str = "No supported browser found on this computer.";

// ---------------------------------------------------------------------------
// Pure helpers (also used by the interactive screen)
// ---------------------------------------------------------------------------

/// True when the RPC error text starts with `unknown method`.
pub fn is_unknown_method(err: &CliError) -> bool {
    err.display_message()
        .trim_start()
        .starts_with("unknown method")
}

/// Extension status line for an `ext_status` result, or `Err` when the app
/// is too old (`unknown method`).
pub fn format_status(result: &Value) -> Result<String, String> {
    let outdated = result
        .get("error")
        .and_then(Value::as_str)
        .filter(|error| error.trim_start().starts_with("unknown method"));
    if let Some(error) = outdated {
        return Err(error.to_string());
    }
    if is_connected(result) {
        return Ok("● Browser extension connected".to_string());
    }
    if is_installed(result) {
        return Ok("○ Extension installed. Open your browser.".to_string());
    }
    Ok("○ Browser extension not set up. Type ext and press Enter.".to_string())
}

/// True when the `ext_status` result says the extension is connected.
pub fn is_connected(result: &Value) -> bool {
    result.get("connected").and_then(Value::as_bool) == Some(true)
}

/// True when the `installed` array is non-empty.
pub fn is_installed(result: &Value) -> bool {
    result
        .get("installed")
        .and_then(Value::as_array)
        .is_some_and(|installed| !installed.is_empty())
}

/// Browser labels from `installed` (accepts strings and `{label}` objects).
pub fn installed_labels(result: &Value) -> Vec<String> {
    let mut labels = Vec::new();
    if let Some(installed) = result.get("installed").and_then(Value::as_array) {
        for entry in installed {
            let label = entry
                .as_str()
                .or_else(|| entry.get("label").and_then(Value::as_str));
            if let Some(label) = label {
                let label = sanitize(label).trim().to_string();
                if !label.is_empty() && !labels.contains(&label) {
                    labels.push(label);
                }
            }
        }
    }
    labels
}

// ---------------------------------------------------------------------------
// ext_setup result parsing
// ---------------------------------------------------------------------------

/// Parsed `ext_setup` result.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct SetupOutcome {
    pub host: Option<String>,
    pub host_error: Option<String>,
    pub warnings: Vec<String>,
    pub unpacked_path: Option<String>,
    pub browsers: Vec<String>,
    pub page_opened: bool,
}

fn browser_label(entry: &Value) -> Option<String> {
    let label = entry
        .as_str()
        .or_else(|| entry.get("label").and_then(Value::as_str))?;
    let label = sanitize(label).trim().to_string();
    if label.is_empty() {
        None
    } else {
        Some(label)
    }
}

/// Parse an `ext_setup` result value into a [`SetupOutcome`].
pub fn parse_setup(value: &Value) -> SetupOutcome {
    let mut outcome = SetupOutcome::default();
    if let Some(host) = value
        .get("host")
        .and_then(Value::as_str)
        .filter(|host| !host.is_empty())
    {
        outcome.host = Some(host.to_string());
    }
    match value.get("hostError") {
        Some(Value::String(text)) if !text.is_empty() => {
            outcome.host_error = Some(text.clone());
        }
        Some(Value::Array(entries)) => {
            let joined: Vec<String> = entries
                .iter()
                .filter_map(Value::as_str)
                .filter(|text| !text.is_empty())
                .map(str::to_string)
                .collect();
            if !joined.is_empty() {
                outcome.host_error = Some(joined.join("; "));
            }
        }
        _ => {}
    }
    if let Some(policy) = value.get("policy") {
        if let Some(warnings) = policy.get("warnings").and_then(Value::as_array) {
            for warning in warnings.iter().filter_map(Value::as_str) {
                let warning = sanitize(warning);
                if !warning.trim().is_empty() {
                    outcome.warnings.push(warning);
                }
            }
        }
        if let Some(path) = policy
            .get("unpackedPath")
            .and_then(Value::as_str)
            .filter(|path| !path.trim().is_empty())
        {
            outcome.unpacked_path = Some(path.to_string());
        }
        if let Some(browsers) = policy.get("browsers").and_then(Value::as_array) {
            for browser in browsers {
                let label =
                    browser_label(browser).filter(|label| !outcome.browsers.contains(label));
                if let Some(label) = label {
                    outcome.browsers.push(label);
                }
            }
        }
        // The app serializes `pageOpened` as the browser label (for example
        // `"Brave"`), while older/test payloads may use a plain boolean.
        match policy.get("pageOpened") {
            Some(Value::Bool(opened)) => outcome.page_opened = *opened,
            Some(Value::String(text)) if !text.trim().is_empty() => {
                outcome.page_opened = true;
            }
            _ => {}
        }
    }
    outcome
}

/// The extensions page URL for a browser label (`Chrome`, `Edge`, `Brave`).
/// An explicit browser choice wins when it matches one of the setup browsers;
/// otherwise the first setup browser, then the default, is used.
pub fn extensions_url_for(browsers: &[String], default_browser: Option<&str>) -> String {
    let wanted = default_browser
        .map(str::trim)
        .filter(|label| !label.is_empty());
    let matching = wanted.and_then(|wanted| {
        let wanted_lower = wanted.to_ascii_lowercase();
        browsers
            .iter()
            .map(|label| label.trim())
            .find(|label| {
                let lower = label.to_ascii_lowercase();
                !lower.is_empty()
                    && (lower == wanted_lower
                        || lower.contains(&wanted_lower)
                        || wanted_lower.contains(&lower))
            })
            .map(str::to_string)
    });
    let label = matching
        .or_else(|| {
            browsers
                .iter()
                .find(|label| !label.trim().is_empty())
                .cloned()
        })
        .or_else(|| wanted.map(str::to_string))
        .unwrap_or_else(|| "Chrome".to_string());
    let lower = label.to_ascii_lowercase();
    if lower.contains("edge") {
        "edge://extensions".to_string()
    } else if lower.contains("brave") {
        "brave://extensions".to_string()
    } else {
        "chrome://extensions".to_string()
    }
}

/// Platform whose file-dialog shortcut is printed in the instructions.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TargetOs {
    Windows,
    MacOs,
    Linux,
    Other,
}

impl TargetOs {
    pub fn current() -> Self {
        if cfg!(target_os = "windows") {
            TargetOs::Windows
        } else if cfg!(target_os = "macos") {
            TargetOs::MacOs
        } else if cfg!(target_os = "linux") {
            TargetOs::Linux
        } else {
            TargetOs::Other
        }
    }
}

/// Instruction lines printed after `ext_setup` (pure, unit-testable).
pub fn instruction_lines(path: &str, url: &str, page_opened: bool, os: TargetOs) -> Vec<String> {
    let mut lines = Vec::new();
    if page_opened {
        lines.push(format!("The app opened the extensions page at {url}."));
    } else {
        lines.push(format!("Open {url} in your browser."));
    }
    lines.push("Turn on Developer mode.".to_string());
    lines.push("Click \"Load unpacked\".".to_string());
    lines.push(format!("Paste the folder path: {path}"));
    let hint = match os {
        TargetOs::Windows => "On Windows, paste the path in the dialog's address bar.",
        TargetOs::MacOs => "On macOS, press Cmd+Shift+G in the dialog, then paste the path.",
        TargetOs::Linux => "On Linux, press Ctrl+L in the dialog, then paste the path.",
        TargetOs::Other => "Paste the path into the dialog.",
    };
    lines.push(hint.to_string());
    lines
}

// ---------------------------------------------------------------------------
// The `zy ext` flow
// ---------------------------------------------------------------------------

#[cfg(unix)]
static SIGINT_SKIP: AtomicBool = AtomicBool::new(false);

#[cfg(unix)]
extern "C" fn sigint_handler(_signal: libc::c_int) {
    // Only stores to an atomic, so it is safe in a signal handler.
    SIGINT_SKIP.store(true, Ordering::SeqCst);
}

/// Run the `zy ext` flow. `out` receives the human output, `err` the
/// diagnostics.
pub fn run(
    global: &GlobalOpts,
    browser: Option<&str>,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> i32 {
    // 1. Auto-start the app if needed.
    let endpoint = match rpc::connect_auto(global) {
        Ok(endpoint) => endpoint,
        Err(error) => {
            let _ = writeln!(err, "{}", error.display_message());
            return error.exit_code();
        }
    };
    let client = endpoint.client();

    // 2. Ask for the extension status.
    let status = match client.call("ext_status", json!({})) {
        Ok(value) => value,
        Err(error) => {
            if is_unknown_method(&error) {
                let _ = writeln!(err, "{NEEDS_UPDATE}");
                return EXIT_RPC;
            }
            let _ = writeln!(err, "{}", sanitize(&error.display_message()));
            return error.exit_code();
        }
    };
    if let Err(message) = format_status(&status) {
        if message.trim_start().starts_with("unknown method") {
            let _ = writeln!(err, "{NEEDS_UPDATE}");
        } else {
            let _ = writeln!(err, "{}", sanitize(&message));
        }
        return EXIT_RPC;
    }
    if is_connected(&status) {
        let _ = writeln!(out, "√ Browser extension connected");
        return EXIT_OK;
    }

    // 2b. Installed but not connected: ask the user to open the browser and
    // wait up to 60 s.
    if is_installed(&status) {
        let labels = installed_labels(&status);
        if labels.is_empty() {
            let _ = writeln!(out, "○ Extension installed. Open your browser.");
        } else {
            let _ = writeln!(
                out,
                "○ Extension installed. Open {} to connect the extension.",
                sanitize(&labels.join(", "))
            );
        }
        if wait_for_connected(&client, Duration::from_secs(60), None) {
            let _ = writeln!(out, "√ Browser extension connected");
            return EXIT_OK;
        }
    }

    // 3. Set the extension up.
    let params = match browser {
        Some(name) => json!({ "browser": name }),
        None => json!({}),
    };
    let result = match client.call("ext_setup", params) {
        Ok(value) => value,
        Err(error) => {
            if is_unknown_method(&error) {
                let _ = writeln!(err, "{NEEDS_UPDATE}");
                return EXIT_RPC;
            }
            let _ = writeln!(err, "{}", sanitize(&error.display_message()));
            return error.exit_code();
        }
    };
    let setup = parse_setup(&result);
    if let Some(ref host_error) = setup.host_error {
        let _ = writeln!(err, "hostError: {}", sanitize(host_error));
    }
    for warning in &setup.warnings {
        let _ = writeln!(err, "{}", sanitize(warning));
    }
    let path = match setup.unpacked_path.clone().filter(|p| !p.trim().is_empty()) {
        Some(path) => path,
        None => {
            let _ = writeln!(out, "{NO_BROWSER}");
            return EXIT_FAILED;
        }
    };

    // Copy the folder path to the clipboard and keep the clipboard object
    // alive while we wait: on X11 the selection disappears when its owner is
    // dropped.
    let _clipboard = match arboard::Clipboard::new() {
        Ok(mut clipboard) => {
            let _ = clipboard.set_text(&path);
            Some(clipboard)
        }
        Err(_) => None,
    };

    let path_shown = sanitize(&path);
    let _ = writeln!(out, "Extension folder: {path_shown}");
    let url = extensions_url_for(&setup.browsers, browser);
    for line in instruction_lines(&path_shown, &url, setup.page_opened, TargetOs::current()) {
        let _ = writeln!(out, "{line}");
    }

    // 4. Wait up to 5 minutes for the extension to connect. Ctrl+C skips.
    #[cfg(unix)]
    let skip_flag: &'static AtomicBool = {
        SIGINT_SKIP.store(false, Ordering::SeqCst);
        // SAFETY: `sigint_handler` only performs an atomic store.
        unsafe {
            libc::signal(
                libc::SIGINT,
                sigint_handler as *const () as libc::sighandler_t,
            );
        }
        &SIGINT_SKIP
    };
    #[cfg(not(unix))]
    let skip_flag = AtomicBool::new(false);
    #[cfg(not(unix))]
    let skip_flag = &skip_flag;

    if wait_for_connected(&client, Duration::from_secs(300), Some(skip_flag)) {
        let _ = writeln!(out, "√ Browser connected");
        return EXIT_OK;
    }
    if skip_flag.load(Ordering::SeqCst) {
        let _ = writeln!(out, "Skipped waiting. Run `zy ext` again to check.");
        return EXIT_OK;
    }
    let _ = writeln!(out, "The browser extension is not connected yet.");
    let _ = writeln!(
        out,
        "Load the extension folder (see the path above), then check again with `zy ext`."
    );
    EXIT_FAILED
}

/// Poll `ext_status` every second until `connected`, the timeout, or the
/// optional skip flag is set.
fn wait_for_connected(client: &RpcClient, timeout: Duration, skip: Option<&AtomicBool>) -> bool {
    let deadline = Instant::now() + timeout;
    loop {
        if Instant::now() >= deadline {
            return false;
        }
        if skip.is_some_and(|flag| flag.load(Ordering::SeqCst)) {
            return false;
        }
        if let Ok(value) = client.call("ext_status", json!({})) {
            if is_connected(&value) {
                return true;
            }
        }
        // Sleep one second in small slices so Ctrl+C is noticed promptly.
        let wake = Instant::now() + Duration::from_secs(1);
        while Instant::now() < wake && Instant::now() < deadline {
            if skip.is_some_and(|flag| flag.load(Ordering::SeqCst)) {
                return false;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn format_status_connected() {
        let result = json!({ "connected": true, "installed": [] });
        assert_eq!(
            format_status(&result).unwrap(),
            "● Browser extension connected"
        );
    }

    #[test]
    fn format_status_installed() {
        let result = json!({ "connected": false, "installed": [{ "label": "Chrome" }] });
        assert_eq!(
            format_status(&result).unwrap(),
            "○ Extension installed. Open your browser."
        );
    }

    #[test]
    fn format_status_not_set_up() {
        let result = json!({ "connected": false, "installed": [] });
        assert_eq!(
            format_status(&result).unwrap(),
            "○ Browser extension not set up. Type ext and press Enter."
        );
    }

    #[test]
    fn format_status_unknown_method_error() {
        let result = json!({ "error": "unknown method: ext_status" });
        assert!(format_status(&result)
            .unwrap_err()
            .contains("unknown method"));
        let result = json!({ "error": "some other error" });
        assert!(format_status(&result).is_ok());
    }

    #[test]
    fn is_unknown_method_detects_rpc_errors() {
        let err = CliError::Rpc("unknown method: ext_status".to_string());
        assert!(is_unknown_method(&err));
        let err = CliError::Rpc("other error".to_string());
        assert!(!is_unknown_method(&err));
        let err = CliError::Transport("unknown method".to_string());
        assert!(
            !is_unknown_method(&err),
            "transport errors are not RPC method errors"
        );
    }

    #[test]
    fn installed_labels_reads_strings_and_objects() {
        let result = json!({
            "installed": [
                { "label": "Chrome", "version": "1" },
                { "label": "Edge" },
                "Brave",
                { "label": "Chrome" },
                { "label": "" }
            ]
        });
        assert_eq!(installed_labels(&result), vec!["Chrome", "Edge", "Brave"]);
        assert!(installed_labels(&json!({})).is_empty());
        assert!(is_installed(&json!({ "installed": [{"label":"Chrome"}] })));
        assert!(!is_installed(&json!({ "installed": [] })));
    }

    #[test]
    fn parse_setup_extracts_fields() {
        let value = json!({
            "host": "zylra",
            "hostError": "x",
            "policy": {
                "browsers": [{"label": "Chrome"}, {"label": "Edge"}, "Brave"],
                "pageOpened": true,
                "unpackedPath": "/tmp/ext",
                "warnings": ["w1", "w2"]
            }
        });
        let setup = parse_setup(&value);
        assert_eq!(setup.host.as_deref(), Some("zylra"));
        assert_eq!(setup.host_error.as_deref(), Some("x"));
        assert_eq!(setup.warnings, vec!["w1", "w2"]);
        assert_eq!(setup.unpacked_path.as_deref(), Some("/tmp/ext"));
        assert_eq!(
            setup.browsers,
            vec![
                "Chrome".to_string(),
                "Edge".to_string(),
                "Brave".to_string()
            ]
        );
        assert!(setup.page_opened);
    }

    #[test]
    fn parse_setup_accepts_page_opened_browser_label() {
        let setup = parse_setup(&json!({
            "policy": { "pageOpened": "Brave", "unpackedPath": "/tmp/ext" }
        }));
        assert!(setup.page_opened, "a non-empty browser label means opened");
        let false_setup = parse_setup(&json!({ "policy": { "pageOpened": "" } }));
        assert!(!false_setup.page_opened);
        let bool_setup = parse_setup(&json!({ "policy": { "pageOpened": true } }));
        assert!(bool_setup.page_opened);
    }

    #[test]
    fn parse_setup_missing_unpacked_path() {
        let setup = parse_setup(&json!({ "policy": { "warnings": ["no browser"] } }));
        assert_eq!(setup.unpacked_path, None);
        assert!(setup.browsers.is_empty());
        assert!(!setup.page_opened);
        assert_eq!(setup.warnings, vec!["no browser"]);
    }

    #[test]
    fn parse_setup_sanitizes_warnings_and_host_error_list() {
        let value = json!({
            "hostError": ["bad\u{1b}[31mhost", "second"],
            "policy": {
                "warnings": ["warn\u{1b}]0;title\u{7}", "  "],
                "unpackedPath": "   "
            }
        });
        let setup = parse_setup(&value);
        assert_eq!(
            setup.host_error.as_deref(),
            Some("bad\u{1b}[31mhost; second")
        );
        assert_eq!(setup.warnings, vec!["warn]0;title"]);
        assert_eq!(setup.unpacked_path, None, "blank path is missing");
    }

    #[test]
    fn extensions_url_for_browsers() {
        assert_eq!(
            extensions_url_for(&["Chrome".to_string()], None),
            "chrome://extensions"
        );
        assert_eq!(
            extensions_url_for(&["Chromium".to_string()], None),
            "chrome://extensions"
        );
        assert_eq!(
            extensions_url_for(&["Edge".to_string()], None),
            "edge://extensions"
        );
        assert_eq!(
            extensions_url_for(&["Microsoft Edge".to_string()], None),
            "edge://extensions"
        );
        assert_eq!(
            extensions_url_for(&["Brave".to_string()], None),
            "brave://extensions"
        );
        assert_eq!(
            extensions_url_for(&["Brave Browser".to_string()], None),
            "brave://extensions"
        );
        assert_eq!(extensions_url_for(&[], Some("Edge")), "edge://extensions");
        assert_eq!(extensions_url_for(&[], Some("Brave")), "brave://extensions");
        assert_eq!(extensions_url_for(&[], None), "chrome://extensions");
        // An explicit browser choice wins when it is in the setup list.
        assert_eq!(
            extensions_url_for(
                &["Chrome".to_string(), "Microsoft Edge".to_string()],
                Some("Edge")
            ),
            "edge://extensions"
        );
        assert_eq!(
            extensions_url_for(&["Chrome".to_string(), "Brave".to_string()], Some("Brave")),
            "brave://extensions"
        );
    }

    #[test]
    fn instruction_lines_cover_each_browser_url_and_platform_hint() {
        let chrome = instruction_lines(
            "/ext/dir",
            &extensions_url_for(&["Chrome".to_string()], None),
            false,
            TargetOs::Linux,
        );
        assert!(chrome[0].contains("chrome://extensions"), "{chrome:?}");
        assert!(chrome.iter().any(|l| l.contains("Developer mode")));
        assert!(chrome.iter().any(|l| l.contains("Load unpacked")));
        assert!(chrome.iter().any(|l| l.contains("/ext/dir")));
        assert!(chrome.iter().any(|l| l.contains("Ctrl+L")));

        let edge = instruction_lines(
            "/ext/dir",
            &extensions_url_for(&["Edge".to_string()], None),
            true,
            TargetOs::Windows,
        );
        assert!(edge[0].contains("opened the extensions page"), "{edge:?}");
        assert!(edge[0].contains("edge://extensions"), "{edge:?}");
        assert!(edge.iter().any(|l| l.contains("address bar")));

        let brave = instruction_lines(
            "/ext/dir",
            &extensions_url_for(&["Brave".to_string()], None),
            false,
            TargetOs::MacOs,
        );
        assert!(brave[0].contains("brave://extensions"), "{brave:?}");
        assert!(brave.iter().any(|l| l.contains("Cmd+Shift+G")));
    }

    #[test]
    fn is_connected_detects_flag() {
        assert!(is_connected(&json!({ "connected": true })));
        assert!(!is_connected(&json!({ "connected": false })));
        assert!(!is_connected(&json!({})));
    }
}
