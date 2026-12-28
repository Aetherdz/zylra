//! Command dispatch shared by `main` and the unit tests.
//!
//! Classic commands keep the original single-file CLI behaviour exactly
//! (`--launch` required to auto-start, human/JSON output, exit codes).
//! The new modes auto-start the app hidden:
//!
//! - `zy URL...` follows progress (`--json` behaves exactly like `add --json`)
//! - `zy -b URL...` is `add` output/exit with auto-start
//! - `zy -f links.txt [-b]` defers to `follow::run_file`
//! - `zy` in a terminal opens the interactive screen
//! - `zy ext [--browser NAME]` defers to `ext::run`
//! - `zy __path add|remove` defers to `pathcmd::run`

use std::io::Write;

use serde_json::{json, Value};

use crate::args::{parse_args, Command, GlobalOpts, Parsed};
use crate::error::{transport, CliError, EXIT_OK};
use crate::output::{
    print_add_human, print_list_human, print_status_human, report_error, write_json,
};
use crate::rpc::{call_auto, call_rpc};

const HELP: &str = "\
zylra-cli - command-line client for Zylra

Usage:
  zylra-cli [GLOBAL OPTIONS] <COMMAND> [OPTIONS]
  zylra-cli [GLOBAL OPTIONS] <url>...        Add and follow downloads
  zylra-cli [GLOBAL OPTIONS] -b <url>...     Add without following
  zylra-cli [GLOBAL OPTIONS] -f <file> [-b]  Add URLs from a links file

Commands:
  add <url>...        Queue one or more URLs
  list                List downloads
  status <id>         Show one download
  pause <id>          Pause a download
  resume <id>         Resume a download
  retry <id>          Retry a download
  remove <id>         Remove a download from the queue
  version             Print the running app's version
  ext [--browser NAME]
                      Show or set up the browser extension

Running `zylra-cli` with no arguments in a terminal opens the interactive
screen. `zylra-cli <url>` starts Zylra if needed and shows progress until
the download finishes; `-f <file>` reads one URL per line (blank lines and
`#` comments are skipped).

Add options (valid for `add`, URL mode and `-f` mode):
  --dir <path>                  Download directory
  --limit <rate>                Rate limit (for example 500K or 2M)
  --checksum <hex>              Expected checksum
  --checksum-algo <algorithm>   auto, sha256, sha1, or md5
  --engine <engine>             auto, idm, or ytdlp

Global options:
  --json              Print machine-readable JSON
  --port <u16>        Override the bridge port (token is still read from app data)
  --app-data <dir>    Override the Zylra app data directory
  --launch            Start Zylra if the bridge is not reachable
  -b                  Batch: add without following progress
  -h, --help          Show this help
  -V, --version       Show the zylra-cli version

Exit codes:
  0 success, 1 a download failed, was canceled or removed, or was invalid,
  2 usage error, 3 app not running, 4 RPC error, 5 transport error

Multiple queues are permanently excluded from Zylra.
";

pub fn run_with<W: Write, E: Write>(args: &[String], out: &mut W, err: &mut E) -> i32 {
    let json_hint = args.iter().any(|arg| arg == "--json");
    let parsed = match parse_args(args) {
        Ok(parsed) => parsed,
        Err(error) => {
            report_error(err, &error, json_hint);
            return error.exit_code();
        }
    };

    match &parsed.command {
        Command::Help => {
            if let Err(error) = write!(out, "{HELP}") {
                let error = transport(format!("cannot write output: {error}"));
                report_error(err, &error, false);
                return error.exit_code();
            }
            return EXIT_OK;
        }
        Command::LocalVersion => {
            if let Err(error) = writeln!(out, "zylra-cli {}", env!("CARGO_PKG_VERSION")) {
                let error = transport(format!("cannot write output: {error}"));
                report_error(err, &error, false);
                return error.exit_code();
            }
            return EXIT_OK;
        }
        Command::Interactive => {
            // `parse_args` only returns this for bare `zy` when both stdin
            // and stdout are terminals.
            return crate::interactive::run(&parsed.global);
        }
        Command::Ext { browser } => {
            return crate::ext::run(&parsed.global, browser.as_deref(), out, err);
        }
        Command::Path { remove } => {
            return crate::pathcmd::run(*remove);
        }
        Command::Url(add) => {
            // `--json` in URL mode behaves exactly like `add --json`, just
            // with auto-start instead of requiring `--launch`.
            if parsed.global.json {
                return run_add_with(&parsed.global, add.params(), true, out, err);
            }
            return match crate::follow::run_urls(&parsed.global, add, out, err) {
                Ok(code) => code,
                Err(error) => {
                    report_error(err, &error, parsed.global.json);
                    error.exit_code()
                }
            };
        }
        Command::UrlBatch(add) => {
            return run_add_with(&parsed.global, add.params(), parsed.global.json, out, err);
        }
        Command::File { path, batch, add } => {
            return match crate::follow::run_file(&parsed.global, path, *batch, add, out, err) {
                Ok(code) => code,
                Err(error) => {
                    report_error(err, &error, parsed.global.json);
                    error.exit_code()
                }
            };
        }
        Command::Add(_)
        | Command::List
        | Command::Status { .. }
        | Command::Pause { .. }
        | Command::Resume { .. }
        | Command::Retry { .. }
        | Command::Remove { .. }
        | Command::Version => {}
    }

    match execute_classic(&parsed) {
        Ok(result) => match print_classic_success(&parsed, &result, out) {
            Ok(()) => EXIT_OK,
            Err(error) => {
                report_error(err, &error, parsed.global.json);
                error.exit_code()
            }
        },
        Err(error) => {
            report_error(err, &error, parsed.global.json);
            error.exit_code()
        }
    }
}

/// Auto-starting `add` shared by URL `--json` mode and `-b` batch mode:
/// identical output and exit code to the classic `add`, except the app is
/// started hidden when needed instead of requiring `--launch`.
fn run_add_with<W: Write, E: Write>(
    global: &GlobalOpts,
    params: Value,
    json: bool,
    out: &mut W,
    err: &mut E,
) -> i32 {
    match call_auto(global, "add", params) {
        Ok(result) => {
            let printed = if json {
                write_json(out, &result)
            } else {
                print_add_human(out, &result)
                    .map_err(|error| transport(format!("cannot write output: {error}")))
            };
            match printed {
                Ok(()) => EXIT_OK,
                Err(error) => {
                    report_error(err, &error, json);
                    error.exit_code()
                }
            }
        }
        Err(error) => {
            report_error(err, &error, json);
            error.exit_code()
        }
    }
}

fn execute_classic(parsed: &Parsed) -> Result<Value, CliError> {
    let global = &parsed.global;
    match &parsed.command {
        Command::Add(add) => call_rpc(global, "add", add.params()),
        Command::List => call_rpc(global, "list", json!({})),
        Command::Status { id } => call_rpc(global, "status", json!({ "id": id })),
        Command::Pause { id } => call_rpc(global, "pause", json!({ "id": id })),
        Command::Resume { id } => call_rpc(global, "resume", json!({ "id": id })),
        Command::Retry { id } => call_rpc(global, "retry", json!({ "id": id })),
        Command::Remove { id } => call_rpc(global, "remove", json!({ "id": id })),
        Command::Version => call_rpc(global, "version", json!({})),
        _ => Err(transport("unexpected command")),
    }
}

fn print_classic_success<W: Write>(
    parsed: &Parsed,
    result: &Value,
    out: &mut W,
) -> Result<(), CliError> {
    if parsed.global.json {
        if let Command::Status { .. } = parsed.command {
            let null = Value::Null;
            let value = match result.get("item") {
                Some(Value::Null) | None => &null,
                Some(item) => item,
            };
            return write_json(out, value);
        }
        return write_json(out, result);
    }

    let write_result = match &parsed.command {
        Command::Add(_) => print_add_human(out, result),
        Command::List => print_list_human(out, result),
        Command::Status { id } => print_status_human(out, *id, result),
        Command::Pause { id } => writeln!(out, "Paused download {id}"),
        Command::Resume { id } => writeln!(out, "Resumed download {id}"),
        Command::Retry { id } => writeln!(out, "Retried download {id}"),
        Command::Remove { id } => writeln!(out, "Removed download {id}"),
        Command::Version => match result.get("version").and_then(Value::as_str) {
            Some(version) => writeln!(out, "{version}"),
            None => match result.as_str() {
                Some(version) => writeln!(out, "{version}"),
                None => match serde_json::to_string(result) {
                    Ok(text) => writeln!(out, "{text}"),
                    Err(error) => Err(std::io::Error::new(std::io::ErrorKind::InvalidData, error)),
                },
            },
        },
        _ => Ok(()),
    };
    write_result.map_err(|error| transport(format!("cannot write output: {error}")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::error::CliError;
    use crate::rpc::test_support::{request_value, ScriptedServer};
    use serde_json::json;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU64, Ordering};

    fn v(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    struct TempAppData {
        path: PathBuf,
    }

    impl TempAppData {
        fn new() -> Self {
            static COUNTER: AtomicU64 = AtomicU64::new(0);
            let unique = COUNTER.fetch_add(1, Ordering::Relaxed);
            let path = std::env::temp_dir()
                .join(format!("zylra-app-test-{}-{unique}", std::process::id()));
            let _ = std::fs::remove_dir_all(&path);
            std::fs::create_dir_all(&path).expect("create temp app data dir");
            TempAppData { path }
        }
        fn write_token(&self, token: &str) {
            std::fs::write(self.path.join("bridge_token"), token).expect("write token");
        }
        fn str(&self) -> String {
            self.path.to_str().expect("utf-8 temp path").to_string()
        }
    }

    impl Drop for TempAppData {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.path);
        }
    }

    fn ok(result: Value) -> String {
        json!({ "ok": true, "result": result }).to_string()
    }

    #[test]
    fn exit_code_mapping() {
        assert_eq!(CliError::Usage("x".into()).exit_code(), 2);
        assert_eq!(CliError::NotRunning("x".into()).exit_code(), 3);
        assert_eq!(CliError::Rpc("x".into()).exit_code(), 4);
        assert_eq!(CliError::Transport("x".into()).exit_code(), 5);
        assert_eq!(crate::error::EXIT_FAILED, 1);
        assert_eq!(crate::error::EXIT_OK, 0);
    }

    #[test]
    fn help_and_local_version_exit_zero_without_network() {
        let mut out = Vec::new();
        let mut err = Vec::new();
        assert_eq!(run_with(&v(&["--help"]), &mut out, &mut err), 0);
        assert!(err.is_empty());
        let text = String::from_utf8(out).unwrap();
        assert!(text.contains("Usage:"));
        assert!(text.contains("add <url>..."));
        assert!(text.contains("--launch"));
        assert!(text.contains("<url>..."));
        assert!(text.contains("-f <file>"));
        assert!(text.contains("ext [--browser NAME]"));
        assert!(text.contains("Multiple queues are permanently excluded from Zylra."));

        let mut out = Vec::new();
        let mut err = Vec::new();
        assert_eq!(run_with(&v(&["--version"]), &mut out, &mut err), 0);
        assert_eq!(
            String::from_utf8(out).unwrap(),
            format!("zylra-cli {}\n", env!("CARGO_PKG_VERSION"))
        );

        let mut out = Vec::new();
        let mut err = Vec::new();
        assert_eq!(run_with(&v(&["list", "--help"]), &mut out, &mut err), 0);
        assert!(String::from_utf8(out).unwrap().contains("Usage:"));
    }

    #[test]
    fn usage_errors_exit_2_and_json_shape() {
        let mut out = Vec::new();
        let mut err = Vec::new();
        assert_eq!(run_with(&v(&["--json", "bogus"]), &mut out, &mut err), 2);
        assert!(out.is_empty());
        let value: Value = serde_json::from_slice(&err).expect("json stderr");
        assert_eq!(value.get("ok"), Some(&Value::Bool(false)));
        assert!(value["error"]
            .as_str()
            .unwrap()
            .starts_with("cli.invalid_argument: "));

        // Bare-domain suggestion reaches the user verbatim.
        let mut out = Vec::new();
        let mut err = Vec::new();
        assert_eq!(run_with(&v(&["example.com/a.zip"]), &mut out, &mut err), 2);
        let text = String::from_utf8(err).unwrap();
        assert!(
            text.contains("did you mean https://example.com/a.zip?"),
            "{text}"
        );

        // No args outside a terminal: legacy usage error, exit 2. (In the
        // test harness stdout is a pipe, never a terminal.)
        let mut out = Vec::new();
        let mut err = Vec::new();
        assert_eq!(run_with(&v(&[]), &mut out, &mut err), 2);
        assert!(String::from_utf8(err).unwrap().contains("missing command"));
    }

    #[test]
    fn missing_bridge_files_exit_3_without_launch() {
        let app = TempAppData::new();
        let mut out = Vec::new();
        let mut err = Vec::new();
        let code = run_with(
            &v(&["list", "--app-data", &app.str(), "--port", "9"]),
            &mut out,
            &mut err,
        );
        assert_eq!(code, 3);
        assert!(out.is_empty());
        assert!(String::from_utf8(err)
            .unwrap()
            .starts_with("cli.app_not_running: "));
    }

    #[test]
    fn classic_list_json_and_human_via_mock() {
        let app = TempAppData::new();
        app.write_token("token-abc-123");
        let result = json!({
            "items": [{"id": 7, "url": "https://example.com/file.bin",
                        "title": "Example File", "status": "downloading", "progress": 42.5}]
        });
        let body = ok(result.clone());
        let server = ScriptedServer::start(move |_| Some(body.clone()));
        let mut out = Vec::new();
        let mut err = Vec::new();
        let code = run_with(
            &v(&[
                "list",
                "--json",
                "--app-data",
                &app.str(),
                "--port",
                &server.port().to_string(),
            ]),
            &mut out,
            &mut err,
        );
        assert_eq!(code, 0, "stderr: {}", String::from_utf8_lossy(&err));
        let printed: Value = serde_json::from_slice(&out).expect("stdout json");
        assert_eq!(printed, result);
        let requests = server.requests();
        assert!(requests[0].contains("Authorization: Bearer token-abc-123\r\n"));
        assert!(requests[0].contains("\"method\":\"list\""));
    }

    #[test]
    fn classic_add_params_and_output_unchanged() {
        let app = TempAppData::new();
        app.write_token("tok");
        let summary = json!({
            "added": 1, "duplicates": 0, "invalid": 1,
            "results": [
                {"url": "https://example.com/a", "status": "added", "message": "queued", "id": 12},
                {"url": "bad://url", "status": "invalid", "message": "unsupported scheme", "id": null}
            ]
        });
        let body = ok(summary);
        let server = ScriptedServer::start(move |_| Some(body.clone()));
        let mut out = Vec::new();
        let mut err = Vec::new();
        let code = run_with(
            &v(&[
                "add",
                "https://example.com/a",
                "bad://url",
                "--dir",
                "/downloads",
                "--app-data",
                &app.str(),
                "--port",
                &server.port().to_string(),
            ]),
            &mut out,
            &mut err,
        );
        assert_eq!(code, 0, "stderr: {}", String::from_utf8_lossy(&err));
        let text = String::from_utf8(out).unwrap();
        assert!(text.contains("Added 1"));
        assert!(text.contains("added: https://example.com/a (id 12) - queued"));
        let requests = server.requests();
        let sent = request_value(&requests[0]);
        assert_eq!(sent["method"], "add");
        assert_eq!(sent["params"]["options"]["downloadDir"], "/downloads");
    }

    #[test]
    fn url_mode_follows_via_auto_connect() {
        // URL mode auto-connects: health check first (app already running),
        // then add + status like the follower. The scripted server answers
        // by method.
        let app = TempAppData::new();
        app.write_token("tok");
        let mut status_calls = 0usize;
        let server = ScriptedServer::start(move |request| {
            let value = request_value(request);
            match value["method"].as_str().unwrap_or("") {
                "health" => Some(ok(json!({ "status": "ok", "version": "0.7.0" }))),
                "add" => Some(ok(json!({
                    "added": 1, "duplicates": 0, "invalid": 0,
                    "results": [{"url": "https://e.com/u.iso", "status": "added",
                                  "message": "queued", "id": 77}]
                }))),
                "status" => {
                    status_calls += 1;
                    if status_calls == 1 {
                        Some(ok(json!({ "item": {
                            "id": 77, "url": "https://e.com/u.iso", "title": "ubuntu.iso",
                            "status": "downloading", "progress": 10, "batchId": "bb",
                            "totalBytes": 100, "downloadedBytes": 10
                        }})))
                    } else {
                        Some(ok(json!({ "item": {
                            "id": 77, "url": "https://e.com/u.iso", "title": "ubuntu.iso",
                            "status": "completed", "progress": 100, "batchId": "bb",
                            "filePath": "/dl/ubuntu.iso", "totalBytes": 100, "downloadedBytes": 100
                        }})))
                    }
                }
                _ => Some(ok(json!({}))),
            }
        });
        let mut out = Vec::new();
        let mut err = Vec::new();
        let code = run_with(
            &v(&[
                "https://e.com/u.iso",
                "--app-data",
                &app.str(),
                "--port",
                &server.port().to_string(),
            ]),
            &mut out,
            &mut err,
        );
        let text = String::from_utf8_lossy(&out).to_string();
        assert_eq!(code, 0, "out={text} err={}", String::from_utf8_lossy(&err));
        assert!(text.contains("done /dl/ubuntu.iso"), "{text}");
        let methods = server.methods();
        assert_eq!(methods[0], "health");
        assert_eq!(methods[1], "add");
    }

    #[test]
    fn url_batch_and_url_json_behave_like_add() {
        // -b mode: health (auto-connect) + one add, human output, exit 0.
        let app = TempAppData::new();
        app.write_token("tok");
        let summary = json!({
            "added": 1, "duplicates": 0, "invalid": 0,
            "results": [{"url": "https://e.com/b.zip", "status": "added",
                          "message": "queued", "id": 5}]
        });
        let body = ok(summary.clone());
        let server = ScriptedServer::start(move |request| {
            let value = request_value(request);
            match value["method"].as_str().unwrap_or("") {
                "health" => Some(ok(json!({ "status": "ok" }))),
                _ => Some(body.clone()),
            }
        });
        let mut out = Vec::new();
        let mut err = Vec::new();
        let code = run_with(
            &v(&[
                "-b",
                "https://e.com/b.zip",
                "--app-data",
                &app.str(),
                "--port",
                &server.port().to_string(),
            ]),
            &mut out,
            &mut err,
        );
        assert_eq!(code, 0, "err={}", String::from_utf8_lossy(&err));
        assert!(String::from_utf8(out).unwrap().contains("Added 1"));
        assert_eq!(
            server.methods(),
            vec!["health".to_string(), "add".to_string()]
        );

        // URL mode with --json: same one-shot add, JSON stdout, no follow.
        let body = ok(summary);
        let server = ScriptedServer::start(move |request| {
            let value = request_value(request);
            match value["method"].as_str().unwrap_or("") {
                "health" => Some(ok(json!({ "status": "ok" }))),
                _ => Some(body.clone()),
            }
        });
        let mut out = Vec::new();
        let mut err = Vec::new();
        let code = run_with(
            &v(&[
                "https://e.com/b.zip",
                "--json",
                "--app-data",
                &app.str(),
                "--port",
                &server.port().to_string(),
            ]),
            &mut out,
            &mut err,
        );
        assert_eq!(code, 0, "err={}", String::from_utf8_lossy(&err));
        let printed: Value = serde_json::from_slice(&out).expect("json stdout");
        assert_eq!(printed["added"], 1);
        assert_eq!(
            server.methods(),
            vec!["health".to_string(), "add".to_string()],
            "json URL mode must not follow progress"
        );
    }
}
