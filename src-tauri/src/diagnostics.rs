//! Copyable diagnostics summary for bug reports.
//!
//! The report holds only version/platform fields, paths the user already knows
//! and the redacted log tail. Cookies, bridge tokens, proxy credentials and
//! signed URLs never appear here because they never reach the log in the first
//! place (see `logging::redact`).

use crate::logging;

pub const LOG_TAIL_LINES: usize = 120;

#[derive(Debug, Clone)]
pub struct DiagnosticsInput<'a> {
    pub version: &'a str,
    pub os: &'a str,
    pub arch: &'a str,
    pub language: &'a str,
    pub app_data_dir: &'a str,
    pub host_installed: bool,
    pub bridge_clients: u32,
    pub log_path: &'a str,
    pub log_bytes: u64,
    pub log_tail: &'a str,
}

/// Formats the report. Missing log lines simply omit the tail section.
pub fn format_report(input: &DiagnosticsInput<'_>) -> String {
    let mut text = String::new();
    text.push_str("Zylra diagnostics\n");
    text.push_str(&format!("version: {}\n", input.version));
    text.push_str(&format!("platform: {} {}\n", input.os, input.arch));
    text.push_str(&format!("language: {}\n", input.language));
    text.push_str(&format!("app_data_dir: {}\n", input.app_data_dir));
    text.push_str(&format!(
        "native_host: {}\n",
        if input.host_installed {
            "installed"
        } else {
            "missing"
        }
    ));
    text.push_str(&format!("bridge_clients: {}\n", input.bridge_clients));
    text.push_str(&format!(
        "log_file: {} ({} bytes)\n",
        input.log_path, input.log_bytes
    ));
    if !input.log_tail.trim().is_empty() {
        text.push_str("--- recent log ---\n");
        text.push_str(input.log_tail.trim_end());
        text.push('\n');
    } else {
        text.push_str("--- recent log ---\n(empty)\n");
    }
    text
}

/// Builds the report from the running app, reading at most `LOG_TAIL_LINES`
/// lines of the rotating log.
pub fn collect(
    version: &str,
    language: &str,
    app_data_dir: &str,
    host_installed: bool,
    bridge_clients: u32,
) -> String {
    let (log_tail, log_bytes) = logging::tail(LOG_TAIL_LINES);
    let log_path = logging::log_path()
        .map(|path| path.to_string_lossy().into_owned())
        .unwrap_or_default();
    format_report(&DiagnosticsInput {
        version,
        os: std::env::consts::OS,
        arch: std::env::consts::ARCH,
        language,
        app_data_dir,
        host_installed,
        bridge_clients,
        log_path: &log_path,
        log_bytes,
        log_tail: &log_tail,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn report_contains_platform_and_redacted_log_tail() {
        let report = format_report(&DiagnosticsInput {
            version: "0.6.3",
            os: "linux",
            arch: "x86_64",
            language: "ar",
            app_data_dir: "/tmp/app-data",
            host_installed: true,
            bridge_clients: 2,
            log_path: "/tmp/app-data/logs/zylra.log",
            log_bytes: 12,
            log_tail: "2026-01-01T00:00:00Z INFO  started\n",
        });
        assert!(report.contains("version: 0.6.3"));
        assert!(report.contains("platform: linux x86_64"));
        assert!(report.contains("native_host: installed"));
        assert!(report.contains("bridge_clients: 2"));
        assert!(report.contains("started"));
        assert!(report.contains("12 bytes"));
    }

    #[test]
    fn empty_log_tail_is_marked_empty() {
        let report = format_report(&DiagnosticsInput {
            version: "0.6.3",
            os: "windows",
            arch: "x86_64",
            language: "en",
            app_data_dir: "C:\\Users\\Test\\AppData\\Roaming\\app.zylra.desktop",
            host_installed: false,
            bridge_clients: 0,
            log_path: "",
            log_bytes: 0,
            log_tail: "",
        });
        assert!(report.contains("--- recent log ---\n(empty)"));
        assert!(report.contains("native_host: missing"));
    }
}
