//! One-shot progress follower for URL mode (`zy URL...`) and `-f` mode.
//!
//! For each URL there is exactly one `add` RPC call ([`AddArgs::params_for_url`]
//! via the add options), so every URL gets its own `batchId`, then the item
//! is read back with `status(id)` and watched (see `watch` module) until
//! every item of that URL is terminal. Duplicates are resolved against
//! `list` (follow unfinished, `already downloaded: <path>` for completed,
//! `already downloaded` when absent); a placeholder that is already gone on
//! the first read is reported as a playlist that was added.
//!
//! Polling is every 500 ms by default: `status` per id for up to 8 watched
//! items, one `list` otherwise. Transport failures (including connection
//! refusals mid-follow) are retried for 30 s from the last successful call;
//! after that the follow fails with a transport error (exit 5) saying the
//! connection was lost and downloads may still be running.
//!
//! Rendering:
//! - Not a terminal: no ANSI, no logo, no redrawing — one line per status
//!   change (`name: waiting`, `name: 61% 12.4 MB/s 03:12`, `name: done <path>`,
//!   ...). Final per-item lines double as the per-URL outcome.
//! - A terminal: the live region for the current URL is redrawn in place
//!   with plain ANSI cursor-up/erase-line (no raw mode, no hidden cursor, no
//!   Ctrl+C handler — Ctrl+C just ends the CLI and the app keeps
//!   downloading). Names are truncated by display width, the bar is teal
//!   (`#3FB0C4`, truecolor or 256-colour 74), respecting `NO_COLOR` and
//!   `TERM=dumb`.
//!
//! ## Public API used by `app.rs`
//!
//! - [`FollowConfig`] — poll interval, transport-retry budget, TTY flag.
//! - [`run_urls`] / [`run_file`] — auto-starting entry points taking
//!   `&GlobalOpts` (used by the real CLI).
//! - [`run_urls_with_client`] / [`run_file_with_client`] — the same flows
//!   against an explicit [`RpcClient`] and config (used by tests, and by the
//!   wrappers above).
//!
//! All four return `Ok(exit_code)` for completed flows (0, or 1 when any
//! item failed/was canceled/was removed/was invalid) and `Err(CliError)`
//! for transport/RPC/usage failures the caller should report.

use std::collections::{HashMap, HashSet};
use std::io::{IsTerminal, Write};
use std::time::{Duration, Instant};

use serde_json::{json, Value};

use crate::args::{parse_links_file, AddArgs, GlobalOpts, LinkEntry};
use crate::error::{transport, CliError, EXIT_FAILED, EXIT_OK};
use crate::output::{print_add_human, write_json};
use crate::rpc::{connect_auto, RpcClient};
use crate::text::{display_width, format_bytes, item_name, sanitize, truncate_width};
use crate::watch::{
    classify_duplicate, extract_item, extract_items, initial_from_status, item_id,
    DuplicateOutcome, InitialObservation, ItemStatus, Outcome, WatchedSet,
};

/// Tunables for the follower. Defaults match the spec (500 ms polling,
/// 30 s of transport retries); tests use much shorter values.
#[derive(Debug, Clone)]
pub struct FollowConfig {
    pub poll_interval: Duration,
    pub transport_timeout: Duration,
    /// Whether stdout is a terminal (live redraw) or not (plain lines).
    pub tty: bool,
}

impl Default for FollowConfig {
    fn default() -> Self {
        FollowConfig {
            poll_interval: Duration::from_millis(500),
            transport_timeout: Duration::from_secs(30),
            tty: false,
        }
    }
}

impl FollowConfig {
    /// Defaults with TTY detection from the real stdout.
    pub fn for_stdout() -> Self {
        FollowConfig {
            tty: std::io::stdout().is_terminal(),
            ..FollowConfig::default()
        }
    }
}

/// Auto-starting URL mode: connect (launching the app hidden if needed),
/// then follow each URL in `add`.
pub fn run_urls(
    global: &GlobalOpts,
    add: &AddArgs,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> Result<i32, CliError> {
    let endpoint = connect_auto(global)?;
    let config = FollowConfig::for_stdout();
    run_urls_with_client(&endpoint.client(), add, &config, out, err)
}

/// Auto-starting `-f` mode. The file is read once up front so an unreadable
/// file fails (usage error) before the app is started.
pub fn run_file(
    global: &GlobalOpts,
    path: &str,
    batch: bool,
    add: &AddArgs,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> Result<i32, CliError> {
    std::fs::read_to_string(path).map_err(|error| {
        CliError::Usage(format!(
            "cannot read links file `{}`: {error}",
            clean_line(path)
        ))
    })?;
    let endpoint = connect_auto(global)?;
    let config = FollowConfig::for_stdout();
    run_file_with_client(
        &endpoint.client(),
        path,
        batch,
        global.json,
        add,
        &config,
        out,
        err,
    )
}

/// Follows every URL in `add` against an explicit client.
pub fn run_urls_with_client(
    client: &RpcClient,
    add: &AddArgs,
    config: &FollowConfig,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> Result<i32, CliError> {
    let _ = err;
    let mut renderer = Renderer::new(out, config.tty);
    let mut failed = false;
    for url in &add.urls {
        let outcome = follow_one(client, url, add, config, &mut renderer)?;
        if outcome.is_failure() {
            failed = true;
        }
    }
    renderer.finish_section()?;
    Ok(if failed { EXIT_FAILED } else { EXIT_OK })
}

/// `-f` mode against an explicit client. Bad lines are reported to `err` by
/// line number and make the final exit code 1; the valid URLs are then
/// followed (`batch == false`, `json == false`), added in one batch with
/// `add`-style human output (`batch == true`), or added in one batch with
/// JSON output (`json == true`, exactly like `add --json`).
#[allow(clippy::too_many_arguments)]
pub fn run_file_with_client(
    client: &RpcClient,
    path: &str,
    batch: bool,
    json: bool,
    add: &AddArgs,
    config: &FollowConfig,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> Result<i32, CliError> {
    let content = std::fs::read_to_string(path).map_err(|error| {
        CliError::Usage(format!(
            "cannot read links file `{}`: {error}",
            clean_line(path)
        ))
    })?;
    let mut urls: Vec<String> = Vec::new();
    let mut has_bad = false;
    for entry in parse_links_file(&content) {
        match entry {
            LinkEntry::Url { url, .. } => urls.push(url),
            LinkEntry::Bad { line, text } => {
                has_bad = true;
                let _ = writeln!(err, "line {line}: not a URL: {}", clean_line(&text));
            }
        }
    }
    let _ = err.flush();

    if urls.is_empty() {
        if has_bad {
            return Ok(EXIT_FAILED);
        }
        return Err(CliError::Usage(format!(
            "links file `{}` contains no URLs",
            clean_line(path)
        )));
    }

    if batch || json {
        let batch_add = AddArgs {
            urls,
            ..add.clone()
        };
        let mut budget = RetryBudget::new(config);
        let result = budget.call(client, "add", batch_add.params())?;
        if json {
            write_json(out, &result)?;
        } else {
            print_add_human(out, &result)
                .map_err(|error| transport(format!("cannot write output: {error}")))?;
        }
        let _ = out.flush();
        return Ok(if has_bad { EXIT_FAILED } else { EXIT_OK });
    }

    let mut renderer = Renderer::new(out, config.tty);
    let mut failed = has_bad;
    for url in &urls {
        let outcome = follow_one(client, url, add, config, &mut renderer)?;
        if outcome.is_failure() {
            failed = true;
        }
    }
    renderer.finish_section()?;
    Ok(if failed { EXIT_FAILED } else { EXIT_OK })
}

// ---------------------------------------------------------------------------
// Transport retry budget
// ---------------------------------------------------------------------------

struct RetryBudget {
    last_success: Instant,
    limit: Duration,
    poll_interval: Duration,
}

impl RetryBudget {
    fn new(config: &FollowConfig) -> Self {
        RetryBudget {
            last_success: Instant::now(),
            limit: config.transport_timeout,
            poll_interval: config.poll_interval,
        }
    }

    /// One RPC call, retrying transport-level failures (including connect
    /// refusals reported as `NotRunning`) until `limit` has elapsed since
    /// the last success, then failing with exit-5 transport error. RPC
    /// errors are returned immediately (a missing item is not a transport
    /// failure).
    fn call(&mut self, client: &RpcClient, method: &str, params: Value) -> Result<Value, CliError> {
        loop {
            match client.call(method, params.clone()) {
                Ok(value) => {
                    self.last_success = Instant::now();
                    return Ok(value);
                }
                Err(CliError::Transport(_)) | Err(CliError::NotRunning(_)) => {
                    let elapsed = self.last_success.elapsed();
                    if elapsed >= self.limit {
                        return Err(transport(
                            "connection was lost; downloads may still be running in Zylra",
                        ));
                    }
                    let remaining = self.limit - elapsed;
                    let sleep_for = self
                        .poll_interval
                        .max(Duration::from_millis(1))
                        .min(remaining);
                    std::thread::sleep(sleep_for);
                }
                Err(other) => return Err(other),
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Following one URL
// ---------------------------------------------------------------------------

fn follow_one(
    client: &RpcClient,
    url: &str,
    add_options: &AddArgs,
    config: &FollowConfig,
    renderer: &mut Renderer<'_>,
) -> Result<Outcome, CliError> {
    let mut budget = RetryBudget::new(config);
    let add_result = budget.call(client, "add", add_options.params_for_url(url))?;

    let Some(entry) = add_result
        .get("results")
        .and_then(Value::as_array)
        .and_then(|results| results.first())
        .cloned()
    else {
        renderer.print_line(&format!("{}: invalid", clean_line(url)))?;
        return Ok(Outcome::Invalid);
    };

    let entry_status = entry.get("status").and_then(Value::as_str).unwrap_or("");
    let entry_url = entry
        .get("url")
        .and_then(Value::as_str)
        .unwrap_or(url)
        .to_string();
    let entry_message = clean_line(entry.get("message").and_then(Value::as_str).unwrap_or(""));

    match entry_status {
        "invalid" => {
            let line = if entry_message.is_empty() {
                format!("{}: invalid", clean_line(&entry_url))
            } else {
                format!("{}: invalid: {}", clean_line(&entry_url), entry_message)
            };
            renderer.print_line(&line)?;
            Ok(Outcome::Invalid)
        }
        "duplicate" => {
            let list_result = budget.call(client, "list", json!({}))?;
            let items = extract_items(&list_result);
            match classify_duplicate(&items, &entry_url) {
                DuplicateOutcome::Follow(ids) => {
                    let mut watched = WatchedSet::new(None, None);
                    for item in &items {
                        let follows = item_id(item).is_some_and(|id| ids.contains(&id));
                        let same_url =
                            item.get("url").and_then(Value::as_str) == Some(entry_url.as_str());
                        if follows && same_url {
                            watched.observe(item);
                        }
                    }
                    follow_watched(client, watched, config, renderer, &mut budget)
                }
                DuplicateOutcome::Completed { path } => {
                    if path.is_empty() {
                        renderer.print_line("already downloaded")?;
                    } else {
                        renderer.print_line(&format!("already downloaded: {path}"))?;
                    }
                    Ok(Outcome::Success)
                }
                DuplicateOutcome::AlreadyDownloaded => {
                    renderer.print_line("already downloaded")?;
                    Ok(Outcome::Success)
                }
            }
        }
        "added" => {
            let Some(id) = entry.get("id").and_then(Value::as_i64) else {
                renderer.print_line(&format!("{}: invalid", clean_line(&entry_url)))?;
                return Ok(Outcome::Invalid);
            };
            // Read it right after adding. An RPC not-found error and an
            // explicit `{item: null}` both mean the id is already gone.
            let first_item: Option<Value> = match budget.call(client, "status", json!({ "id": id }))
            {
                Ok(result) => extract_item(&result),
                Err(CliError::Rpc(_)) => None,
                Err(other) => return Err(other),
            };
            match initial_from_status(id, first_item.as_ref()) {
                InitialObservation::PlaylistAdded => {
                    let name = item_name(&json!({ "url": entry_url }));
                    renderer.print_line(&format!(
                        "{name}: playlist added (run `zy list` to see the downloads)"
                    ))?;
                    Ok(Outcome::Success)
                }
                InitialObservation::Tracked(watched) => {
                    follow_watched(client, watched, config, renderer, &mut budget)
                }
            }
        }
        _ => {
            let line = if entry_message.is_empty() {
                format!("{}: invalid", clean_line(&entry_url))
            } else {
                format!("{}: invalid: {}", clean_line(&entry_url), entry_message)
            };
            renderer.print_line(&line)?;
            Ok(Outcome::Invalid)
        }
    }
}

fn follow_watched(
    client: &RpcClient,
    mut watched: WatchedSet,
    config: &FollowConfig,
    renderer: &mut Renderer<'_>,
    budget: &mut RetryBudget,
) -> Result<Outcome, CliError> {
    renderer.render(&watched)?;
    loop {
        if watched.all_terminal() {
            break;
        }
        if watched.is_empty() {
            renderer.finish_section()?;
            return Ok(Outcome::Removed);
        }
        std::thread::sleep(config.poll_interval);
        poll_once(client, &mut watched, budget)?;
        renderer.render(&watched)?;
    }
    let outcome = watched.overall_outcome().unwrap_or(Outcome::Success);
    renderer.finish_section()?;
    Ok(outcome)
}

fn already_terminal(watched: &WatchedSet, id: i64) -> bool {
    watched
        .status_of(id)
        .is_some_and(|status| status.is_terminal())
}

fn handle_missing(
    client: &RpcClient,
    watched: &mut WatchedSet,
    budget: &mut RetryBudget,
    id: i64,
) -> Result<(), CliError> {
    if already_terminal(watched, id) {
        // A finished item vanishing from the queue (history pruning, the
        // user clearing completed rows) must not rewrite its outcome.
        return Ok(());
    }
    let list_result = budget.call(client, "list", json!({}))?;
    let items = extract_items(&list_result);
    watched.handle_disappearance(id, &items);
    Ok(())
}

fn poll_once(
    client: &RpcClient,
    watched: &mut WatchedSet,
    budget: &mut RetryBudget,
) -> Result<(), CliError> {
    let ids = watched.ids();
    if ids.len() > 8 {
        // One list call for the whole batch (plus any expansion children).
        let list_result = budget.call(client, "list", json!({}))?;
        let items = extract_items(&list_result);
        let present: HashSet<i64> = items.iter().filter_map(item_id).collect();
        // Refresh already-tracked items first (without adopting children
        // yet, so disappearance handling can still spot the expansion).
        for item in &items {
            if let Some(id) = item_id(item) {
                if ids.contains(&id) {
                    watched.observe(item);
                }
            }
        }
        for id in &ids {
            if !present.contains(id) && !already_terminal(watched, *id) {
                watched.handle_disappearance(*id, &items);
            }
        }
        watched.observe_list(&items);
        return Ok(());
    }

    for id in &ids {
        if watched.status_of(*id).is_none() {
            continue; // dropped as an expanded placeholder earlier this cycle
        }
        match budget.call(client, "status", json!({ "id": id })) {
            Ok(result) => match extract_item(&result) {
                Some(item) => watched.observe(&item),
                None => handle_missing(client, watched, budget, *id)?,
            },
            Err(CliError::Rpc(_)) => handle_missing(client, watched, budget, *id)?,
            Err(other) => return Err(other),
        }
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Rendering
// ---------------------------------------------------------------------------

struct Renderer<'a> {
    out: &'a mut dyn Write,
    tty: bool,
    last_plain: HashMap<i64, String>,
    tty_lines: usize,
}

impl<'a> Renderer<'a> {
    fn new(out: &'a mut dyn Write, tty: bool) -> Self {
        Renderer {
            out,
            tty,
            last_plain: HashMap::new(),
            tty_lines: 0,
        }
    }

    fn render(&mut self, watched: &WatchedSet) -> Result<(), CliError> {
        if self.tty {
            self.render_tty(watched)
        } else {
            self.render_plain(watched)
        }
    }

    fn render_plain(&mut self, watched: &WatchedSet) -> Result<(), CliError> {
        let items = watched.items();
        for (index, id) in watched.ids().iter().enumerate() {
            let Some(item) = items.get(index) else {
                continue;
            };
            let Some(status) = watched.status_of(*id) else {
                continue;
            };
            let line = plain_line_for_item(item, &status);
            if self.last_plain.get(id) != Some(&line) {
                writeln!(self.out, "{line}")
                    .map_err(|error| transport(format!("cannot write output: {error}")))?;
                self.last_plain.insert(*id, line);
            }
        }
        self.out
            .flush()
            .map_err(|error| transport(format!("cannot write output: {error}")))?;
        Ok(())
    }

    fn render_tty(&mut self, watched: &WatchedSet) -> Result<(), CliError> {
        let width = terminal_width();
        let (color, truecolor) = env_color_choice();
        let items = watched.items();
        let mut lines: Vec<String> = Vec::new();
        for (index, id) in watched.ids().iter().enumerate() {
            let (Some(item), Some(status)) = (items.get(index), watched.status_of(*id)) else {
                continue;
            };
            lines.push(tty_line_for_item(item, &status, width, color, truecolor));
        }
        self.redraw(&lines)
    }

    /// Redraws the live region in place: cursor-up over the previous lines,
    /// erase-and-rewrite each, and clear any surplus lines below.
    fn redraw(&mut self, lines: &[String]) -> Result<(), CliError> {
        let mut buf = String::new();
        if self.tty_lines > 0 {
            if self.tty_lines > 1 {
                buf.push_str(&format!("\r\x1b[{}A", self.tty_lines - 1));
            } else {
                buf.push('\r');
            }
        }
        for (index, line) in lines.iter().enumerate() {
            if index > 0 {
                buf.push_str("\r\n");
            }
            buf.push_str("\x1b[2K");
            buf.push_str(line);
        }
        if lines.len() < self.tty_lines {
            let extra = self.tty_lines - lines.len();
            for _ in 0..extra {
                buf.push_str("\r\n\x1b[2K");
            }
            buf.push_str(&format!("\r\x1b[{extra}A"));
        }
        self.tty_lines = lines.len();
        self.out
            .write_all(buf.as_bytes())
            .and_then(|()| self.out.flush())
            .map_err(|error| transport(format!("cannot write output: {error}")))?;
        Ok(())
    }

    /// Ends the current live region: the rendered lines stay in scrollback
    /// and the next section (or final line) starts below them.
    fn finish_section(&mut self) -> Result<(), CliError> {
        if self.tty && self.tty_lines > 0 {
            write!(self.out, "\r\n")
                .and_then(|()| self.out.flush())
                .map_err(|error| transport(format!("cannot write output: {error}")))?;
            self.tty_lines = 0;
        }
        Ok(())
    }

    fn print_line(&mut self, line: &str) -> Result<(), CliError> {
        self.finish_section()?;
        writeln!(self.out, "{}", clean_line(line))
            .and_then(|()| self.out.flush())
            .map_err(|error| transport(format!("cannot write output: {error}")))?;
        Ok(())
    }
}

fn terminal_width() -> usize {
    crossterm::terminal::size()
        .map(|(columns, _)| columns as usize)
        .ok()
        .filter(|columns| *columns > 0)
        .unwrap_or(80)
}

/// `(color_enabled, truecolor)` from environment values: `NO_COLOR` set or
/// `TERM=dumb` disables colour; `COLORTERM=truecolor|24bit` selects
/// truecolor, otherwise the 256-colour palette is used.
fn color_choice(no_color: bool, term_dumb: bool, colorterm: Option<&str>) -> (bool, bool) {
    if no_color || term_dumb {
        return (false, false);
    }
    let truecolor = colorterm.is_some_and(|value| {
        value.eq_ignore_ascii_case("truecolor") || value.eq_ignore_ascii_case("24bit")
    });
    (true, truecolor)
}

fn env_color_choice() -> (bool, bool) {
    color_choice(
        std::env::var_os("NO_COLOR").is_some(),
        std::env::var("TERM").is_ok_and(|term| term == "dumb"),
        std::env::var("COLORTERM").ok().as_deref(),
    )
}

/// One-line, sanitized version of a remote/local string for display.
fn clean_line(text: &str) -> String {
    let mapped: String = text
        .chars()
        .map(|ch| match ch {
            '\n' | '\r' | '\t' => ' ',
            other => other,
        })
        .collect();
    sanitize(&mapped)
}

/// `61%` / `61.5%` rendering of a 0..=100 progress value (same rounding
/// as the classic `status` output).
fn format_percent_value(value: f64) -> String {
    if !value.is_finite() {
        return "-".to_string();
    }
    let rounded = (value * 10.0).round() / 10.0;
    if rounded.fract().abs() < f64::EPSILON {
        format!("{rounded:.0}%")
    } else {
        format!("{rounded:.1}%")
    }
}

fn downloading_plain(progress: f64, downloaded: u64, total: u64, speed: &str, eta: &str) -> String {
    let mut parts: Vec<String> = Vec::new();
    if total > 0 {
        parts.push(format_percent_value(progress));
    } else {
        parts.push(format_bytes(downloaded));
    }
    if !speed.is_empty() {
        parts.push(speed.to_string());
    }
    if !eta.is_empty() {
        parts.push(eta.to_string());
    }
    parts.join(" ")
}

fn plain_line_for_item(item: &Value, status: &ItemStatus) -> String {
    let name = item_name(item);
    let text = match status {
        ItemStatus::Waiting => "waiting".to_string(),
        ItemStatus::ReadingPlaylist => "reading playlist\u{2026}".to_string(),
        ItemStatus::Downloading {
            progress,
            speed,
            eta,
            downloaded,
            total,
        } => downloading_plain(*progress, *downloaded, *total, speed, eta),
        ItemStatus::Paused { progress } => {
            format!("paused {}", format_percent_value(*progress))
        }
        ItemStatus::Done { path } => {
            if path.is_empty() {
                "done".to_string()
            } else {
                format!("done {path}")
            }
        }
        ItemStatus::Failed { error } => {
            if error.is_empty() {
                "failed".to_string()
            } else {
                format!("failed: {error}")
            }
        }
        ItemStatus::Canceled => "canceled".to_string(),
        ItemStatus::Removed => "removed".to_string(),
        ItemStatus::PlaylistAdded => "playlist added".to_string(),
    };
    format!("{name}: {text}")
}

fn bar_color_prefix(color: bool, truecolor: bool) -> &'static str {
    if !color {
        ""
    } else if truecolor {
        "\x1b[38;2;63;176;196m" // teal #3FB0C4
    } else {
        "\x1b[38;5;74m" // nearest 256-colour teal
    }
}

fn tty_line_for_item(
    item: &Value,
    status: &ItemStatus,
    width: usize,
    color: bool,
    truecolor: bool,
) -> String {
    let name = item_name(item);
    let (extra_plain, extra_rendered): (String, String) = match status {
        ItemStatus::Waiting => ("waiting".into(), "waiting".into()),
        ItemStatus::ReadingPlaylist => (
            "reading playlist\u{2026}".into(),
            "reading playlist\u{2026}".into(),
        ),
        ItemStatus::Downloading {
            progress,
            speed,
            eta,
            downloaded,
            total,
        } => {
            if *total > 0 {
                let bar_len = 20usize;
                let filled = ((*progress / 100.0) * bar_len as f64).round() as usize;
                let filled = filled.min(bar_len);
                let bar_plain: String = std::iter::repeat('█')
                    .take(filled)
                    .chain(std::iter::repeat('░').take(bar_len - filled))
                    .collect();
                let mut suffix = format!(" {}", format_percent_value(*progress));
                if !speed.is_empty() {
                    suffix.push_str(&format!(" {speed}"));
                }
                if !eta.is_empty() {
                    suffix.push_str(&format!(" {eta}"));
                }
                let plain = format!("{bar_plain}{suffix}");
                let rendered = format!(
                    "{}{bar_plain}\x1b[0m{suffix}",
                    bar_color_prefix(color, truecolor)
                );
                let rendered = if color { rendered } else { plain.clone() };
                (plain, rendered)
            } else {
                let text = downloading_plain(*progress, *downloaded, *total, speed, eta);
                (text.clone(), text)
            }
        }
        ItemStatus::Paused { progress } => {
            let text = format!("paused  {}", format_percent_value(*progress));
            (text.clone(), text)
        }
        ItemStatus::Done { path } => {
            let text = if path.is_empty() {
                "done".to_string()
            } else {
                format!("done {path}")
            };
            (text.clone(), text)
        }
        ItemStatus::Failed { error } => {
            let text = if error.is_empty() {
                "failed".to_string()
            } else {
                format!("failed: {error}")
            };
            (text.clone(), text)
        }
        ItemStatus::Canceled => ("canceled".into(), "canceled".into()),
        ItemStatus::Removed => ("removed".into(), "removed".into()),
        ItemStatus::PlaylistAdded => ("playlist added".into(), "playlist added".into()),
    };

    if width == 0 {
        return extra_rendered;
    }
    let mut extra_plain = extra_plain;
    let mut extra_rendered = extra_rendered;
    let mut extra_width = display_width(&extra_plain);
    // Keep a small column budget for the name even when the status tail
    // would otherwise consume the whole line; the status is truncated with
    // an ellipsis rather than hiding the item name completely.
    let min_name_cols = 8usize.min(width / 4).max(1);
    if width > min_name_cols + 1 {
        let max_extra = width - min_name_cols - 1;
        if extra_width > max_extra {
            extra_plain = truncate_width(&extra_plain, max_extra);
            extra_rendered = extra_plain.clone();
            extra_width = display_width(&extra_plain);
        }
    }
    if extra_width >= width {
        return truncate_width(&extra_plain, width);
    }
    // One column for the separating space; the name gets the rest and is
    // truncated (with an ellipsis) instead of pushing the status off-screen.
    let room_for_name = width - extra_width - 1;
    if room_for_name == 0 {
        return truncate_width(&extra_plain, width);
    }
    let name_display = truncate_width(&name, room_for_name);
    format!("{name_display} {extra_rendered}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rpc::test_support::{request_value, ScriptedServer};
    use serde_json::json;
    use std::collections::HashMap;
    use std::sync::atomic::{AtomicU64, Ordering};

    fn ok(result: Value) -> String {
        json!({ "ok": true, "result": result }).to_string()
    }

    fn rpc_error(message: &str) -> String {
        json!({ "ok": false, "error": message }).to_string()
    }

    fn test_config() -> FollowConfig {
        FollowConfig {
            poll_interval: Duration::from_millis(5),
            transport_timeout: Duration::from_secs(5),
            tty: false,
        }
    }

    fn test_client(port: u16) -> RpcClient {
        RpcClient::new(
            port,
            "tok".to_string(),
            Duration::from_secs(2),
            Duration::from_secs(2),
        )
    }

    fn add_args(urls: &[&str]) -> AddArgs {
        AddArgs {
            urls: urls.iter().map(|url| url.to_string()).collect(),
            ..AddArgs::default()
        }
    }

    fn added(id: i64, url: &str) -> String {
        ok(json!({
            "added": 1, "duplicates": 0, "invalid": 0,
            "results": [{"url": url, "status": "added", "message": "queued", "id": id, "code": ""}]
        }))
    }

    fn queue_item(id: i64, status: &str, extra: Value) -> Value {
        let mut item = json!({
            "id": id, "url": format!("https://e.com/{id}"), "title": format!("File {id}"),
            "status": status, "progress": 0, "batchId": "b1", "filePath": "",
            "error": "", "speed": "", "eta": "", "speedBps": 0,
            "totalBytes": 0, "downloadedBytes": 0
        });
        if let Value::Object(extra_map) = extra {
            if let Value::Object(map) = &mut item {
                map.extend(extra_map);
            }
        }
        item
    }

    fn status_body(item: Value) -> String {
        ok(json!({ "item": item }))
    }

    struct Counter {
        map: HashMap<String, usize>,
    }

    impl Counter {
        fn new() -> Self {
            Counter {
                map: HashMap::new(),
            }
        }
        fn bump(&mut self, key: &str) -> usize {
            let entry = self.map.entry(key.to_string()).or_insert(0);
            *entry += 1;
            *entry
        }
    }

    #[test]
    fn follows_progress_to_completion() {
        let mut counts = Counter::new();
        let server = ScriptedServer::start(move |request| {
            let value = request_value(request);
            match value["method"].as_str().unwrap_or("") {
                "add" => Some(added(10, "https://e.com/file.bin")),
                "status" => {
                    let n = counts.bump("status");
                    let item = match n {
                        1 => queue_item(
                            10,
                            "downloading",
                            json!({"progress": 50, "totalBytes": 2000, "downloadedBytes": 1000}),
                        ),
                        2 => queue_item(
                            10,
                            "downloading",
                            json!({"progress": 61, "totalBytes": 2000, "downloadedBytes": 1220, "speedBps": 1536, "eta": "03:12"}),
                        ),
                        _ => queue_item(
                            10,
                            "completed",
                            json!({"progress": 100, "filePath": "/dl/file.bin"}),
                        ),
                    };
                    Some(status_body(item))
                }
                _ => Some(ok(json!({}))),
            }
        });
        let client = test_client(server.port());
        let mut out = Vec::new();
        let mut err = Vec::new();
        let code = run_urls_with_client(
            &client,
            &add_args(&["https://e.com/file.bin"]),
            &test_config(),
            &mut out,
            &mut err,
        )
        .expect("follow ok");
        let text = String::from_utf8(out).unwrap();
        assert_eq!(code, 0);
        assert!(text.contains("50%"), "{text}");
        assert!(text.contains("61%"), "{text}");
        assert!(text.contains("1.5 KB/s"), "{text}");
        assert!(text.contains("03:12"), "{text}");
        assert!(text.contains("done /dl/file.bin"), "{text}");
        let methods = server.methods();
        assert_eq!(methods[0], "add");
        assert!(
            methods.iter().skip(1).all(|method| method == "status"),
            "{methods:?}"
        );
    }

    #[test]
    fn error_item_exits_1() {
        let mut counts = Counter::new();
        let server = ScriptedServer::start(move |request| {
            let value = request_value(request);
            match value["method"].as_str().unwrap_or("") {
                "add" => Some(added(11, "https://e.com/x")),
                "status" => {
                    let n = counts.bump("status");
                    if n == 1 {
                        Some(status_body(queue_item(
                            11,
                            "downloading",
                            json!({"progress": 5}),
                        )))
                    } else {
                        Some(status_body(queue_item(
                            11,
                            "error",
                            json!({"error": "HTTP 403 Forbidden"}),
                        )))
                    }
                }
                _ => Some(ok(json!({}))),
            }
        });
        let client = test_client(server.port());
        let mut out = Vec::new();
        let mut err = Vec::new();
        let code = run_urls_with_client(
            &client,
            &add_args(&["https://e.com/x"]),
            &test_config(),
            &mut out,
            &mut err,
        )
        .expect("follow returns outcome code");
        let text = String::from_utf8(out).unwrap();
        assert_eq!(code, 1);
        assert!(text.contains("failed: HTTP 403 Forbidden"), "{text}");
    }

    #[test]
    fn removed_item_exits_1() {
        let mut counts = Counter::new();
        let server = ScriptedServer::start(move |request| {
            let value = request_value(request);
            match value["method"].as_str().unwrap_or("") {
                "add" => Some(added(12, "https://e.com/gone")),
                "status" => {
                    let n = counts.bump("status");
                    if n == 1 {
                        Some(status_body(queue_item(
                            12,
                            "downloading",
                            json!({"progress": 5}),
                        )))
                    } else {
                        Some(ok(json!({ "item": null })))
                    }
                }
                "list" => Some(ok(json!({ "items": [] }))),
                _ => Some(ok(json!({}))),
            }
        });
        let client = test_client(server.port());
        let mut out = Vec::new();
        let mut err = Vec::new();
        let code = run_urls_with_client(
            &client,
            &add_args(&["https://e.com/gone"]),
            &test_config(),
            &mut out,
            &mut err,
        )
        .expect("follow returns outcome code");
        let text = String::from_utf8(out).unwrap();
        assert_eq!(code, 1);
        assert!(text.contains(": removed"), "{text}");
        assert!(server.methods().contains(&"list".to_string()));
    }

    #[test]
    fn playlist_expansion_follows_children() {
        let mut counts = Counter::new();
        let server = ScriptedServer::start(move |request| {
            let value = request_value(request);
            match value["method"].as_str().unwrap_or("") {
                "add" => Some(added(20, "https://e.com/playlist")),
                "status" => {
                    let id = value["params"]["id"].as_i64().unwrap_or(0);
                    let key = format!("status-{id}");
                    let n = counts.bump(&key);
                    let item = match id {
                        20 => {
                            if n == 1 {
                                queue_item(20, "expanding", json!({}))
                            } else {
                                return Some(ok(json!({ "item": null })));
                            }
                        }
                        21 => {
                            if n == 1 {
                                queue_item(
                                    21,
                                    "downloading",
                                    json!({"title": "Part One", "progress": 10}),
                                )
                            } else {
                                queue_item(
                                    21,
                                    "completed",
                                    json!({"title": "Part One", "filePath": "/dl/one.mp4"}),
                                )
                            }
                        }
                        22 => queue_item(
                            22,
                            "completed",
                            json!({"title": "Part Two", "filePath": "/dl/two.mp4"}),
                        ),
                        _ => queue_item(id, "queued", json!({})),
                    };
                    Some(status_body(item))
                }
                "list" => Some(ok(json!({
                    "items": [
                        queue_item(21, "downloading", json!({"title": "Part One", "progress": 10})),
                        queue_item(22, "downloading", json!({"title": "Part Two", "progress": 20}))
                    ]
                }))),
                _ => Some(ok(json!({}))),
            }
        });
        let client = test_client(server.port());
        let mut out = Vec::new();
        let mut err = Vec::new();
        let code = run_urls_with_client(
            &client,
            &add_args(&["https://e.com/playlist"]),
            &test_config(),
            &mut out,
            &mut err,
        )
        .expect("follow ok");
        let text = String::from_utf8(out).unwrap();
        assert_eq!(code, 0, "{text}");
        assert!(text.contains("reading playlist"), "{text}");
        assert!(text.contains("done /dl/one.mp4"), "{text}");
        assert!(text.contains("done /dl/two.mp4"), "{text}");
        assert!(!text.contains("removed"), "{text}");
        assert!(server.methods().contains(&"list".to_string()));
    }

    #[test]
    fn first_read_gone_reports_playlist_added() {
        let server = ScriptedServer::start(|request| {
            let value = request_value(request);
            match value["method"].as_str().unwrap_or("") {
                "add" => Some(added(30, "https://e.com/pl")),
                "status" => Some(ok(json!({ "item": null }))),
                _ => Some(ok(json!({ "items": [] }))),
            }
        });
        let client = test_client(server.port());
        let mut out = Vec::new();
        let mut err = Vec::new();
        let code = run_urls_with_client(
            &client,
            &add_args(&["https://e.com/pl"]),
            &test_config(),
            &mut out,
            &mut err,
        )
        .expect("follow ok");
        let text = String::from_utf8(out).unwrap();
        assert_eq!(code, 0);
        assert!(text.contains("playlist added"), "{text}");
        assert!(text.contains("zy list"), "{text}");
        assert_eq!(
            server.methods(),
            vec!["add".to_string(), "status".to_string()]
        );
    }

    #[test]
    fn first_read_rpc_not_found_is_also_playlist_added() {
        let server = ScriptedServer::start(|request| {
            let value = request_value(request);
            match value["method"].as_str().unwrap_or("") {
                "add" => Some(added(31, "https://e.com/pl2")),
                "status" => Some(rpc_error("queue.not_found: download 31")),
                _ => Some(ok(json!({ "items": [] }))),
            }
        });
        let client = test_client(server.port());
        let mut out = Vec::new();
        let mut err = Vec::new();
        let code = run_urls_with_client(
            &client,
            &add_args(&["https://e.com/pl2"]),
            &test_config(),
            &mut out,
            &mut err,
        )
        .expect("follow ok");
        assert_eq!(code, 0);
        assert!(String::from_utf8(out).unwrap().contains("playlist added"));
    }

    #[test]
    fn duplicate_unfinished_is_followed() {
        let mut counts = Counter::new();
        let server = ScriptedServer::start(move |request| {
            let value = request_value(request);
            match value["method"].as_str().unwrap_or("") {
                "add" => Some(ok(json!({
                    "added": 0, "duplicates": 1, "invalid": 0,
                    "results": [{"url": "https://e.com/dup", "status": "duplicate", "message": "already queued", "id": null}]
                }))),
                "list" => Some(ok(json!({
                    "items": [json!({"id": 40, "url": "https://e.com/dup", "title": "Dup File",
                                      "status": "downloading", "progress": 10, "batchId": "bd",
                                      "totalBytes": 100, "downloadedBytes": 10})]
                }))),
                "status" => {
                    let _ = counts.bump("status");
                    Some(status_body(json!({
                        "id": 40, "url": "https://e.com/dup", "title": "Dup File",
                        "status": "completed", "progress": 100, "batchId": "bd",
                        "filePath": "/dl/dup.bin", "totalBytes": 100, "downloadedBytes": 100
                    })))
                }
                _ => Some(ok(json!({}))),
            }
        });
        let client = test_client(server.port());
        let mut out = Vec::new();
        let mut err = Vec::new();
        let code = run_urls_with_client(
            &client,
            &add_args(&["https://e.com/dup"]),
            &test_config(),
            &mut out,
            &mut err,
        )
        .expect("follow ok");
        let text = String::from_utf8(out).unwrap();
        assert_eq!(code, 0, "{text}");
        assert!(text.contains("done /dl/dup.bin"), "{text}");
        assert_eq!(
            server.methods()[..2],
            ["add".to_string(), "list".to_string()]
        );
    }

    #[test]
    fn duplicate_completed_and_absent_print_already_downloaded() {
        // Completed in queue -> with path.
        let server = ScriptedServer::start(|request| {
            let value = request_value(request);
            match value["method"].as_str().unwrap_or("") {
                "add" => Some(ok(json!({
                    "added": 0, "duplicates": 1, "invalid": 0,
                    "results": [{"url": "https://e.com/done", "status": "duplicate", "message": "", "id": null}]
                }))),
                "list" => Some(ok(json!({
                    "items": [{"id": 41, "url": "https://e.com/done", "status": "completed",
                                "filePath": "/dl/done.bin", "batchId": "b"}]
                }))),
                _ => Some(ok(json!({}))),
            }
        });
        let client = test_client(server.port());
        let mut out = Vec::new();
        let mut err = Vec::new();
        let code = run_urls_with_client(
            &client,
            &add_args(&["https://e.com/done"]),
            &test_config(),
            &mut out,
            &mut err,
        )
        .expect("follow ok");
        assert_eq!(code, 0);
        assert_eq!(
            String::from_utf8(out).unwrap().trim(),
            "already downloaded: /dl/done.bin"
        );

        // Absent from the queue (history only) -> plain message.
        let server = ScriptedServer::start(|request| {
            let value = request_value(request);
            match value["method"].as_str().unwrap_or("") {
                "add" => Some(ok(json!({
                    "added": 0, "duplicates": 1, "invalid": 0,
                    "results": [{"url": "https://e.com/hist", "status": "duplicate", "message": "", "id": null}]
                }))),
                "list" => Some(ok(json!({ "items": [] }))),
                _ => Some(ok(json!({}))),
            }
        });
        let client = test_client(server.port());
        let mut out = Vec::new();
        let mut err = Vec::new();
        let code = run_urls_with_client(
            &client,
            &add_args(&["https://e.com/hist"]),
            &test_config(),
            &mut out,
            &mut err,
        )
        .expect("follow ok");
        assert_eq!(code, 0);
        assert_eq!(String::from_utf8(out).unwrap().trim(), "already downloaded");
    }

    #[test]
    fn invalid_add_exits_1_without_polling() {
        let server = ScriptedServer::start(|request| {
            let value = request_value(request);
            match value["method"].as_str().unwrap_or("") {
                "add" => Some(ok(json!({
                    "added": 0, "duplicates": 0, "invalid": 1,
                    "results": [{"url": "https://e.com/bad", "status": "invalid",
                                  "message": "unsupported scheme", "id": null}]
                }))),
                _ => Some(ok(json!({}))),
            }
        });
        let client = test_client(server.port());
        let mut out = Vec::new();
        let mut err = Vec::new();
        let code = run_urls_with_client(
            &client,
            &add_args(&["https://e.com/bad"]),
            &test_config(),
            &mut out,
            &mut err,
        )
        .expect("follow returns outcome code");
        let text = String::from_utf8(out).unwrap();
        assert_eq!(code, 1);
        assert!(text.contains("invalid: unsupported scheme"), "{text}");
        assert_eq!(server.methods(), vec!["add".to_string()]);
    }

    #[test]
    fn paused_keeps_waiting_until_it_finishes() {
        let mut counts = Counter::new();
        let server = ScriptedServer::start(move |request| {
            let value = request_value(request);
            match value["method"].as_str().unwrap_or("") {
                "add" => Some(added(45, "https://e.com/p")),
                "status" => {
                    let n = counts.bump("status");
                    if n == 1 {
                        Some(status_body(queue_item(
                            45,
                            "paused",
                            json!({"progress": 30}),
                        )))
                    } else {
                        Some(status_body(queue_item(
                            45,
                            "completed",
                            json!({"progress": 100, "filePath": "/dl/p.bin"}),
                        )))
                    }
                }
                _ => Some(ok(json!({}))),
            }
        });
        let client = test_client(server.port());
        let mut out = Vec::new();
        let mut err = Vec::new();
        let code = run_urls_with_client(
            &client,
            &add_args(&["https://e.com/p"]),
            &test_config(),
            &mut out,
            &mut err,
        )
        .expect("follow ok");
        let text = String::from_utf8(out).unwrap();
        assert_eq!(code, 0, "{text}");
        assert!(text.contains("paused 30%"), "{text}");
        assert!(text.contains("done /dl/p.bin"), "{text}");
    }

    #[test]
    fn connection_drop_retries_then_exits_5() {
        let mut counts = Counter::new();
        let server = ScriptedServer::start(move |request| {
            let value = request_value(request);
            match value["method"].as_str().unwrap_or("") {
                "add" => Some(added(50, "https://e.com/drop")),
                "status" => {
                    let n = counts.bump("status");
                    if n == 1 {
                        Some(status_body(queue_item(
                            50,
                            "downloading",
                            json!({"progress": 5}),
                        )))
                    } else {
                        None // drop the connection without answering
                    }
                }
                _ => Some(ok(json!({}))),
            }
        });
        let client = test_client(server.port());
        let config = FollowConfig {
            poll_interval: Duration::from_millis(5),
            transport_timeout: Duration::from_millis(150),
            tty: false,
        };
        let mut out = Vec::new();
        let mut err = Vec::new();
        let error = run_urls_with_client(
            &client,
            &add_args(&["https://e.com/drop"]),
            &config,
            &mut out,
            &mut err,
        )
        .expect_err("transport exhaustion");
        assert!(matches!(error, CliError::Transport(_)), "{error:?}");
        assert_eq!(error.exit_code(), 5);
        assert!(
            error.display_message().contains("connection was lost"),
            "{}",
            error.display_message()
        );
        assert!(
            error.display_message().contains("may still be running"),
            "{}",
            error.display_message()
        );
        let methods = server.methods();
        assert!(
            methods.iter().filter(|method| *method == "status").count() >= 3,
            "expected retries, got {methods:?}"
        );
    }

    struct TempLinks {
        dir: std::path::PathBuf,
        file: std::path::PathBuf,
    }

    impl TempLinks {
        fn new(content: &str) -> Self {
            static COUNTER: AtomicU64 = AtomicU64::new(0);
            let unique = COUNTER.fetch_add(1, Ordering::Relaxed);
            let dir = std::env::temp_dir()
                .join(format!("zylra-follow-test-{}-{unique}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).expect("create temp dir");
            let file = dir.join("links.txt");
            std::fs::write(&file, content).expect("write links file");
            TempLinks { dir, file }
        }
        fn path_str(&self) -> String {
            self.file.to_str().expect("utf8 path").to_string()
        }
    }

    impl Drop for TempLinks {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.dir);
        }
    }

    fn file_follow_server() -> ScriptedServer {
        let mut counts = Counter::new();
        ScriptedServer::start(move |request| {
            let value = request_value(request);
            match value["method"].as_str().unwrap_or("") {
                "add" => {
                    let url = value["params"]["urls"][0]
                        .as_str()
                        .unwrap_or("")
                        .to_string();
                    let id = if url.contains("a.zip") { 61 } else { 62 };
                    Some(added(id, &url))
                }
                "status" => {
                    let id = value["params"]["id"].as_i64().unwrap_or(0);
                    let key = format!("status-{id}");
                    let n = counts.bump(&key);
                    if id == 61 && n == 1 {
                        Some(status_body(queue_item(
                            61,
                            "downloading",
                            json!({"progress": 10}),
                        )))
                    } else if id == 61 {
                        Some(status_body(queue_item(
                            61,
                            "completed",
                            json!({"filePath": "/dl/a.zip"}),
                        )))
                    } else {
                        Some(status_body(queue_item(
                            62,
                            "completed",
                            json!({"filePath": "/dl/b.zip"}),
                        )))
                    }
                }
                _ => Some(ok(json!({}))),
            }
        })
    }

    #[test]
    fn file_mode_follows_valid_and_reports_bad_lines() {
        let links =
            TempLinks::new("# links\n\nhttps://e.com/a.zip\nnotaurl\nhttps://e.com/b.zip\n");
        let server = file_follow_server();
        let client = test_client(server.port());
        let mut out = Vec::new();
        let mut err = Vec::new();
        let code = run_file_with_client(
            &client,
            &links.path_str(),
            false,
            false,
            &AddArgs::default(),
            &test_config(),
            &mut out,
            &mut err,
        )
        .expect("file follow");
        let text = String::from_utf8(out).unwrap();
        let err_text = String::from_utf8(err).unwrap();
        assert_eq!(code, 1, "bad line must fail the run");
        assert!(
            err_text.contains("line 4: not a URL: notaurl"),
            "{err_text}"
        );
        assert!(text.contains("done /dl/a.zip"), "{text}");
        assert!(text.contains("done /dl/b.zip"), "{text}");
        // One add per valid URL.
        let methods = server.methods();
        assert_eq!(methods.iter().filter(|method| *method == "add").count(), 2);
    }

    #[test]
    fn file_mode_batch_adds_once_like_add() {
        let links = TempLinks::new("https://e.com/a.zip\nhttps://e.com/b.zip\n");
        let server = ScriptedServer::start(|request| {
            let value = request_value(request);
            match value["method"].as_str().unwrap_or("") {
                "add" => Some(ok(json!({
                    "added": 2, "duplicates": 0, "invalid": 0,
                    "results": [
                        {"url": "https://e.com/a.zip", "status": "added", "message": "queued", "id": 61},
                        {"url": "https://e.com/b.zip", "status": "added", "message": "queued", "id": 62}
                    ]
                }))),
                _ => Some(ok(json!({}))),
            }
        });
        let client = test_client(server.port());
        let mut out = Vec::new();
        let mut err = Vec::new();
        let code = run_file_with_client(
            &client,
            &links.path_str(),
            true,
            false,
            &AddArgs::default(),
            &test_config(),
            &mut out,
            &mut err,
        )
        .expect("batch file");
        let text = String::from_utf8(out).unwrap();
        assert_eq!(code, 0, "{text}");
        assert!(
            text.contains("Added 2 (duplicates: 0, invalid: 0)"),
            "{text}"
        );
        assert_eq!(server.methods(), vec!["add".to_string()]);
        let requests = server.requests();
        let sent = request_value(&requests[0]);
        assert_eq!(
            sent["params"]["urls"],
            json!(["https://e.com/a.zip", "https://e.com/b.zip"])
        );
    }

    #[test]
    fn file_mode_json_adds_once_and_bad_lines_still_fail() {
        let links = TempLinks::new("https://e.com/a.zip\noops\n");
        let result = json!({
            "added": 1, "duplicates": 0, "invalid": 0,
            "results": [{"url": "https://e.com/a.zip", "status": "added", "message": "queued", "id": 61}]
        });
        let body = ok(result.clone());
        let server = ScriptedServer::start(move |_| Some(body.clone()));
        let client = test_client(server.port());
        let mut out = Vec::new();
        let mut err = Vec::new();
        let code = run_file_with_client(
            &client,
            &links.path_str(),
            false,
            true,
            &AddArgs::default(),
            &test_config(),
            &mut out,
            &mut err,
        )
        .expect("json file");
        assert_eq!(code, 1, "bad line fails even in json mode");
        let printed: Value = serde_json::from_slice(&out).expect("stdout is pure JSON");
        assert_eq!(printed, result);
        assert!(String::from_utf8(err)
            .unwrap()
            .contains("line 2: not a URL: oops"));
        assert_eq!(server.methods(), vec!["add".to_string()]);
    }

    #[test]
    fn file_mode_missing_all_bad_and_empty() {
        let client = test_client(9);

        let missing = JoinPathMissing;
        let mut out = Vec::new();
        let mut err = Vec::new();
        let error = run_file_with_client(
            &client,
            &missing.path_str(),
            false,
            false,
            &AddArgs::default(),
            &test_config(),
            &mut out,
            &mut err,
        )
        .expect_err("missing file");
        assert!(matches!(error, CliError::Usage(_)));
        assert_eq!(error.exit_code(), 2);

        // All lines bad: exit 1 without any RPC.
        let server = ScriptedServer::start(|_| Some(ok(json!({}))));
        let client = test_client(server.port());
        let links = TempLinks::new("nope\nalso-nope\n");
        let mut out = Vec::new();
        let mut err = Vec::new();
        let code = run_file_with_client(
            &client,
            &links.path_str(),
            false,
            false,
            &AddArgs::default(),
            &test_config(),
            &mut out,
            &mut err,
        )
        .expect("all bad");
        assert_eq!(code, 1);
        assert!(server.requests().is_empty());

        // Only comments/blanks: usage error.
        let links = TempLinks::new("# nothing here\n\n");
        let mut out = Vec::new();
        let mut err = Vec::new();
        let error = run_file_with_client(
            &client,
            &links.path_str(),
            false,
            false,
            &AddArgs::default(),
            &test_config(),
            &mut out,
            &mut err,
        )
        .expect_err("empty links file");
        assert!(matches!(error, CliError::Usage(_)));
    }

    // Helper producing a path that does not exist.
    struct JoinPathMissing;
    impl JoinPathMissing {
        fn path_str(&self) -> String {
            std::env::temp_dir()
                .join("zylra-follow-test-definitely-missing-links.txt")
                .to_str()
                .expect("utf8")
                .to_string()
        }
    }

    #[test]
    fn plain_and_tty_line_formatting() {
        let item = json!({"title": "Ubuntu ISO", "url": "https://e.com/ubuntu.iso"});
        let status = ItemStatus::Downloading {
            progress: 61.0,
            speed: "12.4 MB/s".into(),
            eta: "03:12".into(),
            downloaded: 610,
            total: 1000,
        };
        let plain = plain_line_for_item(&item, &status);
        assert_eq!(plain, "Ubuntu ISO: 61% 12.4 MB/s 03:12");

        // totalBytes == 0: downloaded bytes instead of a percent.
        let status0 = ItemStatus::Downloading {
            progress: 0.0,
            speed: "1.5 KB/s".into(),
            eta: String::new(),
            downloaded: 1536,
            total: 0,
        };
        assert_eq!(
            plain_line_for_item(&item, &status0),
            "Ubuntu ISO: 1.5 KB 1.5 KB/s"
        );

        assert_eq!(
            plain_line_for_item(&item, &ItemStatus::Waiting),
            "Ubuntu ISO: waiting"
        );
        assert_eq!(
            plain_line_for_item(&item, &ItemStatus::ReadingPlaylist),
            "Ubuntu ISO: reading playlist\u{2026}"
        );
        assert_eq!(
            plain_line_for_item(
                &item,
                &ItemStatus::Done {
                    path: "/dl/u.iso".into()
                }
            ),
            "Ubuntu ISO: done /dl/u.iso"
        );
        assert_eq!(
            plain_line_for_item(
                &item,
                &ItemStatus::Failed {
                    error: "HTTP 403".into()
                }
            ),
            "Ubuntu ISO: failed: HTTP 403"
        );

        // TTY line without colour: bar + percent + speed + eta within width.
        let line = tty_line_for_item(&item, &status, 80, false, false);
        assert!(!line.contains('\u{1b}'), "{line:?}");
        assert!(line.contains('█') && line.contains('░'), "{line}");
        assert!(line.contains("61% 12.4 MB/s 03:12"), "{line}");
        assert!(display_width(&line) <= 80, "{line}");

        // Long names are truncated by width; the status tail survives.
        let long_item = json!({"title": "a-very-long-download-name-that-goes-on-and-on.zip"});
        let line = tty_line_for_item(&long_item, &status, 40, false, false);
        assert!(display_width(&line) <= 40, "{line}");
        assert!(line.contains('…'), "{line}");
        assert!(line.contains("61%"), "{line}");

        // Colour variants: 256-colour and truecolor teal, reset afterwards.
        let line256 = tty_line_for_item(&item, &status, 80, true, false);
        assert!(line256.contains("\x1b[38;5;74m"), "{line256:?}");
        assert!(line256.contains("\x1b[0m"), "{line256:?}");
        let line24 = tty_line_for_item(&item, &status, 80, true, true);
        assert!(line24.contains("\x1b[38;2;63;176;196m"), "{line24:?}");

        // Paused TTY text keeps the two-space column from the spec.
        let paused = tty_line_for_item(
            &item,
            &ItemStatus::Paused { progress: 30.0 },
            80,
            false,
            false,
        );
        assert!(paused.contains("paused  30%"), "{paused}");

        // Colour choice from environment values.
        assert_eq!(color_choice(true, false, Some("truecolor")), (false, false));
        assert_eq!(color_choice(false, true, None), (false, false));
        assert_eq!(color_choice(false, false, Some("24bit")), (true, true));
        assert_eq!(color_choice(false, false, Some("TRUECOLOR")), (true, true));
        assert_eq!(color_choice(false, false, None), (true, false));
    }
}
