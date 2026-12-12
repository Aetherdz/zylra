//! Background availability.
//!
//! The browser extension only needs the local bridge, not the window, so Zylra
//! can start hidden with the user session. No extra daemon is installed: the
//! login entry points at this same executable with `--hidden`, and the bridge
//! that already ships with the app answers extension requests.

use std::path::PathBuf;

/// Marker that tells the app to start without building the main window.
pub const HIDDEN_FLAG: &str = "--hidden";

/// True when this process was started by the login entry or by the user with
/// `--hidden`, which keeps the main window unbuilt.
pub fn launched_hidden() -> bool {
    std::env::args().any(|argument| argument == HIDDEN_FLAG)
}

#[allow(dead_code)]
fn executable() -> PathBuf {
    // A Linux AppImage runs from a temporary mount that disappears on logout,
    // so the real AppImage path is the only stable thing to point at.
    #[cfg(target_os = "linux")]
    if let Ok(path) = std::env::var("APPIMAGE") {
        if !path.is_empty() {
            return PathBuf::from(path);
        }
    }
    std::env::current_exe().unwrap_or_else(|_| PathBuf::from("zylra"))
}

#[allow(dead_code)]
fn command_line() -> String {
    format!("\"{}\" {HIDDEN_FLAG}", executable().display())
}

#[cfg(target_os = "linux")]
fn entry_path() -> Option<PathBuf> {
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".config")))?;
    Some(base.join("autostart").join("app.zylra.desktop.desktop"))
}

#[cfg(target_os = "linux")]
fn desktop_entry(command: &str) -> String {
    format!(
        "[Desktop Entry]\n\
         Type=Application\n\
         Name=Zylra\n\
         Comment=Local download bridge\n\
         Exec={command}\n\
         Terminal=false\n\
         NoDisplay=true\n\
         X-GNOME-Autostart-enabled=true\n"
    )
}

#[cfg(target_os = "linux")]
pub fn apply(enabled: bool) -> Result<(), String> {
    let Some(path) = entry_path() else {
        return Err("no home directory is available for the autostart entry".to_string());
    };
    if enabled {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|error| format!("cannot create {}: {error}", parent.display()))?;
        }
        std::fs::write(&path, desktop_entry(&command_line()))
            .map_err(|error| format!("cannot write {}: {error}", path.display()))
    } else {
        match std::fs::remove_file(&path) {
            Ok(()) => Ok(()),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(error) => Err(format!("cannot remove {}: {error}", path.display())),
        }
    }
}

#[cfg(target_os = "macos")]
fn launch_agent_path() -> Option<PathBuf> {
    std::env::var_os("HOME")
        .map(|home| PathBuf::from(home).join("Library/LaunchAgents/app.zylra.desktop.plist"))
}

#[cfg(target_os = "macos")]
fn xml_escape(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

#[cfg(target_os = "macos")]
fn launch_agent() -> String {
    let exe = xml_escape(&executable().display().to_string());
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n\
         <plist version=\"1.0\">\n\
         <dict>\n\
         \t<key>Label</key>\n\
         \t<string>app.zylra.desktop</string>\n\
         \t<key>ProgramArguments</key>\n\
         \t<array>\n\
         \t\t<string>{exe}</string>\n\
         \t\t<string>{HIDDEN_FLAG}</string>\n\
         \t</array>\n\
         \t<key>RunAtLoad</key>\n\
         \t<true/>\n\
         </dict>\n\
         </plist>\n"
    )
}

#[cfg(target_os = "macos")]
pub fn apply(enabled: bool) -> Result<(), String> {
    let Some(path) = launch_agent_path() else {
        return Err("no home directory is available for the login item".to_string());
    };
    if enabled {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|error| format!("cannot create {}: {error}", parent.display()))?;
        }
        std::fs::write(&path, launch_agent())
            .map_err(|error| format!("cannot write {}: {error}", path.display()))
    } else {
        match std::fs::remove_file(&path) {
            Ok(()) => Ok(()),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(error) => Err(format!("cannot remove {}: {error}", path.display())),
        }
    }
}

#[cfg(target_os = "windows")]
pub fn apply(enabled: bool) -> Result<(), String> {
    use std::process::Command;

    use std::os::windows::process::CommandExt;

    const KEY: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";
    // CREATE_NO_WINDOW: a GUI app must never flash a console for reg.exe.
    let mut command = Command::new("reg");
    if enabled {
        command.args([
            "add",
            KEY,
            "/v",
            "Zylra",
            "/t",
            "REG_SZ",
            "/d",
            &command_line(),
            "/f",
        ]);
    } else {
        command.args(["delete", KEY, "/v", "Zylra", "/f"]);
    }
    let output = command
        .creation_flags(0x0800_0000)
        .output()
        .map_err(|error| format!("cannot run reg.exe: {error}"))?;
    if output.status.success() {
        return Ok(());
    }
    // Removing a value that was never written is not a failure.
    if !enabled {
        return Ok(());
    }
    let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
    Err(if stderr.is_empty() {
        "reg.exe refused the login entry".to_string()
    } else {
        stderr
    })
}

#[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
pub fn apply(_enabled: bool) -> Result<(), String> {
    Ok(())
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;

    #[test]
    fn entry_starts_hidden() {
        let entry = desktop_entry("\"/opt/Zylra/zylra\" --hidden");
        assert!(entry.contains("Exec=\"/opt/Zylra/zylra\" --hidden"));
        assert!(entry.contains("X-GNOME-Autostart-enabled=true"));
        assert!(entry.contains("NoDisplay=true"));
    }
}
