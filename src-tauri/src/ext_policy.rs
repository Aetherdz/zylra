//! Installs the browser extension itself, from inside the app.
//!
//! The bridge alone is not enough: Chrome, Edge, Brave and Chromium refuse an
//! off-store `.crx` unless a policy force-installs it. This module writes that
//! policy — `ExtensionSettings` with the pinned id, the signed CRX update URL
//! and `toolbar_pin: force_pinned`, so the icon is already in the toolbar —
//! for every Chromium browser it can find, then opens the browser.
//!
//! On Linux the policy directories belong to root, so the write is elevated
//! through `pkexec` in a single prompt. On Windows the same settings are
//! written under `HKCU` and need no elevation. On macOS Chrome reads policies
//! only from a configuration profile, so one is generated and opened.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use serde_json::{json, Value};

use crate::ext_install::CHROME_EXTENSION_ID;

/// Where the signed CRX and its update manifest are published.
pub const UPDATE_URL: &str = "https://zylra.aetherdz.cv/extension/updates.xml";

const POLICY_FILE: &str = "zylra-extension.json";
#[cfg(target_os = "macos")]
const PROFILE_ID: &str = "app.zylra.extension";

/// Result for one browser.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub enum InstallState {
    /// The policy file is in place; the browser installs and pins the icon.
    Installed,
    /// macOS: the profile was opened and waits for the user to approve it.
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    Pending,
    /// Nothing could be written; `detail` says why.
    Failed,
}

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BrowserInstall {
    pub label: String,
    pub policy_path: String,
    pub status: InstallState,
    pub detail: String,
    pub launcher: Option<String>,
}

#[derive(Debug, Clone, Default, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PolicyReport {
    pub browsers: Vec<BrowserInstall>,
    /// True when the Linux write needed an elevated prompt.
    pub elevated: bool,
    /// Browser that was started after the policy was written, if any.
    pub launched: Option<String>,
    pub warnings: Vec<String>,
}

/// The policy itself. `toolbar_pin` is the field that pins the icon.
pub fn policy_json() -> String {
    let mut settings = serde_json::Map::new();
    settings.insert("installation_mode".into(), json!("force_installed"));
    settings.insert("update_url".into(), json!(UPDATE_URL));
    settings.insert("toolbar_pin".into(), json!("force_pinned"));

    let mut by_id = serde_json::Map::new();
    by_id.insert(CHROME_EXTENSION_ID.to_string(), Value::Object(settings));

    let mut root = serde_json::Map::new();
    root.insert("ExtensionSettings".into(), Value::Object(by_id));
    format!("{:#}\n", Value::Object(root))
}

fn home_dir() -> PathBuf {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/"))
}

#[cfg(target_os = "linux")]
fn config_base() -> PathBuf {
    std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| home_dir().join(".config"))
}

#[cfg(any(target_os = "linux", target_os = "windows"))]
fn on_path(program: &str) -> bool {
    let Some(path) = std::env::var_os("PATH") else {
        return false;
    };
    std::env::split_paths(&path)
        .map(|dir| dir.join(program))
        .any(|candidate| candidate.is_file())
}

/// Command names of the processes currently running, truncated by the kernel
/// to 15 bytes but enough to tell a browser from anything else.
fn running_commands() -> Vec<String> {
    #[allow(unused_mut)]
    let mut names = Vec::new();
    #[cfg(target_os = "linux")]
    {
        if let Ok(entries) = std::fs::read_dir("/proc") {
            for entry in entries.flatten() {
                let name = entry.file_name();
                if !name.to_string_lossy().chars().all(|c| c.is_ascii_digit()) {
                    continue;
                }
                if let Ok(comm) = std::fs::read_to_string(entry.path().join("comm")) {
                    names.push(comm.trim().to_lowercase());
                }
            }
        }
    }
    #[cfg(target_os = "windows")]
    {
        if let Ok(output) = Command::new("tasklist").arg("/FO").arg("CSV").output() {
            for line in String::from_utf8_lossy(&output.stdout).lines() {
                if let Some(first) = line.split(',').next() {
                    names.push(first.trim_matches('"').to_lowercase());
                }
            }
        }
    }
    #[cfg(target_os = "macos")]
    {
        if let Ok(output) = Command::new("ps").args(["-axo", "comm="]).output() {
            for line in String::from_utf8_lossy(&output.stdout).lines() {
                names.push(line.trim().to_lowercase());
            }
        }
    }
    names
}

fn is_running(commands: &[String], browser: &str) -> bool {
    let needle = browser.to_lowercase();
    commands.iter().any(|name| {
        let base = name.rsplit('/').next().unwrap_or(name);
        base.contains(&needle) || (needle.contains(base) && base.len() > 3)
    })
}

fn spawn(binary: &str) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    if binary.starts_with('/') {
        return Command::new("open")
            .arg("-a")
            .arg(binary)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map(|_| ())
            .map_err(|error| format!("cannot open {binary}: {error}"));
    }

    let mut command = Command::new(binary);
    command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000);
    }
    command
        .spawn()
        .map(|_| ())
        .map_err(|error| format!("cannot start {binary}: {error}"))
}

/// Starts a browser by label. Labels come from `install`, never from the
/// renderer, but only the known ones are accepted anyway.
pub fn launch(label: &str) -> Result<(), String> {
    let binary = launcher_for(label)
        .ok_or_else(|| format!("no browser named {label} was detected on this computer"))?;
    spawn(binary)
}

/// The browser this desktop opens links with. Rotating through every browser
/// on the machine is wrong: a person expects the one they actually use.
#[cfg(target_os = "linux")]
fn default_browser_label() -> Option<String> {
    let output = Command::new("xdg-settings")
        .args(["get", "default-web-browser"])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    if output.status.success() {
        if let Some(label) = label_for_desktop_id(&String::from_utf8_lossy(&output.stdout)) {
            return Some(label.to_string());
        }
    }
    let output = Command::new("gio")
        .args(["mime", "x-scheme-handler/https"])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    if output.status.success() {
        if let Some(label) = label_for_desktop_id(&String::from_utf8_lossy(&output.stdout)) {
            return Some(label.to_string());
        }
    }
    None
}

#[cfg(target_os = "windows")]
fn default_browser_label() -> Option<String> {
    use std::os::windows::process::CommandExt;
    let mut command = Command::new("reg");
    command
        .args([
            "query",
            r"HKCU\Software\Microsoft\Windows\Shell\Associations\UrlAssociations\https\UserChoice",
            "/v",
            "ProgId",
        ])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        // No console window may flash while the app is in the foreground.
        .creation_flags(0x0800_0000);
    let output = command.output().ok()?;
    let text = String::from_utf8_lossy(&output.stdout).to_lowercase();
    if text.contains("chromehtml") {
        return Some("Google Chrome".to_string());
    }
    if text.contains("msedgehtm") {
        return Some("Microsoft Edge".to_string());
    }
    if text.contains("bravehtml") {
        return Some("Brave".to_string());
    }
    if text.contains("vivaldihtm") {
        return Some("Vivaldi".to_string());
    }
    None
}

#[cfg(not(any(target_os = "linux", target_os = "windows")))]
fn default_browser_label() -> Option<String> {
    None
}

#[cfg(target_os = "linux")]
fn label_for_desktop_id(text: &str) -> Option<&'static str> {
    let lower = text.to_lowercase();
    // `xdg-settings` prints the id alone; `gio` wraps it in a sentence.
    let id = lower
        .split(|ch: char| {
            ch.is_whitespace() || ch == ':' || ch == '"' || ch == '\u{201c}' || ch == '\u{201d}'
        })
        .find(|token| token.ends_with(".desktop"))
        .unwrap_or_else(|| lower.trim());
    if id.starts_with("google-chrome") {
        Some("Google Chrome")
    } else if id.starts_with("chromium") {
        Some("Chromium")
    } else if id.starts_with("microsoft-edge") {
        Some("Microsoft Edge")
    } else if id.starts_with("brave") {
        Some("Brave")
    } else if id.starts_with("vivaldi") {
        Some("Vivaldi")
    } else {
        None
    }
}

/// Starts the browser that was just configured: the desktop default when it is
/// one of them, otherwise the only/first path policy was written to. A browser
/// that is already open is left alone — the policy is picked up on its next
/// start and the page says so.
fn open_preferred(report: &mut PolicyReport) {
    let installed: Vec<&BrowserInstall> = report
        .browsers
        .iter()
        .filter(|entry| entry.status == InstallState::Installed && entry.launcher.is_some())
        .collect();
    let preferred = default_browser_label();
    let Some(chosen) = preferred
        .as_deref()
        .and_then(|label| installed.iter().copied().find(|entry| entry.label == label))
        .or_else(|| installed.first().copied())
    else {
        return;
    };
    let Some(launcher) = chosen.launcher.as_deref() else {
        return;
    };
    if is_running(&running_commands(), launcher) {
        report.warnings.push(format!(
            "{} is already open. Restart it once to pick up the extension.",
            chosen.label
        ));
        return;
    }
    match spawn(launcher) {
        Ok(()) => report.launched = Some(chosen.label.clone()),
        Err(error) => report.warnings.push(error),
    }
}

// ---------------------------------------------------------------------------
// Linux
// ---------------------------------------------------------------------------

#[cfg(target_os = "linux")]
struct Candidate {
    label: &'static str,
    launcher: &'static str,
    policy_dirs: Vec<PathBuf>,
}

#[cfg(target_os = "linux")]
fn chrome_installed(base: &Path) -> Option<Candidate> {
    let variants = [
        "google-chrome",
        "google-chrome-beta",
        "google-chrome-unstable",
    ];
    let present = variants.iter().any(|dir| base.join(dir).is_dir())
        || variants.iter().any(|bin| on_path(bin))
        || on_path("google-chrome-stable");
    present.then_some(Candidate {
        label: "Google Chrome",
        launcher: "google-chrome",
        policy_dirs: vec![PathBuf::from("/etc/opt/chrome/policies/managed")],
    })
}

#[cfg(target_os = "linux")]
fn chromium_installed(home: &Path, base: &Path) -> Option<Candidate> {
    let snap = home.join("snap/chromium/current");
    let mut dirs = Vec::new();
    if base.join("chromium").is_dir() || on_path("chromium") || on_path("chromium-browser") {
        dirs.push(PathBuf::from("/etc/chromium/policies/managed"));
        if Path::new("/etc/chromium-browser").exists() {
            dirs.push(PathBuf::from("/etc/chromium-browser/policies/managed"));
        }
    }
    if snap.exists() {
        let dir = PathBuf::from("/var/snap/chromium/current/policies/managed");
        if !dirs.contains(&dir) {
            dirs.push(dir);
        }
    }
    (!dirs.is_empty()).then_some(Candidate {
        label: "Chromium",
        launcher: "chromium",
        policy_dirs: dirs,
    })
}

#[cfg(target_os = "linux")]
fn edge_installed(base: &Path) -> Option<Candidate> {
    let variants = [
        "microsoft-edge",
        "microsoft-edge-beta",
        "microsoft-edge-dev",
    ];
    let present = variants.iter().any(|dir| base.join(dir).is_dir())
        || variants.iter().any(|bin| on_path(bin));
    present.then_some(Candidate {
        label: "Microsoft Edge",
        launcher: "microsoft-edge",
        policy_dirs: vec![PathBuf::from("/etc/opt/edge/policies/managed")],
    })
}

#[cfg(target_os = "linux")]
fn brave_installed(home: &Path, base: &Path) -> Option<Candidate> {
    let variants = [
        "BraveSoftware/Brave-Browser",
        "BraveSoftware/Brave-Browser-Beta",
        "BraveSoftware/Brave-Browser-Nightly",
    ];
    let snap = home.join("snap/brave/current");
    let mut dirs = Vec::new();
    if variants.iter().any(|dir| base.join(dir).is_dir())
        || on_path("brave-browser")
        || on_path("brave")
    {
        dirs.push(PathBuf::from("/etc/brave/policies/managed"));
    }
    if snap.exists() {
        dirs.push(PathBuf::from("/var/snap/brave/current/policies/managed"));
    }
    (!dirs.is_empty()).then_some(Candidate {
        label: "Brave",
        launcher: "brave-browser",
        policy_dirs: dirs,
    })
}

#[cfg(target_os = "linux")]
fn vivaldi_installed(base: &Path) -> Option<Candidate> {
    let present = base.join("vivaldi").is_dir() || on_path("vivaldi-stable");
    present.then_some(Candidate {
        label: "Vivaldi",
        launcher: "vivaldi-stable",
        policy_dirs: vec![PathBuf::from("/etc/opt/vivaldi/policies/managed")],
    })
}

#[cfg(target_os = "linux")]
fn launcher_for(label: &str) -> Option<&'static str> {
    match label {
        "Google Chrome" => Some("google-chrome"),
        "Chromium" => Some("chromium"),
        "Microsoft Edge" => Some("microsoft-edge"),
        "Brave" => Some("brave-browser"),
        "Vivaldi" => Some("vivaldi-stable"),
        _ => None,
    }
}

#[cfg(target_os = "linux")]
fn candidates(home: &Path, base: &Path) -> Vec<Candidate> {
    [
        chrome_installed(base),
        chromium_installed(home, base),
        edge_installed(base),
        brave_installed(home, base),
        vivaldi_installed(base),
    ]
    .into_iter()
    .flatten()
    .collect()
}

/// Writes a file directly when the directory is writable by this user.
#[cfg(any(target_os = "linux", test))]
fn write_direct(dir: &Path, body: &str) -> Result<PathBuf, String> {
    std::fs::create_dir_all(dir).map_err(|error| format!("{}: {error}", dir.display()))?;
    let file = dir.join(POLICY_FILE);
    std::fs::write(&file, body).map_err(|error| format!("{}: {error}", file.display()))?;
    Ok(file)
}

/// Writes every policy through one `pkexec` prompt.
#[cfg(target_os = "linux")]
fn write_elevated(
    app_data_dir: &Path,
    targets: &[(&str, &Path)],
    body: &str,
) -> Result<(), String> {
    let staging = app_data_dir.join("extension-policy.json");
    if let Some(parent) = staging.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    std::fs::write(&staging, body).map_err(|error| format!("cannot stage the policy: {error}"))?;

    let mut script = String::from("set -eu\n");
    for (_, dir) in targets {
        script.push_str(&format!("mkdir -p '{}'\n", dir.to_string_lossy()));
    }
    for (_, dir) in targets {
        script.push_str(&format!(
            "install -m 0644 '{}' '{}/{POLICY_FILE}'\n",
            staging.to_string_lossy(),
            dir.to_string_lossy()
        ));
    }

    let output = Command::new("pkexec")
        .arg("/bin/sh")
        .arg("-c")
        .arg(&script)
        .stdin(Stdio::null())
        .output();
    let _ = std::fs::remove_file(&staging);

    match output {
        Ok(output) if output.status.success() => Ok(()),
        Ok(output) => {
            let stderr = String::from_utf8_lossy(&output.stderr);
            let text = stderr
                .lines()
                .map(str::trim)
                .rfind(|line| !line.is_empty())
                .unwrap_or("the elevated write was refused");
            Err(text.to_string())
        }
        Err(error) => Err(format!(
            "could not ask for elevated rights ({error}). Install pkexec, or use the command from the website."
        )),
    }
}

#[cfg(target_os = "linux")]
fn install(app_data_dir: &Path, body: &str) -> Result<PolicyReport, String> {
    let home = home_dir();
    let base = config_base();
    let candidates = candidates(&home, &base);
    let mut report = PolicyReport::default();

    if candidates.is_empty() {
        report.warnings.push(
            "No Chromium browser was found. Install Chrome, Chromium, Edge, Brave or Vivaldi, then run this again."
                .to_string(),
        );
        return Ok(report);
    }

    let mut pending: Vec<(&str, &Path)> = Vec::new();
    let mut written: Vec<(String, PathBuf, String)> = Vec::new();

    for candidate in &candidates {
        for dir in &candidate.policy_dirs {
            match write_direct(dir, body) {
                Ok(file) => written.push((
                    candidate.label.to_string(),
                    file,
                    candidate.launcher.to_string(),
                )),
                Err(_) => pending.push((candidate.label, dir.as_path())),
            }
        }
    }

    if !pending.is_empty() {
        match write_elevated(app_data_dir, &pending, body) {
            Ok(()) => {
                report.elevated = true;
                for (label, dir) in &pending {
                    written.push((
                        (*label).to_string(),
                        dir.join(POLICY_FILE),
                        launcher_for(label).unwrap_or("").to_string(),
                    ));
                }
            }
            Err(error) => {
                for (label, dir) in &pending {
                    report.browsers.push(BrowserInstall {
                        label: (*label).to_string(),
                        policy_path: dir.display().to_string(),
                        status: InstallState::Failed,
                        detail: error.clone(),
                        launcher: launcher_for(label).map(str::to_string),
                    });
                }
            }
        }
    }

    let mut seen = std::collections::HashSet::new();
    for (label, path, launcher) in written {
        if !seen.insert(path.clone()) {
            continue;
        }
        report.browsers.push(BrowserInstall {
            label,
            policy_path: path.display().to_string(),
            status: InstallState::Installed,
            detail: String::new(),
            launcher: (!launcher.is_empty()).then_some(launcher),
        });
    }

    if report
        .browsers
        .iter()
        .any(|entry| entry.status == InstallState::Installed)
    {
        open_preferred(&mut report);
    }

    Ok(report)
}

// ---------------------------------------------------------------------------
// Windows
// ---------------------------------------------------------------------------

#[cfg(target_os = "windows")]
fn launcher_for(label: &str) -> Option<&'static str> {
    match label {
        "Google Chrome" => Some(r"C:\Program Files\Google\Chrome\Application\chrome.exe"),
        "Microsoft Edge" => Some(r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe"),
        "Brave" => Some(r"C:\Program Files\BraveSoftware\Brave-Browser\Application\brave.exe"),
        "Vivaldi" => Some(r"C:\Program Files\Vivaldi\Application\vivaldi.exe"),
        _ => None,
    }
}

#[cfg(target_os = "windows")]
fn install(_app_data_dir: &Path, _body: &str) -> Result<PolicyReport, String> {
    let bases: [(&str, &str, &str); 5] = [
        (
            "Google Chrome",
            r"Software\Policies\Google\Chrome\ExtensionSettings",
            r"C:\Program Files\Google\Chrome\Application\chrome.exe",
        ),
        (
            "Microsoft Edge",
            r"Software\Policies\Microsoft\Edge\ExtensionSettings",
            r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe",
        ),
        (
            "Brave",
            r"Software\Policies\BraveSoftware\Brave\ExtensionSettings",
            r"C:\Program Files\BraveSoftware\Brave-Browser\Application\brave.exe",
        ),
        (
            "Vivaldi",
            r"Software\Policies\Vivaldi\ExtensionSettings",
            r"C:\Program Files\Vivaldi\Application\vivaldi.exe",
        ),
        (
            "Chromium",
            r"Software\Policies\Chromium\ExtensionSettings",
            "",
        ),
    ];

    let mut report = PolicyReport::default();
    for (label, key, exe) in bases {
        let installed = (!exe.is_empty() && Path::new(exe).is_file())
            || std::env::var_os("LOCALAPPDATA")
                .map(|base| PathBuf::from(base).join(label).is_dir())
                .unwrap_or(false);
        if !installed {
            continue;
        }
        let root = format!(r"HKCU\{key}\{CHROME_EXTENSION_ID}");
        let mut ok = true;
        for (name, value) in [
            ("installation_mode", "force_installed"),
            ("update_url", UPDATE_URL),
            ("toolbar_pin", "force_pinned"),
        ] {
            let mut command = Command::new("reg");
            command
                .args(["add", &root, "/v", name, "/t", "REG_SZ", "/d", value, "/f"])
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null());
            {
                use std::os::windows::process::CommandExt;
                command.creation_flags(0x0800_0000);
            }
            ok &= command
                .status()
                .map(|status| status.success())
                .unwrap_or(false);
        }
        report.browsers.push(BrowserInstall {
            label: label.to_string(),
            policy_path: root,
            status: if ok {
                InstallState::Installed
            } else {
                InstallState::Failed
            },
            detail: if ok {
                String::new()
            } else {
                "the registry key could not be written".to_string()
            },
            launcher: (!exe.is_empty()).then(|| exe.to_string()),
        });
    }

    if report.browsers.is_empty() {
        report
            .warnings
            .push("No Chromium browser was found in the usual install folders.".to_string());
    } else if report
        .browsers
        .iter()
        .any(|entry| entry.status == InstallState::Installed)
    {
        open_preferred(&mut report);
    }

    Ok(report)
}

// ---------------------------------------------------------------------------
// macOS
// ---------------------------------------------------------------------------

#[cfg(target_os = "macos")]
fn launcher_for(label: &str) -> Option<&'static str> {
    match label {
        "Google Chrome" => Some("/Applications/Google Chrome.app"),
        "Microsoft Edge" => Some("/Applications/Microsoft Edge.app"),
        "Brave" => Some("/Applications/Brave Browser.app"),
        "Vivaldi" => Some("/Applications/Vivaldi.app"),
        _ => None,
    }
}

#[cfg(target_os = "macos")]
fn uuid() -> String {
    use std::time::{SystemTime, UNIX_EPOCH};
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|value| value.as_nanos())
        .unwrap_or_default();
    format!(
        "{:08X}-{:04X}-4{:03X}-8{:03X}-{:012X}",
        (nanos >> 32) as u32,
        (nanos >> 16) as u16,
        (nanos & 0xfff) as u16,
        ((nanos >> 12) & 0xfff) as u16,
        (nanos & 0xffff_ffff_ffff) as u64
    )
}

#[cfg(target_os = "macos")]
fn payload(domain: &str, settings: &str) -> String {
    format!(
        r#"    <dict>
      <key>PayloadType</key><string>com.apple.ManagedClient.preferences</string>
      <key>PayloadIdentifier</key><string>{PROFILE_ID}.{domain}</string>
      <key>PayloadUUID</key><string>{uuid}</string>
      <key>PayloadVersion</key><integer>1</integer>
      <key>PayloadDisplayName</key><string>Zylra extension for {domain}</string>
      <key>PayloadContent</key>
      <dict>
        <key>{domain}</key>
        <dict>
          <key>Forced</key>
          <array>
            <dict>
              <key>mcx_preference_settings</key>
              {settings}
            </dict>
          </array>
        </dict>
      </dict>
    </dict>
"#,
        uuid = uuid()
    )
}

#[cfg(target_os = "macos")]
fn install(app_data_dir: &Path, _body: &str) -> Result<PolicyReport, String> {
    use std::fmt::Write as _;

    let mut report = PolicyReport::default();
    let browsers = [
        (
            "Google Chrome",
            "com.google.Chrome",
            "/Applications/Google Chrome.app",
        ),
        (
            "Microsoft Edge",
            "com.microsoft.Edge",
            "/Applications/Microsoft Edge.app",
        ),
        (
            "Brave",
            "com.brave.Browser",
            "/Applications/Brave Browser.app",
        ),
        (
            "Vivaldi",
            "com.vivaldi.Vivaldi",
            "/Applications/Vivaldi.app",
        ),
    ];

    let settings = format!(
        "<dict><key>ExtensionSettings</key><dict><key>{CHROME_EXTENSION_ID}</key><dict><key>installation_mode</key><string>force_installed</string><key>update_url</key><string>{UPDATE_URL}</string><key>toolbar_pin</key><string>force_pinned</string></dict></dict></dict>"
    );

    let mut payloads = String::new();
    for (label, domain, app) in browsers {
        if !Path::new(app).exists() {
            continue;
        }
        let _ = write!(payloads, "{}", payload(domain, &settings));
        report.browsers.push(BrowserInstall {
            label: label.to_string(),
            policy_path: format!("/Library/Managed Preferences/{domain}"),
            status: InstallState::Pending,
            detail: "Approve the profile in System Settings, then reopen the browser.".to_string(),
            launcher: launcher_for(label).map(str::to_string),
        });
    }

    if report.browsers.is_empty() {
        report.warnings.push(
            "No supported browser was found in /Applications. Install Chrome, Edge or Brave first."
                .to_string(),
        );
        return Ok(report);
    }

    let file = app_data_dir.join("zylra-extension.mobileconfig");
    let profile = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>PayloadType</key><string>Configuration</string>
  <key>PayloadIdentifier</key><string>{PROFILE_ID}</string>
  <key>PayloadUUID</key><string>{uuid}</string>
  <key>PayloadVersion</key><integer>1</integer>
  <key>PayloadDisplayName</key><string>Zylra browser extension</string>
  <key>PayloadOrganization</key><string>Zylra</string>
  <key>PayloadDescription</key><string>Installs and pins the Zylra extension in Chrome, Edge, Brave and Vivaldi.</string>
  <key>PayloadContent</key>
  <array>
{payloads}  </array>
</dict>
</plist>
"#,
        uuid = uuid()
    );

    std::fs::write(&file, profile).map_err(|error| format!("cannot write the profile: {error}"))?;
    let opened = Command::new("open")
        .arg(&file)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .is_ok();
    if !opened {
        report.warnings.push(format!(
            "The profile was written to {} but could not be opened.",
            file.display()
        ));
    }
    Ok(report)
}

/// Entry point used by the command.
pub fn install_policy(app_data_dir: &Path) -> Result<PolicyReport, String> {
    install(app_data_dir, &policy_json())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn policy_forces_install_and_pins() {
        let body = policy_json();
        let value: serde_json::Value = serde_json::from_str(&body).unwrap();
        let entry = &value["ExtensionSettings"][CHROME_EXTENSION_ID];
        assert_eq!(entry["installation_mode"], "force_installed");
        assert_eq!(entry["update_url"], UPDATE_URL);
        assert_eq!(entry["toolbar_pin"], "force_pinned");
    }

    #[test]
    fn direct_write_creates_the_file() {
        let dir = std::env::temp_dir().join(format!("zylra-policy-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let file = write_direct(&dir.join("managed"), &policy_json()).expect("write");
        assert!(file.is_file());
        let text = std::fs::read_to_string(&file).unwrap();
        assert!(text.contains(CHROME_EXTENSION_ID));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
