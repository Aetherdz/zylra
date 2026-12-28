//! `zylra-cli` (`zy`) - command-line client for the Zylra desktop app.
//!
//! It talks to the authenticated loopback RPC bridge (`POST /rpc`) over
//! HTTP/1.1. The bridge token is read from the app data directory and sent as
//! `Authorization: Bearer <token>`; it is never printed or included in error
//! messages.
//!
//! Module layout (all files live inside `src/bin/zylra-cli/`, never directly
//! in `src/bin/`, because every file there becomes an installed binary):
//!
//! - `args`      argument parsing and URL/file detection
//! - `error`     error type and exit codes
//! - `rpc`       endpoint discovery, HTTP/1.1 client, app launch
//! - `text`      sanitizing remote text, display width, names, unit formats
//! - `output`    human and JSON output for the classic commands
//! - `watch`     watched-set state machine for playlist expansion and removal
//! - `follow`    one-shot follower (URL / -f mode)
//! - `ext`       `zy ext` extension setup flow
//! - `logo`      Braille logo derived from `brand/zylra-mark.svg`
//! - `interactive` the interactive terminal screen
//! - `pathcmd`   hidden `__path add|remove` Windows PATH helper
//! - `app`       command dispatch (also used by the unit tests)

mod app;
mod args;
mod error;
mod ext;
mod follow;
mod interactive;
mod logo;
mod output;
mod pathcmd;
mod rpc;
mod text;
mod watch;

use std::io::Write;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let stdout = std::io::stdout();
    let stderr = std::io::stderr();
    let mut out = stdout.lock();
    let mut err = stderr.lock();
    let code = app::run_with(&args, &mut out, &mut err);
    let _ = out.flush();
    let _ = err.flush();
    std::process::exit(code);
}
