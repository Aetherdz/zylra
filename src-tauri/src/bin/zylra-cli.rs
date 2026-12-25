//! `zylra-cli` - standalone command-line client for the Zylra desktop app.
//!
//! It talks to the authenticated loopback RPC bridge (`POST /rpc`) over
//! HTTP/1.1 using only `std` and `serde_json`. The bridge token is read from
//! the app data directory and sent as `Authorization: Bearer <token>`; it is
//! never printed or included in error messages.

use std::fmt;
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::{Duration, Instant};

use serde_json::{json, Map, Value};

const APP_IDENTIFIER: &str = "app.zylra.desktop";

/// Maximum response size accepted from the bridge (headers + body).
const MAX_RESPONSE_BYTES: usize = 32 * 1024 * 1024;
/// Maximum request body the CLI will send.
const MAX_REQUEST_BODY_BYTES: usize = 1024 * 1024;

const CONNECT_TIMEOUT: Duration = Duration::from_secs(5);
const IO_TIMEOUT: Duration = Duration::from_secs(120);
const HEALTH_TIMEOUT: Duration = Duration::from_secs(2);
const LAUNCH_TIMEOUT: Duration = Duration::from_secs(20);
const LAUNCH_POLL_INTERVAL: Duration = Duration::from_millis(100);

const EXIT_OK: i32 = 0;
const EXIT_USAGE: i32 = 2;
const EXIT_NOT_RUNNING: i32 = 3;
const EXIT_RPC: i32 = 4;
const EXIT_TRANSPORT: i32 = 5;

const HELP: &str = "\
zylra-cli - command-line client for Zylra

Usage:
  zylra-cli [GLOBAL OPTIONS] <COMMAND> [OPTIONS]

Commands:
  add <url>...        Queue one or more URLs
  list                List downloads
  status <id>         Show one download
  pause <id>          Pause a download
  resume <id>         Resume a download
  retry <id>          Retry a download
  remove <id>         Remove a download from the queue
  version             Print the running app's version

Add options:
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
  -h, --help          Show this help
  -V, --version       Show the zylra-cli version

Exit codes:
  0 success, 2 usage error, 3 app not running, 4 RPC error, 5 transport error

Multiple queues are permanently excluded from Zylra.
";

// ---------------------------------------------------------------------------
// Errors
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq)]
enum CliError {
    /// Bad arguments or local validation failure (exit 2).
    Usage(String),
    /// App not running / bridge missing or unreachable (exit 3).
    NotRunning(String),
    /// Server returned an error string, passed through verbatim (exit 4).
    Rpc(String),
    /// I/O, protocol, oversized or malformed response (exit 5).
    Transport(String),
}

impl CliError {
    fn exit_code(&self) -> i32 {
        match self {
            CliError::Usage(_) => EXIT_USAGE,
            CliError::NotRunning(_) => EXIT_NOT_RUNNING,
            CliError::Rpc(_) => EXIT_RPC,
            CliError::Transport(_) => EXIT_TRANSPORT,
        }
    }

    fn display_message(&self) -> String {
        match self {
            CliError::Usage(message) => format!("cli.invalid_argument: {message}"),
            CliError::NotRunning(message) => format!("cli.app_not_running: {message}"),
            CliError::Rpc(message) => message.clone(),
            CliError::Transport(message) => format!("cli.transport_failed: {message}"),
        }
    }
}

fn usage(message: impl Into<String>) -> CliError {
    CliError::Usage(message.into())
}

fn transport(message: impl Into<String>) -> CliError {
    CliError::Transport(message.into())
}

// ---------------------------------------------------------------------------
// Arguments
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct GlobalOpts {
    json: bool,
    port: Option<u16>,
    app_data: Option<PathBuf>,
    launch: bool,
    help: bool,
    version: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct AddArgs {
    urls: Vec<String>,
    dir: Option<String>,
    limit: Option<String>,
    checksum: Option<String>,
    checksum_algo: Option<String>,
    engine: Option<String>,
}

impl AddArgs {
    fn options_map(&self) -> Map<String, Value> {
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

    fn params(&self) -> Value {
        let mut params = Map::new();
        params.insert(
            "urls".to_string(),
            Value::Array(self.urls.iter().cloned().map(Value::String).collect()),
        );
        params.insert("options".to_string(), Value::Object(self.options_map()));
        Value::Object(params)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Command {
    Help,
    LocalVersion,
    Add(AddArgs),
    List,
    Status { id: i64 },
    Pause { id: i64 },
    Resume { id: i64 },
    Retry { id: i64 },
    Remove { id: i64 },
    Version,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Parsed {
    global: GlobalOpts,
    command: Command,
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

fn parse_args(args: &[String]) -> Result<Parsed, CliError> {
    let mut global = GlobalOpts::default();
    let mut command_name: Option<String> = None;
    let mut positionals: Vec<String> = Vec::new();
    let mut add = AddArgs::default();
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

    let command_name =
        command_name.ok_or_else(|| usage("missing command (try `zylra-cli --help`)"))?;

    let has_add_options = add.dir.is_some()
        || add.limit.is_some()
        || add.checksum.is_some()
        || add.checksum_algo.is_some()
        || add.engine.is_some();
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
        _ => return Err(usage(format!("unknown command `{command_name}`"))),
    };

    Ok(Parsed { global, command })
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

// ---------------------------------------------------------------------------
// App data directory and bridge endpoint files
// ---------------------------------------------------------------------------

fn non_empty_env(name: &str) -> Option<std::ffi::OsString> {
    std::env::var_os(name).filter(|value| !value.is_empty())
}

#[cfg(target_os = "windows")]
fn default_app_data_dir() -> Option<PathBuf> {
    non_empty_env("APPDATA").map(|base| PathBuf::from(base).join(APP_IDENTIFIER))
}

#[cfg(target_os = "macos")]
fn default_app_data_dir() -> Option<PathBuf> {
    non_empty_env("HOME").map(|home| {
        PathBuf::from(home)
            .join("Library")
            .join("Application Support")
            .join(APP_IDENTIFIER)
    })
}

#[cfg(all(unix, not(target_os = "macos")))]
fn default_app_data_dir() -> Option<PathBuf> {
    let base = non_empty_env("XDG_DATA_HOME")
        .map(PathBuf::from)
        .or_else(|| {
            non_empty_env("HOME").map(|home| PathBuf::from(home).join(".local").join("share"))
        })?;
    Some(base.join(APP_IDENTIFIER))
}

#[cfg(not(any(unix, target_os = "windows")))]
fn default_app_data_dir() -> Option<PathBuf> {
    non_empty_env("HOME").map(|home| {
        PathBuf::from(home)
            .join(".local")
            .join("share")
            .join(APP_IDENTIFIER)
    })
}

fn app_data_dir(global: &GlobalOpts) -> Result<PathBuf, CliError> {
    if let Some(dir) = &global.app_data {
        return Ok(dir.clone());
    }
    default_app_data_dir().ok_or_else(|| {
        CliError::NotRunning("cannot determine the app data directory; pass --app-data".to_string())
    })
}

fn read_bridge_port(dir: &Path) -> Result<u16, CliError> {
    let path = dir.join("bridge_port");
    let text = std::fs::read_to_string(&path).map_err(|error| {
        CliError::NotRunning(format!(
            "bridge port file is unavailable at {}: {error}",
            path.display()
        ))
    })?;
    let trimmed = text.trim();
    let port: u16 = trimmed.parse().map_err(|_| {
        CliError::NotRunning(format!(
            "bridge port file at {} is not a valid port",
            path.display()
        ))
    })?;
    if port == 0 {
        return Err(CliError::NotRunning(format!(
            "bridge port file at {} is not a valid port",
            path.display()
        )));
    }
    Ok(port)
}

fn read_bridge_token(dir: &Path) -> Result<String, CliError> {
    let path = dir.join("bridge_token");
    let text = std::fs::read_to_string(&path).map_err(|error| {
        CliError::NotRunning(format!(
            "bridge token file is unavailable at {}: {error}",
            path.display()
        ))
    })?;
    let token = text.trim().to_string();
    if token.is_empty() {
        return Err(CliError::NotRunning(format!(
            "bridge token file at {} is empty",
            path.display()
        )));
    }
    // Reject anything that could break out of the Authorization header.
    if token
        .chars()
        .any(|ch| ch == '\r' || ch == '\n' || ch == '\0')
    {
        return Err(CliError::NotRunning(format!(
            "bridge token file at {} is malformed",
            path.display()
        )));
    }
    Ok(token)
}

#[derive(Clone, PartialEq, Eq)]
struct Endpoint {
    port: u16,
    token: String,
}

impl fmt::Debug for Endpoint {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Endpoint")
            .field("port", &self.port)
            .field("token", &"<redacted>")
            .finish()
    }
}

impl Endpoint {
    fn client(&self) -> RpcClient {
        RpcClient {
            port: self.port,
            token: self.token.clone(),
            connect_timeout: CONNECT_TIMEOUT,
            io_timeout: IO_TIMEOUT,
        }
    }

    fn health_client(&self) -> RpcClient {
        RpcClient {
            port: self.port,
            token: self.token.clone(),
            connect_timeout: HEALTH_TIMEOUT,
            io_timeout: HEALTH_TIMEOUT,
        }
    }
}

fn resolve_endpoint(global: &GlobalOpts) -> Result<Endpoint, CliError> {
    let dir = app_data_dir(global)?;
    let token = read_bridge_token(&dir)?;
    let port = match global.port {
        Some(port) => port,
        None => read_bridge_port(&dir)?,
    };
    Ok(Endpoint { port, token })
}

// ---------------------------------------------------------------------------
// --launch support
// ---------------------------------------------------------------------------

fn push_unique(candidates: &mut Vec<PathBuf>, candidate: PathBuf) {
    if !candidates.iter().any(|existing| existing == &candidate) {
        candidates.push(candidate);
    }
}

fn desktop_binary_name() -> &'static str {
    if cfg!(windows) {
        "zylra.exe"
    } else {
        "zylra"
    }
}

/// Appends the desktop binary names searched inside `dir`. macOS bundles may
/// name the executable `Zylra` as well as the lowercase CLI name.
fn push_desktop_binary_candidates(candidates: &mut Vec<PathBuf>, dir: &Path) {
    push_unique(candidates, dir.join(desktop_binary_name()));
    #[cfg(target_os = "macos")]
    push_unique(candidates, dir.join("Zylra"));
}

fn desktop_binary_candidates(
    current_exe: &Path,
    argv0: Option<&Path>,
    extra_dirs: &[PathBuf],
) -> Vec<PathBuf> {
    let mut candidates = Vec::new();
    let Some(dir) = current_exe.parent() else {
        return candidates;
    };
    push_unique(&mut candidates, dir.join(desktop_binary_name()));

    #[cfg(unix)]
    if let Some(argv0) = argv0 {
        if let Some(name) = argv0.file_name().and_then(|name| name.to_str()) {
            if let Some(index) = name.find("-cli") {
                let stripped = format!("{}{}", &name[..index], &name[index + 4..]);
                if !stripped.is_empty() {
                    push_unique(&mut candidates, dir.join(stripped));
                }
                if index > 0 {
                    // e.g. `zylra-cli-x86_64-...` -> `zylra`
                    push_unique(&mut candidates, dir.join(&name[..index]));
                }
            }
        }
    }
    #[cfg(not(unix))]
    let _ = argv0;

    for extra_dir in extra_dirs {
        push_desktop_binary_candidates(&mut candidates, extra_dir);
    }
    candidates
}

#[cfg(all(unix, not(target_os = "macos")))]
fn standard_desktop_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Some(home) = non_empty_env("HOME") {
        dirs.push(PathBuf::from(home).join(".local").join("bin"));
    }
    dirs.extend([
        PathBuf::from("/usr/local/bin"),
        PathBuf::from("/usr/bin"),
        PathBuf::from("/opt/zylra"),
    ]);
    dirs
}

#[cfg(target_os = "macos")]
fn standard_desktop_dirs() -> Vec<PathBuf> {
    let mut dirs = vec![PathBuf::from("/Applications/Zylra.app/Contents/MacOS")];
    if let Some(home) = non_empty_env("HOME") {
        dirs.push(
            PathBuf::from(home)
                .join("Applications")
                .join("Zylra.app")
                .join("Contents")
                .join("MacOS"),
        );
    }
    dirs.extend([
        PathBuf::from("/opt/homebrew/bin"),
        PathBuf::from("/usr/local/bin"),
        PathBuf::from("/usr/bin"),
    ]);
    dirs
}

#[cfg(windows)]
fn standard_desktop_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Some(local) = non_empty_env("LOCALAPPDATA") {
        let base = PathBuf::from(local);
        dirs.push(base.join("Zylra"));
        dirs.push(base.join("Programs").join("Zylra"));
    }
    if let Some(program_files) = non_empty_env("PROGRAMFILES") {
        dirs.push(PathBuf::from(program_files).join("Zylra"));
    }
    if let Some(program_files_x86) = non_empty_env("PROGRAMFILES(X86)") {
        dirs.push(PathBuf::from(program_files_x86).join("Zylra"));
    }
    dirs
}

#[cfg(not(any(unix, windows)))]
fn standard_desktop_dirs() -> Vec<PathBuf> {
    Vec::new()
}

fn desktop_search_dirs() -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = match std::env::var_os("PATH") {
        Some(path) => std::env::split_paths(&path)
            .filter(|dir| !dir.as_os_str().is_empty())
            .collect(),
        None => Vec::new(),
    };
    dirs.extend(standard_desktop_dirs());
    dirs
}

fn find_desktop_binary() -> Result<PathBuf, CliError> {
    let current_exe = std::env::current_exe().map_err(|error| {
        CliError::NotRunning(format!("cannot locate the zylra-cli executable: {error}"))
    })?;
    let argv0 = std::env::args_os().next().map(PathBuf::from);
    let search_dirs = desktop_search_dirs();
    let candidates = desktop_binary_candidates(&current_exe, argv0.as_deref(), &search_dirs);
    for candidate in &candidates {
        if candidate.is_file() {
            return Ok(candidate.clone());
        }
    }
    let looked = candidates
        .iter()
        .map(|path| path.display().to_string())
        .collect::<Vec<_>>()
        .join(", ");
    Err(CliError::NotRunning(format!(
        "cannot find the Zylra desktop binary (looked for {looked})"
    )))
}

#[cfg(unix)]
fn detach_command(command: &mut std::process::Command) {
    use std::os::unix::process::CommandExt;
    command.process_group(0);
}

#[cfg(windows)]
fn detach_command(command: &mut std::process::Command) {
    use std::os::windows::process::CommandExt;
    const DETACHED_PROCESS: u32 = 0x0000_0008;
    const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
    command.creation_flags(DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP);
}

#[cfg(not(any(unix, windows)))]
fn detach_command(_command: &mut std::process::Command) {}

fn is_health_ok(result: &Value) -> bool {
    result.get("status").and_then(Value::as_str) == Some("ok")
}

fn try_health(endpoint: &Endpoint) -> Result<Value, CliError> {
    endpoint.health_client().call("health", json!({}))
}

fn launch_and_wait(global: &GlobalOpts) -> Result<Endpoint, CliError> {
    let binary = find_desktop_binary()?;
    let mut command = std::process::Command::new(&binary);
    command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    detach_command(&mut command);
    let _child = command.spawn().map_err(|error| {
        CliError::NotRunning(format!("failed to launch {}: {error}", binary.display()))
    })?;

    let deadline = Instant::now() + LAUNCH_TIMEOUT;
    loop {
        if let Ok(endpoint) = resolve_endpoint(global) {
            if let Ok(result) = try_health(&endpoint) {
                if is_health_ok(&result) {
                    return Ok(endpoint);
                }
            }
        }
        if Instant::now() >= deadline {
            return Err(CliError::NotRunning(format!(
                "timed out after {} seconds waiting for Zylra to start",
                LAUNCH_TIMEOUT.as_secs()
            )));
        }
        std::thread::sleep(LAUNCH_POLL_INTERVAL);
    }
}

fn ensure_running_with_launch(global: &GlobalOpts) -> Result<Endpoint, CliError> {
    match resolve_endpoint(global) {
        Ok(endpoint) => match try_health(&endpoint) {
            Ok(result) if is_health_ok(&result) => return Ok(endpoint),
            Ok(_) => return Err(transport("unexpected health response from the running app")),
            Err(CliError::NotRunning(_)) => {
                // Stale port/token or app not started yet: fall through to launch.
            }
            Err(other) => return Err(other),
        },
        Err(CliError::NotRunning(_)) => {
            // Missing port/token: fall through to launch.
        }
        Err(other) => return Err(other),
    }
    launch_and_wait(global)
}

fn call_rpc(global: &GlobalOpts, method: &str, params: Value) -> Result<Value, CliError> {
    if !global.launch {
        let endpoint = resolve_endpoint(global)?;
        return endpoint.client().call(method, params);
    }
    let endpoint = ensure_running_with_launch(global)?;
    endpoint.client().call(method, params)
}

// ---------------------------------------------------------------------------
// HTTP/1.1 JSON-over-loopback client
// ---------------------------------------------------------------------------

struct RpcClient {
    port: u16,
    token: String,
    connect_timeout: Duration,
    io_timeout: Duration,
}

impl fmt::Debug for RpcClient {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RpcClient")
            .field("port", &self.port)
            .field("token", &"<redacted>")
            .finish()
    }
}

#[derive(Debug)]
struct HttpResponse {
    status: u16,
    body: Vec<u8>,
}

impl RpcClient {
    fn call(&self, method: &str, params: Value) -> Result<Value, CliError> {
        let body_value = json!({ "method": method, "params": params });
        let body = serde_json::to_vec(&body_value)
            .map_err(|error| transport(format!("cannot encode request: {error}")))?;
        if body.len() > MAX_REQUEST_BODY_BYTES {
            return Err(usage(format!(
                "request body exceeds the {MAX_REQUEST_BODY_BYTES}-byte limit"
            )));
        }

        let address = SocketAddr::from(([127, 0, 0, 1], self.port));
        let mut stream =
            TcpStream::connect_timeout(&address, self.connect_timeout).map_err(|error| {
                CliError::NotRunning(format!(
                    "cannot connect to Zylra on 127.0.0.1:{}: {error}",
                    self.port
                ))
            })?;
        let _ = stream.set_nodelay(true);
        stream
            .set_read_timeout(Some(self.io_timeout))
            .map_err(|error| transport(format!("cannot set read timeout: {error}")))?;
        stream
            .set_write_timeout(Some(self.io_timeout))
            .map_err(|error| transport(format!("cannot set write timeout: {error}")))?;

        let head = format!(
            "POST /rpc HTTP/1.1\r\n\
             Host: 127.0.0.1:{}\r\n\
             Authorization: Bearer {}\r\n\
             Content-Type: application/json\r\n\
             Content-Length: {}\r\n\
             Connection: close\r\n\
             \r\n",
            self.port,
            self.token,
            body.len()
        );
        let mut request = Vec::with_capacity(head.len() + body.len());
        request.extend_from_slice(head.as_bytes());
        request.extend_from_slice(&body);
        stream
            .write_all(&request)
            .map_err(|error| transport(format!("failed to send request: {error}")))?;
        stream
            .flush()
            .map_err(|error| transport(format!("failed to send request: {error}")))?;

        let response = read_response(&mut stream, MAX_RESPONSE_BYTES)?;
        classify_response(response)
    }
}

fn find_header_end(bytes: &[u8]) -> Option<usize> {
    bytes.windows(4).position(|window| window == b"\r\n\r\n")
}

/// Reads one HTTP/1.1 response, enforcing `cap` over headers and body.
fn read_response<R: Read>(reader: &mut R, cap: usize) -> Result<HttpResponse, CliError> {
    let mut buf: Vec<u8> = Vec::new();
    let mut chunk = [0u8; 8192];

    let header_end = loop {
        if let Some(position) = find_header_end(&buf) {
            let end = position + 4;
            if end > cap {
                return Err(transport(format!(
                    "response headers exceed the {cap}-byte response limit"
                )));
            }
            break end;
        }
        if buf.len() >= cap {
            return Err(transport(format!(
                "response exceeds the {cap}-byte response limit"
            )));
        }
        match reader.read(&mut chunk) {
            Ok(0) => {
                return Err(transport(
                    "connection closed before the response headers were complete",
                ))
            }
            Ok(count) => {
                buf.extend_from_slice(&chunk[..count]);
                if buf.len() > cap && find_header_end(&buf).is_none() {
                    return Err(transport(format!(
                        "response exceeds the {cap}-byte response limit"
                    )));
                }
            }
            Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(error) => return Err(transport(format!("failed to read response: {error}"))),
        }
    };

    let head = std::str::from_utf8(&buf[..header_end - 4])
        .map_err(|_| transport("response headers are not valid UTF-8"))?;
    let mut lines = head.split("\r\n");
    let status_line = lines
        .next()
        .ok_or_else(|| transport("response is missing a status line"))?;
    let mut status_parts = status_line.split_whitespace();
    let version = status_parts.next().unwrap_or("");
    if version != "HTTP/1.1" {
        return Err(transport(format!(
            "unsupported HTTP response version `{version}`"
        )));
    }
    let status_text = status_parts
        .next()
        .ok_or_else(|| transport("response status line is malformed"))?;
    let status: u16 = status_text
        .parse()
        .map_err(|_| transport(format!("invalid HTTP status code `{status_text}`")))?;
    if !(100..=599).contains(&status) {
        return Err(transport(format!(
            "invalid HTTP status code `{status_text}`"
        )));
    }

    let mut content_length: Option<usize> = None;
    for line in lines {
        if line.is_empty() {
            continue;
        }
        if line.starts_with(' ') || line.starts_with('\t') {
            return Err(transport(
                "obsolete folded response header is not supported",
            ));
        }
        let Some((name, value)) = line.split_once(':') else {
            return Err(transport(format!(
                "malformed response header line `{line}`"
            )));
        };
        let name = name.trim();
        if name.is_empty() || name.contains(char::is_whitespace) {
            return Err(transport(format!(
                "malformed response header line `{line}`"
            )));
        }
        let name_lower = name.to_ascii_lowercase();
        let value = value.trim();
        match name_lower.as_str() {
            "transfer-encoding" => {
                return Err(transport(format!(
                    "unsupported Transfer-Encoding header `{value}`"
                )));
            }
            "content-length" => {
                if value.is_empty() || !value.bytes().all(|byte| byte.is_ascii_digit()) {
                    return Err(transport("invalid Content-Length header"));
                }
                let parsed: usize = value
                    .parse()
                    .map_err(|_| transport("invalid Content-Length header"))?;
                match content_length {
                    Some(previous) if previous != parsed => {
                        return Err(transport("conflicting Content-Length headers"))
                    }
                    _ => content_length = Some(parsed),
                }
            }
            _ => {}
        }
    }

    let content_length =
        content_length.ok_or_else(|| transport("response is missing a Content-Length header"))?;
    if content_length > cap {
        return Err(transport(format!(
            "response body of {content_length} bytes exceeds the {cap}-byte response limit"
        )));
    }
    let total = header_end
        .checked_add(content_length)
        .ok_or_else(|| transport("response length overflow"))?;
    if total > cap {
        return Err(transport(format!(
            "response of {total} bytes exceeds the {cap}-byte response limit"
        )));
    }

    let mut body = buf[header_end..].to_vec();
    if body.len() > content_length {
        body.truncate(content_length);
    }
    let mut remaining = content_length - body.len();
    while remaining > 0 {
        let want = remaining.min(chunk.len());
        match reader.read(&mut chunk[..want]) {
            Ok(0) => {
                return Err(transport(
                    "connection closed before the full response body was received",
                ))
            }
            Ok(count) => {
                body.extend_from_slice(&chunk[..count]);
                remaining -= count;
            }
            Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(error) => return Err(transport(format!("failed to read response body: {error}"))),
        }
    }

    Ok(HttpResponse { status, body })
}

fn describe_http_error(status: u16, body: &[u8]) -> String {
    let text = String::from_utf8_lossy(body);
    let trimmed = text.trim();
    if trimmed.is_empty() {
        format!("HTTP {status}")
    } else {
        let snippet: String = trimmed.chars().take(200).collect();
        format!("HTTP {status}: {snippet}")
    }
}

fn classify_response(response: HttpResponse) -> Result<Value, CliError> {
    let status_ok = (200..300).contains(&response.status);
    let parsed: Result<Value, _> = serde_json::from_slice(&response.body);
    let object = parsed.as_ref().ok().and_then(Value::as_object);
    let ok_field = object
        .and_then(|map| map.get("ok"))
        .and_then(Value::as_bool);

    match ok_field {
        Some(true) if status_ok => Ok(object
            .and_then(|map| map.get("result"))
            .cloned()
            .unwrap_or(Value::Null)),
        Some(false) => {
            let message = object
                .and_then(|map| map.get("error"))
                .and_then(Value::as_str)
                .map(str::to_string)
                .unwrap_or_else(|| describe_http_error(response.status, &response.body));
            Err(CliError::Rpc(message))
        }
        Some(true) => Err(CliError::Rpc(describe_http_error(
            response.status,
            &response.body,
        ))),
        None => {
            if !status_ok {
                let message = object
                    .and_then(|map| map.get("error"))
                    .and_then(Value::as_str)
                    .map(str::to_string)
                    .unwrap_or_else(|| describe_http_error(response.status, &response.body));
                Err(CliError::Rpc(message))
            } else if parsed.is_ok() {
                Err(transport("malformed response: missing boolean `ok` field"))
            } else {
                Err(transport("malformed response: body is not valid JSON"))
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Output formatting and command execution
// ---------------------------------------------------------------------------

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

fn single_line(text: &str) -> String {
    text.chars()
        .map(|ch| match ch {
            '\n' | '\r' | '\t' => ' ',
            other => other,
        })
        .collect()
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

fn print_add_human<W: Write>(out: &mut W, result: &Value) -> std::io::Result<()> {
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
            if message.is_empty() {
                writeln!(out, "  {status}: {url}{id_part}")?;
            } else {
                writeln!(out, "  {status}: {url}{id_part} - {}", single_line(message))?;
            }
        }
    }
    Ok(())
}

fn print_list_human<W: Write>(out: &mut W, result: &Value) -> std::io::Result<()> {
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
        let title = item.get("title").and_then(Value::as_str).unwrap_or("");
        let url = item.get("url").and_then(Value::as_str).unwrap_or("");
        let label = if !title.is_empty() { title } else { url };
        let label = if label.is_empty() { "-" } else { label };
        writeln!(
            out,
            "{:<6} {:<12} {:<8} {}",
            id,
            single_line(status),
            percent,
            single_line(label)
        )?;
    }
    Ok(())
}

fn print_status_human<W: Write>(out: &mut W, id: i64, result: &Value) -> std::io::Result<()> {
    let Some(item) = status_item(result) else {
        return writeln!(out, "No download found with id {id}");
    };
    let id_text = field_text(item, "id").unwrap_or_else(|| id.to_string());
    writeln!(out, "ID: {id_text}")?;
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

fn write_json<W: Write>(out: &mut W, value: &Value) -> Result<(), CliError> {
    let text = serde_json::to_string(value)
        .map_err(|error| transport(format!("cannot encode result as JSON: {error}")))?;
    writeln!(out, "{text}").map_err(|error| transport(format!("cannot write output: {error}")))
}

fn print_success<W: Write>(parsed: &Parsed, result: &Value, out: &mut W) -> Result<(), CliError> {
    if parsed.global.json {
        if let Command::Status { .. } = parsed.command {
            let null = Value::Null;
            let value = status_item(result).unwrap_or(&null);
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
        Command::Help | Command::LocalVersion => Ok(()),
    };
    write_result.map_err(|error| transport(format!("cannot write output: {error}")))
}

fn execute_command(parsed: &Parsed) -> Result<Value, CliError> {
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
        Command::Help | Command::LocalVersion => {
            unreachable!("help and local version are handled before RPC")
        }
    }
}

fn report_error<E: Write>(err: &mut E, error: &CliError, json: bool) {
    let message = error.display_message();
    if json {
        let payload = json!({ "ok": false, "error": message });
        let _ = writeln!(err, "{payload}");
    } else {
        let _ = writeln!(err, "{message}");
    }
}

fn run_with<W: Write, E: Write>(args: &[String], out: &mut W, err: &mut E) -> i32 {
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
        _ => {}
    }

    match execute_command(&parsed) {
        Ok(result) => match print_success(&parsed, &result, out) {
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

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let stdout = std::io::stdout();
    let stderr = std::io::stderr();
    let mut out = stdout.lock();
    let mut err = stderr.lock();
    let code = run_with(&args, &mut out, &mut err);
    let _ = out.flush();
    let _ = err.flush();
    std::process::exit(code);
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::io::Cursor;
    use std::net::TcpListener;
    use std::sync::atomic::{AtomicU64, Ordering};

    fn args(list: &[&str]) -> Vec<String> {
        list.iter().map(|item| item.to_string()).collect()
    }

    fn parse(list: &[&str]) -> Parsed {
        parse_args(&args(list)).expect("expected arguments to parse")
    }

    fn parse_err(list: &[&str]) -> CliError {
        parse_args(&args(list)).expect_err("expected argument error")
    }

    fn http_response(status_line: &str, body: &str) -> Vec<u8> {
        format!(
            "HTTP/1.1 {status_line}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
            body.len(),
            body
        )
        .into_bytes()
    }

    fn read_mock_request(stream: &mut TcpStream) -> String {
        let mut buf = Vec::new();
        let mut chunk = [0u8; 4096];
        loop {
            if let Some(position) = find_header_end(&buf) {
                let head = String::from_utf8_lossy(&buf[..position]).to_string();
                let content_length = head
                    .lines()
                    .find_map(|line| {
                        let (name, value) = line.split_once(':')?;
                        if name.trim().eq_ignore_ascii_case("content-length") {
                            value.trim().parse::<usize>().ok()
                        } else {
                            None
                        }
                    })
                    .unwrap_or(0);
                if buf.len() >= position + 4 + content_length {
                    return String::from_utf8_lossy(&buf).into_owned();
                }
            }
            match stream.read(&mut chunk) {
                Ok(0) => return String::from_utf8_lossy(&buf).into_owned(),
                Ok(count) => buf.extend_from_slice(&chunk[..count]),
                Err(_) => return String::from_utf8_lossy(&buf).into_owned(),
            }
        }
    }

    struct MockServer {
        port: u16,
        handle: std::thread::JoinHandle<String>,
    }

    impl MockServer {
        fn once(response: Vec<u8>) -> Self {
            let listener = TcpListener::bind(("127.0.0.1", 0)).expect("bind mock listener");
            let port = listener.local_addr().expect("mock addr").port();
            let handle = std::thread::spawn(move || {
                let (mut stream, _) = listener.accept().expect("accept mock connection");
                let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
                let _ = stream.set_write_timeout(Some(Duration::from_secs(5)));
                let request = read_mock_request(&mut stream);
                let _ = stream.write_all(&response);
                let _ = stream.flush();
                request
            });
            Self { port, handle }
        }

        fn finish(self) -> String {
            self.handle.join().expect("mock server thread")
        }
    }

    fn test_client(port: u16, token: &str) -> RpcClient {
        RpcClient {
            port,
            token: token.to_string(),
            connect_timeout: Duration::from_secs(2),
            io_timeout: Duration::from_secs(2),
        }
    }

    struct TempAppData {
        path: PathBuf,
    }

    impl TempAppData {
        fn new() -> Self {
            static COUNTER: AtomicU64 = AtomicU64::new(0);
            let unique = COUNTER.fetch_add(1, Ordering::Relaxed);
            let path = std::env::temp_dir().join(format!(
                "zylra-cli-test-{}-{}",
                std::process::id(),
                unique
            ));
            let _ = std::fs::remove_dir_all(&path);
            std::fs::create_dir_all(&path).expect("create temp app data dir");
            Self { path }
        }

        fn write_token(&self, token: &str) {
            std::fs::write(self.path.join("bridge_token"), token).expect("write token");
        }

        fn str(&self) -> &str {
            self.path.to_str().expect("utf-8 temp path")
        }
    }

    impl Drop for TempAppData {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.path);
        }
    }

    #[test]
    fn global_flags_parse_before_and_after_subcommand() {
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
    fn supports_equals_and_separate_value_forms() {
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
            add.urls,
            vec!["https://example.com/a", "https://example.com/b"]
        );
        assert_eq!(add.dir.as_deref(), Some("/tmp/dl"));
        assert_eq!(add.limit.as_deref(), Some("1M"));
        assert_eq!(add.checksum.as_deref(), Some("abc123"));
        assert_eq!(add.checksum_algo.as_deref(), Some("sha256"));
        assert_eq!(add.engine.as_deref(), Some("idm"));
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

        let parsed = parse(&["--port=1234", "list"]);
        assert_eq!(parsed.global.port, Some(1234));
        assert_eq!(parsed.command, Command::List);
    }

    #[test]
    fn add_without_flags_sends_empty_options() {
        let parsed = parse(&["add", "https://example.com/file"]);
        let Command::Add(add) = parsed.command else {
            panic!("expected add");
        };
        assert_eq!(
            add.params(),
            json!({
                "urls": ["https://example.com/file"],
                "options": {}
            })
        );
    }

    #[test]
    fn rejects_missing_values_unknown_options_and_commands() {
        for case in [
            vec!["--port"],
            vec!["--app-data"],
            vec!["--dir"],
            vec!["add", "https://example.com/a", "--dir"],
            vec!["add", "https://example.com/a", "--limit"],
            vec!["add", "https://example.com/a", "--checksum"],
            vec!["add", "https://example.com/a", "--checksum-algo"],
            vec!["add", "https://example.com/a", "--engine"],
        ] {
            let error = parse_err(&case);
            assert!(matches!(error, CliError::Usage(_)), "case {case:?}");
            assert_eq!(error.exit_code(), 2);
            assert!(error
                .display_message()
                .starts_with("cli.invalid_argument: "));
        }

        assert!(matches!(parse_err(&["bogus"]), CliError::Usage(_)));
        assert!(matches!(
            parse_err(&["list", "--bogus"]),
            CliError::Usage(_)
        ));
        assert!(matches!(
            parse_err(&["--json=yes", "list"]),
            CliError::Usage(_)
        ));
        assert!(matches!(parse_err(&[]), CliError::Usage(_)));
        assert!(matches!(parse_err(&["list", "extra"]), CliError::Usage(_)));
    }

    #[test]
    fn rejects_bad_ports_ids_algorithms_and_engines() {
        for port in ["0", "65536", "abc", "-1", ""] {
            let case = vec!["--port", port, "list"];
            assert!(matches!(parse_err(&case), CliError::Usage(_)), "{port}");
        }
        for case in [
            vec!["status", "abc"],
            vec!["status", "0"],
            vec!["status", "-3"],
            vec!["pause", "1.5"],
            vec!["resume"],
            vec!["retry", "1", "2"],
            vec!["remove", "999999999999999999999999999"],
        ] {
            let error = parse_err(&case);
            assert!(matches!(error, CliError::Usage(_)), "case {case:?}");
            assert_eq!(error.exit_code(), 2);
        }
        for bad in ["md4", "SHA256", "", "sha512"] {
            let case = vec!["add", "https://example.com/a", "--checksum-algo", bad];
            let error = parse_err(&case);
            assert!(matches!(error, CliError::Usage(_)), "{bad}");
            assert!(error.display_message().contains("--checksum-algo"));
        }
        for bad in ["curl", "AUTO", "", "wget"] {
            let case = vec!["add", "https://example.com/a", "--engine", bad];
            let error = parse_err(&case);
            assert!(matches!(error, CliError::Usage(_)), "{bad}");
            assert!(error.display_message().contains("--engine"));
        }
        for valid in ["auto", "sha256", "sha1", "md5"] {
            assert!(parse_args(&args(&[
                "add",
                "https://example.com/a",
                "--checksum-algo",
                valid
            ]))
            .is_ok());
        }
        for valid in ["auto", "idm", "ytdlp"] {
            assert!(
                parse_args(&args(&["add", "https://example.com/a", "--engine", valid])).is_ok()
            );
        }
    }

    #[test]
    fn subcommand_shape_validation() {
        assert!(matches!(parse_err(&["add"]), CliError::Usage(_)));
        assert!(matches!(
            parse_err(&["add", "--dir", "/tmp"]),
            CliError::Usage(_)
        ));
        assert!(matches!(
            parse_err(&["list", "--dir", "/tmp"]),
            CliError::Usage(_)
        ));
        assert!(matches!(
            parse_err(&["--engine", "idm", "list"]),
            CliError::Usage(_)
        ));
        assert!(parse(&["status", "42"]).command == Command::Status { id: 42 });
        assert!(parse(&["pause", "1"]).command == Command::Pause { id: 1 });
        assert!(parse(&["resume", "2"]).command == Command::Resume { id: 2 });
        assert!(parse(&["retry", "3"]).command == Command::Retry { id: 3 });
        assert!(parse(&["remove", "4"]).command == Command::Remove { id: 4 });
        assert_eq!(parse(&["version"]).command, Command::Version);
        assert_eq!(parse(&["--version"]).command, Command::LocalVersion);
        assert_eq!(parse(&["-V"]).command, Command::LocalVersion);
        assert_eq!(parse(&["--help"]).command, Command::Help);
        assert_eq!(parse(&["-h"]).command, Command::Help);
        assert_eq!(parse(&["list", "--help"]).command, Command::Help);
    }

    #[test]
    fn double_dash_keeps_dash_prefixed_add_urls() {
        let parsed = parse(&["add", "--", "--not-an-option"]);
        let Command::Add(add) = parsed.command else {
            panic!("expected add");
        };
        assert_eq!(add.urls, vec!["--not-an-option"]);
    }

    #[test]
    fn http_client_sends_required_headers_and_parses_result() {
        let body = r#"{"ok":true,"result":{"version":"0.6.3"}}"#;
        let mock = MockServer::once(http_response("200 OK", body));
        let port = mock.port;
        let client = test_client(port, "secret-token-value");
        let result = client.call("version", json!({})).expect("rpc result");
        assert_eq!(result, json!({ "version": "0.6.3" }));
        let request = mock.finish();

        assert!(request.starts_with("POST /rpc HTTP/1.1\r\n"), "{request}");
        assert!(request.contains(&format!("Host: 127.0.0.1:{port}\r\n")));
        assert!(request.contains("Authorization: Bearer secret-token-value\r\n"));
        assert!(request.contains("Content-Type: application/json\r\n"));
        assert!(request.contains("Connection: close\r\n"));
        let lowered = request.to_ascii_lowercase();
        assert!(!lowered.contains("\r\norigin:"), "{request}");
        assert!(!lowered.starts_with("origin:"));
        let (head, raw_body) = request.split_once("\r\n\r\n").expect("request split");
        let expected_body = json!({ "method": "version", "params": {} }).to_string();
        assert_eq!(raw_body, expected_body);
        assert!(head.contains(&format!("Content-Length: {}\r\n", raw_body.len())));
        assert!(!raw_body.contains('\n'));
    }

    #[test]
    fn http_client_parses_lowercase_headers_and_error_passthrough() {
        let body = r#"{"ok":false,"error":"download.not_found: no download with id 9"}"#;
        let response = format!(
            "HTTP/1.1 404 Not Found\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{}",
            body.len(),
            body
        )
        .into_bytes();
        let mock = MockServer::once(response);
        let error = test_client(mock.port, "tok")
            .call("status", json!({ "id": 9 }))
            .expect_err("expected rpc error");
        let _ = mock.finish();
        assert_eq!(
            error,
            CliError::Rpc("download.not_found: no download with id 9".to_string())
        );
        assert_eq!(error.exit_code(), 4);
        assert_eq!(
            error.display_message(),
            "download.not_found: no download with id 9"
        );
        assert!(!error.display_message().contains("tok"));
    }

    #[test]
    fn ok_false_on_http_200_is_rpc_error_and_non_json_http_error_is_rpc() {
        let body = r#"{"ok":false,"error":"queue.item_not_found: 5"}"#;
        let mock = MockServer::once(http_response("200 OK", body));
        let error = test_client(mock.port, "tok")
            .call("status", json!({ "id": 5 }))
            .expect_err("expected rpc error");
        let _ = mock.finish();
        assert_eq!(error, CliError::Rpc("queue.item_not_found: 5".to_string()));
        assert_eq!(error.exit_code(), 4);

        let mock = MockServer::once(
            b"HTTP/1.1 401 Unauthorized\r\nContent-Length: 13\r\nConnection: close\r\n\r\nauth rejected"
                .to_vec(),
        );
        let error = test_client(mock.port, "tok")
            .call("list", json!({}))
            .expect_err("expected rpc error");
        let _ = mock.finish();
        assert_eq!(error.exit_code(), 4);
        assert!(error.display_message().contains("HTTP 401"));
        assert!(error.display_message().contains("auth rejected"));
    }

    #[test]
    fn malformed_json_response_is_transport_failure() {
        let mock = MockServer::once(http_response("200 OK", "not-json"));
        let error = test_client(mock.port, "tok")
            .call("list", json!({}))
            .expect_err("expected transport error");
        let _ = mock.finish();
        assert!(matches!(error, CliError::Transport(_)));
        assert_eq!(error.exit_code(), 5);
        assert!(error
            .display_message()
            .starts_with("cli.transport_failed: "));
        assert!(error.display_message().contains("not valid JSON"));
    }

    #[test]
    fn connection_refused_is_app_not_running_without_leaking_token() {
        let listener = TcpListener::bind(("127.0.0.1", 0)).expect("bind temp listener");
        let port = listener.local_addr().expect("addr").port();
        drop(listener);
        let error = test_client(port, "super-secret-token")
            .call("list", json!({}))
            .expect_err("expected not running");
        assert!(matches!(error, CliError::NotRunning(_)));
        assert_eq!(error.exit_code(), 3);
        assert!(error.display_message().starts_with("cli.app_not_running: "));
        assert!(!error.display_message().contains("super-secret-token"));
    }

    #[test]
    fn oversized_content_length_is_rejected_by_client() {
        let response = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
            MAX_RESPONSE_BYTES + 1
        )
        .into_bytes();
        let mock = MockServer::once(response);
        let error = test_client(mock.port, "tok")
            .call("list", json!({}))
            .expect_err("expected oversized error");
        let _ = mock.finish();
        assert!(matches!(error, CliError::Transport(_)));
        assert_eq!(error.exit_code(), 5);
        assert!(error.display_message().contains("exceeds"));
        assert!(error.display_message().contains("response limit"));
    }

    #[test]
    fn read_response_rejects_chunked_missing_length_and_truncation() {
        let mut chunked = Cursor::new(
            b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\nContent-Length: 2\r\n\r\n{}"
                .to_vec(),
        );
        let error = read_response(&mut chunked, 1024).expect_err("chunked must fail");
        assert!(matches!(error, CliError::Transport(_)));
        assert!(error.display_message().contains("Transfer-Encoding"));
        assert!(error.display_message().contains("chunked"));

        let mut identity = Cursor::new(
            b"HTTP/1.1 200 OK\r\nTransfer-Encoding: identity\r\nContent-Length: 2\r\n\r\n{}"
                .to_vec(),
        );
        let error = read_response(&mut identity, 1024).expect_err("identity must fail");
        assert!(matches!(error, CliError::Transport(_)));
        assert!(error.display_message().contains("Transfer-Encoding"));
        assert!(error.display_message().contains("identity"));

        let mut empty_transfer = Cursor::new(
            b"HTTP/1.1 200 OK\r\nTransfer-Encoding:\r\nContent-Length: 2\r\n\r\n{}".to_vec(),
        );
        let error = read_response(&mut empty_transfer, 1024).expect_err("empty must fail");
        assert!(matches!(error, CliError::Transport(_)));
        assert!(error.display_message().contains("Transfer-Encoding"));

        for version in ["HTTP/1.0", "HTTP/2", "http/1.1"] {
            let mut unsupported = Cursor::new(
                format!("{version} 200 OK\r\nContent-Length: 2\r\n\r\n{{}}").into_bytes(),
            );
            let error = read_response(&mut unsupported, 1024).expect_err("version must fail");
            assert!(matches!(error, CliError::Transport(_)), "{version}");
            assert!(error.display_message().contains(version), "{version}");
        }

        let mut missing =
            Cursor::new(b"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\n\r\n{}".to_vec());
        let error = read_response(&mut missing, 1024).expect_err("missing length must fail");
        assert!(error.display_message().contains("missing a Content-Length"));

        let mut truncated = Cursor::new(
            b"HTTP/1.1 200 OK\r\nContent-Length: 10\r\nConnection: close\r\n\r\n{}".to_vec(),
        );
        let error = read_response(&mut truncated, 1024).expect_err("truncated body must fail");
        assert!(error.display_message().contains("full response body"));

        let mut bad_status = Cursor::new(b"HTTP/1.1 OK\r\nContent-Length: 0\r\n\r\n".to_vec());
        assert!(read_response(&mut bad_status, 1024).is_err());

        let mut conflicting = Cursor::new(
            b"HTTP/1.1 200 OK\r\nContent-Length: 1\r\nContent-Length: 2\r\n\r\n{}".to_vec(),
        );
        assert!(read_response(&mut conflicting, 1024)
            .expect_err("conflicting lengths must fail")
            .display_message()
            .contains("conflicting Content-Length"));

        let mut folded = Cursor::new(
            b"HTTP/1.1 200 OK\r\nX-Test: a\r\n  b\r\nContent-Length: 0\r\n\r\n".to_vec(),
        );
        assert!(read_response(&mut folded, 1024).is_err());

        let mut small_cap = Cursor::new(b"HTTP/1.1 200 OK\r\nContent-Length: 100\r\n\r\n".to_vec());
        assert!(read_response(&mut small_cap, 64)
            .expect_err("cap must reject declared body")
            .display_message()
            .contains("exceeds"));

        let mut header_cap = Cursor::new(
            b"HTTP/1.1 200 OK\r\nX-Very-Long-Header-Name: aaaaaaaaaaaaaaaaaaaaaaaaaaaa\r\nContent-Length: 0\r\n\r\n".to_vec(),
        );
        assert!(read_response(&mut header_cap, 24).is_err());

        let mut ok = Cursor::new(
            b"HTTP/1.1 200 OK\r\ncontent-length: 2\r\nX-Ignored: yes\r\n\r\n{}trailing".to_vec(),
        );
        let response = read_response(&mut ok, 1024).expect("valid response");
        assert_eq!(response.status, 200);
        assert_eq!(response.body, b"{}");
    }

    #[test]
    fn request_body_cap_is_enforced() {
        let listener = TcpListener::bind(("127.0.0.1", 0)).expect("bind");
        let port = listener.local_addr().expect("addr").port();
        let huge = "x".repeat(MAX_REQUEST_BODY_BYTES + 1);
        let error = test_client(port, "tok")
            .call("add", json!({ "urls": [huge], "options": {} }))
            .expect_err("request cap");
        assert!(matches!(error, CliError::Usage(_)));
        assert!(error.display_message().contains("request body exceeds"));
    }

    #[test]
    fn health_ok_requires_status_ok() {
        assert!(is_health_ok(&json!({ "version": "0.6.3", "status": "ok" })));
        assert!(!is_health_ok(&json!({ "status": "starting" })));
        assert!(!is_health_ok(&json!({})));
        assert!(!is_health_ok(&Value::Null));
    }

    #[cfg(unix)]
    #[test]
    fn desktop_binary_candidates_locate_zylra_sibling() {
        let no_extra: &[PathBuf] = &[];
        let candidates = desktop_binary_candidates(
            Path::new("/opt/zylra/zylra-cli"),
            Some(Path::new("zylra-cli")),
            no_extra,
        );
        assert_eq!(candidates[0], PathBuf::from("/opt/zylra/zylra"));

        let candidates = desktop_binary_candidates(
            Path::new("/opt/zylra/zylra-cli-x86_64-unknown-linux-gnu"),
            Some(Path::new("zylra-cli-x86_64-unknown-linux-gnu")),
            no_extra,
        );
        assert!(candidates.contains(&PathBuf::from("/opt/zylra/zylra")));
        assert!(candidates.contains(&PathBuf::from("/opt/zylra/zylra-x86_64-unknown-linux-gnu")));

        // Sibling candidates come first, then PATH/standard search directories
        // in order; duplicate entries collapse.
        let search_dirs = vec![
            PathBuf::from("/custom/bin"),
            PathBuf::from("/opt/zylra"),
            PathBuf::from("/custom/bin"),
        ];
        let candidates = desktop_binary_candidates(
            Path::new("/opt/zylra/zylra-cli"),
            Some(Path::new("zylra-cli")),
            &search_dirs,
        );
        assert_eq!(candidates[0], PathBuf::from("/opt/zylra/zylra"));
        let custom_index = candidates
            .iter()
            .position(|path| path.as_path() == Path::new("/custom/bin/zylra"))
            .expect("PATH candidate");
        assert_eq!(custom_index, 1);
        assert_eq!(
            candidates
                .iter()
                .filter(|path| path.as_path() == Path::new("/opt/zylra/zylra"))
                .count(),
            1
        );
        assert_eq!(
            candidates
                .iter()
                .filter(|path| path.as_path() == Path::new("/custom/bin/zylra"))
                .count(),
            1
        );
    }

    #[test]
    fn help_and_version_exit_zero_without_touching_network() {
        let mut out = Vec::new();
        let mut err = Vec::new();
        let code = run_with(&args(&["--help"]), &mut out, &mut err);
        assert_eq!(code, 0);
        assert!(err.is_empty());
        let text = String::from_utf8(out).unwrap();
        assert!(text.contains("Usage:"));
        assert!(text.contains("add <url>..."));
        assert!(text.contains("--launch"));
        assert!(text.contains("Multiple queues are permanently excluded from Zylra."));

        let mut out = Vec::new();
        let mut err = Vec::new();
        let code = run_with(&args(&["list", "--help"]), &mut out, &mut err);
        assert_eq!(code, 0);
        assert!(err.is_empty());
        assert!(String::from_utf8(out).unwrap().contains("Usage:"));

        let mut out = Vec::new();
        let mut err = Vec::new();
        let code = run_with(&args(&["--version"]), &mut out, &mut err);
        assert_eq!(code, 0);
        assert!(err.is_empty());
        assert_eq!(
            String::from_utf8(out).unwrap(),
            format!("zylra-cli {}\n", env!("CARGO_PKG_VERSION"))
        );

        let mut out = Vec::new();
        let mut err = Vec::new();
        let code = run_with(&args(&["-V"]), &mut out, &mut err);
        assert_eq!(code, 0);
        assert_eq!(
            String::from_utf8(out).unwrap(),
            format!("zylra-cli {}\n", env!("CARGO_PKG_VERSION"))
        );
    }

    #[test]
    fn usage_errors_use_exit_2_and_json_error_shape_when_requested() {
        let mut out = Vec::new();
        let mut err = Vec::new();
        let code = run_with(&args(&["--json", "bogus"]), &mut out, &mut err);
        assert_eq!(code, 2);
        assert!(out.is_empty());
        let value: Value = serde_json::from_slice(&err).expect("json stderr");
        assert_eq!(value.get("ok"), Some(&Value::Bool(false)));
        let error = value.get("error").and_then(Value::as_str).unwrap();
        assert!(error.starts_with("cli.invalid_argument: "));
        assert!(error.contains("unknown command `bogus`"));

        let mut out = Vec::new();
        let mut err = Vec::new();
        let code = run_with(&args(&["bogus"]), &mut out, &mut err);
        assert_eq!(code, 2);
        let text = String::from_utf8(err).unwrap();
        assert!(text.starts_with("cli.invalid_argument: "));
        assert!(!text.starts_with('{'));
    }

    #[test]
    fn missing_bridge_files_exit_3_without_launch() {
        let app = TempAppData::new();
        let mut out = Vec::new();
        let mut err = Vec::new();
        let code = run_with(
            &args(&["list", "--app-data", app.str(), "--port", "9"]),
            &mut out,
            &mut err,
        );
        assert_eq!(code, 3);
        assert!(out.is_empty());
        let text = String::from_utf8(err).unwrap();
        assert!(text.starts_with("cli.app_not_running: "));

        let mut out = Vec::new();
        let mut err = Vec::new();
        let code = run_with(
            &args(&["--json", "list", "--app-data", app.str()]),
            &mut out,
            &mut err,
        );
        assert_eq!(code, 3);
        let value: Value = serde_json::from_slice(&err).expect("json stderr");
        assert_eq!(value.get("ok"), Some(&Value::Bool(false)));
        assert!(value
            .get("error")
            .and_then(Value::as_str)
            .unwrap()
            .starts_with("cli.app_not_running: "));
    }

    #[test]
    fn run_with_sends_rpc_and_prints_json_or_human_output() {
        let app = TempAppData::new();
        app.write_token("token-abc-123");

        let result = json!({
            "items": [
                {
                    "id": 7,
                    "url": "https://example.com/file.bin",
                    "title": "Example File",
                    "status": "downloading",
                    "progress": 42.5
                }
            ]
        });
        let body = json!({ "ok": true, "result": result }).to_string();
        let mock = MockServer::once(http_response("200 OK", &body));
        let mut out = Vec::new();
        let mut err = Vec::new();
        let code = run_with(
            &args(&[
                "list",
                "--json",
                "--app-data",
                app.str(),
                "--port",
                &mock.port.to_string(),
            ]),
            &mut out,
            &mut err,
        );
        assert_eq!(code, 0, "stderr: {}", String::from_utf8_lossy(&err));
        assert!(err.is_empty());
        let printed: Value = serde_json::from_slice(&out).expect("stdout json");
        assert_eq!(printed, result);
        let request = mock.finish();
        assert!(request.contains("Authorization: Bearer token-abc-123\r\n"));
        assert!(request.contains("\"method\":\"list\""));
        assert!(request.contains("\"params\":{}"));

        let body = json!({ "ok": true, "result": result }).to_string();
        let mock = MockServer::once(http_response("200 OK", &body));
        let mut out = Vec::new();
        let mut err = Vec::new();
        let code = run_with(
            &args(&[
                "list",
                "--app-data",
                app.str(),
                "--port",
                &mock.port.to_string(),
            ]),
            &mut out,
            &mut err,
        );
        assert_eq!(code, 0, "stderr: {}", String::from_utf8_lossy(&err));
        let text = String::from_utf8(out).unwrap();
        assert!(text.contains("ID"));
        assert!(text.contains("7"));
        assert!(text.contains("downloading"));
        assert!(text.contains("42.5%"));
        assert!(text.contains("Example File"));
        let _ = mock.finish();
    }

    #[test]
    fn run_with_status_json_extracts_item_or_null() {
        let app = TempAppData::new();
        app.write_token("tok");

        let body = json!({
            "ok": true,
            "result": { "item": { "id": 3, "status": "paused", "url": "https://e/x" } }
        })
        .to_string();
        let mock = MockServer::once(http_response("200 OK", &body));
        let mut out = Vec::new();
        let mut err = Vec::new();
        let code = run_with(
            &args(&[
                "status",
                "3",
                "--json",
                "--app-data",
                app.str(),
                "--port",
                &mock.port.to_string(),
            ]),
            &mut out,
            &mut err,
        );
        assert_eq!(code, 0);
        assert_eq!(
            serde_json::from_slice::<Value>(&out).unwrap(),
            json!({ "id": 3, "status": "paused", "url": "https://e/x" })
        );
        let request = mock.finish();
        assert!(request.contains("\"params\":{\"id\":3}"));

        let body = json!({ "ok": true, "result": { "item": null } }).to_string();
        let mock = MockServer::once(http_response("200 OK", &body));
        let mut out = Vec::new();
        let mut err = Vec::new();
        let code = run_with(
            &args(&[
                "status",
                "44",
                "--json",
                "--app-data",
                app.str(),
                "--port",
                &mock.port.to_string(),
            ]),
            &mut out,
            &mut err,
        );
        assert_eq!(code, 0);
        assert_eq!(String::from_utf8(out).unwrap().trim(), "null");
        let request = mock.finish();
        assert!(request.contains("\"params\":{\"id\":44}"));
    }

    #[test]
    fn run_with_add_maps_params_and_human_output() {
        let app = TempAppData::new();
        app.write_token("tok");
        let summary = json!({
            "added": 1,
            "duplicates": 0,
            "invalid": 1,
            "results": [
                {"url": "https://example.com/a", "status": "added", "message": "queued", "id": 12, "code": ""},
                {"url": "bad://url", "status": "invalid", "message": "unsupported scheme", "id": null, "code": "validate.unsupported_scheme"}
            ]
        });
        let body = json!({ "ok": true, "result": summary }).to_string();
        let mock = MockServer::once(http_response("200 OK", &body));
        let mut out = Vec::new();
        let mut err = Vec::new();
        let code = run_with(
            &args(&[
                "add",
                "https://example.com/a",
                "bad://url",
                "--dir",
                "/downloads",
                "--limit",
                "2M",
                "--checksum",
                "deadbeef",
                "--checksum-algo",
                "sha256",
                "--engine",
                "ytdlp",
                "--app-data",
                app.str(),
                "--port",
                &mock.port.to_string(),
            ]),
            &mut out,
            &mut err,
        );
        assert_eq!(code, 0, "stderr: {}", String::from_utf8_lossy(&err));
        let text = String::from_utf8(out).unwrap();
        assert!(text.contains("Added 1"));
        assert!(text.contains("duplicates: 0"));
        assert!(text.contains("invalid: 1"));
        assert!(text.contains("added: https://example.com/a (id 12) - queued"));
        assert!(text.contains("invalid: bad://url - unsupported scheme"));
        let request = mock.finish();
        let (_, raw_body) = request.split_once("\r\n\r\n").expect("split body");
        let sent: Value = serde_json::from_str(raw_body).expect("request json");
        assert_eq!(
            sent,
            json!({
                "method": "add",
                "params": {
                    "urls": ["https://example.com/a", "bad://url"],
                    "options": {
                        "downloadDir": "/downloads",
                        "rateLimit": "2M",
                        "expectedChecksum": "deadbeef",
                        "checksumAlgorithm": "sha256",
                        "engine": "ytdlp"
                    }
                }
            })
        );
    }

    #[test]
    fn run_with_rpc_error_passes_server_string_through() {
        let app = TempAppData::new();
        app.write_token("tok");
        let body =
            json!({ "ok": false, "error": "download.not_found: no such download" }).to_string();
        let mock = MockServer::once(http_response("404 Not Found", &body));
        let mut out = Vec::new();
        let mut err = Vec::new();
        let code = run_with(
            &args(&[
                "pause",
                "9",
                "--json",
                "--app-data",
                app.str(),
                "--port",
                &mock.port.to_string(),
            ]),
            &mut out,
            &mut err,
        );
        assert_eq!(code, 4);
        assert!(out.is_empty());
        let value: Value = serde_json::from_slice(&err).expect("json error");
        assert_eq!(
            value,
            json!({ "ok": false, "error": "download.not_found: no such download" })
        );
        let _ = mock.finish();
    }
}
