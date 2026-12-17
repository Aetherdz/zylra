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

#[cfg_attr(target_os = "windows", allow(dead_code))]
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
    /// Extension version found on disk in this browser's profile after the
    /// policy was written. `None` means the browser has not loaded it yet.
    pub version: Option<String>,
}

/// One browser that already holds the extension, as seen from its profile.
#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BrowserExtension {
    pub label: String,
    pub version: String,
    pub running: bool,
}

/// One browser whose stale extension copy was removed before the policy was
/// applied, so it downloads the version currently advertised by updates.xml.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BrowserUpdate {
    pub label: String,
    /// Old version folders deleted from this browser's profiles.
    pub removed: Vec<String>,
    /// Version the policy will fetch in their place.
    pub to: String,
}

#[derive(Debug, Clone, Default, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PolicyReport {
    pub browsers: Vec<BrowserInstall>,
    /// True when the Linux write needed an elevated prompt.
    pub elevated: bool,
    /// Browser that was started after the policy was written, if any.
    pub launched: Option<String>,
    /// Stale extension copies that were deleted, one entry per browser.
    pub updated: Vec<BrowserUpdate>,
    /// Browser whose extensions page was opened after an update.
    pub page_opened: Option<String>,
    pub warnings: Vec<String>,
}

/// Compile-time copy of extension/release.json, the single version file.
const EXTENSION_RELEASE: &str = include_str!("../../extension/release.json");

/// Extension version currently advertised by the self-hosted update manifest.
/// The release check keeps `published` in lockstep with updates.xml.
pub fn latest_version() -> &'static str {
    static VERSION: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    VERSION.get_or_init(|| {
        serde_json::from_str::<Value>(EXTENSION_RELEASE)
            .ok()
            .and_then(|value| value.get("published")?.as_str().map(str::to_string))
            .unwrap_or_default()
    })
}

/// Chromium builds each expose their extensions manager on their own scheme.
fn extensions_page_url(label: &str) -> &'static str {
    match label {
        "Microsoft Edge" => "edge://extensions/",
        "Brave" => "brave://extensions/",
        "Vivaldi" => "vivaldi://extensions/",
        _ => "chrome://extensions/",
    }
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

#[cfg_attr(target_os = "windows", allow(dead_code))]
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

/// Runs a helper without giving Windows a console window to flash. The app is
/// a GUI process, so every `Command` it starts must opt out explicitly.
#[cfg(target_os = "windows")]
fn hidden(program: &str) -> Command {
    use std::os::windows::process::CommandExt;
    let mut command = Command::new(program);
    command.creation_flags(0x0800_0000);
    command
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
        // Polled by the extension page, so a console here would flash every
        // few seconds while it is open.
        if let Ok(output) = hidden("tasklist")
            .arg("/FO")
            .arg("CSV")
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .output()
        {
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

fn spawn_with_page(binary: &str, page: Option<&str>) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    if binary.starts_with('/') {
        let mut command = Command::new("open");
        command.arg("-a").arg(binary);
        if let Some(url) = page {
            command.arg(url);
        }
        return command
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map(|_| ())
            .map_err(|error| format!("cannot open {binary}: {error}"));
    }

    let mut command = Command::new(binary);
    if let Some(url) = page {
        command.arg(url);
    }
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

fn spawn(binary: &str) -> Result<(), String> {
    spawn_with_page(binary, None)
}

/// Starts a browser by label or by the binary path reported by `install`.
/// Paths are checked against the detected browsers first, so the renderer
/// cannot turn this into a generic process launcher.
pub fn launch(launcher: &str) -> Result<(), String> {
    let is_path = launcher.contains(std::path::MAIN_SEPARATOR);
    if is_path {
        let path = PathBuf::from(launcher);
        if !path.exists() {
            return Err(format!("{} is no longer installed", path.display()));
        }
        if !known_launcher(&path) {
            return Err("that program was not reported by the browser scan".to_string());
        }
        return spawn(launcher);
    }
    let binary = launcher_for(launcher)
        .ok_or_else(|| format!("no browser named {launcher} was detected on this computer"))?;
    spawn(binary)
}

/// True when `path` is one of the browsers this build knows how to open.
fn known_launcher(path: &Path) -> bool {
    known_launchers().iter().any(|candidate| candidate == path)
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

/// Which browser the install should watch for the extension appearing.
enum Opened {
    Launched(String),
    AlreadyRunning(String),
    None,
}

/// Starts the browser that was just configured: the desktop default when it is
/// one of them, otherwise the only/first policy that was written. A browser
/// that is already open is left alone unless `open_page` is set (an old
/// extension copy was removed): then its extensions page is opened in the
/// running browser so the fresh install is visible. Chromium watches its policy
/// directory and installs the extension while it runs, so no restart is needed.
fn open_preferred(report: &mut PolicyReport, open_page: bool) -> Opened {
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
        return Opened::None;
    };
    let Some(launcher) = chosen.launcher.as_deref() else {
        return Opened::None;
    };
    let label = chosen.label.clone();
    let page = open_page.then(|| extensions_page_url(&label));
    if is_running(&running_commands(), program_name(launcher)) {
        if let Some(page) = page {
            match spawn_with_page(launcher, Some(page)) {
                Ok(()) => report.page_opened = Some(label.clone()),
                Err(error) => report.warnings.push(error),
            }
        }
        return Opened::AlreadyRunning(label);
    }
    match spawn_with_page(launcher, page) {
        Ok(()) => {
            report.launched = Some(label.clone());
            if page.is_some() {
                report.page_opened = Some(label.clone());
            }
            Opened::Launched(label)
        }
        Err(error) => {
            report.warnings.push(error);
            Opened::None
        }
    }
}

/// Command name of a launcher that may be a bare name or an absolute path.
fn program_name(launcher: &str) -> &str {
    Path::new(launcher)
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or(launcher)
}

// ---------------------------------------------------------------------------
// Linux
// ---------------------------------------------------------------------------

/// A Chromium browser found on this machine.
#[cfg(target_os = "linux")]
#[derive(Clone)]
struct Candidate {
    label: &'static str,
    launcher: &'static str,
    binary: PathBuf,
    /// Directories this browser is known to read policies from. Replaced by the
    /// browser's own answer when `probe_policy_dir` succeeds.
    fallback_dirs: Vec<PathBuf>,
    /// Profile folders under `XDG_CONFIG_HOME` that hold `Extensions/<id>`.
    profile_names: Vec<&'static str>,
    /// Profiles outside the config home (snap).
    extra_roots: Vec<PathBuf>,
}

#[cfg(target_os = "linux")]
impl Candidate {
    fn roots(&self, base: &Path) -> Vec<PathBuf> {
        let mut roots: Vec<PathBuf> = self
            .profile_names
            .iter()
            .map(|name| base.join(name))
            .filter(|path| path.is_dir())
            .collect();
        roots.extend(
            self.extra_roots
                .iter()
                .filter(|path| path.is_dir())
                .cloned(),
        );
        roots
    }
}

#[cfg(target_os = "linux")]
fn which(name: &str) -> Option<PathBuf> {
    let direct = PathBuf::from(name);
    if name.contains('/') {
        return direct.is_file().then_some(direct);
    }
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path)
        .map(|dir| dir.join(name))
        .find(|candidate| candidate.is_file())
}

#[cfg(target_os = "linux")]
fn first_binary(names: &[&str], extra: &[&str]) -> Option<PathBuf> {
    names
        .iter()
        .find_map(|name| which(name))
        .or_else(|| extra.iter().map(PathBuf::from).find(|path| path.is_file()))
}

#[cfg(target_os = "linux")]
fn chrome_candidate(_base: &Path) -> Option<Candidate> {
    let binary = first_binary(
        &[
            "google-chrome",
            "google-chrome-stable",
            "google-chrome-beta",
            "google-chrome-unstable",
        ],
        &[
            "/opt/google/chrome/google-chrome",
            "/opt/google/chrome-beta/google-chrome-beta",
            "/opt/google/chrome-unstable/google-chrome-unstable",
        ],
    )?;
    let lower = binary.to_string_lossy().to_lowercase();
    // Chrome for Testing keeps its policies somewhere else entirely.
    if lower.contains("for_testing")
        || lower.contains("for-testing")
        || lower.contains("chrome-linux")
    {
        return Some(Candidate {
            label: "Google Chrome for Testing",
            launcher: "chrome",
            binary,
            fallback_dirs: vec![PathBuf::from(
                "/etc/opt/chrome_for_testing/policies/managed",
            )],
            profile_names: vec!["google-chrome-for-testing"],
            extra_roots: Vec::new(),
        });
    }
    Some(Candidate {
        label: "Google Chrome",
        launcher: "google-chrome",
        binary,
        fallback_dirs: vec![PathBuf::from("/etc/opt/chrome/policies/managed")],
        profile_names: vec![
            "google-chrome",
            "google-chrome-beta",
            "google-chrome-unstable",
        ],
        extra_roots: Vec::new(),
    })
}

#[cfg(target_os = "linux")]
fn chromium_candidate(home: &Path, _base: &Path) -> Option<Candidate> {
    let binary = first_binary(
        &["chromium", "chromium-browser"],
        &[
            "/usr/lib/chromium/chromium",
            "/usr/lib/chromium-browser/chromium-browser",
        ],
    )?;
    let mut fallback_dirs = vec![PathBuf::from("/etc/chromium/policies/managed")];
    if Path::new("/etc/chromium-browser").exists() {
        fallback_dirs.push(PathBuf::from("/etc/chromium-browser/policies/managed"));
    }
    let mut extra_roots = Vec::new();
    if home.join("snap/chromium/current").exists() {
        fallback_dirs.push(PathBuf::from("/var/snap/chromium/current/policies/managed"));
        let snap_profile = home.join("snap/chromium/common/chromium");
        if snap_profile.is_dir() {
            extra_roots.push(snap_profile);
        }
    }
    Some(Candidate {
        label: "Chromium",
        launcher: "chromium",
        binary,
        fallback_dirs,
        profile_names: vec!["chromium"],
        extra_roots,
    })
}

#[cfg(target_os = "linux")]
fn edge_candidate(_base: &Path) -> Option<Candidate> {
    let binary = first_binary(
        &[
            "microsoft-edge",
            "microsoft-edge-stable",
            "microsoft-edge-beta",
            "microsoft-edge-dev",
        ],
        &[
            "/opt/microsoft/msedge/microsoft-edge",
            "/opt/microsoft/msedge-beta/microsoft-edge-beta",
        ],
    )?;
    Some(Candidate {
        label: "Microsoft Edge",
        launcher: "microsoft-edge",
        binary,
        fallback_dirs: vec![PathBuf::from("/etc/opt/edge/policies/managed")],
        profile_names: vec![
            "microsoft-edge",
            "microsoft-edge-beta",
            "microsoft-edge-dev",
        ],
        extra_roots: Vec::new(),
    })
}

#[cfg(target_os = "linux")]
fn brave_candidate(home: &Path, _base: &Path) -> Option<Candidate> {
    let binary = first_binary(
        &["brave-browser", "brave"],
        &["/opt/brave.com/brave/brave", "/usr/bin/brave-browser"],
    )?;
    let mut fallback_dirs = vec![PathBuf::from("/etc/brave/policies/managed")];
    let mut extra_roots = Vec::new();
    if home.join("snap/brave/current").exists() {
        fallback_dirs.push(PathBuf::from("/var/snap/brave/current/policies/managed"));
        let snap_profile = home.join("snap/brave/common/Brave-Browser");
        if snap_profile.is_dir() {
            extra_roots.push(snap_profile);
        }
    }
    Some(Candidate {
        label: "Brave",
        launcher: "brave-browser",
        binary,
        fallback_dirs,
        profile_names: vec![
            "BraveSoftware/Brave-Browser",
            "BraveSoftware/Brave-Browser-Beta",
        ],
        extra_roots,
    })
}

#[cfg(target_os = "linux")]
fn vivaldi_candidate(_base: &Path) -> Option<Candidate> {
    let binary = first_binary(
        &["vivaldi-stable", "vivaldi"],
        &["/opt/vivaldi/vivaldi", "/usr/bin/vivaldi-stable"],
    )?;
    Some(Candidate {
        label: "Vivaldi",
        launcher: "vivaldi-stable",
        binary,
        fallback_dirs: vec![PathBuf::from("/etc/opt/vivaldi/policies/managed")],
        profile_names: vec!["vivaldi"],
        extra_roots: Vec::new(),
    })
}

#[cfg(target_os = "linux")]
fn candidates(home: &Path, base: &Path) -> Vec<Candidate> {
    let mut found: Vec<Candidate> = [
        chrome_candidate(base),
        chromium_candidate(home, base),
        edge_candidate(base),
        brave_candidate(home, base),
        vivaldi_candidate(base),
    ]
    .into_iter()
    .flatten()
    .collect();
    let mut seen = std::collections::HashSet::new();
    found.retain(|candidate| {
        std::fs::canonicalize(&candidate.binary)
            .map(|path| seen.insert(path))
            .unwrap_or(true)
    });
    found
}

#[cfg(target_os = "linux")]
fn known_launchers() -> Vec<PathBuf> {
    candidates(&home_dir(), &config_base())
        .into_iter()
        .map(|candidate| candidate.binary)
        .collect()
}

#[cfg(target_os = "linux")]
fn launcher_for(label: &str) -> Option<&'static str> {
    match label {
        "Google Chrome" => Some("google-chrome"),
        "Google Chrome for Testing" => Some("chrome"),
        "Chromium" => Some("chromium"),
        "Microsoft Edge" => Some("microsoft-edge"),
        "Brave" => Some("brave-browser"),
        "Vivaldi" => Some("vivaldi-stable"),
        _ => None,
    }
}

/// Reads the managed-policy directory out of a browser's own verbose log. The
/// path differs per product (Chrome for Testing, Chromium, snap builds,
/// Flatpak), and guessing it wrong is why a policy write can look successful
/// while the browser ignores it.
#[cfg(any(target_os = "linux", test))]
fn parse_policy_dir(text: &str) -> Option<PathBuf> {
    for line in text.lines() {
        let rest = if let Some(index) = line.find("no policy file was found at: ") {
            &line[index..]
        } else if let Some(index) = line.find("Found mandatory policy file: ") {
            &line[index..]
        } else {
            continue;
        };
        let Some((_, value)) = rest.split_once(':') else {
            continue;
        };
        let value = value.trim();
        if !value.starts_with('/') {
            continue;
        }
        let mut path = PathBuf::from(value);
        if path
            .extension()
            .is_some_and(|extension| extension.eq_ignore_ascii_case("json"))
        {
            let Some(parent) = path.parent() else {
                continue;
            };
            path = parent.to_path_buf();
        }
        if path.to_string_lossy().ends_with("/policies/managed") {
            return Some(path);
        }
    }
    None
}

/// Asks one browser binary where it reads managed policies from. Runs headless
/// with a throwaway profile, exits on its own, and cleans up after itself.
#[cfg(target_os = "linux")]
fn probe_policy_dir(binary: &Path, scratch: &Path, stem: &str) -> Option<PathBuf> {
    let dir = scratch.join(stem);
    let log_path = scratch.join(format!("{stem}.log"));
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::remove_file(&log_path);
    std::fs::create_dir_all(&dir).ok()?;
    let log = std::fs::File::create(&log_path).ok()?;
    let mut child = Command::new(binary)
        .args([
            "--headless=new",
            "--disable-gpu",
            "--no-first-run",
            "--no-default-browser-check",
            "--enable-logging=stderr",
            "--v=1",
            "--dump-dom",
        ])
        .arg(format!("--user-data-dir={}", dir.display()))
        .arg("about:blank")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::from(log))
        .spawn()
        .ok()?;
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(12);
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if std::time::Instant::now() < deadline => {
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                break;
            }
        }
    }
    let text = std::fs::read_to_string(&log_path).unwrap_or_default();
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::remove_file(&log_path);
    parse_policy_dir(&text)
}

/// One policy directory per detected browser, probed in small parallel groups.
#[cfg(target_os = "linux")]
fn discover_dirs(browsers: &[Candidate], app_data_dir: &Path) -> Vec<Vec<PathBuf>> {
    let scratch = app_data_dir.join("policy-probe");
    let _ = std::fs::create_dir_all(&scratch);
    let mut probed: Vec<Option<PathBuf>> = vec![None; browsers.len()];
    for (chunk_index, chunk) in browsers.chunks(2).enumerate() {
        let base_index = chunk_index * 2;
        std::thread::scope(|scope| {
            let handles: Vec<_> = chunk
                .iter()
                .enumerate()
                .map(|(offset, candidate)| {
                    let binary = candidate.binary.clone();
                    let scratch = scratch.clone();
                    let stem = format!("{}-{}", base_index + offset, candidate.launcher);
                    scope.spawn(move || {
                        (
                            base_index + offset,
                            probe_policy_dir(&binary, &scratch, &stem),
                        )
                    })
                })
                .collect();
            for handle in handles {
                if let Ok((index, dir)) = handle.join() {
                    probed[index] = dir;
                }
            }
        });
    }
    let _ = std::fs::remove_dir_all(&scratch);
    browsers
        .iter()
        .zip(probed)
        .map(|(candidate, dir)| match dir {
            Some(dir) => vec![dir],
            None => candidate.fallback_dirs.clone(),
        })
        .collect()
}

/// Highest extension version installed under any of `roots`.
fn installed_in(roots: &[PathBuf], id: &str) -> Option<String> {
    let mut best: Option<String> = None;
    for root in roots {
        let Ok(profiles) = std::fs::read_dir(root) else {
            continue;
        };
        for profile in profiles.flatten() {
            let folder = profile.path().join("Extensions").join(id);
            let Ok(versions) = std::fs::read_dir(&folder) else {
                continue;
            };
            for version in versions.flatten() {
                if !version.path().is_dir() {
                    continue;
                }
                let name = version.file_name().to_string_lossy().to_string();
                if !name.starts_with(|character: char| character.is_ascii_digit()) {
                    continue;
                }
                let replace = match &best {
                    None => true,
                    Some(current) => version_newer(&name, current),
                };
                if replace {
                    best = Some(name);
                }
            }
        }
    }
    best
}

/// Version folders below `Extensions/<id>` that are older than `latest`.
/// Non-version folders (Chrome's `Temp`, `_metadata`) are left alone, and an
/// empty latest version disables the purge entirely.
fn stale_version_dirs(roots: &[PathBuf], id: &str, latest: &str) -> Vec<(String, PathBuf)> {
    if latest.trim().is_empty() {
        return Vec::new();
    }
    let mut found = Vec::new();
    for root in roots {
        let Ok(profiles) = std::fs::read_dir(root) else {
            continue;
        };
        for profile in profiles.flatten() {
            let folder = profile.path().join("Extensions").join(id);
            let Ok(versions) = std::fs::read_dir(&folder) else {
                continue;
            };
            for version in versions.flatten() {
                if !version.path().is_dir() {
                    continue;
                }
                let name = version.file_name().to_string_lossy().to_string();
                if !name.starts_with(|character: char| character.is_ascii_digit()) {
                    continue;
                }
                if version_newer(latest, &name) {
                    found.push((name, version.path()));
                }
            }
        }
    }
    found
}

/// Deletes old extension copies so the policy re-fetches the current CRX.
/// Returns the versions that were actually removed.
fn remove_stale_versions(roots: &[PathBuf], id: &str, latest: &str) -> Vec<String> {
    let mut removed: Vec<String> = Vec::new();
    for (version, path) in stale_version_dirs(roots, id, latest) {
        if std::fs::remove_dir_all(&path).is_ok() && !removed.contains(&version) {
            removed.push(version);
        }
    }
    removed.sort();
    removed
}

/// Records one browser's removed copies, merging repeated profile roots.
fn purge_stale_for(updates: &mut Vec<BrowserUpdate>, label: &str, roots: &[PathBuf], latest: &str) {
    let removed = remove_stale_versions(roots, CHROME_EXTENSION_ID, latest);
    if removed.is_empty() {
        return;
    }
    if let Some(entry) = updates.iter_mut().find(|entry| entry.label == label) {
        for version in removed {
            if !entry.removed.contains(&version) {
                entry.removed.push(version);
            }
        }
        return;
    }
    updates.push(BrowserUpdate {
        label: label.to_string(),
        removed,
        to: latest.to_string(),
    });
}

/// Polls each browser's profile until the extension shows up, or the budget
/// runs out. The filesystem is the only place that proves the browser obeyed
/// the policy.
fn wait_for_extension(
    targets: &[(String, Vec<PathBuf>)],
    budget: std::time::Duration,
) -> std::collections::HashMap<String, String> {
    let mut found: std::collections::HashMap<String, String> = std::collections::HashMap::new();
    let deadline = std::time::Instant::now() + budget;
    while targets.iter().any(|(label, _)| !found.contains_key(label)) {
        for (label, roots) in targets {
            if found.contains_key(label) {
                continue;
            }
            if let Some(version) = installed_in(roots, CHROME_EXTENSION_ID) {
                found.insert(label.clone(), version);
            }
        }
        if std::time::Instant::now() >= deadline {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(250));
    }
    found
}

/// How Chrome recorded an extension in its profile: 4 is unpacked, 8 is
/// command line, 9 is policy. An old unpacked copy with our pinned id shadows
/// the policy build, which looks exactly like "nothing happened".
#[cfg_attr(target_os = "windows", allow(dead_code))]
fn extension_location(roots: &[PathBuf], id: &str) -> Option<i64> {
    for root in roots {
        let Ok(profiles) = std::fs::read_dir(root) else {
            continue;
        };
        for profile in profiles.flatten() {
            for file in ["Preferences", "Secure Preferences"] {
                let path = profile.path().join(file);
                let Ok(text) = std::fs::read_to_string(&path) else {
                    continue;
                };
                let Ok(value) = serde_json::from_str::<serde_json::Value>(&text) else {
                    continue;
                };
                let location = value
                    .pointer("/extensions/settings")
                    .and_then(|settings| settings.get(id))
                    .and_then(|entry| entry.get("location"))
                    .and_then(serde_json::Value::as_i64);
                if location.is_some() {
                    return location;
                }
            }
        }
    }
    None
}

fn version_newer(candidate: &str, current: &str) -> bool {
    let parse = |value: &str| -> Vec<u64> {
        value
            .split('.')
            .map(|part| part.parse::<u64>().unwrap_or(0))
            .collect()
    };
    let left = parse(candidate);
    let right = parse(current);
    for index in 0..left.len().max(right.len()) {
        let left = left.get(index).copied().unwrap_or(0);
        let right = right.get(index).copied().unwrap_or(0);
        if left != right {
            return left > right;
        }
    }
    false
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
    let browsers = candidates(&home, &base);
    let mut report = PolicyReport::default();

    if browsers.is_empty() {
        report.warnings.push(
            "No Chromium browser was found. Install Chrome, Chromium, Edge, Brave or Vivaldi, then run this again."
                .to_string(),
        );
        return Ok(report);
    }

    let dirs = discover_dirs(&browsers, app_data_dir);
    let mut written: Vec<(&Candidate, PathBuf)> = Vec::new();
    let mut pending: Vec<(&Candidate, PathBuf)> = Vec::new();
    for (candidate, targets) in browsers.iter().zip(dirs) {
        for dir in targets {
            match write_direct(&dir, body) {
                Ok(_) => written.push((candidate, dir)),
                Err(_) => pending.push((candidate, dir)),
            }
        }
    }

    if !pending.is_empty() {
        let targets: Vec<(&str, &Path)> = pending
            .iter()
            .map(|(candidate, dir)| (candidate.label, dir.as_path()))
            .collect();
        match write_elevated(app_data_dir, &targets, body) {
            Ok(()) => {
                report.elevated = true;
                written.extend(
                    pending
                        .iter()
                        .map(|(candidate, dir)| (*candidate, dir.clone())),
                );
            }
            Err(error) => {
                for (candidate, dir) in &pending {
                    report.browsers.push(BrowserInstall {
                        label: candidate.label.to_string(),
                        policy_path: dir.display().to_string(),
                        status: InstallState::Failed,
                        detail: error.clone(),
                        launcher: Some(candidate.binary.display().to_string()),
                        version: None,
                    });
                }
            }
        }
    }

    let mut seen = std::collections::HashSet::new();
    for (candidate, dir) in &written {
        let path = dir.display().to_string();
        if !seen.insert(path.clone()) {
            continue;
        }
        report.browsers.push(BrowserInstall {
            label: candidate.label.to_string(),
            policy_path: path,
            status: InstallState::Installed,
            detail: String::new(),
            launcher: Some(candidate.binary.display().to_string()),
            version: None,
        });
    }

    let latest = latest_version();
    for (candidate, _) in &written {
        purge_stale_for(
            &mut report.updated,
            candidate.label,
            &candidate.roots(&base),
            latest,
        );
    }

    if report
        .browsers
        .iter()
        .any(|entry| entry.status == InstallState::Installed)
    {
        let updated_any = !report.updated.is_empty();
        let opened = open_preferred(&mut report, updated_any);
        let watch_label = match &opened {
            Opened::Launched(label) | Opened::AlreadyRunning(label) => Some(label.clone()),
            Opened::None => None,
        };

        let mut watch: Vec<&Candidate> = Vec::new();
        for (candidate, _) in &written {
            let selected = watch_label
                .as_deref()
                .map(|label| label == candidate.label)
                .unwrap_or(false);
            if selected || watch_label.is_none() {
                watch.push(candidate);
            }
        }
        watch.retain(|candidate| {
            !candidate.profile_names.is_empty() || !candidate.extra_roots.is_empty()
        });

        // The browser profile is the only honest proof: the policy file alone
        // says we wrote something, not that the browser read it.
        let targets: Vec<(String, Vec<PathBuf>)> = watch
            .iter()
            .map(|candidate| (candidate.label.to_string(), candidate.roots(&base)))
            .collect();
        let applied = wait_for_extension(&targets, std::time::Duration::from_secs(8));

        for entry in report.browsers.iter_mut() {
            if let Some(version) = applied.get(entry.label.as_str()) {
                entry.version = Some(version.clone());
            }
        }

        if !watch.is_empty() && !report.browsers.iter().any(|entry| entry.version.is_some()) {
            let unpacked = watch.iter().find(|candidate| {
                extension_location(&candidate.roots(&base), CHROME_EXTENSION_ID) == Some(4)
            });
            if let Some(candidate) = unpacked {
                report.warnings.push(format!(
                    "An unpacked copy of the extension is loaded in {}. Remove it from chrome://extensions, then add it again so the signed build can take over.",
                    candidate.label
                ));
            } else {
                match &opened {
                    Opened::AlreadyRunning(label) => report.warnings.push(format!(
                        "{label} is open but has not loaded the extension yet. Check chrome://extensions, then restart {label} once."
                    )),
                    Opened::Launched(label) => report.warnings.push(format!(
                        "{label} started but did not load the extension. Open chrome://extensions to see the reason, then add it again."
                    )),
                    Opened::None => {}
                }
            }
        }
    }

    Ok(report)
}

#[cfg(target_os = "linux")]
fn platform_installed_versions(_force: bool) -> Vec<BrowserExtension> {
    let base = config_base();
    // Linux reads /proc directly; no process is spawned on any poll.
    let commands = running_commands();
    candidates(&home_dir(), &base)
        .into_iter()
        .filter_map(|candidate| {
            installed_in(&candidate.roots(&base), CHROME_EXTENSION_ID).map(|version| {
                BrowserExtension {
                    label: candidate.label.to_string(),
                    version,
                    running: browser_running(Some(&commands), candidate.launcher),
                }
            })
        })
        .collect()
}

// ---------------------------------------------------------------------------
// Windows
// ---------------------------------------------------------------------------

#[cfg(target_os = "windows")]
const WINDOWS_BROWSERS: [(&str, &str, &str); 5] = [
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

#[cfg(target_os = "windows")]
fn launcher_for(label: &str) -> Option<&'static str> {
    WINDOWS_BROWSERS
        .iter()
        .find(|(name, _, exe)| *name == label && !exe.is_empty())
        .map(|(_, _, exe)| *exe)
}

#[cfg(target_os = "windows")]
fn known_launchers() -> Vec<PathBuf> {
    WINDOWS_BROWSERS
        .iter()
        .filter(|(_, _, exe)| !exe.is_empty())
        .map(|(_, _, exe)| PathBuf::from(exe))
        .collect()
}

/// Profile folder holding `Extensions\<id>` for this browser.
#[cfg(target_os = "windows")]
fn profile_roots_for(label: &str) -> Vec<PathBuf> {
    let Some(local) = std::env::var_os("LOCALAPPDATA").map(PathBuf::from) else {
        return Vec::new();
    };
    let relative = match label {
        "Google Chrome" => r"Google\Chrome\User Data",
        "Microsoft Edge" => r"Microsoft\Edge\User Data",
        "Brave" => r"BraveSoftware\Brave-Browser\User Data",
        "Vivaldi" => r"Vivaldi\User Data",
        "Chromium" => r"Chromium\User Data",
        _ => return Vec::new(),
    };
    let root = local.join(relative);
    root.is_dir().then_some(root).into_iter().collect()
}

#[cfg(target_os = "windows")]
fn install(_app_data_dir: &Path, _body: &str) -> Result<PolicyReport, String> {
    let mut report = PolicyReport::default();
    for (label, key, exe) in WINDOWS_BROWSERS {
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
            version: None,
        });
    }

    if report.browsers.is_empty() {
        report
            .warnings
            .push("No Chromium browser was found in the usual install folders.".to_string());
        return Ok(report);
    }

    let latest = latest_version();
    for entry in report
        .browsers
        .iter()
        .filter(|entry| entry.status == InstallState::Installed)
    {
        purge_stale_for(
            &mut report.updated,
            &entry.label,
            &profile_roots_for(&entry.label),
            latest,
        );
    }

    if report
        .browsers
        .iter()
        .any(|entry| entry.status == InstallState::Installed)
    {
        let updated_any = !report.updated.is_empty();
        let opened = open_preferred(&mut report, updated_any);
        let watch: Vec<(String, Vec<PathBuf>)> = match &opened {
            Opened::Launched(label) | Opened::AlreadyRunning(label) => {
                vec![(label.clone(), profile_roots_for(label))]
            }
            Opened::None => report
                .browsers
                .iter()
                .filter(|entry| entry.status == InstallState::Installed)
                .map(|entry| (entry.label.clone(), profile_roots_for(&entry.label)))
                .collect(),
        };
        let watch: Vec<(String, Vec<PathBuf>)> = watch
            .into_iter()
            .filter(|(_, roots)| !roots.is_empty())
            .collect();
        let applied = wait_for_extension(&watch, std::time::Duration::from_secs(8));
        for entry in report.browsers.iter_mut() {
            if let Some(version) = applied.get(&entry.label) {
                entry.version = Some(version.clone());
            }
        }
        if !watch.is_empty() && !report.browsers.iter().any(|entry| entry.version.is_some()) {
            report.warnings.push(match &opened {
                Opened::AlreadyRunning(label) => format!(
                    "{label} is open but has not loaded the extension yet. Check chrome://extensions, then restart {label} once."
                ),
                Opened::Launched(label) => format!(
                    "{label} started but did not load the extension. Open chrome://extensions to see the reason, then add it again."
                ),
                Opened::None => "The policy was written. Open the browser once to finish the install.".to_string(),
            });
        }
    }

    Ok(report)
}

#[cfg(target_os = "windows")]
fn platform_installed_versions(force: bool) -> Vec<BrowserExtension> {
    // Only the manual "Check again" (force) may spawn tasklist (D12). A plain
    // poll answers "running" from ext_bridge::client_count() instead.
    let commands = force.then(running_commands);
    WINDOWS_BROWSERS
        .iter()
        .filter(|(_, _, exe)| !exe.is_empty())
        .filter_map(|(label, _, exe)| {
            installed_in(&profile_roots_for(label), CHROME_EXTENSION_ID).map(|version| {
                BrowserExtension {
                    label: (*label).to_string(),
                    version,
                    running: browser_running(commands.as_deref(), program_name(exe)),
                }
            })
        })
        .collect()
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
    let latest = latest_version();
    for (label, domain, app) in browsers {
        if !Path::new(app).exists() {
            continue;
        }
        let roots = profile_roots_for(label);
        purge_stale_for(&mut report.updated, label, &roots, latest);
        let _ = write!(payloads, "{}", payload(domain, &settings));
        report.browsers.push(BrowserInstall {
            label: label.to_string(),
            policy_path: format!("/Library/Managed Preferences/{domain}"),
            status: InstallState::Pending,
            detail: "Approve the profile in System Settings, then reopen the browser.".to_string(),
            launcher: launcher_for(label).map(str::to_string),
            version: installed_in(&roots, CHROME_EXTENSION_ID),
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

#[cfg(target_os = "macos")]
fn known_launchers() -> Vec<PathBuf> {
    [
        "/Applications/Google Chrome.app",
        "/Applications/Microsoft Edge.app",
        "/Applications/Brave Browser.app",
        "/Applications/Vivaldi.app",
    ]
    .iter()
    .map(PathBuf::from)
    .collect()
}

/// Profile folder holding `Extensions/<id>` for this browser.
#[cfg(target_os = "macos")]
fn profile_roots_for(label: &str) -> Vec<PathBuf> {
    let support = home_dir().join("Library/Application Support");
    let relative = match label {
        "Google Chrome" => "Google/Chrome",
        "Microsoft Edge" => "Microsoft Edge",
        "Brave" => "BraveSoftware/Brave-Browser",
        "Vivaldi" => "Vivaldi",
        _ => return Vec::new(),
    };
    let root = support.join(relative);
    root.is_dir().then_some(root).into_iter().collect()
}

#[cfg(target_os = "macos")]
fn platform_installed_versions(force: bool) -> Vec<BrowserExtension> {
    // Spawning `ps` on every poll is what D12 removes on macOS too.
    let commands = force.then(running_commands);
    ["Google Chrome", "Microsoft Edge", "Brave", "Vivaldi"]
        .iter()
        .filter_map(|label| {
            installed_in(&profile_roots_for(label), CHROME_EXTENSION_ID).map(|version| {
                BrowserExtension {
                    label: (*label).to_string(),
                    version,
                    running: browser_running(commands.as_deref(), label),
                }
            })
        })
        .collect()
}

/// How long a full browser scan (which may spawn `tasklist` on Windows) is
/// reused before the manual "Check again" is needed (D12).
const INSTALLED_CACHE_TTL: std::time::Duration = std::time::Duration::from_secs(15);

type InstalledCache = Option<(std::time::Instant, Vec<BrowserExtension>)>;

fn installed_cache() -> &'static std::sync::Mutex<InstalledCache> {
    static CACHE: std::sync::OnceLock<std::sync::Mutex<InstalledCache>> =
        std::sync::OnceLock::new();
    CACHE.get_or_init(|| std::sync::Mutex::new(None))
}

/// Drops the 15 s scan cache after a policy run changed what is on disk.
fn invalidate_installed_cache() {
    if let Ok(mut guard) = installed_cache().lock() {
        *guard = None;
    }
}

/// Running state for one browser. A forced refresh (manual "Check again")
/// reads the process list; a background poll spawns nothing and treats an open
/// extension bridge connection as the authoritative "running" signal.
fn browser_running(commands: Option<&[String]>, browser: &str) -> bool {
    match commands {
        Some(names) => is_running(names, browser),
        None => crate::ext_bridge::client_count() > 0,
    }
}

/// Browsers that already hold the extension, read from their own profiles.
/// `force` bypasses the 15 s cache and is the only path that spawns a process
/// on Windows/macOS. The background poll must pass `false`.
pub fn installed_versions(force: bool) -> Vec<BrowserExtension> {
    let now = std::time::Instant::now();
    if !force {
        if let Ok(guard) = installed_cache().lock() {
            if let Some((at, cached)) = guard.as_ref() {
                if now.duration_since(*at) < INSTALLED_CACHE_TTL {
                    return cached.clone();
                }
            }
        }
    }
    let fresh = platform_installed_versions(force);
    if let Ok(mut guard) = installed_cache().lock() {
        *guard = Some((now, fresh.clone()));
    }
    fresh
}

/// Entry point used by the command.
pub fn install_policy(app_data_dir: &Path) -> Result<PolicyReport, String> {
    let report = install(app_data_dir, &policy_json());
    // The profile scan is cached for 15 s; the install just changed it.
    invalidate_installed_cache();
    report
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

    #[test]
    fn policy_dir_comes_from_the_browser_log() {
        let missing = "[1:1:0101/000000.000000:VERBOSE1:components/policy/core/common/config_dir_policy_loader.cc:120] Skipping mandatory platform policies because no policy file was found at: /etc/opt/chrome_for_testing/policies/managed";
        assert_eq!(
            parse_policy_dir(missing),
            Some(PathBuf::from(
                "/etc/opt/chrome_for_testing/policies/managed"
            ))
        );

        let found = "[1:1:0101/000000.000000:VERBOSE1:components/policy/core/common/config_dir_policy_loader.cc:115] Found mandatory policy file: /etc/opt/chrome/policies/managed/zylra-extension.json";
        assert_eq!(
            parse_policy_dir(found),
            Some(PathBuf::from("/etc/opt/chrome/policies/managed"))
        );

        assert_eq!(parse_policy_dir("nothing useful here"), None);
    }

    #[test]
    fn latest_version_tracks_the_release_file() {
        let parsed: serde_json::Value = serde_json::from_str(EXTENSION_RELEASE).unwrap();
        let published = parsed["published"].as_str().unwrap_or_default();
        assert!(!published.is_empty());
        assert_eq!(latest_version(), published);
    }

    #[test]
    fn stale_extension_copies_are_removed() {
        let root = std::env::temp_dir().join(format!("zylra-stale-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let folder = root
            .join("Default")
            .join("Extensions")
            .join(CHROME_EXTENSION_ID);
        for version in ["1.0.2", "1.0.3", "1.0.10", "1.0.11"] {
            std::fs::create_dir_all(folder.join(version)).unwrap();
        }
        std::fs::create_dir_all(folder.join("Temp")).unwrap();

        let removed =
            remove_stale_versions(std::slice::from_ref(&root), CHROME_EXTENSION_ID, "1.0.10");
        assert_eq!(removed, vec!["1.0.2".to_string(), "1.0.3".to_string()]);
        assert!(!folder.join("1.0.2").exists());
        assert!(!folder.join("1.0.3").exists());
        assert!(folder.join("1.0.10").is_dir());
        // A copy newer than the advertised version is kept.
        assert!(folder.join("1.0.11").is_dir());
        assert!(folder.join("Temp").is_dir());

        // Nothing to purge, and an empty latest version never deletes files.
        assert!(
            remove_stale_versions(std::slice::from_ref(&root), CHROME_EXTENSION_ID, "1.0.10")
                .is_empty()
        );
        std::fs::create_dir_all(folder.join("0.9.0")).unwrap();
        assert!(
            remove_stale_versions(std::slice::from_ref(&root), CHROME_EXTENSION_ID, "").is_empty()
        );
        assert!(folder.join("0.9.0").is_dir());

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn each_chromium_opens_its_own_extensions_page() {
        assert_eq!(extensions_page_url("Google Chrome"), "chrome://extensions/");
        assert_eq!(extensions_page_url("Chromium"), "chrome://extensions/");
        assert_eq!(extensions_page_url("Microsoft Edge"), "edge://extensions/");
        assert_eq!(extensions_page_url("Brave"), "brave://extensions/");
        assert_eq!(extensions_page_url("Vivaldi"), "vivaldi://extensions/");
    }

    #[test]
    fn highest_installed_version_wins() {
        let root = std::env::temp_dir().join(format!("zylra-profile-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let extensions = root
            .join("Default")
            .join("Extensions")
            .join(CHROME_EXTENSION_ID);
        std::fs::create_dir_all(extensions.join("1.0.2")).unwrap();
        std::fs::create_dir_all(extensions.join("1.0.10")).unwrap();
        std::fs::create_dir_all(extensions.join("Temp")).unwrap();
        assert_eq!(
            installed_in(std::slice::from_ref(&root), CHROME_EXTENSION_ID),
            Some("1.0.10".to_string())
        );
        assert!(version_newer("1.0.10", "1.0.2"));
        assert!(!version_newer("1.0.2", "1.0.10"));
        assert_eq!(installed_in(&[], CHROME_EXTENSION_ID), None);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn unpacked_copy_is_visible_in_preferences() {
        let root = std::env::temp_dir().join(format!("zylra-prefs-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let profile = root.join("Default");
        std::fs::create_dir_all(&profile).unwrap();
        std::fs::write(
            profile.join("Preferences"),
            format!(
                r#"{{"extensions":{{"settings":{{"{CHROME_EXTENSION_ID}":{{"location":4}}}}}}}}"#
            ),
        )
        .unwrap();
        assert_eq!(
            extension_location(std::slice::from_ref(&root), CHROME_EXTENSION_ID),
            Some(4)
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn launcher_paths_are_named_for_running_checks() {
        assert_eq!(
            program_name("/opt/google/chrome/google-chrome"),
            "google-chrome"
        );
        assert_eq!(program_name("google-chrome"), "google-chrome");
    }

    /// Real end-to-end check, opt-in because it starts a browser. The policy
    /// file must already be in the directory the binary reads (the test prints
    /// it when it is missing).
    ///
    /// ZYLRA_TEST_CHROME=/path/to/chrome cargo test --lib -- --ignored --nocapture
    #[cfg(target_os = "linux")]
    #[test]
    #[ignore]
    fn browser_installs_the_extension_from_the_policy() {
        let Ok(chrome) = std::env::var("ZYLRA_TEST_CHROME") else {
            return;
        };
        let binary = PathBuf::from(chrome);
        let scratch = std::env::temp_dir().join(format!("zylra-e2e-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&scratch);
        std::fs::create_dir_all(&scratch).unwrap();

        let dir =
            probe_policy_dir(&binary, &scratch, "e2e").expect("the browser prints its policy dir");
        let policy_file = dir.join(POLICY_FILE);
        assert!(
            policy_file.is_file(),
            "put the managed policy at {} first",
            policy_file.display()
        );

        let profile = scratch.join("profile");
        let mut child = Command::new(&binary)
            .args([
                "--headless=new",
                "--disable-gpu",
                "--no-first-run",
                "--no-default-browser-check",
            ])
            .arg(format!("--user-data-dir={}", profile.display()))
            .arg("about:blank")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .expect("browser start");

        let found = wait_for_extension(
            &[("Test".to_string(), vec![profile])],
            std::time::Duration::from_secs(30),
        );
        let _ = child.kill();
        let _ = child.wait();
        let _ = std::fs::remove_dir_all(&scratch);
        let version = found.get("Test").expect("extension installed from policy");
        assert!(!version.is_empty());
    }
}
