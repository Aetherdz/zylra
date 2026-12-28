//! Interactive terminal screen (`zy` in a terminal).
//!
//! Layout, top to bottom: header (Braille logo + version/extension status/hint
//! lines, or the compact `Z↓ Zylra <version>` header on narrow terminals and
//! `TERM=dumb`), the paste hint, the live list of unfinished items plus items
//! that finished during this session (`+N more` when they do not fit), and
//! the `› ` input line.
//!
//! RPC calls run on a worker thread (one `list` per second). The UI thread
//! only reads crossterm events, redraws its live region and talks to the
//! worker through channels.

use std::collections::HashSet;
use std::io::{self, BufRead, IsTerminal, Write};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use crossterm::cursor::{Hide, MoveToColumn, MoveUp, Show};
use crossterm::event::{self, Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use crossterm::execute;
use crossterm::terminal::{self, Clear, ClearType};
use serde_json::{json, Value};

use crate::args::{is_http_url, AddArgs, GlobalOpts};
use crate::error::{EXIT_OK, EXIT_USAGE};
use crate::ext;
use crate::logo;
use crate::rpc::{self, Endpoint, RpcClient};
use crate::text::{
    display_width, format_bytes, item_eta, item_name, item_speed, percent, sanitize, truncate_width,
};

const BAR_CELLS: usize = 20;
const MIN_NAME_COLS: usize = 8;
const NAME_COLUMN: usize = 30;
const NAME_GAP: usize = 3;
const LOGO_COLS: usize = logo::COLS;
const LOGO_GAP: usize = 2;
/// First logo line that carries header text (the 3 text lines are centred
/// vertically beside the logo).
const HEADER_TEXT_START: usize = (logo::LINES - 3) / 2;

// ---------------------------------------------------------------------------
// Input parsing
// ---------------------------------------------------------------------------

/// What the input line asks for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InputAction {
    /// All whitespace-separated tokens are URLs: submit them.
    Submit(Vec<String>),
    /// A token is not a URL; the payload is the error message.
    NotUrl(String),
    /// The line is exactly `ext`.
    Ext,
    /// The line is exactly `q`.
    Quit,
    /// Empty input (or only whitespace).
    Empty,
}

/// True only for an absolute `http://` or `https://` URL with a non-empty
/// host and without embedded credentials (the CLI contract never accepts
/// URLs with `user:pass@`).
fn is_valid_web_url(text: &str) -> bool {
    if !is_http_url(text) || text.chars().any(|ch| ch.is_whitespace() || ch.is_control()) {
        return false;
    }
    let Ok(parsed) = url::Url::parse(text) else {
        return false;
    };
    if parsed.scheme() != "http" && parsed.scheme() != "https" {
        return false;
    }
    if !parsed.host_str().is_some_and(|host| !host.is_empty()) {
        return false;
    }
    parsed.username().is_empty() && parsed.password().is_none()
}

/// Parse the input line. `ext` and `q` are commands; otherwise every
/// whitespace-separated token (spaces or newlines) must be an http(s) URL.
pub fn input_action(line: &str) -> InputAction {
    let trimmed = line.trim();
    if trimmed == "ext" {
        return InputAction::Ext;
    }
    if trimmed == "q" {
        return InputAction::Quit;
    }
    if trimmed.is_empty() {
        return InputAction::Empty;
    }
    let tokens: Vec<&str> = trimmed.split_whitespace().collect();
    for token in &tokens {
        if !is_valid_web_url(token) {
            return InputAction::NotUrl(not_url_message(token));
        }
    }
    InputAction::Submit(tokens.into_iter().map(str::to_string).collect())
}

/// One-line error for a token that is not a URL (sanitized).
pub fn not_url_message(token: &str) -> String {
    let token = sanitize(token);
    let host_part = token.split('/').next().unwrap_or(token.as_str());
    if !token.contains("://") && host_part.contains('.') && !host_part.starts_with('.') {
        format!("not a URL: {token} (did you mean https://{token}?)")
    } else {
        format!("not a URL: {token}")
    }
}

/// The clipboard candidate must be a single http(s) URL (trimmed, no
/// internal whitespace or control characters). Returns it only then.
pub fn clipboard_url(candidate: &str) -> Option<String> {
    let trimmed = candidate.trim();
    if trimmed.is_empty() {
        return None;
    }
    if trimmed
        .chars()
        .any(|ch| ch.is_control() || ch.is_whitespace())
    {
        return None;
    }
    if is_valid_web_url(trimmed) {
        Some(trimmed.to_string())
    } else {
        None
    }
}

// ---------------------------------------------------------------------------
// Header lines
// ---------------------------------------------------------------------------

/// Header lines: the Braille logo (or the compact `Z↓ Zylra <version>` line
/// when the terminal is narrower than 60 columns) with the version line,
/// extension status line and the downloads hint beside it. `ColorMode::None`
/// keeps the Braille logo uncoloured (`NO_COLOR`).
#[cfg(test)]
pub fn header_lines(
    version: &str,
    status: &str,
    mode: logo::ColorMode,
    width: usize,
) -> Vec<String> {
    header_lines_for(version, status, mode, width, false)
}

/// Same as [`header_lines`] with an explicit `dumb` flag (`TERM=dumb` hides
/// the logo and falls back to the compact line).
pub fn header_lines_for(
    version: &str,
    status: &str,
    mode: logo::ColorMode,
    width: usize,
    dumb: bool,
) -> Vec<String> {
    let version = sanitize(version).trim().to_string();
    if dumb || width < 60 {
        return vec![logo::render_compact(&version)];
    }
    let logo_lines = logo::render(mode);
    let version_text = format!("Zylra {version}");
    let status_text = sanitize(status).trim().to_string();
    let hint_text = "Downloads keep running after you quit".to_string();
    let text_budget = width.saturating_sub(LOGO_COLS + LOGO_GAP);
    let mut out = Vec::with_capacity(logo::LINES);
    for (i, logo_line) in logo_lines.iter().enumerate() {
        let text = if i == HEADER_TEXT_START {
            version_text.as_str()
        } else if i == HEADER_TEXT_START + 1 {
            status_text.as_str()
        } else if i == HEADER_TEXT_START + 2 {
            hint_text.as_str()
        } else {
            ""
        };
        if text.is_empty() || text_budget == 0 {
            out.push(logo_line.clone());
            continue;
        }
        let pad = LOGO_COLS.saturating_sub(logo::line_width(i)) + LOGO_GAP;
        let text = truncate_width(text, text_budget);
        let mut line = format!("{logo_line}{}{text}", " ".repeat(pad));
        while line.ends_with(' ') {
            let _ = line.pop();
        }
        out.push(line);
    }
    out
}

/// The clipboard hint line, truncated to `width`.
pub fn clipboard_hint_line(url: &str, width: usize) -> String {
    let clean = sanitize(url.trim());
    let prefix = "Enter: download the link in your clipboard (";
    let suffix = ")";
    let fixed = display_width(prefix) + display_width(suffix);
    let full = format!("{prefix}{clean}{suffix}");
    if width <= fixed {
        return truncate_width(&full, width);
    }
    let budget = width - fixed;
    let shown = truncate_width(&clean, budget);
    let line = format!("{prefix}{shown}{suffix}");
    if display_width(&line) > width {
        truncate_width(&line, width)
    } else {
        line
    }
}

// ---------------------------------------------------------------------------
// List lines
// ---------------------------------------------------------------------------

/// Symbol for an item status.
pub fn symbol_for_status(status: &str) -> char {
    match status {
        "downloading" => '↓',
        "completed" => '√',
        "error" | "canceled" | "removed" => '×',
        _ => '○',
    }
}

/// True for terminal statuses: completed, error, canceled, removed.
pub fn is_terminal_status(status: &str) -> bool {
    matches!(status, "completed" | "error" | "canceled" | "removed")
}

fn status_of(item: &Value) -> String {
    item.get("status")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string()
}

/// Item id as a string (accepts JSON strings and numbers).
pub fn item_id(item: &Value) -> String {
    match item.get("id") {
        Some(Value::String(id)) => id.clone(),
        Some(Value::Number(id)) => id.to_string(),
        _ => String::new(),
    }
}

/// A progress bar of 20 cells built from `█` and `░`.
fn bar_string(progress: f64) -> String {
    let filled = ((progress / 100.0) * BAR_CELLS as f64).round() as usize;
    let filled = filled.min(BAR_CELLS);
    format!("{}{}", "█".repeat(filled), "░".repeat(BAR_CELLS - filled))
}

/// One text line for a list item composed to at most `width` columns,
/// without colour.
pub fn format_list_line(item: &Value, width: usize) -> String {
    format_list_line_mode(item, width, logo::ColorMode::None)
}

/// One text line for a list item composed to at most `width` columns. The
/// progress bar is teal in colour modes; everything else uses the default
/// colour.
pub fn format_list_line_mode(item: &Value, width: usize, mode: logo::ColorMode) -> String {
    if width == 0 {
        return String::new();
    }
    let status = status_of(item);
    let symbol = symbol_for_status(&status);
    let name = item_name(item);

    let mut detail_plain = String::new();
    let mut detail_colored = String::new();

    match status.as_str() {
        "downloading" => {
            let total = item.get("totalBytes").and_then(Value::as_u64).unwrap_or(0);
            let progress = percent(item).unwrap_or(0.0);
            if total > 0 {
                let mut parts = vec![format!("{}%", progress.round() as u64)];
                let speed = item_speed(item);
                if !speed.is_empty() {
                    parts.push(speed);
                }
                let eta = item_eta(item);
                if !eta.is_empty() {
                    parts.push(eta);
                }
                let suffix = parts.join("  ");
                let bar_detail_width = BAR_CELLS + NAME_GAP + display_width(&suffix);
                if width >= 2 + NAME_GAP + MIN_NAME_COLS + bar_detail_width {
                    let bar = bar_string(progress);
                    detail_plain = format!("{bar}   {suffix}");
                    detail_colored = if mode == logo::ColorMode::None {
                        detail_plain.clone()
                    } else {
                        let teal = logo::sgr_fg(mode, logo::BAR_COLOR);
                        format!("{teal}{bar}\x1b[0m   {suffix}")
                    };
                } else {
                    detail_plain = suffix.clone();
                    detail_colored = suffix;
                }
            } else {
                let downloaded = item
                    .get("downloadedBytes")
                    .and_then(Value::as_u64)
                    .unwrap_or(0);
                let bytes = format_bytes(downloaded);
                detail_plain = bytes.clone();
                detail_colored = bytes;
            }
        }
        "completed" => {
            let path = sanitize(item.get("filePath").and_then(Value::as_str).unwrap_or(""));
            detail_plain = format!("done  {path}").trim_end().to_string();
            detail_colored = detail_plain.clone();
        }
        "error" => {
            let message = sanitize(item.get("error").and_then(Value::as_str).unwrap_or(""));
            detail_plain = format!("failed: {message}").trim_end().to_string();
            detail_colored = detail_plain.clone();
        }
        "canceled" => {
            detail_plain = "canceled".to_string();
            detail_colored = detail_plain.clone();
        }
        "removed" => {
            detail_plain = "removed".to_string();
            detail_colored = detail_plain.clone();
        }
        "expanding" => {
            detail_plain = "reading playlist…".to_string();
            detail_colored = detail_plain.clone();
        }
        "paused" => {
            let text = match percent(item) {
                Some(value) => format!("paused  {}%", value.round() as u64),
                None => "paused".to_string(),
            };
            detail_plain = text.clone();
            detail_colored = text;
        }
        "queued" | "scheduled" => {
            detail_plain = "waiting".to_string();
            detail_colored = detail_plain.clone();
        }
        _ => {}
    }

    compose_line(symbol, &name, &detail_plain, &detail_colored, width)
}

fn compose_line(
    symbol: char,
    name: &str,
    detail_plain: &str,
    detail_colored: &str,
    width: usize,
) -> String {
    let prefix = format!("{symbol} ");
    let prefix_w = display_width(&prefix);
    if prefix_w >= width {
        return truncate_width(&format!("{symbol} {name}"), width);
    }
    let name_only = |budget: usize| -> String {
        if budget == 0 {
            format!("{symbol} ")
        } else {
            format!("{prefix}{}", truncate_width(name, budget))
        }
    };
    if detail_plain.is_empty() {
        return name_only(width - prefix_w);
    }

    // Truncate the detail to leave a little room for the name.
    let min_name = MIN_NAME_COLS.min(width / 4).max(1);
    let max_detail = width.saturating_sub(prefix_w + NAME_GAP + min_name);
    let (plain, colored): (String, String) = if display_width(detail_plain) > max_detail {
        let cut = truncate_width(detail_plain, max_detail);
        (cut.clone(), cut)
    } else {
        (detail_plain.to_string(), detail_colored.to_string())
    };
    let detail_w = display_width(&plain);
    let available = width.saturating_sub(prefix_w + detail_w);
    if available <= NAME_GAP {
        return name_only(width - prefix_w);
    }
    let name_col = NAME_COLUMN.min(available - NAME_GAP).max(1);
    let shown = truncate_width(name, name_col);
    let shown_w = display_width(&shown);
    let pad = name_col.saturating_sub(shown_w) + NAME_GAP;
    format!("{prefix}{shown}{}{colored}", " ".repeat(pad))
}

/// `+N more` line for overflow items.
pub fn plus_more(count: usize) -> String {
    format!("+{count} more")
}

/// How many items to show and how many overflow, for `rows` available lines
/// (one of them is used by the `+N more` line when overflowing).
pub fn list_window(total: usize, rows: usize) -> (usize, usize) {
    if rows == 0 {
        (0, 0)
    } else if total <= rows {
        (total, 0)
    } else {
        let shown = rows - 1;
        (shown, total - shown)
    }
}

// ---------------------------------------------------------------------------
// Session tracking (finished-this-session items stay visible)
// ---------------------------------------------------------------------------

fn tracking_key(item: &Value) -> String {
    let id = item_id(item);
    if !id.is_empty() {
        return id;
    }
    let url = item.get("url").and_then(Value::as_str).unwrap_or("");
    format!("url:{url}")
}

/// Keep every unfinished item plus the items that finished during this
/// session. `seen` collects the ids of items that were unfinished.
pub fn visible_items(items: Vec<Value>, seen: &mut HashSet<String>) -> Vec<Value> {
    let mut unfinished = Vec::new();
    let mut finished = Vec::new();
    for item in items {
        let key = tracking_key(&item);
        let status = status_of(&item);
        if is_terminal_status(&status) {
            if seen.contains(&key) {
                finished.push(item);
            }
        } else {
            seen.insert(key);
            unfinished.push(item);
        }
    }
    // Unfinished in queue order first, then items that finished this session.
    unfinished.extend(finished);
    unfinished
}

// ---------------------------------------------------------------------------
// Key handling
// ---------------------------------------------------------------------------

/// What a key press asked the runtime to do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KeyAction {
    None,
    Quit,
    Ext,
    Submit(Vec<String>),
    /// Enter with an empty input line: handle the clipboard URL.
    EnterEmpty,
    NotUrl(String),
}

/// Apply one key event to the input buffer and return what the runtime
/// should do. Only `KeyEventKind::Press` is handled (Windows also delivers
/// release events, which must not type a character twice).
pub fn handle_key_event(input: &mut String, key: KeyEvent) -> KeyAction {
    if key.kind != KeyEventKind::Press {
        return KeyAction::None;
    }
    let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
    match key.code {
        KeyCode::Esc => KeyAction::Quit,
        KeyCode::Enter => {
            let line = input.trim().to_string();
            input.clear();
            match input_action(&line) {
                InputAction::Submit(urls) => KeyAction::Submit(urls),
                InputAction::NotUrl(message) => KeyAction::NotUrl(message),
                InputAction::Ext => KeyAction::Ext,
                InputAction::Quit => KeyAction::Quit,
                InputAction::Empty => KeyAction::EnterEmpty,
            }
        }
        KeyCode::Char(ch) if ctrl => match ch.to_ascii_lowercase() {
            'c' => KeyAction::Quit,
            'u' => {
                input.clear();
                KeyAction::None
            }
            'd' => {
                if input.trim().is_empty() {
                    KeyAction::Quit
                } else {
                    KeyAction::None
                }
            }
            _ => KeyAction::None,
        },
        KeyCode::Char(ch) if !key.modifiers.contains(KeyModifiers::ALT) => {
            if !ch.is_control() {
                input.push(ch);
            }
            KeyAction::None
        }
        KeyCode::Backspace => {
            let _ = input.pop();
            KeyAction::None
        }
        _ => KeyAction::None,
    }
}

/// Insert pasted text into the input buffer. Newlines become spaces so Enter
/// submits the whole paste; control characters (including ESC) are dropped.
pub fn paste_into(input: &mut String, text: &str) {
    for ch in text.chars() {
        match ch {
            '\r' => {}
            '\n' => input.push(' '),
            _ if ch.is_control() => {}
            _ => input.push(ch),
        }
    }
}

/// Keep the tail of `text` that fits in `max_width` columns, prefixed with
/// `…` when truncated (the cursor sits at the end of the input line).
fn tail_width(text: &str, max_width: usize) -> String {
    if max_width == 0 {
        return String::new();
    }
    if display_width(text) <= max_width {
        return text.to_string();
    }
    let budget = max_width - 1;
    let mut used = 0usize;
    let mut chars: Vec<char> = Vec::new();
    for ch in text.chars().rev() {
        let w = display_width(&ch.to_string());
        if used + w > budget {
            break;
        }
        used += w;
        chars.push(ch);
    }
    let mut out = String::new();
    out.push('…');
    for ch in chars.into_iter().rev() {
        out.push(ch);
    }
    out
}

// ---------------------------------------------------------------------------
// Screen state and frame
// ---------------------------------------------------------------------------

struct Screen {
    version: String,
    status_line: Option<String>,
    outdated: bool,
    mode: logo::ColorMode,
    dumb: bool,
    width: usize,
    height: usize,
    items: Vec<Value>,
    seen: HashSet<String>,
    notices: Vec<String>,
    clipboard_hint: Option<String>,
    input: String,
    connection_lost: Option<String>,
}

impl Screen {
    fn new(
        version: String,
        status_line: Option<String>,
        outdated: bool,
        mode: logo::ColorMode,
        dumb: bool,
        width: usize,
        height: usize,
    ) -> Self {
        let mut notices = Vec::new();
        if outdated {
            notices.push(ext::NEEDS_UPDATE.to_string());
        }
        Screen {
            version,
            status_line,
            outdated,
            mode,
            dumb,
            width: width.max(1),
            height: height.max(1),
            items: Vec::new(),
            seen: HashSet::new(),
            notices,
            clipboard_hint: None,
            input: String::new(),
            connection_lost: None,
        }
    }

    fn push_notice(&mut self, message: String) {
        if self.notices.last() == Some(&message) {
            return;
        }
        self.notices.push(message);
        if self.notices.len() > 3 {
            let drop_count = self.notices.len() - 3;
            self.notices.drain(0..drop_count);
        }
    }

    fn set_status_line(&mut self, line: String) {
        if self.status_line.as_deref() == Some(line.as_str()) && !self.outdated {
            return;
        }
        let changed = self.status_line.as_deref() != Some(line.as_str());
        self.outdated = false;
        self.status_line = Some(line.clone());
        if changed {
            let notice = if line.starts_with('●') {
                "Browser extension connected.".to_string()
            } else {
                line
            };
            self.push_notice(notice);
        }
    }

    fn mark_outdated(&mut self) {
        if self.outdated {
            return;
        }
        self.outdated = true;
        self.status_line = None;
        self.push_notice(ext::NEEDS_UPDATE.to_string());
    }

    fn apply(&mut self, update: WorkerUpdate) {
        match update {
            WorkerUpdate::List(items) => {
                self.connection_lost = None;
                self.items = visible_items(items, &mut self.seen);
            }
            WorkerUpdate::ExtStatusLine(line) => self.set_status_line(line),
            WorkerUpdate::ExtStatusUnknown => self.mark_outdated(),
            WorkerUpdate::ConnectionLost(message) => self.connection_lost = Some(message),
            WorkerUpdate::Notice(message) => self.push_notice(message),
        }
    }

    fn input_line(&self) -> String {
        let prompt = match self.mode {
            logo::ColorMode::None => "› ".to_string(),
            mode => format!("{}› \x1b[0m", logo::sgr_fg(mode, logo::PROMPT_COLOR)),
        };
        let budget = self.width.saturating_sub(2);
        let shown = tail_width(&self.input, budget);
        format!("{prompt}{shown}")
    }

    fn frame(&self) -> Vec<String> {
        let width = self.width.max(1);
        let height = self.height.max(1);
        let status = self.status_line.as_deref().unwrap_or("");
        let mut fixed: Vec<String> =
            header_lines_for(&self.version, status, self.mode, width, self.dumb);
        fixed.push(truncate_width(
            "Paste one or more links and press Enter. Esc quits.",
            width,
        ));
        if let Some(url) = self
            .clipboard_hint
            .as_ref()
            .filter(|_| self.input.trim().is_empty())
        {
            fixed.push(clipboard_hint_line(url, width));
        }

        let mut notice_lines: Vec<String> = Vec::new();
        let mut notice_budget = height.saturating_sub(fixed.len() + 1);
        if let Some(lost) = &self.connection_lost {
            if notice_budget > 0 {
                notice_lines.push(truncate_width(lost, width));
                notice_budget -= 1;
            }
        }
        for notice in self.notices.iter().rev().take(2).rev() {
            if notice_budget == 0 {
                break;
            }
            notice_lines.push(truncate_width(notice, width));
            notice_budget -= 1;
        }

        let mut lines = fixed;
        let rows = height.saturating_sub(lines.len() + notice_lines.len() + 1);
        let (shown, extra) = list_window(self.items.len(), rows);
        for item in self.items.iter().take(shown) {
            lines.push(format_list_line_mode(item, width, self.mode));
        }
        if extra > 0 {
            lines.push(plus_more(extra));
        }
        lines.extend(notice_lines);
        let input_line = self.input_line();
        lines.push(input_line.clone());

        if lines.len() > height {
            let _ = lines.pop();
            lines.truncate(height.saturating_sub(1));
            if height >= 1 {
                lines.push(input_line);
            }
        }
        lines
    }
}

// ---------------------------------------------------------------------------
// Worker thread
// ---------------------------------------------------------------------------

#[derive(Debug)]
enum WorkerRequest {
    Submit(Vec<String>),
}

#[derive(Debug)]
enum WorkerUpdate {
    List(Vec<Value>),
    ExtStatusLine(String),
    ExtStatusUnknown,
    ConnectionLost(String),
    Notice(String),
}

fn poll_once(client: &RpcClient, tx: &mpsc::Sender<WorkerUpdate>) {
    match client.call("list", json!({})) {
        Ok(value) => {
            let items = value
                .get("items")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();
            let _ = tx.send(WorkerUpdate::List(items));
        }
        Err(_) => {
            let _ = tx.send(WorkerUpdate::ConnectionLost(
                "Connection to Zylra lost. Retrying…".to_string(),
            ));
        }
    }
    match client.call("ext_status", json!({})) {
        Ok(value) => match ext::format_status(&value) {
            Ok(line) => {
                let _ = tx.send(WorkerUpdate::ExtStatusLine(line));
            }
            Err(_) => {
                let _ = tx.send(WorkerUpdate::ExtStatusUnknown);
            }
        },
        Err(error) => {
            if ext::is_unknown_method(&error) {
                let _ = tx.send(WorkerUpdate::ExtStatusUnknown);
            }
        }
    }
}

fn worker_loop(
    client: RpcClient,
    req_rx: mpsc::Receiver<WorkerRequest>,
    tx: mpsc::Sender<WorkerUpdate>,
) {
    poll_once(&client, &tx);
    let mut next_tick = Instant::now() + Duration::from_secs(1);
    loop {
        let wait = next_tick.saturating_duration_since(Instant::now());
        match req_rx.recv_timeout(wait) {
            Ok(WorkerRequest::Submit(urls)) => {
                for url in urls {
                    let args = AddArgs {
                        urls: vec![url.clone()],
                        ..AddArgs::default()
                    };
                    let params = args.params_for_url(&url);
                    if let Err(error) = client.call("add", params) {
                        let _ = tx.send(WorkerUpdate::Notice(format!(
                            "Could not add link: {}",
                            sanitize(&error.display_message())
                        )));
                    }
                }
                poll_once(&client, &tx);
                next_tick = Instant::now() + Duration::from_secs(1);
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {
                poll_once(&client, &tx);
                next_tick = Instant::now() + Duration::from_secs(1);
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => return,
        }
    }
}

// ---------------------------------------------------------------------------
// Terminal guard (raw mode, bracketed paste, cursor, panic hook)
// ---------------------------------------------------------------------------

static TERMINAL_OWNED: AtomicBool = AtomicBool::new(false);

fn restore_terminal() {
    let _ = terminal::disable_raw_mode();
    let mut stdout = io::stdout();
    #[cfg(not(windows))]
    {
        let _ = execute!(stdout, crossterm::event::DisableBracketedPaste);
    }
    let _ = execute!(stdout, Show, crossterm::style::ResetColor);
    let _ = stdout.write_all(b"\x1b[0m\r\n");
    let _ = stdout.flush();
}

fn install_panic_hook() {
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        if TERMINAL_OWNED.swap(false, Ordering::SeqCst) {
            restore_terminal();
        }
        previous(info);
    }));
}

struct TerminalGuard;

impl TerminalGuard {
    fn enter() -> io::Result<Self> {
        terminal::enable_raw_mode()?;
        #[cfg(not(windows))]
        {
            if let Err(error) = execute!(io::stdout(), crossterm::event::EnableBracketedPaste) {
                let _ = terminal::disable_raw_mode();
                return Err(error);
            }
        }
        TERMINAL_OWNED.store(true, Ordering::SeqCst);
        Ok(Self)
    }
}

impl Drop for TerminalGuard {
    fn drop(&mut self) {
        if TERMINAL_OWNED.swap(false, Ordering::SeqCst) {
            restore_terminal();
        }
    }
}

// ---------------------------------------------------------------------------
// Drawing
// ---------------------------------------------------------------------------

/// Erase the live region and leave the cursor at its top-left cell, so plain
/// output (such as `ext` setup instructions) starts where the screen was.
fn clear_live_region(stdout: &mut io::Stdout, drawn: usize) {
    if drawn > 1 {
        let _ = execute!(stdout, MoveUp((drawn - 1) as u16));
    }
    let _ = execute!(
        stdout,
        MoveToColumn(0),
        Clear(ClearType::FromCursorDown),
        crossterm::style::ResetColor
    );
}

fn draw(frame: &[String], drawn: &mut usize) {
    let mut stdout = io::stdout();
    let _ = execute!(stdout, Hide);
    if *drawn > 1 {
        let _ = execute!(stdout, MoveUp((*drawn - 1) as u16));
    }
    let _ = execute!(stdout, MoveToColumn(0), Clear(ClearType::FromCursorDown));
    for (index, line) in frame.iter().enumerate() {
        if index > 0 {
            let _ = stdout.write_all(b"\r\n");
        }
        let _ = write!(stdout, "{line}");
    }
    let _ = write!(stdout, "\x1b[0m");
    let _ = execute!(stdout, Show);
    let _ = stdout.flush();
    *drawn = frame.len();
}

// ---------------------------------------------------------------------------
// Clipboard helpers
// ---------------------------------------------------------------------------

fn read_clipboard_url(clipboard: &mut Option<arboard::Clipboard>) -> Option<String> {
    let clipboard = clipboard.as_mut()?;
    let text = clipboard.get_text().ok()?;
    clipboard_url(&text)
}

fn refresh_clipboard_hint(
    clipboard: &mut Option<arboard::Clipboard>,
    screen: &mut Screen,
    added: &HashSet<String>,
) {
    match read_clipboard_url(clipboard) {
        Some(url) if !added.contains(&url) => screen.clipboard_hint = Some(url),
        _ => screen.clipboard_hint = None,
    }
}

fn submit_urls(urls: &[String], added: &mut HashSet<String>, req_tx: &mpsc::Sender<WorkerRequest>) {
    for url in urls {
        added.insert(url.clone());
    }
    let _ = req_tx.send(WorkerRequest::Submit(urls.to_vec()));
}

// ---------------------------------------------------------------------------
// Startup queries
// ---------------------------------------------------------------------------

fn app_version(endpoint: &Endpoint) -> String {
    if let Ok(result) = endpoint.client().call("version", json!({})) {
        let version = result
            .get("version")
            .and_then(Value::as_str)
            .or_else(|| result.as_str());
        if let Some(version) = version {
            let version = sanitize(version).trim().to_string();
            if !version.is_empty() {
                return version;
            }
        }
    }
    env!("CARGO_PKG_VERSION").to_string()
}

fn fetch_status(endpoint: &Endpoint) -> (Option<String>, bool) {
    match endpoint.client().call("ext_status", json!({})) {
        Ok(result) => match ext::format_status(&result) {
            Ok(line) => (Some(line), false),
            Err(_) => (None, true),
        },
        Err(error) => {
            if ext::is_unknown_method(&error) {
                (None, true)
            } else {
                (None, false)
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Entry point
// ---------------------------------------------------------------------------

pub fn run(global: &GlobalOpts) -> i32 {
    if !io::stdin().is_terminal() || !io::stdout().is_terminal() {
        let message = crate::error::usage("missing command (try `zylra-cli --help`)");
        let _ = writeln!(io::stderr(), "{}", message.display_message());
        return EXIT_USAGE;
    }
    let mode = logo::detect_color_mode();
    let dumb = !logo::logo_enabled();
    let endpoint = match rpc::connect_auto(global) {
        Ok(endpoint) => endpoint,
        Err(error) => {
            let _ = writeln!(io::stderr(), "{}", error.display_message());
            return error.exit_code();
        }
    };
    let version = app_version(&endpoint);
    let (status_line, outdated) = fetch_status(&endpoint);

    if dumb {
        return run_plain(global, &endpoint, &version, status_line, outdated);
    }

    install_panic_hook();
    let guard = match TerminalGuard::enter() {
        Ok(guard) => guard,
        Err(_) => {
            return run_plain(global, &endpoint, &version, status_line, outdated);
        }
    };

    let (width, height) = terminal::size()
        .map(|(w, h)| (w as usize, h as usize))
        .unwrap_or((80, 24));

    let (tx, rx) = mpsc::channel::<WorkerUpdate>();
    let (req_tx, req_rx) = mpsc::channel::<WorkerRequest>();
    let client = endpoint.client();
    let worker = std::thread::spawn(move || worker_loop(client, req_rx, tx));

    let mut clipboard = arboard::Clipboard::new().ok();
    let mut added: HashSet<String> = HashSet::new();
    let mut screen = Screen::new(version, status_line, outdated, mode, false, width, height);
    if let Some(url) = read_clipboard_url(&mut clipboard) {
        screen.clipboard_hint = Some(url);
    }

    let mut drawn = 0usize;
    let mut quit = false;
    let mut pending_ext = false;

    while !quit {
        while let Ok(update) = rx.try_recv() {
            screen.apply(update);
        }

        if pending_ext {
            pending_ext = false;
            // Leave the screen cleanly, run the setup flow with plain
            // stdin/stdout, then return to raw mode and redraw below.
            let _ = terminal::disable_raw_mode();
            let mut stdout = io::stdout();
            #[cfg(not(windows))]
            let _ = execute!(stdout, crossterm::event::DisableBracketedPaste);
            let _ = execute!(stdout, Show, crossterm::style::ResetColor);
            clear_live_region(&mut stdout, drawn);
            let _ = stdout.flush();
            let mut stderr = io::stderr();
            let _ = ext::run(global, None, &mut stdout, &mut stderr);
            let _ = terminal::enable_raw_mode();
            #[cfg(not(windows))]
            let _ = execute!(io::stdout(), crossterm::event::EnableBracketedPaste);
            drawn = 0;
        }

        let frame = screen.frame();
        draw(&frame, &mut drawn);

        if event::poll(Duration::from_millis(150)).unwrap_or(false) {
            match event::read() {
                Ok(Event::Key(key)) => match handle_key_event(&mut screen.input, key) {
                    KeyAction::None => {}
                    KeyAction::Quit => quit = true,
                    KeyAction::Ext => pending_ext = true,
                    KeyAction::NotUrl(message) => screen.push_notice(message),
                    KeyAction::Submit(urls) => {
                        submit_urls(&urls, &mut added, &req_tx);
                        refresh_clipboard_hint(&mut clipboard, &mut screen, &added);
                    }
                    KeyAction::EnterEmpty => {
                        let candidate = read_clipboard_url(&mut clipboard);
                        screen.clipboard_hint = None;
                        if let Some(url) = candidate.filter(|url| !added.contains(url.as_str())) {
                            added.insert(url.clone());
                            let _ = req_tx.send(WorkerRequest::Submit(vec![url]));
                            refresh_clipboard_hint(&mut clipboard, &mut screen, &added);
                        }
                    }
                },
                Ok(Event::Resize(w, h)) => {
                    screen.width = (w as usize).max(1);
                    screen.height = (h as usize).max(1);
                }
                Ok(Event::Paste(text)) => paste_into(&mut screen.input, &text),
                _ => {}
            }
        }
    }

    drop(req_tx);
    drop(guard);
    let running = screen
        .items
        .iter()
        .filter(|item| !is_terminal_status(&status_of(item)))
        .count();
    let mut out = io::stdout();
    if running > 0 {
        let _ = writeln!(out, "{running} downloads still running.");
    } else {
        let _ = writeln!(out, "No downloads running.");
    }
    let _ = out.flush();
    drop(worker);
    EXIT_OK
}

// ---------------------------------------------------------------------------
// Plain line-mode fallback (TERM=dumb or raw mode unavailable)
// ---------------------------------------------------------------------------

fn run_plain(
    global: &GlobalOpts,
    endpoint: &Endpoint,
    version: &str,
    status_line: Option<String>,
    outdated: bool,
) -> i32 {
    use std::collections::HashMap;

    let (tx, rx) = mpsc::channel::<WorkerUpdate>();
    let (req_tx, req_rx) = mpsc::channel::<WorkerRequest>();
    let client = endpoint.client();
    let worker = std::thread::spawn(move || worker_loop(client, req_rx, tx));

    let (line_tx, line_rx) = mpsc::channel::<String>();
    let _line_reader = std::thread::spawn(move || {
        let stdin = io::stdin();
        for line in stdin.lock().lines() {
            match line {
                Ok(line) => {
                    if line_tx.send(line).is_err() {
                        break;
                    }
                }
                Err(_) => break,
            }
        }
    });

    let mut out = io::stdout();
    let mut err = io::stderr();
    let _ = writeln!(out, "{}", logo::render_compact(sanitize(version).trim()));
    let mut status_line = status_line;
    let mut outdated = outdated;
    if let Some(status) = &status_line {
        let _ = writeln!(out, "{status}");
    }
    if outdated {
        let _ = writeln!(out, "{}", ext::NEEDS_UPDATE);
    }
    let _ = writeln!(
        out,
        "Paste one or more links and press Enter. Type q and Enter to quit."
    );
    let _ = out.flush();

    let mut seen = HashSet::new();
    let mut added: HashSet<String> = HashSet::new();
    let mut items: Vec<Value> = Vec::new();
    let mut printed: HashMap<String, String> = HashMap::new();
    let mut clipboard = arboard::Clipboard::new().ok();
    let mut connection_lost = false;

    loop {
        while let Ok(update) = rx.try_recv() {
            match update {
                WorkerUpdate::List(list) => {
                    connection_lost = false;
                    items = visible_items(list, &mut seen);
                    let width = terminal::size()
                        .map(|(w, _)| (w as usize).max(1))
                        .unwrap_or(80);
                    for item in &items {
                        let id = tracking_key(item);
                        let status = status_of(item);
                        if printed.get(&id) != Some(&status) {
                            let line = format_list_line(item, width);
                            let _ = writeln!(out, "{line}");
                            let _ = out.flush();
                            let _ = printed.insert(id, status);
                        }
                    }
                }
                WorkerUpdate::ExtStatusLine(line) => {
                    if status_line.as_deref() != Some(line.as_str()) {
                        let notice = if line.starts_with('●') {
                            "Browser extension connected.".to_string()
                        } else {
                            line.clone()
                        };
                        status_line = Some(line);
                        outdated = false;
                        let _ = writeln!(out, "{notice}");
                        let _ = out.flush();
                    }
                }
                WorkerUpdate::ExtStatusUnknown => {
                    if !outdated {
                        outdated = true;
                        status_line = None;
                        let _ = writeln!(out, "{}", ext::NEEDS_UPDATE);
                        let _ = out.flush();
                    }
                }
                WorkerUpdate::ConnectionLost(message) => {
                    if !connection_lost {
                        connection_lost = true;
                        let _ = writeln!(out, "{message}");
                        let _ = out.flush();
                    }
                }
                WorkerUpdate::Notice(message) => {
                    let _ = writeln!(out, "{message}");
                    let _ = out.flush();
                }
            }
        }

        match line_rx.recv_timeout(Duration::from_millis(150)) {
            Ok(line) => match input_action(&line) {
                InputAction::Submit(urls) => {
                    for url in &urls {
                        added.insert(url.clone());
                    }
                    let _ = req_tx.send(WorkerRequest::Submit(urls));
                }
                InputAction::Ext => {
                    let _ = ext::run(global, None, &mut out, &mut err);
                }
                InputAction::Quit => break,
                InputAction::NotUrl(message) => {
                    let _ = writeln!(out, "{message}");
                    let _ = out.flush();
                }
                InputAction::Empty => {
                    let candidate = read_clipboard_url(&mut clipboard);
                    if let Some(url) = candidate.filter(|url| !added.contains(url.as_str())) {
                        added.insert(url.clone());
                        let _ = req_tx.send(WorkerRequest::Submit(vec![url]));
                    }
                }
            },
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        }
    }

    drop(req_tx);
    drop(worker);
    let running = items
        .iter()
        .filter(|item| !is_terminal_status(&status_of(item)))
        .count();
    if running > 0 {
        let _ = writeln!(out, "{running} downloads still running.");
    } else {
        let _ = writeln!(out, "No downloads running.");
    }
    let _ = out.flush();
    EXIT_OK
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn strip_ansi(text: &str) -> String {
        let mut out = String::new();
        let mut chars = text.chars().peekable();
        while let Some(ch) = chars.next() {
            if ch == '\x1b' {
                // Skip CSI sequence up to its final byte.
                if chars.peek() == Some(&'[') {
                    chars.next();
                    for next in chars.by_ref() {
                        if ('@'..='~').contains(&next) {
                            break;
                        }
                    }
                }
            } else {
                out.push(ch);
            }
        }
        out
    }

    #[test]
    fn input_action_parses_urls_and_commands() {
        assert_eq!(
            input_action("https://a.com/x https://b.com/y"),
            InputAction::Submit(vec![
                "https://a.com/x".to_string(),
                "https://b.com/y".to_string()
            ])
        );
        assert_eq!(
            input_action("https://a.com/x\nhttps://b.com/y"),
            InputAction::Submit(vec![
                "https://a.com/x".to_string(),
                "https://b.com/y".to_string()
            ])
        );
        assert_eq!(
            input_action("foo"),
            InputAction::NotUrl("not a URL: foo".to_string())
        );
        assert_eq!(
            input_action("example.com/a.zip"),
            InputAction::NotUrl(
                "not a URL: example.com/a.zip (did you mean https://example.com/a.zip?)"
                    .to_string()
            )
        );
        assert_eq!(
            input_action("https://a.com/x foo"),
            InputAction::NotUrl("not a URL: foo".to_string())
        );
        assert_eq!(input_action("ext"), InputAction::Ext);
        assert_eq!(input_action("  ext  "), InputAction::Ext);
        assert_eq!(input_action("q"), InputAction::Quit);
        assert_eq!(input_action("   "), InputAction::Empty);
        assert_eq!(input_action(""), InputAction::Empty);

        // URLs with embedded credentials or a missing host are rejected.
        assert!(matches!(
            input_action("https://user:pass@example.com/a.zip"),
            InputAction::NotUrl(message) if message.contains("not a URL")
        ));
        assert!(matches!(
            input_action("https://user@example.com/a.zip"),
            InputAction::NotUrl(message) if message.contains("not a URL")
        ));
        assert!(matches!(
            input_action("https://"),
            InputAction::NotUrl(message) if message.contains("not a URL")
        ));
    }

    #[test]
    fn not_url_message_sanitizes_remote_text() {
        let message = not_url_message("bad\u{1b}[31m.com");
        assert!(!message.contains('\x1b'), "{message:?}");
        assert!(message.contains("not a URL: bad[31m.com"), "{message:?}");
    }

    #[test]
    fn clipboard_url_gates_single_http_urls() {
        assert_eq!(
            clipboard_url("https://example.com/a.zip"),
            Some("https://example.com/a.zip".to_string())
        );
        assert_eq!(clipboard_url("not a url"), None);
        assert_eq!(clipboard_url("https://a.com/x https://b.com"), None);
        assert_eq!(
            clipboard_url("  https://a.com  "),
            Some("https://a.com".to_string())
        );
        assert_eq!(clipboard_url("file:///etc/passwd"), None);
        assert_eq!(clipboard_url(""), None);
        assert_eq!(
            clipboard_url("https://a.com/x\ny"),
            None,
            "internal newline is not a single URL"
        );
        assert_eq!(
            clipboard_url("https://a.com/x\u{1b}[31m"),
            None,
            "control characters are rejected"
        );
        assert_eq!(
            clipboard_url("https://user:pass@a.com/x"),
            None,
            "embedded credentials are rejected"
        );
        assert_eq!(clipboard_url("https://"), None, "missing host is rejected");
    }

    #[test]
    fn header_lines_compact_when_narrow_or_dumb() {
        let compact = vec![logo::render_compact("0.8.0")];
        assert_eq!(
            header_lines("0.8.0", "status", logo::ColorMode::Ansi256, 59),
            compact
        );
        assert_eq!(
            header_lines("0.8.0", "status", logo::ColorMode::TrueColor, 40),
            compact
        );
        assert_eq!(
            header_lines_for("0.8.0", "status", logo::ColorMode::Ansi256, 100, true),
            compact
        );
        assert_eq!(
            header_lines_for("0.8.0", "status", logo::ColorMode::None, 100, true),
            compact
        );
    }

    #[test]
    fn header_lines_wide_shows_logo_and_three_text_lines() {
        let lines = header_lines(
            "0.8.0",
            "● Browser extension connected",
            logo::ColorMode::None,
            100,
        );
        assert_eq!(lines.len(), logo::LINES);
        // ColorMode::None (NO_COLOR) keeps the uncoloured Braille logo.
        assert!(
            lines[0]
                .chars()
                .next()
                .is_some_and(|ch| ('\u{2800}'..='\u{28ff}').contains(&ch)),
            "{:?}",
            lines[0]
        );
        assert!(
            lines[HEADER_TEXT_START].contains("Zylra 0.8.0"),
            "{:?}",
            lines[HEADER_TEXT_START]
        );
        assert!(
            lines[HEADER_TEXT_START + 1].contains("● Browser extension connected"),
            "{:?}",
            lines[HEADER_TEXT_START + 1]
        );
        assert!(
            lines[HEADER_TEXT_START + 2].contains("Downloads keep running after you quit"),
            "{:?}",
            lines[HEADER_TEXT_START + 2]
        );
        for line in &lines {
            assert!(display_width(line) <= 100, "too wide: {line:?}");
            assert!(!line.ends_with(' '), "trailing space: {line:?}");
        }
        // Hidden status line (older app): no extension text in the header.
        let hidden = header_lines("0.8.0", "", logo::ColorMode::None, 100);
        assert!(!hidden
            .iter()
            .any(|line| line.contains("Browser extension") || line.contains("not set up")));

        // Coloured header keeps the same visible text and alignment.
        let colored = header_lines("0.8.0", "status", logo::ColorMode::TrueColor, 100);
        assert_eq!(colored.len(), logo::LINES);
        assert!(
            colored[HEADER_TEXT_START].contains("\x1b[38;2;"),
            "{:?}",
            colored[HEADER_TEXT_START]
        );
        let plain = strip_ansi(&colored[HEADER_TEXT_START]);
        assert!(plain.contains("Zylra 0.8.0"), "{plain:?}");
        assert!(display_width(&plain) <= 100, "{plain:?}");
    }

    #[test]
    fn header_keeps_full_hint_at_sixty_columns() {
        let lines = header_lines(
            "0.8.0",
            "● Browser extension connected",
            logo::ColorMode::TrueColor,
            60,
        );
        assert_eq!(lines.len(), logo::LINES);
        assert!(lines[HEADER_TEXT_START + 2].contains("Downloads keep running after you quit"));
        for line in &lines {
            let plain = strip_ansi(line);
            assert!(display_width(&plain) <= 60, "too wide: {plain:?}");
        }
    }

    #[test]
    fn clipboard_hint_line_fits_width() {
        let url = "https://example.com/very/long/path/to/a/download/file.iso";
        for width in [20, 40, 60, 80, 120] {
            let line = clipboard_hint_line(url, width);
            assert!(
                display_width(&line) <= width,
                "width {width}: {line:?} is {}",
                display_width(&line)
            );
        }
        let line = clipboard_hint_line("https://a.com/x", 80);
        assert_eq!(
            line,
            "Enter: download the link in your clipboard (https://a.com/x)"
        );
        let long = clipboard_hint_line(url, 60);
        assert!(long.contains('(') && long.contains(')'), "{long:?}");
        assert!(long.contains('…'), "{long:?}");
    }

    #[test]
    fn format_list_line_per_status() {
        let downloading = json!({
            "id": 1, "url": "https://e.com/ubuntu.iso",
            "title": "ubuntu-24.04-desktop-amd64.iso", "status": "downloading",
            "progress": 61, "totalBytes": 100000000, "downloadedBytes": 61000000,
            "speedBps": 13000000, "eta": "03:12"
        });
        let line = format_list_line(&downloading, 100);
        assert_eq!(
            line,
            "↓ ubuntu-24.04-desktop-amd64.iso   ████████████░░░░░░░░   61%  12.4 MB/s  03:12"
        );
        assert_eq!(display_width(&line), 79);

        // Coloured mode only wraps the bar in the teal color; same layout.
        let colored = format_list_line_mode(&downloading, 100, logo::ColorMode::TrueColor);
        assert!(colored.contains("\x1b[38;2;63;176;196m"), "{colored:?}");
        assert_eq!(strip_ansi(&colored), line);
        let ansi = format_list_line_mode(&downloading, 100, logo::ColorMode::Ansi256);
        assert!(ansi.contains("\x1b[38;5;"), "{ansi:?}");
        assert_eq!(strip_ansi(&ansi), line);

        let no_total = json!({
            "id": 2, "url": "https://e.com/x", "title": "x.bin", "status": "downloading",
            "progress": 10, "totalBytes": 0, "downloadedBytes": 512
        });
        let line = format_list_line(&no_total, 100);
        assert!(!line.contains('█') && !line.contains('░'), "{line}");
        assert!(line.contains("512 B"), "{line}");

        let completed = json!({ "id": 3, "url": "https://e.com/r", "title": "r", "status": "completed", "filePath": "/dl/report.pdf" });
        let line = format_list_line(&completed, 100);
        assert!(line.starts_with("√ "), "{line}");
        assert!(line.contains("done  /dl/report.pdf"), "{line}");

        let failed = json!({ "id": 4, "url": "https://e.com/s", "title": "s", "status": "error", "error": "HTTP 403 Forbidden" });
        let line = format_list_line(&failed, 100);
        assert!(line.starts_with("× "), "{line}");
        assert!(line.contains("failed: HTTP 403 Forbidden"), "{line}");

        let canceled =
            json!({ "id": 5, "url": "https://e.com/t", "title": "t", "status": "canceled" });
        let line = format_list_line(&canceled, 100);
        assert!(line.starts_with("× "), "{line}");
        assert!(line.contains("canceled"), "{line}");

        let expanding =
            json!({ "id": 6, "url": "https://e.com/p", "title": "p", "status": "expanding" });
        let line = format_list_line(&expanding, 100);
        assert!(line.starts_with("○ "), "{line}");
        assert!(line.contains("reading playlist…"), "{line}");

        let queued = json!({ "id": 7, "url": "https://e.com/q", "title": "q", "status": "queued" });
        assert!(format_list_line(&queued, 100).contains("waiting"));
        let scheduled =
            json!({ "id": 8, "url": "https://e.com/s", "title": "s", "status": "scheduled" });
        assert!(format_list_line(&scheduled, 100).contains("waiting"));
        let paused = json!({ "id": 9, "url": "https://e.com/p", "title": "p", "status": "paused", "progress": 42 });
        let line = format_list_line(&paused, 100);
        assert!(line.starts_with("○ "), "{line}");
        assert!(line.contains("paused  42%"), "{line}");
    }

    #[test]
    fn format_list_line_sanitizes_remote_text() {
        let failed = json!({
            "id": 1, "url": "https://e.com/s", "title": "bad\u{1b}[31mname", "status": "error",
            "error": "HTTP 403\u{1b}[2J Forbidden\nsecond line"
        });
        let line = format_list_line(&failed, 100);
        assert!(!line.contains('\x1b'), "{line:?}");
        assert!(!line.contains('\n'), "{line:?}");
        assert!(
            line.contains("failed: HTTP 403[2J Forbiddensecond line"),
            "{line:?}"
        );
    }

    #[test]
    fn format_list_line_truncates_by_display_width() {
        for status in [
            "downloading",
            "queued",
            "paused",
            "completed",
            "error",
            "canceled",
            "expanding",
        ] {
            let item = json!({
                "id": 1, "url": "https://e.com/a", "title": "very long name here",
                "status": status, "progress": 61, "totalBytes": 1000, "downloadedBytes": 610,
                "speedBps": 13000000, "eta": "03:12", "error": "HTTP 403 Forbidden",
                "filePath": "/very/long/path/to/a/file/report.pdf"
            });
            for width in [1, 5, 10, 20, 40, 60, 80, 120] {
                let line = format_list_line(&item, width);
                assert!(
                    display_width(&line) <= width,
                    "status {status} width {width}: {line:?} is {}",
                    display_width(&line)
                );
                let colored = format_list_line_mode(&item, width, logo::ColorMode::TrueColor);
                let plain = strip_ansi(&colored);
                assert!(
                    display_width(&plain) <= width,
                    "colored status {status} width {width}: {plain:?}"
                );
            }
        }
        let item = json!({ "id": 1, "url": "https://e.com/a", "title": "very long name here", "status": "queued" });
        let line = format_list_line(&item, 20);
        assert!(line.contains('…'), "{line}");
        assert!(display_width(&line) <= 20, "line too wide: {line}");
    }

    #[test]
    fn plus_more_and_list_window() {
        assert_eq!(plus_more(3), "+3 more");
        assert_eq!(plus_more(0), "+0 more");
        assert_eq!(list_window(0, 5), (0, 0));
        assert_eq!(list_window(5, 5), (5, 0));
        assert_eq!(list_window(4, 5), (4, 0));
        assert_eq!(list_window(10, 5), (4, 6));
        assert_eq!(list_window(10, 1), (0, 10));
        assert_eq!(list_window(10, 0), (0, 0));
    }

    #[test]
    fn visible_items_keeps_unfinished_and_session_finished() {
        let mut seen = HashSet::new();
        let items = vec![
            json!({ "id": 1, "status": "downloading" }),
            json!({ "id": 2, "status": "completed" }),
            json!({ "id": 3, "status": "queued" }),
        ];
        let visible = visible_items(items, &mut seen);
        assert_eq!(visible.len(), 2, "id 2 was already terminal and never seen");
        assert_eq!(visible[0]["id"].as_i64(), Some(1));
        assert_eq!(visible[1]["id"].as_i64(), Some(3));
        // Unfinished items come first, then finished-this-session items in
        // their original order.
        let mut seen = HashSet::new();
        let first = visible_items(
            vec![
                json!({ "id": 1, "status": "downloading" }),
                json!({ "id": 2, "status": "error" }),
                json!({ "id": 4, "status": "queued" }),
            ],
            &mut seen,
        );
        assert_eq!(first.len(), 2, "id 2 was already terminal and never seen");
        assert_eq!(first[0]["id"].as_i64(), Some(1));
        assert_eq!(first[1]["id"].as_i64(), Some(4));
        let later = visible_items(
            vec![
                json!({ "id": 4, "status": "completed" }),
                json!({ "id": 1, "status": "error" }),
                json!({ "id": 3, "status": "queued" }),
            ],
            &mut seen,
        );
        let ids: Vec<i64> = later.iter().filter_map(|v| v["id"].as_i64()).collect();
        assert_eq!(ids, vec![3, 4, 1]);

        // id 1 finishes during the session -> stays visible; id 4 was never
        // seen unfinished.
        let mut seen = HashSet::new();
        let _ = visible_items(vec![json!({ "id": 1, "status": "downloading" })], &mut seen);
        let items = vec![
            json!({ "id": 1, "status": "completed" }),
            json!({ "id": 4, "status": "error" }),
        ];
        let visible = visible_items(items, &mut seen);
        assert_eq!(visible.len(), 1, "finished during session stays visible");
        assert_eq!(visible[0]["id"].as_i64(), Some(1));

        // String ids work too (the queue uses string ids).
        let mut seen = HashSet::new();
        let items = vec![
            json!({ "id": "a", "status": "downloading" }),
            json!({ "id": "b", "status": "completed" }),
        ];
        let visible = visible_items(items, &mut seen);
        assert_eq!(visible.len(), 1);
        let visible = visible_items(vec![json!({ "id": "a", "status": "completed" })], &mut seen);
        assert_eq!(visible.len(), 1);
    }

    #[test]
    fn terminal_status_detection() {
        assert!(is_terminal_status("completed"));
        assert!(is_terminal_status("error"));
        assert!(is_terminal_status("canceled"));
        assert!(is_terminal_status("removed"));
        assert!(!is_terminal_status("downloading"));
        assert!(!is_terminal_status("queued"));
        assert!(!is_terminal_status("paused"));
    }

    #[test]
    fn key_events_produce_actions() {
        let mut input = String::new();
        let press = |code, mods| KeyEvent::new(code, mods);

        // Typing and backspace.
        assert_eq!(
            handle_key_event(&mut input, press(KeyCode::Char('a'), KeyModifiers::NONE)),
            KeyAction::None
        );
        assert_eq!(
            handle_key_event(&mut input, press(KeyCode::Char('b'), KeyModifiers::NONE)),
            KeyAction::None
        );
        assert_eq!(input, "ab");
        handle_key_event(&mut input, press(KeyCode::Backspace, KeyModifiers::NONE));
        assert_eq!(input, "a");

        // Ctrl+U clears.
        handle_key_event(&mut input, press(KeyCode::Char('u'), KeyModifiers::CONTROL));
        assert_eq!(input, "");
        // Ctrl+A is ignored, not typed as 'a'.
        handle_key_event(&mut input, press(KeyCode::Char('a'), KeyModifiers::CONTROL));
        assert_eq!(input, "");

        // Ctrl+C and Esc quit.
        assert_eq!(
            handle_key_event(&mut input, press(KeyCode::Char('c'), KeyModifiers::CONTROL)),
            KeyAction::Quit
        );
        assert_eq!(
            handle_key_event(&mut input, press(KeyCode::Esc, KeyModifiers::NONE)),
            KeyAction::Quit
        );

        // Ctrl+D quits only on an empty line.
        input.push_str("https://a.com");
        assert_eq!(
            handle_key_event(&mut input, press(KeyCode::Char('d'), KeyModifiers::CONTROL)),
            KeyAction::None
        );
        assert_eq!(input, "https://a.com");
        input.clear();
        assert_eq!(
            handle_key_event(&mut input, press(KeyCode::Char('d'), KeyModifiers::CONTROL)),
            KeyAction::Quit
        );

        // Enter submits URLs and clears the buffer.
        input.push_str("https://a.com/x https://b.com/y");
        assert_eq!(
            handle_key_event(&mut input, press(KeyCode::Enter, KeyModifiers::NONE)),
            KeyAction::Submit(vec![
                "https://a.com/x".to_string(),
                "https://b.com/y".to_string()
            ])
        );
        assert_eq!(input, "");

        // Enter on empty input asks for the clipboard flow.
        assert_eq!(
            handle_key_event(&mut input, press(KeyCode::Enter, KeyModifiers::NONE)),
            KeyAction::EnterEmpty
        );

        // Commands.
        input.push_str("ext");
        assert_eq!(
            handle_key_event(&mut input, press(KeyCode::Enter, KeyModifiers::NONE)),
            KeyAction::Ext
        );
        assert_eq!(input, "");
        input.push('q');
        assert_eq!(
            handle_key_event(&mut input, press(KeyCode::Enter, KeyModifiers::NONE)),
            KeyAction::Quit
        );

        // Not a URL.
        input.push_str("foo");
        assert_eq!(
            handle_key_event(&mut input, press(KeyCode::Enter, KeyModifiers::NONE)),
            KeyAction::NotUrl("not a URL: foo".to_string())
        );

        // Windows release events must be ignored entirely.
        let release = KeyEvent::new_with_kind(
            KeyCode::Char('x'),
            KeyModifiers::NONE,
            KeyEventKind::Release,
        );
        assert_eq!(handle_key_event(&mut input, release), KeyAction::None);
        assert_eq!(input, "");
    }

    #[test]
    fn paste_replaces_newlines_and_drops_controls() {
        let mut input = String::new();
        paste_into(&mut input, "https://a.com/x\r\nhttps://b.com/y\n");
        assert_eq!(input, "https://a.com/x https://b.com/y ");
        let mut input = String::new();
        paste_into(&mut input, "a\u{1b}[31mb");
        assert_eq!(input, "a[31mb");
    }

    #[test]
    fn status_line_mapping_updates_and_outdated_notice() {
        let mut screen = Screen::new(
            "0.8.0".to_string(),
            Some("○ Browser extension not set up. Type ext and press Enter.".to_string()),
            false,
            logo::ColorMode::None,
            false,
            80,
            24,
        );
        // Same status -> no notice.
        screen.apply(WorkerUpdate::ExtStatusLine(
            "○ Browser extension not set up. Type ext and press Enter.".to_string(),
        ));
        assert!(screen.notices.is_empty());

        // Changed status -> notice in the live region.
        screen.apply(WorkerUpdate::ExtStatusLine(
            "● Browser extension connected".to_string(),
        ));
        assert_eq!(
            screen.status_line.as_deref(),
            Some("● Browser extension connected")
        );
        assert_eq!(screen.notices, vec!["Browser extension connected."]);

        // Older app -> status line hidden, notice once.
        screen.apply(WorkerUpdate::ExtStatusUnknown);
        assert!(screen.status_line.is_none());
        assert!(screen.notices.contains(&ext::NEEDS_UPDATE.to_string()));
        let count = screen.notices.len();
        screen.apply(WorkerUpdate::ExtStatusUnknown);
        assert_eq!(screen.notices.len(), count, "outdated notice only once");

        // Outdated from startup shows the notice immediately.
        let screen = Screen::new(
            "0.8.0".to_string(),
            None,
            true,
            logo::ColorMode::None,
            false,
            80,
            24,
        );
        assert_eq!(screen.notices, vec![ext::NEEDS_UPDATE.to_string()]);
        let frame = screen.frame();
        assert!(frame.iter().any(|line| line.contains("needs updating")));
    }

    #[test]
    fn frame_respects_height_and_shows_plus_more() {
        let mut screen = Screen::new(
            "0.8.0".to_string(),
            Some("● Browser extension connected".to_string()),
            false,
            logo::ColorMode::Ansi256,
            false,
            80,
            16,
        );
        screen.items = (0..20)
            .map(|i| json!({ "id": i, "url": "https://e.com/f", "title": format!("file-{i}"), "status": "queued" }))
            .collect();
        let frame = screen.frame();
        assert!(frame.len() <= 16, "frame height {} > 16", frame.len());
        assert!(frame
            .iter()
            .any(|line| line.contains("+") && line.contains("more")));
        assert!(frame.last().unwrap().contains('›'));

        // Tiny terminal still produces a frame with the input line.
        screen.height = 3;
        let frame = screen.frame();
        assert!(frame.len() <= 3, "tiny frame height {}", frame.len());
        assert!(frame.last().unwrap().contains('›'));
    }

    #[test]
    fn frame_shows_clipboard_hint_only_for_empty_input() {
        let mut screen = Screen::new(
            "0.8.0".to_string(),
            None,
            false,
            logo::ColorMode::None,
            false,
            80,
            24,
        );
        screen.clipboard_hint = Some("https://a.com/x".to_string());
        let frame = screen.frame();
        assert!(frame
            .iter()
            .any(|line| line.contains("Enter: download the link in your clipboard")));
        screen.input = "ht".to_string();
        let frame = screen.frame();
        assert!(!frame
            .iter()
            .any(|line| line.contains("Enter: download the link in your clipboard")));
    }

    #[test]
    fn input_line_uses_coral_prompt_and_fits_width() {
        let mut screen = Screen::new(
            "0.8.0".to_string(),
            None,
            false,
            logo::ColorMode::TrueColor,
            false,
            40,
            24,
        );
        screen.input = "https://example.com/a/very/long/path/that/does/not/fit".to_string();
        let line = screen.input_line();
        assert!(
            line.starts_with("\x1b[38;2;242;139;114m› \x1b[0m"),
            "{line:?}"
        );
        let plain = strip_ansi(&line);
        assert!(display_width(&plain) <= 40, "{plain:?}");
        assert!(plain.starts_with('›'));

        let screen = Screen::new(
            "0.8.0".to_string(),
            None,
            false,
            logo::ColorMode::None,
            false,
            40,
            24,
        );
        assert_eq!(screen.input_line(), "› ");
        let frame = screen.frame();
        assert!(frame.last().unwrap().starts_with("› "));
    }
}
