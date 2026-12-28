//! Argument parsing and URL / links-file detection.
//!
//! Classic invocations (`add`, `list`, `status`, ...) keep the exact
//! behaviour, error texts and exit codes of the original single-file CLI.
//! On top of that:
//!
//! - `zy URL...` / `zy -b URL...` — the first positional is not a known
//!   subcommand but starts with `http://`/`https://` (any case): URL mode.
//! - `zy -f links.txt [-b]` — one URL per line from a file.
//! - `zy ext [--browser NAME]` — browser-extension setup.
//! - `zy __path add|remove` — hidden Windows PATH helper (NSIS hooks).
//! - `zy` with no arguments in a terminal — interactive screen. Outside a
//!   terminal it is the classic missing-command usage error.
//! - A bare domain (`example.com/a.zip`) is a usage error suggesting
//!   `https://`; `--dir/--limit/--checksum/--checksum-algo/--engine` are
//!   accepted for `add`, URL mode and `-f` mode.

use std::io::IsTerminal;
use std::path::PathBuf;

use serde_json::{Map, Value};

use crate::error::{usage, CliError};

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GlobalOpts {
    pub json: bool,
    pub port: Option<u16>,
    pub app_data: Option<PathBuf>,
    pub launch: bool,
    pub help: bool,
    pub version: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AddArgs {
    pub urls: Vec<String>,
    pub dir: Option<String>,
    pub limit: Option<String>,
    pub checksum: Option<String>,
    pub checksum_algo: Option<String>,
    pub engine: Option<String>,
}

impl AddArgs {
    pub fn options_map(&self) -> Map<String, Value> {
        let mut options = Map::new();
        if let Some(dir) = &self.dir {
            options.insert("downloadDir".to_string(), Value::String(dir.clone()));
        }
        if let Some(limit) = &self.limit {
            options.insert("rateLimit".to_string(), Value::String(limit.clone()));
        }
        if let Some(checksum) = &self.checksum {
            options.insert(
                "expectedChecksum".to_string(),
                Value::String(checksum.clone()),
            );
        }
        if let Some(algo) = &self.checksum_algo {
            options.insert("checksumAlgorithm".to_string(), Value::String(algo.clone()));
        }
        if let Some(engine) = &self.engine {
            options.insert("engine".to_string(), Value::String(engine.clone()));
        }
        options
    }

    pub fn params(&self) -> Value {
        let mut params = Map::new();
        params.insert(
            "urls".to_string(),
            Value::Array(self.urls.iter().cloned().map(Value::String).collect()),
        );
        params.insert("options".to_string(), Value::Object(self.options_map()));
        Value::Object(params)
    }

    /// Same as `params()` but for exactly one URL (used by the follower so
    /// every URL gets its own `add` call and its own `batchId`).
    pub fn params_for_url(&self, url: &str) -> Value {
        let mut params = Map::new();
        params.insert(
            "urls".to_string(),
            Value::Array(vec![Value::String(url.to_string())]),
        );
        params.insert("options".to_string(), Value::Object(self.options_map()));
        Value::Object(params)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    Help,
    LocalVersion,
    Add(AddArgs),
    List,
    Status {
        id: i64,
    },
    Pause {
        id: i64,
    },
    Resume {
        id: i64,
    },
    Retry {
        id: i64,
    },
    Remove {
        id: i64,
    },
    Version,
    /// `zy URL [URL...]` - start app if needed, add each URL, follow progress.
    Url(AddArgs),
    /// `zy -b URL [URL...]` - start app if needed, same output/exit as `add`.
    UrlBatch(AddArgs),
    /// `zy -f links.txt [-b]` - parse a links file and follow progress.
    File {
        path: String,
        batch: bool,
        add: AddArgs,
    },
    /// `zy` in a terminal.
    Interactive,
    /// `zy ext [--browser NAME]`.
    Ext {
        browser: Option<String>,
    },
    /// Hidden Windows PATH helper: `__path add` / `__path remove`.
    Path {
        remove: bool,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Parsed {
    pub global: GlobalOpts,
    pub command: Command,
}

/// One entry from a links file. Line numbers are 1-based.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LinkEntry {
    Url { line: usize, url: String },
    Bad { line: usize, text: String },
}

fn take_value(
    args: &[String],
    index: &mut usize,
    name: &str,
    inline: Option<String>,
) -> Result<String, CliError> {
    if let Some(value) = inline {
        return Ok(value);
    }
    if *index + 1 >= args.len() {
        return Err(usage(format!("missing value for `{name}`")));
    }
    *index += 1;
    Ok(args[*index].clone())
}

fn reject_inline(name: &str, inline: &Option<String>) -> Result<(), CliError> {
    if inline.is_some() {
        return Err(usage(format!("option `{name}` does not take a value")));
    }
    Ok(())
}

fn require_non_empty(name: &str, value: String) -> Result<String, CliError> {
    if value.is_empty() {
        return Err(usage(format!("option `{name}` requires a non-empty value")));
    }
    Ok(value)
}

fn validate_checksum_algo(value: String) -> Result<String, CliError> {
    match value.as_str() {
        "auto" | "sha256" | "sha1" | "md5" => Ok(value),
        _ => Err(usage(format!(
            "invalid --checksum-algo `{value}` (expected auto, sha256, sha1, or md5)"
        ))),
    }
}

fn validate_engine(value: String) -> Result<String, CliError> {
    match value.as_str() {
        "auto" | "idm" | "ytdlp" => Ok(value),
        _ => Err(usage(format!(
            "invalid --engine `{value}` (expected auto, idm, or ytdlp)"
        ))),
    }
}

fn parse_id(raw: &str) -> Result<i64, CliError> {
    let id: i64 = raw
        .parse()
        .map_err(|_| usage(format!("invalid id `{raw}` (expected a positive integer)")))?;
    if id <= 0 {
        return Err(usage(format!(
            "invalid id `{raw}` (expected a positive integer)"
        )));
    }
    Ok(id)
}

fn expect_no_positionals(command: &str, positionals: &[String]) -> Result<(), CliError> {
    if let Some(extra) = positionals.first() {
        return Err(usage(format!(
            "unexpected argument `{extra}` for `{command}`"
        )));
    }
    Ok(())
}

fn parse_single_id(command: &str, positionals: &[String]) -> Result<i64, CliError> {
    match positionals {
        [only] => parse_id(only),
        [] => Err(usage(format!("`{command}` requires an id"))),
        [_, extra, ..] => Err(usage(format!(
            "unexpected argument `{extra}` for `{command}`"
        ))),
    }
}

const KNOWN_SUBCOMMANDS: [&str; 10] = [
    "add", "list", "status", "pause", "resume", "retry", "remove", "version", "ext", "__path",
];

pub fn parse_args(args: &[String]) -> Result<Parsed, CliError> {
    // Bare `zy` in a terminal opens the interactive screen; anywhere else it
    // is the classic missing-command usage error.
    if args.is_empty() && std::io::stdin().is_terminal() && std::io::stdout().is_terminal() {
        return Ok(Parsed {
            global: GlobalOpts::default(),
            command: Command::Interactive,
        });
    }

    let mut global = GlobalOpts::default();
    let mut command_name: Option<String> = None;
    let mut positionals: Vec<String> = Vec::new();
    let mut add = AddArgs::default();
    let mut batch = false;
    let mut file_path: Option<String> = None;
    let mut browser: Option<String> = None;
    let mut end_of_options = false;
    let mut index = 0;

    while index < args.len() {
        let arg = &args[index];
        if !end_of_options && arg == "--" {
            end_of_options = true;
            index += 1;
            continue;
        }
        if !end_of_options && arg.starts_with('-') && arg.len() > 1 {
            let (name, inline) = match arg.split_once('=') {
                Some((name, value)) => (name, Some(value.to_string())),
                None => (arg.as_str(), None),
            };
            match name {
                "--json" => {
                    reject_inline(name, &inline)?;
                    global.json = true;
                }
                "--launch" => {
                    reject_inline(name, &inline)?;
                    global.launch = true;
                }
                "--help" | "-h" => {
                    reject_inline(name, &inline)?;
                    global.help = true;
                }
                "--version" | "-V" => {
                    reject_inline(name, &inline)?;
                    global.version = true;
                }
                "-b" => {
                    reject_inline(name, &inline)?;
                    batch = true;
                }
                "-f" => {
                    let value = take_value(args, &mut index, name, inline)?;
                    file_path = Some(require_non_empty("-f", value)?);
                }
                "--browser" => {
                    let value = take_value(args, &mut index, name, inline)?;
                    browser = Some(require_non_empty(name, value)?);
                }
                "--port" => {
                    let value = take_value(args, &mut index, name, inline)?;
                    let port: u16 = value
                        .parse()
                        .map_err(|_| usage(format!("invalid port `{value}` (expected 1-65535)")))?;
                    if port == 0 {
                        return Err(usage(format!("invalid port `{value}` (expected 1-65535)")));
                    }
                    global.port = Some(port);
                }
                "--app-data" => {
                    let value = take_value(args, &mut index, name, inline)?;
                    let value = require_non_empty(name, value)?;
                    global.app_data = Some(PathBuf::from(value));
                }
                "--dir" => {
                    let value = take_value(args, &mut index, name, inline)?;
                    add.dir = Some(require_non_empty(name, value)?);
                }
                "--limit" => {
                    let value = take_value(args, &mut index, name, inline)?;
                    add.limit = Some(require_non_empty(name, value)?);
                }
                "--checksum" => {
                    let value = take_value(args, &mut index, name, inline)?;
                    add.checksum = Some(require_non_empty(name, value)?);
                }
                "--checksum-algo" => {
                    let value = take_value(args, &mut index, name, inline)?;
                    add.checksum_algo = Some(validate_checksum_algo(value)?);
                }
                "--engine" => {
                    let value = take_value(args, &mut index, name, inline)?;
                    add.engine = Some(validate_engine(value)?);
                }
                _ => return Err(usage(format!("unknown option `{name}`"))),
            }
        } else if command_name.is_none() {
            command_name = Some(arg.clone());
        } else {
            positionals.push(arg.clone());
        }
        index += 1;
    }

    if global.help {
        return Ok(Parsed {
            global,
            command: Command::Help,
        });
    }
    if global.version {
        return Ok(Parsed {
            global,
            command: Command::LocalVersion,
        });
    }

    let has_add_options = add.dir.is_some()
        || add.limit.is_some()
        || add.checksum.is_some()
        || add.checksum_algo.is_some()
        || add.engine.is_some();

    // `--browser` is only meaningful for `ext`.
    if browser.is_some() && command_name.as_deref() != Some("ext") {
        return Err(usage(
            "option `--browser` is only valid for `ext` (for example `zylra-cli ext --browser Chrome`)",
        ));
    }

    // `-f <file>`: no subcommand and no URL positionals may accompany it.
    if let Some(path) = file_path {
        if let Some(first) = &command_name {
            return Err(usage(format!(
                "option `-f` cannot be combined with `{first}` (pass either a links file or URLs, not both)"
            )));
        }
        return Ok(Parsed {
            global,
            command: Command::File {
                path,
                batch,
                add: AddArgs {
                    urls: Vec::new(),
                    ..add
                },
            },
        });
    }

    let Some(command_name) = command_name else {
        if batch {
            return Err(usage(
                "`-b` requires at least one URL, or a links file with `-f`",
            ));
        }
        return Err(usage("missing command (try `zylra-cli --help`)"));
    };

    // Hidden PATH helper: no other options are accepted with it.
    if command_name == "__path" {
        let has_other_options = global.json
            || global.launch
            || global.port.is_some()
            || global.app_data.is_some()
            || has_add_options
            || batch;
        if has_other_options {
            return Err(usage("`__path` does not take any options"));
        }
        let remove = match positionals.as_slice() {
            [only] if only == "add" => false,
            [only] if only == "remove" => true,
            [] => {
                return Err(usage(
                    "`__path` requires `add` or `remove` (for example `zylra-cli __path add`)",
                ))
            }
            [first, extra, ..] if first == "add" || first == "remove" => {
                return Err(usage(format!("unexpected argument `{extra}` for `__path`")))
            }
            [only, ..] => {
                return Err(usage(format!(
                    "unknown `__path` argument `{only}` (expected `add` or `remove`)"
                )))
            }
        };
        return Ok(Parsed {
            global,
            command: Command::Path { remove },
        });
    }

    let is_known = KNOWN_SUBCOMMANDS.contains(&command_name.as_str());

    if !is_known {
        // No recognised subcommand: URL mode, a bare-domain suggestion, or
        // the classic unknown-command error.
        if is_http_url(&command_name) {
            let mut urls = vec![command_name];
            urls.extend(positionals);
            let add = AddArgs { urls, ..add };
            let command = if batch {
                Command::UrlBatch(add)
            } else {
                Command::Url(add)
            };
            return Ok(Parsed { global, command });
        }
        if batch {
            // `-b` without URLs (and without `-f`, handled above).
            return Err(usage(
                "`-b` requires at least one URL, or a links file with `-f`",
            ));
        }
        if looks_like_bare_domain(&command_name) {
            return Err(usage(format!(
                "not a URL: {command_name} (did you mean https://{command_name}?)"
            )));
        }
        return Err(usage(format!("unknown command `{command_name}`")));
    }

    // From here on the name is a known subcommand.
    if batch {
        return Err(usage(
            "`-b` is only valid with URLs or with `-f` (for example `zylra-cli -b https://example.com/file.zip`)",
        ));
    }

    if command_name != "add" && has_add_options {
        return Err(usage(format!(
            "add options (--dir, --limit, --checksum, --checksum-algo, --engine) are only valid for `add`, not `{command_name}`"
        )));
    }

    let command = match command_name.as_str() {
        "add" => {
            if positionals.is_empty() {
                return Err(usage("`add` requires at least one URL"));
            }
            let urls = std::mem::take(&mut positionals);
            Command::Add(AddArgs { urls, ..add })
        }
        "list" => {
            expect_no_positionals("list", &positionals)?;
            Command::List
        }
        "status" => Command::Status {
            id: parse_single_id("status", &positionals)?,
        },
        "pause" => Command::Pause {
            id: parse_single_id("pause", &positionals)?,
        },
        "resume" => Command::Resume {
            id: parse_single_id("resume", &positionals)?,
        },
        "retry" => Command::Retry {
            id: parse_single_id("retry", &positionals)?,
        },
        "remove" => Command::Remove {
            id: parse_single_id("remove", &positionals)?,
        },
        "version" => {
            expect_no_positionals("version", &positionals)?;
            Command::Version
        }
        "ext" => {
            expect_no_positionals("ext", &positionals)?;
            Command::Ext { browser }
        }
        _ => return Err(usage(format!("unknown command `{command_name}`"))),
    };

    Ok(Parsed { global, command })
}

/// True when `text` starts with `http://` or `https://` (ASCII
/// case-insensitive).
pub fn is_http_url(text: &str) -> bool {
    match text.get(..8) {
        Some(prefix) if prefix.eq_ignore_ascii_case("https://") => true,
        _ => match text.get(..7) {
            Some(prefix) => prefix.eq_ignore_ascii_case("http://"),
            None => false,
        },
    }
}

/// True for a bare domain/path with no scheme, e.g. `example.com/a.zip`:
/// the part before the first `/` contains a `.` and there is no `://`.
fn looks_like_bare_domain(text: &str) -> bool {
    if text.contains("://") || text.contains(char::is_whitespace) {
        return false;
    }
    let head = text.split('/').next().unwrap_or("");
    !head.is_empty()
        && !head.starts_with('.')
        && head.contains('.')
        && head.chars().any(|ch| ch.is_ascii_alphanumeric())
}

/// Splits a links file into URLs and bad lines. Blank lines and `#` comments
/// are skipped; every other line must be a whitespace-free http/https URL
/// with a host and without embedded credentials, otherwise it is reported
/// as a bad line with its 1-based line number.
pub fn parse_links_file(content: &str) -> Vec<LinkEntry> {
    let mut entries = Vec::new();
    for (index, raw_line) in content.lines().enumerate() {
        let line_number = index + 1;
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if is_valid_links_url(line) {
            entries.push(LinkEntry::Url {
                line: line_number,
                url: line.to_string(),
            });
        } else {
            entries.push(LinkEntry::Bad {
                line: line_number,
                text: line.to_string(),
            });
        }
    }
    entries
}

fn is_valid_links_url(text: &str) -> bool {
    if !is_http_url(text) || text.chars().any(char::is_whitespace) {
        return false;
    }
    let Ok(parsed) = url::Url::parse(text) else {
        return false;
    };
    if parsed.scheme() != "http" && parsed.scheme() != "https" {
        return false;
    }
    match parsed.host_str() {
        Some(host) if !host.is_empty() => {}
        _ => return false,
    }
    // Embedded credentials are never accepted.
    parsed.username().is_empty() && parsed.password().is_none()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn v(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    fn parse(list: &[&str]) -> Parsed {
        parse_args(&v(list)).expect("expected arguments to parse")
    }

    fn parse_err(list: &[&str]) -> CliError {
        parse_args(&v(list)).expect_err("expected argument error")
    }

    #[test]
    fn legacy_global_flags_before_and_after_subcommand() {
        let parsed = parse(&[
            "--json",
            "--port",
            "5555",
            "list",
            "--app-data=/tmp/zylra-data",
            "--launch",
        ]);
        assert!(parsed.global.json);
        assert_eq!(parsed.global.port, Some(5555));
        assert_eq!(
            parsed.global.app_data,
            Some(PathBuf::from("/tmp/zylra-data"))
        );
        assert!(parsed.global.launch);
        assert_eq!(parsed.command, Command::List);

        let parsed = parse(&["--app-data", "/x", "add", "https://example.com/a", "--json"]);
        assert!(parsed.global.json);
        assert_eq!(parsed.global.app_data, Some(PathBuf::from("/x")));
        match parsed.command {
            Command::Add(add) => assert_eq!(add.urls, vec!["https://example.com/a"]),
            other => panic!("unexpected command {other:?}"),
        }
    }

    #[test]
    fn legacy_add_equals_and_separate_values_and_params() {
        let parsed = parse(&[
            "add",
            "https://example.com/a",
            "https://example.com/b",
            "--dir=/tmp/dl",
            "--limit=1M",
            "--checksum",
            "abc123",
            "--checksum-algo=sha256",
            "--engine=idm",
        ]);
        let Command::Add(add) = parsed.command else {
            panic!("expected add");
        };
        assert_eq!(
            add.params(),
            json!({
                "urls": ["https://example.com/a", "https://example.com/b"],
                "options": {
                    "downloadDir": "/tmp/dl",
                    "rateLimit": "1M",
                    "expectedChecksum": "abc123",
                    "checksumAlgorithm": "sha256",
                    "engine": "idm"
                }
            })
        );
        assert_eq!(
            add.params_for_url("https://one.example/x"),
            json!({
                "urls": ["https://one.example/x"],
                "options": {
                    "downloadDir": "/tmp/dl",
                    "rateLimit": "1M",
                    "expectedChecksum": "abc123",
                    "checksumAlgorithm": "sha256",
                    "engine": "idm"
                }
            })
        );

        let parsed = parse(&["add", "https://example.com/file"]);
        let Command::Add(add) = parsed.command else {
            panic!("expected add");
        };
        assert_eq!(
            add.params(),
            json!({ "urls": ["https://example.com/file"], "options": {} })
        );
    }

    #[test]
    fn legacy_rejections_still_apply() {
        for case in [
            vec!["--port"],
            vec!["--app-data"],
            vec!["--dir"],
            vec!["add", "https://example.com/a", "--dir"],
            vec!["add", "https://example.com/a", "--engine"],
            vec!["--port", "0", "list"],
            vec!["--port", "65536", "list"],
            vec!["--port", "abc", "list"],
            vec!["status", "abc"],
            vec!["status", "0"],
            vec!["status", "-3"],
            vec!["resume"],
            vec!["retry", "1", "2"],
            vec!["add"],
            vec!["list", "extra"],
            vec!["list", "--bogus"],
            vec!["--json=yes", "list"],
            vec!["add", "https://example.com/a", "--checksum-algo", "SHA256"],
            vec!["add", "https://example.com/a", "--checksum-algo", "sha512"],
            vec!["add", "https://example.com/a", "--engine", "curl"],
            vec!["add", "https://example.com/a", "--engine", "AUTO"],
        ] {
            let error = parse_err(&case);
            assert!(matches!(error, CliError::Usage(_)), "case {case:?}");
            assert_eq!(error.exit_code(), 2, "case {case:?}");
            assert!(error
                .display_message()
                .starts_with("cli.invalid_argument: "));
        }

        assert!(matches!(parse_err(&["bogus"]), CliError::Usage(_)));
        assert!(parse_err(&["bogus"])
            .display_message()
            .contains("unknown command `bogus`"));

        // Missing command with only global flags is still the legacy error.
        let error = parse_err(&["--json"]);
        assert!(error.display_message().contains("missing command"));

        // Empty args outside a terminal (the test harness pipes stdout)
        // is the legacy missing-command error.
        let error = parse_args(&[]).expect_err("empty args");
        assert!(matches!(error, CliError::Usage(_)));
        assert!(error.display_message().contains("missing command"));
    }

    #[test]
    fn legacy_subcommand_shapes() {
        assert_eq!(parse(&["status", "42"]).command, Command::Status { id: 42 });
        assert_eq!(parse(&["pause", "1"]).command, Command::Pause { id: 1 });
        assert_eq!(parse(&["resume", "2"]).command, Command::Resume { id: 2 });
        assert_eq!(parse(&["retry", "3"]).command, Command::Retry { id: 3 });
        assert_eq!(parse(&["remove", "4"]).command, Command::Remove { id: 4 });
        assert_eq!(parse(&["version"]).command, Command::Version);
        assert_eq!(parse(&["--version"]).command, Command::LocalVersion);
        assert_eq!(parse(&["-V"]).command, Command::LocalVersion);
        assert_eq!(parse(&["--help"]).command, Command::Help);
        assert_eq!(parse(&["-h"]).command, Command::Help);
        assert_eq!(parse(&["list", "--help"]).command, Command::Help);

        // `--dir` on `list` keeps the legacy error text.
        let error = parse_err(&["list", "--dir", "/tmp"]);
        assert!(error.display_message().contains(
            "add options (--dir, --limit, --checksum, --checksum-algo, --engine) \
             are only valid for `add`, not `list`"
        ));

        let parsed = parse(&["add", "--", "--not-an-option"]);
        let Command::Add(add) = parsed.command else {
            panic!("expected add");
        };
        assert_eq!(add.urls, vec!["--not-an-option"]);
    }

    #[test]
    fn url_detection() {
        assert!(is_http_url("http://example.com/a"));
        assert!(is_http_url("https://example.com/a"));
        assert!(is_http_url("HTTP://example.com/a"));
        assert!(is_http_url("HtTpS://example.com/a"));
        assert!(!is_http_url("http:/example.com"));
        assert!(!is_http_url("https:/example.com"));
        assert!(!is_http_url("ftp://example.com/a"));
        assert!(!is_http_url(" http://example.com"));
        assert!(!is_http_url(""));
        assert!(!is_http_url("example.com/a.zip"));
        assert!(!is_http_url("écriture://x"));
    }

    #[test]
    fn url_mode_and_batch_mode() {
        let parsed = parse(&["https://example.com/a.zip"]);
        match parsed.command {
            Command::Url(add) => assert_eq!(add.urls, vec!["https://example.com/a.zip"]),
            other => panic!("unexpected {other:?}"),
        }
        assert!(!parsed.global.json);

        let parsed = parse(&[
            "HTTPS://EXAMPLE.COM/A.ZIP",
            "http://e.com/b",
            "--dir",
            "/dl",
            "--limit",
            "2M",
            "--json",
        ]);
        assert!(parsed.global.json);
        match parsed.command {
            Command::Url(add) => {
                assert_eq!(add.urls.len(), 2);
                assert_eq!(add.dir.as_deref(), Some("/dl"));
                assert_eq!(add.limit.as_deref(), Some("2M"));
            }
            other => panic!("unexpected {other:?}"),
        }

        let parsed = parse(&["-b", "https://example.com/a.zip", "https://e.com/b"]);
        match parsed.command {
            Command::UrlBatch(add) => assert_eq!(add.urls.len(), 2),
            other => panic!("unexpected {other:?}"),
        }

        // -b after the URLs works too (options may follow positionals).
        let parsed = parse(&["https://example.com/a.zip", "-b"]);
        assert!(matches!(parsed.command, Command::UrlBatch(_)));

        // `-b` alone is a usage error.
        let error = parse_err(&["-b"]);
        assert!(matches!(error, CliError::Usage(_)));
        assert!(error.display_message().contains("-b"));

        // `-b` with a classic subcommand is a usage error.
        assert!(matches!(parse_err(&["-b", "list"]), CliError::Usage(_)));
        assert!(matches!(
            parse_err(&["add", "-b", "https://e.com/a"]),
            CliError::Usage(_)
        ));
    }

    #[test]
    fn bare_domain_suggests_https() {
        let error = parse_err(&["example.com/a.zip"]);
        assert!(matches!(error, CliError::Usage(_)));
        assert_eq!(error.exit_code(), 2);
        assert!(
            error
                .display_message()
                .contains("not a URL: example.com/a.zip (did you mean https://example.com/a.zip?)"),
            "{}",
            error.display_message()
        );

        let error = parse_err(&["www.example.com/file.iso"]);
        assert!(error
            .display_message()
            .contains("did you mean https://www.example.com/file.iso?"));

        // Unknown commands without a dot keep the legacy error.
        assert!(parse_err(&["bogus"])
            .display_message()
            .contains("unknown command `bogus`"));
        assert!(parse_err(&["localhost/file"])
            .display_message()
            .contains("unknown command `localhost/file`"));
    }

    #[test]
    fn file_mode_parsing() {
        let parsed = parse(&["-f", "links.txt"]);
        match parsed.command {
            Command::File { path, batch, add } => {
                assert_eq!(path, "links.txt");
                assert!(!batch);
                assert!(add.urls.is_empty());
            }
            other => panic!("unexpected {other:?}"),
        }

        let parsed = parse(&[
            "-b",
            "-f",
            "links.txt",
            "--dir",
            "/dl",
            "--checksum-algo",
            "md5",
            "--engine",
            "ytdlp",
        ]);
        match parsed.command {
            Command::File { path, batch, add } => {
                assert_eq!(path, "links.txt");
                assert!(batch);
                assert_eq!(add.dir.as_deref(), Some("/dl"));
                assert_eq!(add.checksum_algo.as_deref(), Some("md5"));
                assert_eq!(add.engine.as_deref(), Some("ytdlp"));
            }
            other => panic!("unexpected {other:?}"),
        }

        let parsed = parse(&["-f=links.txt", "--json"]);
        assert!(parsed.global.json);
        assert!(matches!(parsed.command, Command::File { .. }));

        // Missing path, URL/file conflict, -f with a subcommand.
        assert!(matches!(parse_err(&["-f"]), CliError::Usage(_)));
        let error = parse_err(&["https://example.com/a.zip", "-f", "links.txt"]);
        assert!(matches!(error, CliError::Usage(_)));
        assert!(
            error.display_message().contains("-f"),
            "{}",
            error.display_message()
        );
        assert!(matches!(
            parse_err(&["list", "-f", "links.txt"]),
            CliError::Usage(_)
        ));
    }

    #[test]
    fn ext_and_path_commands() {
        assert_eq!(parse(&["ext"]).command, Command::Ext { browser: None });
        assert_eq!(
            parse(&["ext", "--browser", "Chrome"]).command,
            Command::Ext {
                browser: Some("Chrome".to_string())
            }
        );
        assert_eq!(
            parse(&["--browser=Brave", "ext"]).command,
            Command::Ext {
                browser: Some("Brave".to_string())
            }
        );
        assert!(matches!(parse_err(&["ext", "chrome"]), CliError::Usage(_)));
        let error = parse_err(&["list", "--browser", "Chrome"]);
        assert!(error.display_message().contains("--browser"));
        assert!(matches!(
            parse_err(&["https://e.com/a", "--browser", "Chrome"]),
            CliError::Usage(_)
        ));
        assert!(matches!(
            parse_err(&["ext", "--browser"]),
            CliError::Usage(_)
        ));

        assert_eq!(
            parse(&["__path", "add"]).command,
            Command::Path { remove: false }
        );
        assert_eq!(
            parse(&["__path", "remove"]).command,
            Command::Path { remove: true }
        );
        assert!(matches!(parse_err(&["__path"]), CliError::Usage(_)));
        assert!(matches!(
            parse_err(&["__path", "bogus"]),
            CliError::Usage(_)
        ));
        assert!(matches!(
            parse_err(&["__path", "add", "extra"]),
            CliError::Usage(_)
        ));
        assert!(matches!(
            parse_err(&["__path", "add", "--json"]),
            CliError::Usage(_)
        ));
    }

    #[test]
    fn links_file_parsing() {
        let content = "# heading\r\n\r\nhttps://example.com/a.zip\r\n  https://e.com/b.iso  \n\
                       # another comment\nnot-a-url\nhttps://user:pass@e.com/c\n\
                       http://e.com/d e\nftp://e.com/f\nexample.com/g.zip\nHTTP://EXAMPLE.COM/H\n";
        let entries = parse_links_file(content);
        assert_eq!(
            entries,
            vec![
                LinkEntry::Url {
                    line: 3,
                    url: "https://example.com/a.zip".to_string()
                },
                LinkEntry::Url {
                    line: 4,
                    url: "https://e.com/b.iso".to_string()
                },
                LinkEntry::Bad {
                    line: 6,
                    text: "not-a-url".to_string()
                },
                LinkEntry::Bad {
                    line: 7,
                    text: "https://user:pass@e.com/c".to_string()
                },
                LinkEntry::Bad {
                    line: 8,
                    text: "http://e.com/d e".to_string()
                },
                LinkEntry::Bad {
                    line: 9,
                    text: "ftp://e.com/f".to_string()
                },
                LinkEntry::Bad {
                    line: 10,
                    text: "example.com/g.zip".to_string()
                },
                LinkEntry::Url {
                    line: 11,
                    url: "HTTP://EXAMPLE.COM/H".to_string()
                },
            ]
        );

        assert!(parse_links_file("").is_empty());
        assert!(parse_links_file("\n\n# only comments\n   \n").is_empty());
        // CRLF line endings do not leak `\r` into URLs.
        let entries = parse_links_file("https://e.com/a\r\nhttps://e.com/b\r\n");
        assert_eq!(entries.len(), 2);
        for entry in &entries {
            if let LinkEntry::Url { url, .. } = entry {
                assert!(!url.contains('\r'));
            }
        }
        // Username-only credentials are also bad.
        let entries = parse_links_file("https://user@e.com/a\n");
        assert!(matches!(entries[0], LinkEntry::Bad { line: 1, .. }));
    }
}
