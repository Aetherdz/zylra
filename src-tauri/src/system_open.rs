//! Opens files with the operating system's default handler.
//!
//! The JS opener plugin only allows paths inside its configured scope, which
//! rejects files such as downloaded media in the user's folders. This module
//! goes through the native desktop default instead: `xdg-open` on Linux
//! (with fallbacks when xdg-utils is missing), `open` on macOS and
//! `cmd /C start` on Windows.

use std::path::Path;
use std::process::{Command, Stdio};

/// Opens `path` with the desktop default application for its file type.
pub fn open_with_system_default(path: &Path) -> Result<(), String> {
    if !path.exists() {
        return Err("file does not exist on disk".to_string());
    }
    open_platform(path)
}

#[cfg(target_os = "windows")]
fn open_platform(path: &Path) -> Result<(), String> {
    open_windows(path)
}

#[cfg(target_os = "macos")]
fn open_platform(path: &Path) -> Result<(), String> {
    open_macos(path)
}

#[cfg(all(unix, not(target_os = "macos")))]
fn open_platform(path: &Path) -> Result<(), String> {
    open_unix(path)
}

#[cfg(not(any(unix, target_os = "windows")))]
fn open_platform(path: &Path) -> Result<(), String> {
    let _ = path;
    Err("opening files is not supported on this platform".to_string())
}

#[cfg(target_os = "macos")]
fn open_macos(path: &Path) -> Result<(), String> {
    let mut child = Command::new("open")
        .arg(path)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|error| format!("cannot open file: {error}"))?;
    // `open` returns right away; reap it without blocking the command.
    let _ = std::thread::Builder::new()
        .name("zylra-system-open".into())
        .spawn(move || {
            let _ = child.wait();
        });
    Ok(())
}

#[cfg(target_os = "windows")]
fn open_windows(path: &Path) -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    let mut child = Command::new("cmd")
        .arg("/C")
        .arg("start")
        .arg("")
        .arg(path)
        .creation_flags(CREATE_NO_WINDOW)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|error| format!("cannot open file: {error}"))?;
    let _ = std::thread::Builder::new()
        .name("zylra-system-open".into())
        .spawn(move || {
            let _ = child.wait();
        });
    Ok(())
}

/// Linux and other Unix desktops: prefer `xdg-open`, the standard XDG default
/// present on desktop systems, then fall back to common bundled launchers.
#[cfg(all(unix, not(target_os = "macos")))]
fn open_unix(path: &Path) -> Result<(), String> {
    use std::ffi::OsString;
    use std::time::{Duration, Instant};

    let mut candidates: Vec<(&str, Vec<OsString>)> = vec![
        ("xdg-open", vec![path.as_os_str().to_os_string()]),
        (
            "gio",
            vec![OsString::from("open"), path.as_os_str().to_os_string()],
        ),
        ("gnome-open", vec![path.as_os_str().to_os_string()]),
        ("kde-open5", vec![path.as_os_str().to_os_string()]),
        ("kde-open", vec![path.as_os_str().to_os_string()]),
        ("exo-open", vec![path.as_os_str().to_os_string()]),
    ];
    if std::env::var_os("WSL_DISTRO_NAME").is_some() {
        candidates.push(("wslview", vec![path.as_os_str().to_os_string()]));
    }

    let mut failures: Vec<String> = Vec::new();
    for (program, args) in candidates {
        let spawned = Command::new(program)
            .args(&args)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn();

        let mut child = match spawned {
            Ok(child) => child,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
            Err(error) => {
                failures.push(format!("{program}: {error}"));
                continue;
            }
        };

        // Most launchers return in milliseconds. If one exits with an error
        // (no desktop handler configured, for example), try the next option.
        // If it is still running after a short grace period it has handed off
        // to the application and may stay attached; detach and reap it later.
        let started = Instant::now();
        loop {
            match child.try_wait() {
                Ok(Some(status)) => {
                    if status.success() {
                        return Ok(());
                    }
                    failures.push(format!("{program} exited with {status}"));
                    break;
                }
                Ok(None) => {
                    if started.elapsed() >= Duration::from_millis(250) {
                        let _ = std::thread::Builder::new()
                            .name("zylra-system-open".into())
                            .spawn(move || {
                                let _ = child.wait();
                            });
                        return Ok(());
                    }
                    std::thread::sleep(Duration::from_millis(20));
                }
                Err(error) => {
                    failures.push(format!("{program}: {error}"));
                    break;
                }
            }
        }
    }

    if failures.is_empty() {
        Err("no system file opener found; install xdg-utils (xdg-open)".to_string())
    } else {
        Err(format!(
            "cannot open file with the system default: {}",
            failures.join("; ")
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_paths_are_rejected() {
        let error = open_with_system_default(Path::new("/definitely/not/a/real/file"))
            .expect_err("missing file must fail");
        assert!(error.contains("does not exist"));
    }
}
