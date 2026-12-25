use serde::Deserialize;
use std::env;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use crate::models::QueueRow;
use crate::validate::build_download_section;

mod args;
mod cookies;
mod parse;
mod probe;
mod process;
mod progress;
mod tools;

pub use args::*;
pub use cookies::*;
pub use parse::*;
pub use probe::*;
pub use process::*;
pub use progress::*;
pub use tools::*;

#[cfg(test)]
mod tests;
