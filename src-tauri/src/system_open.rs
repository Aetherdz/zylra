//! Opens files with the operating system's default handler.
//!
//! The JS opener plugin only allows paths inside its configured scope, which
//! rejects files such as downloaded media in the user's folders. This module
//! goes through the native desktop default instead: `xdg-open` on Linux
//! (with fallbacks when xdg-utils is missing), `open` on macOS and
//! `ShellExecuteW` on a file path on Windows.

use std::path::Path;
#[cfg(unix)]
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

/// The shell show state for a normal, foreground window (`SW_SHOWNORMAL`).
#[cfg(target_os = "windows")]
const SW_SHOWNORMAL: i32 = 1;

#[cfg(target_os = "windows")]
#[link(name = "shell32")]
extern "system" {
    fn ShellExecuteW(
        hwnd: *mut std::ffi::c_void,
        operation: *const u16,
        file: *const u16,
        parameters: *const u16,
        directory: *const u16,
        show_cmd: i32,
    ) -> *mut std::ffi::c_void;
}

/// Strips the Windows verbatim (`\\?\`) prefix a canonicalized path carries,
/// including the `\\?\UNC\` form, and returns a NUL-terminated UTF-16 string
/// for the shell call. The path is passed as data, never through a command
/// line, so characters such as `& ^ % ( )` and spaces stay literal.
/// Platform-neutral so the conversion is testable on every host.
#[cfg_attr(not(windows), allow(dead_code))]
fn wide_shell_path(path: &Path) -> Vec<u16> {
    let text = path.to_string_lossy();
    let plain = if let Some(rest) = text.strip_prefix(r"\\?\UNC\") {
        format!(r"\\{rest}")
    } else if let Some(rest) = text.strip_prefix(r"\\?\") {
        rest.to_string()
    } else {
        text.to_string()
    };
    wide_null(&plain)
}

#[cfg_attr(not(windows), allow(dead_code))]
fn wide_null(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

/// `ShellExecuteW` returns a value greater than 32 on success; anything else
/// is an error code from `shellapi.h`.
#[cfg_attr(not(windows), allow(dead_code))]
fn describe_shell_execute_error(code: isize) -> String {
    let reason = match code {
        0 => "the system is out of memory or resources",
        2 => "the file was not found",
        3 => "the path was not found",
        5 => "access was denied",
        31 => "no application is associated with this file type",
        _ => "the shell could not start a handler",
    };
    format!("cannot open file with the system default: {reason} (ShellExecuteW returned {code})")
}

#[cfg(target_os = "windows")]
fn open_windows(path: &Path) -> Result<(), String> {
    let operation = wide_null("open");
    let file = wide_shell_path(path);
    let result = unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            operation.as_ptr(),
            file.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            SW_SHOWNORMAL,
        )
    };
    let code = result as isize;
    if code > 32 {
        Ok(())
    } else {
        Err(describe_shell_execute_error(code))
    }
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

    fn utf16_text(wide: &[u16]) -> Vec<u16> {
        assert_eq!(
            wide.last().copied(),
            Some(0),
            "wide string must be NUL terminated"
        );
        wide[..wide.len() - 1].to_vec()
    }

    #[test]
    fn wide_shell_path_keeps_metacharacters_literal() {
        let path = Path::new("/tmp/downloads/a&calc& ^ % ( ) file.mp4");
        let expected: Vec<u16> = path
            .to_string_lossy()
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();
        assert_eq!(wide_shell_path(path), expected);
    }

    #[test]
    fn wide_shell_path_strips_verbatim_prefix() {
        let path = Path::new(r"\\?\C:\Users\me\a&calc& ^ % ( ).mp4");
        let text: String = String::from_utf16(&utf16_text(&wide_shell_path(path))).unwrap();
        assert_eq!(text, r"C:\Users\me\a&calc& ^ % ( ).mp4");
    }

    #[test]
    fn wide_shell_path_restores_verbatim_unc_prefix() {
        let path = Path::new(r"\\?\UNC\server\share\folder name\a^b&c%.mp4");
        let text: String = String::from_utf16(&utf16_text(&wide_shell_path(path))).unwrap();
        assert_eq!(text, r"\\server\share\folder name\a^b&c%.mp4");
    }

    #[test]
    fn wide_shell_path_leaves_plain_paths_unchanged() {
        for text in [
            r"C:\Users\me\video.mp4",
            r"\\server\share\video.mp4",
            "/home/me/video.mp4",
        ] {
            let wide = wide_shell_path(Path::new(text));
            assert_eq!(
                String::from_utf16(&utf16_text(&wide)).unwrap(),
                text,
                "plain path changed"
            );
        }
    }

    #[test]
    fn shell_execute_failure_codes_are_described() {
        let error = describe_shell_execute_error(31);
        assert!(error.contains("no application"));
        assert!(error.contains("31"));
        let error = describe_shell_execute_error(0);
        assert!(error.contains("returned 0"));
    }
}
