//! Error type shared by every CLI module. Exit codes are part of the public
//! contract and must stay stable.

pub const EXIT_OK: i32 = 0;
/// At least one item failed, was canceled or removed, or was invalid.
pub const EXIT_FAILED: i32 = 1;
pub const EXIT_USAGE: i32 = 2;
pub const EXIT_NOT_RUNNING: i32 = 3;
pub const EXIT_RPC: i32 = 4;
pub const EXIT_TRANSPORT: i32 = 5;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CliError {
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
    pub fn exit_code(&self) -> i32 {
        match self {
            CliError::Usage(_) => EXIT_USAGE,
            CliError::NotRunning(_) => EXIT_NOT_RUNNING,
            CliError::Rpc(_) => EXIT_RPC,
            CliError::Transport(_) => EXIT_TRANSPORT,
        }
    }

    pub fn display_message(&self) -> String {
        match self {
            CliError::Usage(message) => format!("cli.invalid_argument: {message}"),
            CliError::NotRunning(message) => format!("cli.app_not_running: {message}"),
            CliError::Rpc(message) => message.clone(),
            CliError::Transport(message) => format!("cli.transport_failed: {message}"),
        }
    }
}

pub fn usage(message: impl Into<String>) -> CliError {
    CliError::Usage(message.into())
}

pub fn transport(message: impl Into<String>) -> CliError {
    CliError::Transport(message.into())
}
