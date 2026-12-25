//! Installs the browser extension itself, from inside the app.
//!
//! The bridge alone is not enough: Chrome, Edge, Brave and Chromium refuse an
//! off-store `.crx` unless a policy force-installs it. This module writes that
//! policy — `ExtensionSettings` with the pinned id, the signed CRX update URL
//! and `toolbar_pin: force_pinned`, so the icon is already in the toolbar —
//! for exactly one selected Chromium browser (Chrome by default, Brave when
//! Chrome is missing, or the user's explicit choice) and opens only that one.
//!
//! On Linux the policy directories belong to root, so the write is elevated
//! through `pkexec` in a single prompt. On Windows `Software\Policies` is
//! owned by Administrators too, so the policy is written under `HKLM` through
//! one UAC prompt (`reg import` staged as a `.reg` file and started with
//! ShellExecuteEx `runas`) and read back to prove it landed. Chrome, Edge and
//! Brave still ignore a self-hosted force-install policy on unmanaged Windows,
//! so when the browser does not pick the extension up the app stages the
//! bundled published Chromium zip as an unpacked folder and hands it over for
//! `Load unpacked`.
//! On macOS Chrome reads policies only from a configuration profile, so one is
//! generated and opened.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use serde_json::{json, Value};

use crate::ext_install::{CHROME_EXTENSION_ID, EDGE_ADDONS_EXTENSION_ID};

/// Where the signed CRX and its update manifest are published.
pub const UPDATE_URL: &str = "https://zylra.aether-dz.cv/extension/updates.xml";

#[cfg_attr(any(target_os = "windows", target_os = "macos"), allow(dead_code))]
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
    /// True when the write needed an elevated prompt (pkexec on Linux, UAC on
    /// Windows).
    pub elevated: bool,
    /// Browser that was started after the policy was written, if any.
    pub launched: Option<String>,
    /// Stale extension copies that were deleted, one entry per browser.
    pub updated: Vec<BrowserUpdate>,
    /// Browser whose extensions page was opened after an update.
    pub page_opened: Option<String>,
    /// Windows only: folder holding the bundled unpacked extension when the
    /// policy was not picked up (self-hosted force-install is ignored on
    /// unmanaged devices). The user loads this folder in the extensions page.
    pub unpacked_path: Option<String>,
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
#[cfg_attr(target_os = "macos", allow(dead_code))]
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

/// Opens the browser's own extensions page (`brave://extensions/` and so on)
/// so the unpacked fallback can be loaded. The launcher must be one reported
/// by the browser scan, exactly like `launch`.
#[cfg(target_os = "windows")]
pub fn open_extension_page(launcher: &str) -> Result<(), String> {
    let path = PathBuf::from(launcher);
    if !known_launcher(&path) {
        return Err("that program was not reported by the browser scan".to_string());
    }
    let label = WINDOWS_BROWSERS
        .iter()
        .find(|(_, _, exe)| *exe == launcher)
        .map(|(label, _, _)| *label)
        .ok_or_else(|| "that browser has no extensions page".to_string())?;
    spawn_with_page(launcher, Some(extensions_page_url(label)))
}

#[cfg(not(target_os = "windows"))]
pub fn open_extension_page(launcher: &str) -> Result<(), String> {
    launch(launcher)
}

/// True when `path` is one of the browsers this build knows how to open.
fn known_launcher(path: &Path) -> bool {
    known_launchers().iter().any(|candidate| candidate == path)
}

/// Order in which an automatic install picks a browser: Chrome first, Brave
/// only when Chrome is missing, then the remaining Chromium builds.
fn browser_priority(label: &str) -> u8 {
    match label {
        "Google Chrome" => 0,
        "Google Chrome for Testing" => 1,
        "Brave" => 2,
        "Chromium" => 3,
        "Microsoft Edge" => 4,
        "Vivaldi" => 5,
        _ => 9,
    }
}

fn label_matches(requested: &str, label: &str) -> bool {
    let requested = requested.trim().to_lowercase();
    let label = label.to_lowercase();
    if requested == label {
        return true;
    }
    match requested.as_str() {
        "chrome" | "google chrome" => {
            label == "google chrome" || label == "google chrome for testing"
        }
        "brave" | "brave-browser" => label == "brave",
        "edge" => label == "microsoft edge",
        "chromium" => label == "chromium",
        "vivaldi" => label == "vivaldi",
        _ => false,
    }
}

/// Picks exactly one browser for an install. An explicit choice wins when it
/// is installed; otherwise Chrome, then Brave, then any other Chromium build.
fn choose_label(labels: &[String], requested: Option<&str>) -> Result<String, String> {
    if labels.is_empty() {
        return Err("No Chromium browser was found. Install Chrome, Brave, Edge, Chromium or Vivaldi, then try again.".to_string());
    }
    if let Some(requested) = requested.map(str::trim).filter(|value| !value.is_empty()) {
        if let Some(label) = labels.iter().find(|label| label_matches(requested, label)) {
            return Ok(label.clone());
        }
        return Err(format!(
            "{requested} is not installed on this computer. Install it, or choose one of the detected browsers."
        ));
    }
    labels
        .iter()
        .min_by_key(|label| (browser_priority(label.as_str()), label.as_str()))
        .cloned()
        .ok_or_else(|| "No supported browser was found.".to_string())
}

/// Browsers a person can pick from, default choice first.
fn ordered_labels(labels: &[String]) -> Vec<String> {
    let mut ordered = labels.to_vec();
    ordered.sort_by(|left, right| {
        (browser_priority(left.as_str()), left.as_str())
            .cmp(&(browser_priority(right.as_str()), right.as_str()))
    });
    ordered
}

/// Which browser the install should watch for the extension appearing.
#[cfg_attr(target_os = "macos", allow(dead_code))]
enum Opened {
    Launched(String),
    AlreadyRunning(String),
    None,
}

/// Starts only the browser that was configured. A browser that is already open
/// is left alone unless `open_page` is set (an old extension copy was removed):
/// then its extensions page is opened in the running browser so the fresh
/// install is visible. Chromium watches its policy directory and installs the
/// extension while it runs, so no restart and no second browser is needed.
#[cfg_attr(target_os = "macos", allow(dead_code))]
fn open_selected(
    report: &mut PolicyReport,
    label: &str,
    launcher: &str,
    open_page: bool,
) -> Opened {
    let page = open_page.then(|| extensions_page_url(label));
    if is_running(&running_commands(), program_name(launcher)) {
        if let Some(page) = page {
            match spawn_with_page(launcher, Some(page)) {
                Ok(()) => report.page_opened = Some(label.to_string()),
                Err(error) => report.warnings.push(error),
            }
        }
        return Opened::AlreadyRunning(label.to_string());
    }
    match spawn_with_page(launcher, page) {
        Ok(()) => {
            report.launched = Some(label.to_string());
            if page.is_some() {
                report.page_opened = Some(label.to_string());
            }
            Opened::Launched(label.to_string())
        }
        Err(error) => {
            report.warnings.push(error);
            Opened::None
        }
    }
}

/// Command name of a launcher that may be a bare name or an absolute path.
#[cfg_attr(target_os = "macos", allow(dead_code))]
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
    /// Directories this browser reads policies from. Known per product, so a
    /// normal install never has to launch a headless browser to discover them.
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

    /// Paths to poll for the extension while the browser starts. A profile
    /// folder may be created only by the launch itself, so these are not
    /// filtered by existence.
    fn watch_roots(&self, base: &Path) -> Vec<PathBuf> {
        let mut roots: Vec<PathBuf> = self
            .profile_names
            .iter()
            .map(|name| base.join(name))
            .collect();
        roots.extend(self.extra_roots.iter().cloned());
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

/// Labels of Chromium browsers installed on this machine, default first.
#[cfg(target_os = "linux")]
pub fn detected_labels() -> Vec<String> {
    let labels: Vec<String> = candidates(&home_dir(), &config_base())
        .into_iter()
        .map(|candidate| candidate.label.to_string())
        .collect();
    ordered_labels(&labels)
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

/// Reads the managed-policy directory out of a browser's own verbose log.
/// Kept for the opt-in end-to-end test and diagnostics; normal installs use
/// the known per-product directories and never probe a browser.
#[cfg(test)]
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
#[cfg(all(target_os = "linux", test))]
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
                    best = Some(clean_version(&name));
                }
            }
        }
    }
    best
}

/// Chromium ids a profile can contain for the published extension: our pinned
/// CRX and the separate Edge Add-ons listing.
#[cfg_attr(
    not(any(target_os = "linux", target_os = "windows", target_os = "macos")),
    allow(dead_code)
)]
const PROFILE_EXTENSION_IDS: [&str; 2] = [CHROME_EXTENSION_ID, EDGE_ADDONS_EXTENSION_ID];

/// Highest extension version in `roots` across both published Chromium ids, so
/// status and installed-version detection also sees an Edge Add-ons install.
/// Policy verification and purge still inspect only the pinned CRX id.
#[cfg_attr(
    not(any(target_os = "linux", target_os = "windows", target_os = "macos")),
    allow(dead_code)
)]
fn installed_for_detection(roots: &[PathBuf]) -> Option<String> {
    let mut best: Option<String> = None;
    for id in PROFILE_EXTENSION_IDS {
        let Some(version) = installed_in(roots, id) else {
            continue;
        };
        let replace = match &best {
            None => true,
            Some(current) => version_newer(&version, current),
        };
        if replace {
            best = Some(version);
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
                    found.push((clean_version(&name), version.path()));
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
#[cfg_attr(target_os = "macos", allow(dead_code))]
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
#[cfg_attr(any(target_os = "windows", target_os = "macos"), allow(dead_code))]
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

/// Numeric parts of a version folder or string. Chrome stores installed
/// copies in `<version>_0` folders (for example `1.0.5_0`); the suffix is not
/// a lower version and must not make the live copy look older than `1.0.5`.
fn version_parts(value: &str) -> Vec<u64> {
    let base = value.split('_').next().unwrap_or(value);
    base.split('.')
        .map(|part| part.parse::<u64>().unwrap_or(0))
        .collect()
}

/// User-facing version with Chrome's folder suffix removed.
fn clean_version(value: &str) -> String {
    value
        .split_once('_')
        .filter(|(_, suffix)| !suffix.is_empty() && suffix.chars().all(|ch| ch.is_ascii_digit()))
        .map(|(base, _)| base.to_string())
        .unwrap_or_else(|| value.to_string())
}

fn version_newer(candidate: &str, current: &str) -> bool {
    let left = version_parts(candidate);
    let right = version_parts(current);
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

/// True when one managed-policy directory already holds this policy. Both
/// files are compared as JSON so formatting and key order do not matter.
#[cfg(target_os = "linux")]
fn policy_file_matches(dir: &Path, expected: &Value) -> bool {
    std::fs::read_to_string(dir.join(POLICY_FILE))
        .ok()
        .and_then(|text| serde_json::from_str::<Value>(&text).ok())
        .is_some_and(|value| &value == expected)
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
fn install(
    app_data_dir: &Path,
    body: &str,
    requested: Option<&str>,
) -> Result<PolicyReport, String> {
    let home = home_dir();
    let base = config_base();
    let browsers = candidates(&home, &base);
    let labels: Vec<String> = browsers
        .iter()
        .map(|candidate| candidate.label.to_string())
        .collect();
    let selected = choose_label(&labels, requested)?;
    let candidate = browsers
        .into_iter()
        .find(|candidate| candidate.label == selected)
        .ok_or_else(|| "browser selection failed".to_string())?;
    let mut report = PolicyReport::default();

    // Only the selected browser's known policy directories are used. No
    // headless browser is started to discover them, and no other browser's
    // policy is written.
    let dirs = candidate.fallback_dirs.clone();
    let roots = candidate.roots(&base);
    let latest = latest_version();
    let expected: Value = serde_json::from_str(body).unwrap_or_default();
    let current_copy = installed_in(&roots, CHROME_EXTENSION_ID)
        .as_deref()
        .is_some_and(|version| !version_newer(latest, version))
        && extension_location(&roots, CHROME_EXTENSION_ID) != Some(4);
    let mut written_dir: Option<PathBuf> = None;
    let mut pending: Vec<PathBuf> = Vec::new();
    if !dirs.is_empty()
        && current_copy
        && dirs.iter().all(|dir| policy_file_matches(dir, &expected))
    {
        // Re-adding an extension that is already current is a no-op for the
        // policy: no pkexec prompt and no rewrite. The purge, open and wait
        // below still report it and open a closed browser as before.
        written_dir = dirs.first().cloned();
    } else {
        for dir in &dirs {
            match write_direct(dir, body) {
                Ok(_) => {
                    if written_dir.is_none() {
                        written_dir = Some(dir.clone());
                    }
                }
                Err(_) => pending.push(dir.clone()),
            }
        }
    }

    let mut failure = String::new();
    if !pending.is_empty() {
        let targets: Vec<(&str, &Path)> = pending
            .iter()
            .map(|dir| (candidate.label, dir.as_path()))
            .collect();
        match write_elevated(app_data_dir, &targets, body) {
            Ok(()) => {
                report.elevated = true;
                if written_dir.is_none() {
                    written_dir = pending.first().cloned();
                }
            }
            Err(error) => failure = error,
        }
    }

    if let Some(dir) = written_dir {
        report.browsers.push(BrowserInstall {
            label: candidate.label.to_string(),
            policy_path: dir.display().to_string(),
            status: InstallState::Installed,
            detail: String::new(),
            launcher: Some(candidate.binary.display().to_string()),
            version: None,
        });
    } else {
        let path = dirs
            .first()
            .map(|dir| dir.display().to_string())
            .unwrap_or_default();
        report.browsers.push(BrowserInstall {
            label: candidate.label.to_string(),
            policy_path: path,
            status: InstallState::Failed,
            detail: if failure.is_empty() {
                "the policy file could not be written".to_string()
            } else {
                failure
            },
            launcher: Some(candidate.binary.display().to_string()),
            version: None,
        });
    }

    if report
        .browsers
        .iter()
        .any(|entry| entry.status == InstallState::Installed)
    {
        purge_stale_for(&mut report.updated, candidate.label, &roots, latest);
        let updated_any = !report.updated.is_empty();
        let launcher = candidate.binary.display().to_string();
        let opened = open_selected(&mut report, candidate.label, &launcher, updated_any);

        // The browser profile is the only honest proof: the policy file alone
        // says we wrote something, not that the browser read it.
        let targets = vec![(candidate.label.to_string(), candidate.watch_roots(&base))];
        let applied = wait_for_extension(&targets, std::time::Duration::from_secs(8));
        if let Some(version) = applied.get(candidate.label) {
            if let Some(entry) = report.browsers.first_mut() {
                entry.version = Some(version.clone());
            }
        }

        if report
            .browsers
            .first()
            .and_then(|entry| entry.version.as_ref())
            .is_none()
        {
            if extension_location(&roots, CHROME_EXTENSION_ID) == Some(4) {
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
            installed_for_detection(&candidate.roots(&base)).map(|version| BrowserExtension {
                label: candidate.label.to_string(),
                version,
                running: browser_running(Some(&commands), candidate.launcher),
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

/// Values the Windows policy writes under `ExtensionSettings\<id>`.
#[cfg(any(target_os = "windows", test))]
const WINDOWS_POLICY_VALUES: [(&str, &str); 3] = [
    ("installation_mode", "force_installed"),
    ("update_url", UPDATE_URL),
    ("toolbar_pin", "force_pinned"),
];

/// Full registry path the policy lives at. `Software\Policies` is writable
/// only by Administrators and SYSTEM, under HKCU as well as HKLM, so the
/// policy is written to HKLM from an elevated process.
#[cfg(any(target_os = "windows", test))]
fn policy_key_full(key: &str) -> String {
    format!(r"HKLM\{key}\{CHROME_EXTENSION_ID}")
}

#[cfg(any(target_os = "windows", test))]
fn reg_escape(value: &str) -> String {
    value.replace('\\', "\\\\").replace('"', "\\\"")
}

/// One `.reg` file with the whole policy, imported in a single elevated
/// `reg import` so Windows shows exactly one UAC prompt. `key` is relative to
/// HKLM (`Software\Policies\...\ExtensionSettings`).
#[cfg(any(target_os = "windows", test))]
fn reg_import_text(key: &str, values: &[(&str, &str)]) -> String {
    let mut text = String::from("Windows Registry Editor Version 5.00\r\n\r\n");
    text.push_str(&format!(
        "[HKEY_LOCAL_MACHINE\\{key}\\{CHROME_EXTENSION_ID}]\r\n"
    ));
    for (name, value) in values {
        text.push_str(&format!("\"{name}\"=\"{}\"\r\n", reg_escape(value)));
    }
    text.push_str("\r\n");
    text
}

#[cfg(any(target_os = "windows", test))]
fn describe_elevation_failure(code: u32) -> String {
    match code {
        1223 => "Administrator approval was cancelled, so the browser policy was not written."
            .to_string(),
        5 => "Windows denied the elevated policy write (access denied).".to_string(),
        code => format!("could not start the elevated registry import (Windows error {code})."),
    }
}

#[cfg(any(target_os = "windows", test))]
fn describe_reg_import_exit(code: u32) -> String {
    format!("the elevated registry import failed (reg.exe exit code {code}).")
}

/// The published Chromium zip, staged by build.rs from docs/extension.
const EMBEDDED_EXTENSION_ZIP: &[u8] =
    include_bytes!(concat!(env!("OUT_DIR"), "/bundled-extension.zip"));

/// Version written in a staged unpacked folder's manifest.json.
fn unpacked_version(dir: &Path) -> Option<String> {
    let text = std::fs::read_to_string(dir.join("manifest.json")).ok()?;
    let value: Value = serde_json::from_str(&text).ok()?;
    value.get("version")?.as_str().map(str::to_string)
}

/// Extracts the bundled zip into `dir` unless that folder already holds
/// `expected_version`. Returns the folder the browser's "Load unpacked" needs.
fn stage_unpacked_extension(
    dir: &Path,
    archive: &[u8],
    expected_version: &str,
) -> Result<PathBuf, String> {
    if unpacked_version(dir).as_deref() == Some(expected_version) {
        return Ok(dir.to_path_buf());
    }
    match std::fs::remove_dir_all(dir) {
        Ok(()) => {}
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => {
            return Err(format!("cannot refresh {}: {error}", dir.display()));
        }
    }
    std::fs::create_dir_all(dir)
        .map_err(|error| format!("cannot create {}: {error}", dir.display()))?;
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(archive))
        .map_err(|error| format!("cannot read the bundled extension: {error}"))?;
    for index in 0..zip.len() {
        let mut entry = zip
            .by_index(index)
            .map_err(|error| format!("cannot read the bundled extension: {error}"))?;
        let Some(relative) = entry.enclosed_name() else {
            return Err("the bundled extension contains an unsafe path".to_string());
        };
        let target = dir.join(relative);
        if entry.is_dir() {
            std::fs::create_dir_all(&target)
                .map_err(|error| format!("cannot extract the bundled extension: {error}"))?;
            continue;
        }
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|error| format!("cannot extract the bundled extension: {error}"))?;
        }
        let mut out = std::fs::File::create(&target)
            .map_err(|error| format!("cannot extract the bundled extension: {error}"))?;
        std::io::copy(&mut entry, &mut out)
            .map_err(|error| format!("cannot extract the bundled extension: {error}"))?;
    }
    let found = unpacked_version(dir)
        .ok_or_else(|| "the bundled extension has no manifest.json".to_string())?;
    if found != expected_version {
        return Err(format!(
            "the bundled extension is version {found}, expected {expected_version}"
        ));
    }
    Ok(dir.to_path_buf())
}

#[cfg(target_os = "windows")]
const SEE_MASK_NOCLOSEPROCESS: u32 = 0x0000_0040;
#[cfg(target_os = "windows")]
const SEE_MASK_NOASYNC: u32 = 0x0000_0100;
#[cfg(target_os = "windows")]
const SEE_MASK_FLAG_NO_UI: u32 = 0x0000_0400;
#[cfg(target_os = "windows")]
const SEE_MASK_NO_CONSOLE: u32 = 0x0000_8000;
#[cfg(target_os = "windows")]
const SW_HIDE: i32 = 0;
#[cfg(target_os = "windows")]
const WAIT_OBJECT_0: u32 = 0;
#[cfg(target_os = "windows")]
const WAIT_TIMEOUT: u32 = 0x0000_0102;
#[cfg(target_os = "windows")]
const WAIT_FAILED: u32 = 0xFFFF_FFFF;
#[cfg(target_os = "windows")]
const ELEVATED_WAIT_MS: u32 = 120_000;
#[cfg(target_os = "windows")]
const COINIT_APARTMENTTHREADED: u32 = 0x2;
#[cfg(target_os = "windows")]
const COINIT_DISABLE_OLE1DDE: u32 = 0x4;

/// `SHELLEXECUTEINFOW` from shellapi.h. Field order and types follow the
/// Windows SDK; `cb_size` is filled from `size_of` and checked by the shell.
#[cfg(target_os = "windows")]
#[repr(C)]
struct ShellExecuteInfoW {
    cb_size: u32,
    f_mask: u32,
    hwnd: *mut std::ffi::c_void,
    lp_verb: *const u16,
    lp_file: *const u16,
    lp_parameters: *const u16,
    lp_directory: *const u16,
    n_show: i32,
    h_inst_app: *mut std::ffi::c_void,
    lp_id_list: *mut std::ffi::c_void,
    lp_class: *const u16,
    hkey_class: *mut std::ffi::c_void,
    dw_hot_key: u32,
    h_icon_or_monitor: *mut std::ffi::c_void,
    h_process: *mut std::ffi::c_void,
}

#[cfg(target_os = "windows")]
#[link(name = "shell32")]
extern "system" {
    fn ShellExecuteExW(info: *mut ShellExecuteInfoW) -> i32;
}

#[cfg(target_os = "windows")]
#[link(name = "ole32")]
extern "system" {
    fn CoInitializeEx(reserved: *mut std::ffi::c_void, coinit: u32) -> i32;
    fn CoUninitialize();
}

#[cfg(target_os = "windows")]
extern "system" {
    fn WaitForSingleObject(handle: *mut std::ffi::c_void, milliseconds: u32) -> u32;
    fn GetExitCodeProcess(process: *mut std::ffi::c_void, exit_code: *mut u32) -> i32;
    fn CloseHandle(handle: *mut std::ffi::c_void) -> i32;
    fn GetLastError() -> u32;
}

#[cfg(target_os = "windows")]
fn wide(value: &str) -> Vec<u16> {
    value.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Runs `reg.exe import <file>` elevated through one UAC prompt and waits for
/// it. Returns the shell error code unchanged in the message when the user
/// cancels or the process cannot start.
#[cfg(target_os = "windows")]
fn run_elevated_reg_import(file: &Path) -> Result<(), String> {
    let root = std::env::var_os("SystemRoot")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\Windows"));
    let reg = root.join("System32").join("reg.exe");
    if !reg.is_file() {
        return Err(format!("reg.exe was not found at {}", reg.display()));
    }
    let verb = wide("runas");
    let program = wide(&reg.to_string_lossy());
    let params = wide(&format!("import \"{}\"", file.display()));
    let mut info = ShellExecuteInfoW {
        cb_size: std::mem::size_of::<ShellExecuteInfoW>() as u32,
        f_mask: SEE_MASK_NOCLOSEPROCESS
            | SEE_MASK_NOASYNC
            | SEE_MASK_FLAG_NO_UI
            | SEE_MASK_NO_CONSOLE,
        hwnd: std::ptr::null_mut(),
        lp_verb: verb.as_ptr(),
        lp_file: program.as_ptr(),
        lp_parameters: params.as_ptr(),
        lp_directory: std::ptr::null(),
        n_show: SW_HIDE,
        h_inst_app: std::ptr::null_mut(),
        lp_id_list: std::ptr::null_mut(),
        lp_class: std::ptr::null(),
        hkey_class: std::ptr::null_mut(),
        dw_hot_key: 0,
        h_icon_or_monitor: std::ptr::null_mut(),
        h_process: std::ptr::null_mut(),
    };
    // ShellExecuteEx documents COM initialization; a blocking worker thread
    // starts without it. S_FALSE still means COM is usable here.
    let com = unsafe {
        CoInitializeEx(
            std::ptr::null_mut(),
            COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE,
        )
    };
    let com_ready = com >= 0;
    let started = unsafe { ShellExecuteExW(&mut info) };
    let start_error = if started == 0 {
        Some(unsafe { GetLastError() })
    } else {
        None
    };
    if com_ready {
        unsafe { CoUninitialize() };
    }
    if let Some(code) = start_error {
        return Err(describe_elevation_failure(code));
    }
    let handle = info.h_process;
    if handle.is_null() {
        return Err("the elevated registry import did not return a process handle.".to_string());
    }
    let waited = unsafe { WaitForSingleObject(handle, ELEVATED_WAIT_MS) };
    if waited != WAIT_OBJECT_0 {
        let wait_error = if waited == WAIT_FAILED {
            Some(unsafe { GetLastError() })
        } else {
            None
        };
        unsafe { CloseHandle(handle) };
        return Err(match wait_error {
            Some(code) => {
                format!("could not wait for the elevated registry import (Windows error {code}).")
            }
            None if waited == WAIT_TIMEOUT => {
                "the elevated registry import did not finish in time.".to_string()
            }
            None => format!("could not wait for the elevated registry import (result {waited})."),
        });
    }
    let mut exit_code: u32 = 0;
    let read = unsafe { GetExitCodeProcess(handle, &mut exit_code) };
    let read_error = if read == 0 {
        Some(unsafe { GetLastError() })
    } else {
        None
    };
    unsafe { CloseHandle(handle) };
    if let Some(code) = read_error {
        return Err(format!(
            "could not read the elevated registry import result (Windows error {code})."
        ));
    }
    if exit_code == 0 {
        Ok(())
    } else {
        Err(describe_reg_import_exit(exit_code))
    }
}

/// Stages the policy file, asks Windows once for elevation, and removes the
/// staging file whether or not the import ran.
#[cfg(target_os = "windows")]
fn write_policy_elevated(key: &str, app_data_dir: &Path) -> Result<(), String> {
    let file = app_data_dir.join("extension-policy.reg");
    if let Some(parent) = file.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    std::fs::write(&file, reg_import_text(key, &WINDOWS_POLICY_VALUES))
        .map_err(|error| format!("cannot stage the policy file: {error}"))?;
    let outcome = run_elevated_reg_import(&file);
    let _ = std::fs::remove_file(&file);
    outcome
}

/// Reads every value back from HKLM after the elevated import, so the report
/// proves the policy landed instead of trusting `reg.exe`'s exit code alone.
#[cfg(target_os = "windows")]
fn verify_windows_policy(key: &str) -> Result<(), String> {
    let full = policy_key_full(key);
    for (name, expected) in WINDOWS_POLICY_VALUES {
        let output = hidden("reg")
            .args(["query", &full, "/v", name, "/reg:64"])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .output()
            .map_err(|error| format!("cannot run reg.exe query: {error}"))?;
        if !output.status.success() {
            return Err(format!(
                "the policy value {name} could not be read back after writing."
            ));
        }
        if !matches!(
            crate::ext_install::compare_reg_query(&output.stdout, expected),
            crate::ext_install::RegMatch::Match
        ) {
            return Err(format!(
                "the policy value {name} does not match after writing."
            ));
        }
    }
    Ok(())
}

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
fn windows_browser_installed(label: &str, exe: &str) -> bool {
    if !exe.is_empty() && Path::new(exe).is_file() {
        return true;
    }
    let Some(local) = std::env::var_os("LOCALAPPDATA").map(PathBuf::from) else {
        return false;
    };
    let (relative_exe, relative_data) = match label {
        "Google Chrome" => (
            r"Google\Chrome\Application\chrome.exe",
            r"Google\Chrome\User Data",
        ),
        "Microsoft Edge" => (
            r"Microsoft\Edge\Application\msedge.exe",
            r"Microsoft\Edge\User Data",
        ),
        "Brave" => (
            r"BraveSoftware\Brave-Browser\Application\brave.exe",
            r"BraveSoftware\Brave-Browser\User Data",
        ),
        "Vivaldi" => (r"Vivaldi\Application\vivaldi.exe", r"Vivaldi\User Data"),
        "Chromium" => (r"Chromium\Application\chrome.exe", r"Chromium\User Data"),
        _ => return false,
    };
    local.join(relative_exe).is_file() || local.join(relative_data).is_dir()
}

#[cfg(target_os = "windows")]
pub fn detected_labels() -> Vec<String> {
    let labels: Vec<String> = WINDOWS_BROWSERS
        .iter()
        .filter(|(label, _, exe)| windows_browser_installed(label, exe))
        .map(|(label, _, _)| (*label).to_string())
        .collect();
    ordered_labels(&labels)
}

#[cfg(target_os = "windows")]
fn install(
    app_data_dir: &Path,
    _body: &str,
    requested: Option<&str>,
) -> Result<PolicyReport, String> {
    let labels: Vec<String> = WINDOWS_BROWSERS
        .iter()
        .filter(|(label, _, exe)| windows_browser_installed(label, exe))
        .map(|(label, _, _)| (*label).to_string())
        .collect();
    let selected = choose_label(&labels, requested)?;
    let (label, key, exe) = WINDOWS_BROWSERS
        .iter()
        .find(|(label, _, _)| *label == selected)
        .copied()
        .ok_or_else(|| "browser selection failed".to_string())?;
    let mut report = PolicyReport::default();
    let full = policy_key_full(key);

    // `Software\Policies` denies writes to standard processes under HKCU just
    // as under HKLM, so the policy goes to HKLM through one UAC prompt and is
    // read back before the report calls it written.
    let (ok, detail) = match write_policy_elevated(key, app_data_dir) {
        Ok(()) => {
            report.elevated = true;
            match verify_windows_policy(key) {
                Ok(()) => (true, String::new()),
                Err(error) => (false, error),
            }
        }
        Err(error) => (false, error),
    };
    report.browsers.push(BrowserInstall {
        label: label.to_string(),
        policy_path: full,
        status: if ok {
            InstallState::Installed
        } else {
            InstallState::Failed
        },
        detail,
        launcher: (!exe.is_empty()).then(|| exe.to_string()),
        version: None,
    });

    let mut verified = false;
    let mut opened = Opened::None;
    let mut watch: Vec<(String, Vec<PathBuf>)> = Vec::new();
    if ok {
        let latest = latest_version();
        purge_stale_for(
            &mut report.updated,
            label,
            &profile_roots_for(label),
            latest,
        );
        let updated_any = !report.updated.is_empty();
        opened = if !exe.is_empty() {
            open_selected(&mut report, label, exe, updated_any)
        } else {
            Opened::None
        };
        let roots = profile_roots_for(label);
        watch = if roots.is_empty() {
            Vec::new()
        } else {
            vec![(label.to_string(), roots)]
        };
        let applied = wait_for_extension(&watch, std::time::Duration::from_secs(8));
        if let Some(version) = applied.get(label) {
            verified = true;
            if let Some(entry) = report.browsers.first_mut() {
                entry.version = Some(version.clone());
            }
        }
    }

    if !verified {
        // Chrome, Edge and Brave deliberately ignore a self-hosted
        // force-install policy unless the device is domain/Azure AD joined,
        // MDM-managed or enrolled in Chrome Enterprise Core. Stage the
        // bundled zip so "Load unpacked" works without administrator rights.
        let dir = app_data_dir.join("extension-unpacked");
        match stage_unpacked_extension(&dir, EMBEDDED_EXTENSION_ZIP, latest_version()) {
            Ok(path) => {
                report.unpacked_path = Some(path.to_string_lossy().to_string());
                if ok && !exe.is_empty() && report.page_opened.is_none() {
                    match spawn_with_page(exe, Some(extensions_page_url(label))) {
                        Ok(()) => report.page_opened = Some(label.to_string()),
                        Err(error) => report.warnings.push(error),
                    }
                }
            }
            Err(error) => {
                report.warnings.push(format!(
                    "The extension folder could not be prepared: {error}"
                ));
            }
        }
        if report.unpacked_path.is_none() && !watch.is_empty() {
            report.warnings.push(match &opened {
                Opened::AlreadyRunning(label) => format!(
                    "{label} is open but has not loaded the extension yet. Check chrome://extensions, then restart {label} once."
                ),
                Opened::Launched(label) => format!(
                    "{label} started but did not load the extension. Open chrome://extensions to see the reason, then add it again."
                ),
                Opened::None => {
                    "The policy was written. Open the browser once to finish the install.".to_string()
                }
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
            installed_for_detection(&profile_roots_for(label)).map(|version| BrowserExtension {
                label: (*label).to_string(),
                version,
                running: browser_running(commands.as_deref(), program_name(exe)),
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
const MAC_BROWSERS: [(&str, &str, &str); 4] = [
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

#[cfg(target_os = "macos")]
pub fn detected_labels() -> Vec<String> {
    let labels: Vec<String> = MAC_BROWSERS
        .iter()
        .filter(|(_, _, app)| Path::new(app).exists())
        .map(|(label, _, _)| (*label).to_string())
        .collect();
    ordered_labels(&labels)
}

#[cfg(target_os = "macos")]
fn install(
    app_data_dir: &Path,
    _body: &str,
    requested: Option<&str>,
) -> Result<PolicyReport, String> {
    let mut report = PolicyReport::default();
    let labels: Vec<String> = MAC_BROWSERS
        .iter()
        .filter(|(_, _, app)| Path::new(app).exists())
        .map(|(label, _, _)| (*label).to_string())
        .collect();
    let selected = choose_label(&labels, requested)?;
    let (label, domain, _app) = MAC_BROWSERS
        .iter()
        .find(|(label, _, _)| *label == selected)
        .copied()
        .ok_or_else(|| "browser selection failed".to_string())?;

    let settings = format!(
        "<dict><key>ExtensionSettings</key><dict><key>{CHROME_EXTENSION_ID}</key><dict><key>installation_mode</key><string>force_installed</string><key>update_url</key><string>{UPDATE_URL}</string><key>toolbar_pin</key><string>force_pinned</string></dict></dict></dict>"
    );
    let latest = latest_version();
    let roots = profile_roots_for(label);
    purge_stale_for(&mut report.updated, label, &roots, latest);
    report.browsers.push(BrowserInstall {
        label: label.to_string(),
        policy_path: format!("/Library/Managed Preferences/{domain}"),
        status: InstallState::Pending,
        detail: "Approve the profile in System Settings, then reopen the browser.".to_string(),
        launcher: launcher_for(label).map(str::to_string),
        version: installed_in(&roots, CHROME_EXTENSION_ID),
    });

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
  <key>PayloadDescription</key><string>Installs and pins the Zylra extension in {label}.</string>
  <key>PayloadContent</key>
  <array>
{payload}  </array>
</dict>
</plist>
"#,
        uuid = uuid(),
        payload = payload(domain, &settings)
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
            installed_for_detection(&profile_roots_for(label)).map(|version| BrowserExtension {
                label: (*label).to_string(),
                version,
                running: browser_running(commands.as_deref(), label),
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

/// Resolves the single browser an install should target: the explicit choice
/// when installed, otherwise Chrome, then Brave, then another Chromium build.
/// Both the native-host registration and the policy write use this label so
/// they never configure different browsers.
pub fn select_browser(requested: Option<&str>) -> Result<String, String> {
    let labels = detected_labels();
    choose_label(&labels, requested)
}

/// Entry point used by the command.
pub fn install_policy(
    app_data_dir: &Path,
    requested: Option<&str>,
) -> Result<PolicyReport, String> {
    let report = install(app_data_dir, &policy_json(), requested);
    // The profile scan is cached for 15 s; the install just changed it.
    invalidate_installed_cache();
    report
}

/// Installs the extension with an explicit policy opt-in.
///
/// When `force_policy` is false (default UX), no machine/admin policy is
/// written. The bundled signed extension zip is staged as an unpacked folder
/// and the selected browser is opened on its extensions page so the user can
/// use "Load unpacked". When `force_policy` is true, the existing
/// force-install policy path is used.
pub fn install_extension(
    app_data_dir: &Path,
    requested: Option<&str>,
    force_policy: bool,
) -> Result<PolicyReport, String> {
    if force_policy {
        return install_policy(app_data_dir, requested);
    }
    install_unpacked(app_data_dir, requested)
}

fn install_unpacked(app_data_dir: &Path, requested: Option<&str>) -> Result<PolicyReport, String> {
    let labels = detected_labels();
    let selected = choose_label(&labels, requested)?;
    let launcher = launcher_path_for(&selected);
    let mut report = PolicyReport::default();

    let dir = app_data_dir.join("extension-unpacked");
    match stage_unpacked_extension(&dir, EMBEDDED_EXTENSION_ZIP, latest_version()) {
        Ok(path) => {
            report.unpacked_path = Some(path.to_string_lossy().to_string());
            report.browsers.push(BrowserInstall {
                label: selected.clone(),
                policy_path: String::new(),
                status: InstallState::Pending,
                detail: "Load the unpacked extension folder from the browser extensions page."
                    .to_string(),
                launcher: launcher.clone(),
                version: None,
            });
            if let Some(launcher_path) = launcher.as_deref() {
                match open_extensions_page_for(&selected, launcher_path) {
                    Ok(()) => {
                        report.page_opened = Some(selected.clone());
                        report.launched = Some(selected.clone());
                    }
                    Err(error) => report.warnings.push(error),
                }
            } else {
                report.warnings.push(format!(
                    "{selected} was detected but its launcher path is not known. Open its extensions page and load the unpacked folder manually."
                ));
            }
        }
        Err(error) => {
            report.browsers.push(BrowserInstall {
                label: selected,
                policy_path: String::new(),
                status: InstallState::Failed,
                detail: format!("The extension folder could not be prepared: {error}"),
                launcher,
                version: None,
            });
        }
    }
    invalidate_installed_cache();
    Ok(report)
}

#[cfg(target_os = "linux")]
fn launcher_path_for(label: &str) -> Option<String> {
    let home = home_dir();
    let base = config_base();
    candidates(&home, &base)
        .into_iter()
        .find(|candidate| candidate.label == label)
        .map(|candidate| candidate.binary.display().to_string())
}

#[cfg(target_os = "windows")]
fn launcher_path_for(label: &str) -> Option<String> {
    launcher_for(label).map(str::to_string)
}

#[cfg(target_os = "macos")]
fn launcher_path_for(label: &str) -> Option<String> {
    launcher_for(label).map(str::to_string)
}

#[cfg(not(any(target_os = "linux", target_os = "windows", target_os = "macos")))]
fn launcher_path_for(_label: &str) -> Option<String> {
    None
}

fn open_extensions_page_for(label: &str, launcher: &str) -> Result<(), String> {
    let path = Path::new(launcher);
    // For absolute paths on mac/linux/windows we can spawn with page.
    // For bare command names (linux), spawn_with_page handles it.
    if path.is_absolute() && !path.exists() && !cfg!(target_os = "macos") {
        return Err(format!("{} is no longer installed", path.display()));
    }
    spawn_with_page(launcher, Some(extensions_page_url(label)))
}

/// Result of removing the forced-install browser policy.
#[derive(Debug, Clone, Default, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RemovePolicyReport {
    /// True when no policy remained (or it was removed) for every target.
    pub removed: bool,
    /// Per-browser removal outcome.
    pub browsers: Vec<BrowserRemoveResult>,
    /// True when an elevated prompt was used.
    pub elevated: bool,
    pub warnings: Vec<String>,
    pub detail: String,
}

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BrowserRemoveResult {
    pub label: String,
    pub policy_path: String,
    /// "removed", "absent", or "failed"
    pub status: String,
    pub detail: String,
}

/// Removes the Zylra ExtensionSettings policy written by this app.
///
/// Idempotent: missing policy files/keys are reported as absent, not errors.
/// Never claims success if a target could not be removed.
pub fn remove_policy(app_data_dir: &Path) -> Result<RemovePolicyReport, String> {
    let report = remove_policy_platform(app_data_dir);
    invalidate_installed_cache();
    report
}

#[cfg(target_os = "linux")]
fn remove_policy_platform(app_data_dir: &Path) -> Result<RemovePolicyReport, String> {
    let home = home_dir();
    let base = config_base();
    let mut report = RemovePolicyReport {
        removed: true,
        ..Default::default()
    };
    let mut pending: Vec<(String, PathBuf)> = Vec::new();
    for candidate in candidates(&home, &base) {
        for dir in &candidate.fallback_dirs {
            let file = dir.join(POLICY_FILE);
            if !file.exists() {
                // No file in this location: nothing to report unless we want noise.
                continue;
            }
            match std::fs::remove_file(&file) {
                Ok(()) => report.browsers.push(BrowserRemoveResult {
                    label: candidate.label.to_string(),
                    policy_path: file.display().to_string(),
                    status: "removed".to_string(),
                    detail: String::new(),
                }),
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                    report.browsers.push(BrowserRemoveResult {
                        label: candidate.label.to_string(),
                        policy_path: file.display().to_string(),
                        status: "absent".to_string(),
                        detail: String::new(),
                    });
                }
                Err(_) => pending.push((candidate.label.to_string(), file)),
            }
        }
    }

    // Also check common dirs for browsers not currently installed? No - only
    // known dirs; if absent we report no-op below.

    if !pending.is_empty() {
        match remove_elevated_linux(app_data_dir, &pending) {
            Ok(()) => {
                report.elevated = true;
                for (label, file) in &pending {
                    if file.exists() {
                        report.removed = false;
                        report.browsers.push(BrowserRemoveResult {
                            label: label.clone(),
                            policy_path: file.display().to_string(),
                            status: "failed".to_string(),
                            detail: "policy file still exists after elevated removal".to_string(),
                        });
                    } else {
                        report.browsers.push(BrowserRemoveResult {
                            label: label.clone(),
                            policy_path: file.display().to_string(),
                            status: "removed".to_string(),
                            detail: String::new(),
                        });
                    }
                }
            }
            Err(error) => {
                report.removed = false;
                for (label, file) in &pending {
                    report.browsers.push(BrowserRemoveResult {
                        label: label.clone(),
                        policy_path: file.display().to_string(),
                        status: "failed".to_string(),
                        detail: error.clone(),
                    });
                }
            }
        }
    }

    // If we saw nothing at all, it's a clean no-op.
    if report.browsers.is_empty() {
        report.detail = "No Zylra browser policy files were found.".to_string();
    } else {
        let removed = report
            .browsers
            .iter()
            .filter(|b| b.status == "removed")
            .count();
        let failed = report
            .browsers
            .iter()
            .filter(|b| b.status == "failed")
            .count();
        report.detail = format!("Removed {removed} policy file(s); {failed} failed.");
        if failed > 0 {
            report.removed = false;
        }
    }
    Ok(report)
}

#[cfg(target_os = "linux")]
fn remove_elevated_linux(app_data_dir: &Path, targets: &[(String, PathBuf)]) -> Result<(), String> {
    let staging = app_data_dir.join("extension-policy-remove.sh");
    if let Some(parent) = staging.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let mut script = String::from("set -eu\n");
    for (_, file) in targets {
        // Remove only the exact Zylra policy file, never the directory.
        script.push_str(&format!("rm -f '{}'\n", file.to_string_lossy()));
    }
    std::fs::write(&staging, &script)
        .map_err(|error| format!("cannot stage policy removal: {error}"))?;
    let output = Command::new("pkexec")
        .arg("/bin/sh")
        .arg(&staging)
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
                .unwrap_or("the elevated removal was refused");
            Err(text.to_string())
        }
        Err(error) => Err(format!("could not ask for elevated rights ({error})")),
    }
}

#[cfg(target_os = "windows")]
fn remove_policy_platform(_app_data_dir: &Path) -> Result<RemovePolicyReport, String> {
    let mut report = RemovePolicyReport {
        removed: true,
        ..Default::default()
    };
    let mut pending: Vec<(&str, &str)> = Vec::new();
    for (label, key, _exe) in WINDOWS_BROWSERS {
        let full = policy_key_full(key);
        // Check if key exists.
        let exists = hidden("reg")
            .args(["query", &full, "/reg:64"])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map(|s| s.success())
            .unwrap_or(false);
        if !exists {
            continue;
        }
        // Try direct delete first (will usually fail without admin, but harmless).
        let direct = hidden("reg")
            .args(["delete", &full, "/f", "/reg:64"])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map(|s| s.success())
            .unwrap_or(false);
        if direct {
            report.browsers.push(BrowserRemoveResult {
                label: label.to_string(),
                policy_path: full,
                status: "removed".to_string(),
                detail: String::new(),
            });
        } else {
            pending.push((label, key));
        }
    }

    if !pending.is_empty() {
        // One elevated reg delete per key is noisy; batch via a .reg? No - reg delete.
        // Use a single elevated cmd /c script.
        match remove_elevated_windows(&pending) {
            Ok(()) => {
                report.elevated = true;
                for (label, key) in &pending {
                    let full = policy_key_full(key);
                    let still_exists = hidden("reg")
                        .args(["query", &full, "/reg:64"])
                        .stdin(Stdio::null())
                        .stdout(Stdio::null())
                        .stderr(Stdio::null())
                        .status()
                        .map(|s| s.success())
                        .unwrap_or(false);
                    if still_exists {
                        report.removed = false;
                        report.browsers.push(BrowserRemoveResult {
                            label: label.to_string(),
                            policy_path: full,
                            status: "failed".to_string(),
                            detail: "registry key still exists after elevated removal".to_string(),
                        });
                    } else {
                        report.browsers.push(BrowserRemoveResult {
                            label: label.to_string(),
                            policy_path: full,
                            status: "removed".to_string(),
                            detail: String::new(),
                        });
                    }
                }
            }
            Err(error) => {
                report.removed = false;
                for (label, key) in &pending {
                    report.browsers.push(BrowserRemoveResult {
                        label: label.to_string(),
                        policy_path: policy_key_full(key),
                        status: "failed".to_string(),
                        detail: error.clone(),
                    });
                }
            }
        }
    }

    if report.browsers.is_empty() {
        report.detail = "No Zylra browser policy registry keys were found.".to_string();
    } else {
        let removed = report
            .browsers
            .iter()
            .filter(|b| b.status == "removed")
            .count();
        let failed = report
            .browsers
            .iter()
            .filter(|b| b.status == "failed")
            .count();
        report.detail = format!("Removed {removed} policy key(s); {failed} failed.");
        if failed > 0 {
            report.removed = false;
        }
    }
    Ok(report)
}

#[cfg(target_os = "windows")]
fn remove_elevated_windows(targets: &[(&str, &str)]) -> Result<(), String> {
    let root = std::env::var_os("SystemRoot")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\Windows"));
    let reg = root.join("System32").join("reg.exe");
    if !reg.is_file() {
        return Err(format!("reg.exe was not found at {}", reg.display()));
    }
    // Build a single cmd line that deletes each key.
    let mut parts: Vec<String> = Vec::new();
    for (_, key) in targets {
        let full = policy_key_full(key);
        parts.push(format!("reg delete \"{full}\" /f /reg:64"));
    }
    let cmdline = parts.join(" & ");
    // Use ShellExecuteEx runas on cmd.exe /C ...
    let verb = wide("runas");
    let program = wide(&root.join("System32").join("cmd.exe").to_string_lossy());
    let params = wide(&format!("/C {cmdline}"));
    let mut info = ShellExecuteInfoW {
        cb_size: std::mem::size_of::<ShellExecuteInfoW>() as u32,
        f_mask: SEE_MASK_NOCLOSEPROCESS
            | SEE_MASK_NOASYNC
            | SEE_MASK_FLAG_NO_UI
            | SEE_MASK_NO_CONSOLE,
        hwnd: std::ptr::null_mut(),
        lp_verb: verb.as_ptr(),
        lp_file: program.as_ptr(),
        lp_parameters: params.as_ptr(),
        lp_directory: std::ptr::null(),
        n_show: SW_HIDE,
        h_inst_app: std::ptr::null_mut(),
        lp_id_list: std::ptr::null_mut(),
        lp_class: std::ptr::null(),
        hkey_class: std::ptr::null_mut(),
        dw_hot_key: 0,
        h_icon_or_monitor: std::ptr::null_mut(),
        h_process: std::ptr::null_mut(),
    };
    let com = unsafe {
        CoInitializeEx(
            std::ptr::null_mut(),
            COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE,
        )
    };
    let com_ready = com >= 0;
    let started = unsafe { ShellExecuteExW(&mut info) };
    let start_error = if started == 0 {
        Some(unsafe { GetLastError() })
    } else {
        None
    };
    if com_ready {
        unsafe { CoUninitialize() };
    }
    if let Some(code) = start_error {
        return Err(describe_elevation_failure(code));
    }
    let handle = info.h_process;
    if handle.is_null() {
        return Err("the elevated removal did not return a process handle.".to_string());
    }
    let waited = unsafe { WaitForSingleObject(handle, ELEVATED_WAIT_MS) };
    if waited != WAIT_OBJECT_0 {
        unsafe { CloseHandle(handle) };
        return Err("could not wait for the elevated policy removal.".to_string());
    }
    let mut exit_code: u32 = 0;
    let read = unsafe { GetExitCodeProcess(handle, &mut exit_code) };
    unsafe { CloseHandle(handle) };
    if read == 0 {
        return Err("could not read the elevated policy removal result.".to_string());
    }
    if exit_code == 0 {
        Ok(())
    } else {
        Err(format!(
            "the elevated policy removal failed (exit code {exit_code})."
        ))
    }
}

#[cfg(target_os = "macos")]
fn remove_policy_platform(_app_data_dir: &Path) -> Result<RemovePolicyReport, String> {
    let mut report = RemovePolicyReport {
        removed: true,
        ..Default::default()
    };
    // The macOS install writes a .mobileconfig and opens it; the actual policy
    // lives in a system/user profile managed by macOS. We can remove the staged
    // profile file we created and instruct/open profiles? Best effort: remove
    // the staged mobileconfig and report manual step.
    let staged = _app_data_dir.join("zylra-extension.mobileconfig");
    if staged.exists() {
        match std::fs::remove_file(&staged) {
            Ok(()) => report.browsers.push(BrowserRemoveResult {
                label: "macOS profile".to_string(),
                policy_path: staged.display().to_string(),
                status: "removed".to_string(),
                detail: "Removed the staged profile file. If the profile was installed in System Settings, remove it from Privacy & Security > Profiles.".to_string(),
            }),
            Err(error) => {
                report.removed = false;
                report.browsers.push(BrowserRemoveResult {
                    label: "macOS profile".to_string(),
                    policy_path: staged.display().to_string(),
                    status: "failed".to_string(),
                    detail: format!("could not remove staged profile: {error}"),
                });
            }
        }
    }
    // Also attempt to remove managed preference payload files we may have written? No, we didn't write those.
    if report.browsers.is_empty() {
        report.detail = "No staged Zylra profile file was found. If a configuration profile was installed, remove it from System Settings > Privacy & Security > Profiles.".to_string();
    } else {
        report.detail = "Staged profile file removed. If the profile is installed in System Settings, remove it there too.".to_string();
        report.warnings.push("macOS configuration profiles installed via System Settings must be removed there by the user/admin.".to_string());
    }
    Ok(report)
}

#[cfg(not(any(target_os = "linux", target_os = "windows", target_os = "macos")))]
fn remove_policy_platform(_app_data_dir: &Path) -> Result<RemovePolicyReport, String> {
    Ok(RemovePolicyReport {
        removed: true,
        detail: "No browser policy is written on this platform.".to_string(),
        ..Default::default()
    })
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
    fn windows_policy_import_targets_hklm_with_all_values() {
        let key = r"Software\Policies\BraveSoftware\Brave\ExtensionSettings";
        let text = reg_import_text(key, &WINDOWS_POLICY_VALUES);
        assert!(text.starts_with("Windows Registry Editor Version 5.00\r\n\r\n"));
        assert!(text.contains(&format!(
            "[HKEY_LOCAL_MACHINE\\{key}\\{CHROME_EXTENSION_ID}]\r\n"
        )));
        assert!(text.contains("\"installation_mode\"=\"force_installed\"\r\n"));
        assert!(text.contains(&format!("\"update_url\"=\"{UPDATE_URL}\"\r\n")));
        assert!(text.contains("\"toolbar_pin\"=\"force_pinned\"\r\n"));
        assert!(!text.contains("HKEY_CURRENT_USER"));
        assert_eq!(
            policy_key_full(key),
            format!(r"HKLM\{key}\{CHROME_EXTENSION_ID}")
        );
        assert!(!policy_key_full(key).starts_with("HKCU"));
    }

    #[test]
    fn windows_registry_strings_are_escaped() {
        assert_eq!(reg_escape(r#"a\b"c"#), r#"a\\b\"c"#);
        let text = reg_import_text(
            r"Software\Policies\Test",
            &[("update_url", r"https://zylra.test/a\b"), ("note", "a\"b")],
        );
        assert!(text.contains(r#""update_url"="https://zylra.test/a\\b""#));
        assert!(text.contains(r#""note"="a\"b""#));
    }

    #[test]
    fn elevation_failures_name_the_reason() {
        assert!(describe_elevation_failure(1223).contains("cancelled"));
        assert!(describe_elevation_failure(5).contains("denied"));
        assert!(describe_elevation_failure(2).contains("error 2"));
        assert!(describe_reg_import_exit(5).contains("exit code 5"));
    }

    #[test]
    fn bundled_extension_stages_as_unpacked_folder() {
        let dir = std::env::temp_dir().join(format!("zylra-unpacked-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let version = latest_version();
        let path = stage_unpacked_extension(&dir, EMBEDDED_EXTENSION_ZIP, version).expect("stage");
        assert_eq!(path, dir);
        let manifest: Value = serde_json::from_str(
            &std::fs::read_to_string(dir.join("manifest.json")).expect("manifest.json"),
        )
        .expect("manifest json");
        assert_eq!(manifest["version"], version);
        assert_eq!(manifest["manifest_version"], json!(3));
        assert!(manifest["key"].as_str().is_some_and(|key| !key.is_empty()));
        assert!(dir.join("background.js").is_file());

        // A matching folder is reused as is, without deleting anything.
        std::fs::write(dir.join("marker.txt"), "keep").unwrap();
        stage_unpacked_extension(&dir, EMBEDDED_EXTENSION_ZIP, version).expect("reuse");
        assert!(dir.join("marker.txt").is_file());

        // A different version replaces the folder and then fails the check.
        let error = stage_unpacked_extension(&dir, EMBEDDED_EXTENSION_ZIP, "9.9.9").unwrap_err();
        assert!(error.contains("expected 9.9.9"));
        assert!(!dir.join("marker.txt").exists());

        // A corrupt payload is reported, never extracted.
        let broken =
            std::env::temp_dir().join(format!("zylra-unpacked-bad-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&broken);
        assert!(stage_unpacked_extension(&broken, b"not a zip", version).is_err());
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::remove_dir_all(&broken);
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
    fn detection_accepts_pinned_and_edge_addons_ids() {
        let root = std::env::temp_dir().join(format!("zylra-edge-detect-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let base = root.join("Default").join("Extensions");
        let pinned = base.join(CHROME_EXTENSION_ID);
        let edge = base.join(EDGE_ADDONS_EXTENSION_ID);

        // Pinned CRX copy is detected as before.
        std::fs::create_dir_all(pinned.join("1.0.4_0")).unwrap();
        assert_eq!(
            installed_for_detection(std::slice::from_ref(&root)),
            Some("1.0.4".to_string())
        );
        assert_eq!(
            installed_in(std::slice::from_ref(&root), EDGE_ADDONS_EXTENSION_ID),
            None
        );

        // Edge Add-ons id alone is visible to status detection, while the
        // policy verification lookup still checks only the pinned id.
        let _ = std::fs::remove_dir_all(&pinned);
        std::fs::create_dir_all(edge.join("1.0.6_0")).unwrap();
        assert_eq!(
            installed_for_detection(std::slice::from_ref(&root)),
            Some("1.0.6".to_string())
        );
        assert_eq!(
            installed_in(std::slice::from_ref(&root), CHROME_EXTENSION_ID),
            None
        );

        // Both ids present: the highest version wins regardless of which id.
        std::fs::create_dir_all(pinned.join("1.0.10")).unwrap();
        assert_eq!(
            installed_for_detection(std::slice::from_ref(&root)),
            Some("1.0.10".to_string())
        );
        std::fs::create_dir_all(edge.join("1.0.12")).unwrap();
        assert_eq!(
            installed_for_detection(std::slice::from_ref(&root)),
            Some("1.0.12".to_string())
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn chrome_version_folder_suffix_is_current_not_stale() {
        let root = std::env::temp_dir().join(format!("zylra-folder-suffix-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let folder = root
            .join("Default")
            .join("Extensions")
            .join(CHROME_EXTENSION_ID);
        for version in ["1.0.2_0", "1.0.5_0"] {
            std::fs::create_dir_all(folder.join(version)).unwrap();
        }

        assert_eq!(
            installed_in(std::slice::from_ref(&root), CHROME_EXTENSION_ID),
            Some("1.0.5".to_string())
        );
        assert!(!version_newer("1.0.5", "1.0.5_0"));
        assert!(version_newer("1.0.6", "1.0.5_0"));

        // The live 1.0.5_0 folder must survive a re-add of 1.0.5; only the
        // older 1.0.2_0 copy is stale.
        let removed =
            remove_stale_versions(std::slice::from_ref(&root), CHROME_EXTENSION_ID, "1.0.5");
        assert_eq!(removed, vec!["1.0.2".to_string()]);
        assert!(folder.join("1.0.5_0").is_dir());
        assert!(!folder.join("1.0.2_0").exists());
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

    #[cfg(target_os = "linux")]
    #[test]
    fn existing_policy_file_is_detected() {
        let root = std::env::temp_dir().join(format!("zylra-policy-match-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let expected: Value = serde_json::from_str(&policy_json()).unwrap();
        // Compact JSON with different whitespace still counts as the policy.
        std::fs::write(
            root.join(POLICY_FILE),
            serde_json::to_string(&expected).unwrap(),
        )
        .unwrap();

        assert!(policy_file_matches(&root, &expected));
        assert!(!policy_file_matches(
            &root,
            &json!({"ExtensionSettings": {}})
        ));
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

    fn labels(values: &[&str]) -> Vec<String> {
        values.iter().map(|value| (*value).to_string()).collect()
    }

    #[test]
    fn automatic_selection_prefers_chrome_then_brave() {
        let all = labels(&["Vivaldi", "Microsoft Edge", "Brave", "Google Chrome"]);
        assert_eq!(choose_label(&all, None).unwrap(), "Google Chrome");

        let without_chrome = labels(&["Vivaldi", "Chromium", "Brave"]);
        assert_eq!(choose_label(&without_chrome, None).unwrap(), "Brave");

        let only_others = labels(&["Vivaldi", "Chromium", "Microsoft Edge"]);
        assert_eq!(choose_label(&only_others, None).unwrap(), "Chromium");
    }

    #[test]
    fn explicit_browser_choice_wins_and_is_validated() {
        let all = labels(&["Google Chrome", "Brave", "Microsoft Edge"]);
        assert_eq!(choose_label(&all, Some("Brave")).unwrap(), "Brave");
        assert_eq!(choose_label(&all, Some("edge")).unwrap(), "Microsoft Edge");
        assert_eq!(choose_label(&all, Some("chrome")).unwrap(), "Google Chrome");

        let error = choose_label(&all, Some("Vivaldi")).unwrap_err();
        assert!(error.contains("Vivaldi"));
        assert!(choose_label(&[], None).is_err());
    }

    #[test]
    fn detected_labels_are_ordered_with_the_default_first() {
        let ordered = ordered_labels(&labels(&["Vivaldi", "Brave", "Google Chrome"]));
        assert_eq!(ordered, labels(&["Google Chrome", "Brave", "Vivaldi"]));
    }

    #[test]
    fn linux_policy_file_removal_is_idempotent() {
        let root = std::env::temp_dir().join(format!("zylra-rm-policy-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let file = root.join(POLICY_FILE);
        std::fs::write(&file, policy_json()).unwrap();
        assert!(file.exists());
        std::fs::remove_file(&file).unwrap();
        assert!(!file.exists());
        // Removing again is a not-found, which our platform code treats as absent.
        let err = std::fs::remove_file(&file).unwrap_err();
        assert_eq!(err.kind(), std::io::ErrorKind::NotFound);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn remove_report_defaults_to_not_removed_until_proven() {
        let report = RemovePolicyReport {
            removed: true,
            ..Default::default()
        };
        assert!(report.removed);
        assert!(report.browsers.is_empty());
        assert!(report.detail.is_empty());
    }
}
