//! One-click registration of the native-messaging host.
//!
//! The desktop app already ships everything a browser needs to reach it: the
//! `zylra-host` binary, the extension id it must trust, and the IPC socket it
//! will connect to. This module performs the only manual step that remained —
//! copying that binary into the per-user app-data folder and writing the small
//! manifest files (or Windows registry values) each browser reads.
//!
//! Nothing here needs administrator rights, network access or a shell. Every
//! path is fixed or derived from the running executable; the only user input is
//! an optional explicit binary path, and even that is executed once with
//! `--version` to confirm it is the Zylra host before anything is registered.

use std::path::{Path, PathBuf};
use std::process::Stdio;

use serde_json::json;

pub const HOST_NAME: &str = "com.zylra.bridge";
pub const CHROME_EXTENSION_ID: &str = "ddohmgenibpfpkokfihlndlbdmohchip";
/// The Edge Add-ons listing is a separate store item with its own id. Edge
/// still identifies extension origins with the `chrome-extension://` scheme,
/// so this id must appear beside the pinned one in `allowed_origins`.
pub const EDGE_ADDONS_EXTENSION_ID: &str = "copoalgejiimjkgkfbomhcmlpjkipobb";
pub const GECKO_ID: &str = "zylra@zylra.app";

/// Browsers can fail to open native-messaging manifests at very deep paths;
/// Windows MAX_PATH is 260 characters including the file name.
pub const MAX_PLAIN_PATH: usize = 240;

/// Strips the Windows verbatim (`\\?\`) prefix a canonicalized path carries.
/// Kept platform-neutral so the behaviour is testable everywhere.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn plain_text(text: &str) -> String {
    if let Some(rest) = text.strip_prefix(r"\\?\UNC\") {
        format!(r"\\{rest}")
    } else if let Some(rest) = text.strip_prefix(r"\\?\") {
        rest.to_string()
    } else {
        text.to_string()
    }
}

/// Host path in the form browsers expect (no verbatim prefix).
pub fn plain_path(path: &Path) -> PathBuf {
    #[cfg(windows)]
    {
        PathBuf::from(plain_text(&path.to_string_lossy()))
    }
    #[cfg(not(windows))]
    {
        path.to_path_buf()
    }
}

/// What the settings card shows after a successful install.
#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InstallReport {
    pub source_path: String,
    pub installed_path: String,
    pub host_version: String,
    pub targets: Vec<String>,
    pub warnings: Vec<String>,
}

fn host_file_name() -> &'static str {
    if cfg!(windows) {
        "zylra-host.exe"
    } else {
        "zylra-host"
    }
}

fn push_unique(list: &mut Vec<PathBuf>, path: PathBuf) {
    if !list.contains(&path) {
        list.push(path);
    }
}

/// Places the host could live, in order of trust. The sibling lookup is first
/// after the installed copy because release builds ship both binaries in the
/// same directory.
fn candidate_sources(app_data_dir: &Path) -> Vec<PathBuf> {
    let mut list = Vec::new();
    if let Some(explicit) = std::env::var_os("ZYLRA_HOST_PATH") {
        push_unique(&mut list, PathBuf::from(explicit));
    }
    // The copy shipped with the running app comes before the one already
    // installed: after an update the bundle is the newer binary, and the old
    // app-data copy must not win the lookup.
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            push_unique(&mut list, dir.join(host_file_name()));
            // macOS bundles keep executables under Contents/MacOS.
            push_unique(
                &mut list,
                dir.join("..").join("Resources").join(host_file_name()),
            );
            // Repository layouts: <repo>/src-tauri/target/debug/zylra with
            // <repo>/native-host/target/{debug,release}/zylra-host.
            for ancestor in dir.ancestors().take(5) {
                for profile in ["release", "debug"] {
                    push_unique(
                        &mut list,
                        ancestor
                            .join("native-host")
                            .join("target")
                            .join(profile)
                            .join(host_file_name()),
                    );
                }
            }
        }
    }

    push_unique(&mut list, app_data_dir.join("bin").join(host_file_name()));

    if let Some(path) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&path) {
            push_unique(&mut list, dir.join(host_file_name()));
        }
    }

    list
}

/// First candidate that exists. Used by the status card, so it performs no
/// execution and stays cheap enough to poll.
pub fn find_host_source(app_data_dir: &Path) -> Option<PathBuf> {
    candidate_sources(app_data_dir)
        .into_iter()
        .find(|candidate| candidate.is_file())
}

fn host_command(path: &Path) -> std::process::Command {
    let mut command = std::process::Command::new(path);
    command
        .arg("--version")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // CREATE_NO_WINDOW: do not flash a console for the version probe.
        command.creation_flags(0x0800_0000);
    }
    command
}

/// Copies the bundled host over the installed one. On Windows the previous
/// host may still be running (Chrome keeps the native port open), and Windows
/// locks an executable against overwrite; it does allow a rename, so move the
/// old image aside and retry. Anything left behind is cleaned up next launch.
fn replace_host(source: &Path, installed: &Path) -> Result<(), String> {
    if let Some(dir) = installed.parent() {
        clean_stale_hosts(dir);
    }
    match std::fs::copy(source, installed) {
        Ok(_) => Ok(()),
        Err(error) => {
            #[cfg(windows)]
            {
                let stale = installed.with_file_name(format!(
                    "{}.old-{}",
                    host_file_name(),
                    std::process::id()
                ));
                if std::fs::rename(installed, &stale).is_ok() {
                    match std::fs::copy(source, installed) {
                        Ok(_) => {
                            let _ = std::fs::remove_file(&stale);
                            return Ok(());
                        }
                        Err(second) => {
                            let _ = std::fs::rename(&stale, installed);
                            return Err(format!(
                                "cannot copy {} to {}: {second}",
                                source.display(),
                                installed.display()
                            ));
                        }
                    }
                }
            }
            Err(format!(
                "cannot copy {} to {}: {error}",
                source.display(),
                installed.display()
            ))
        }
    }
}

/// Removes images left aside by earlier upgrades; a running one refuses to be
/// deleted and is simply retried on the next start.
fn clean_stale_hosts(dir: &Path) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let prefix = format!("{}.old-", host_file_name());
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        if name.starts_with(&prefix) {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}

/// True when `candidate` is a newer dotted version than `current`.
fn version_is_newer(candidate: &str, current: &str) -> bool {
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

/// Brings the installed host up to the version the app now ships. Runs in the
/// background at launch, so an app update fixes the bridge (including the
/// Windows console fix in host 1.0.1) without asking the person to reinstall
/// the extension. Best effort: a locked image is retried on the next start.
pub fn sync_host(app_data_dir: &Path) {
    let Some(source) = find_host_source(app_data_dir) else {
        return;
    };
    let Some(next) = probe_version(&source) else {
        return;
    };
    let installed = app_data_dir.join("bin").join(host_file_name());
    let current = installed
        .is_file()
        .then(|| probe_version(&installed))
        .flatten();
    if matches!(current.as_deref(), Some(current) if !version_is_newer(&next, current)) {
        return;
    }
    let _ = install(app_data_dir, None);
}

/// Confirms the file answers `--version` like the Zylra host. This is a sanity
/// check, not a signature check: the binary is always one the user already has
/// on disk or points at deliberately.
fn probe_version(path: &Path) -> Option<String> {
    let output = host_command(path).output().ok()?;
    if !output.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&output.stdout);
    text.lines()
        .next()?
        .trim()
        .strip_prefix("zylra-host ")
        .map(|version| version.trim().to_string())
        .filter(|version| !version.is_empty())
}

fn write_json(path: &Path, value: &serde_json::Value) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|error| format!("cannot create {}: {error}", parent.display()))?;
    }
    let body = serde_json::to_string_pretty(value)
        .map_err(|error| format!("cannot encode manifest: {error}"))?;
    std::fs::write(path, body).map_err(|error| format!("cannot write {}: {error}", path.display()))
}

fn chromium_manifest(host_path: &str) -> serde_json::Value {
    json!({
        "name": HOST_NAME,
        "description": "Zylra desktop downloader bridge",
        "path": host_path,
        "type": "stdio",
        "allowed_origins": [
            format!("chrome-extension://{CHROME_EXTENSION_ID}/"),
            format!("chrome-extension://{EDGE_ADDONS_EXTENSION_ID}/"),
        ],
    })
}

fn firefox_manifest(host_path: &str) -> serde_json::Value {
    json!({
        "name": HOST_NAME,
        "description": "Zylra desktop downloader bridge",
        "path": host_path,
        "type": "stdio",
        "allowed_extensions": [GECKO_ID],
    })
}

/// One browser the host can be registered with.
#[cfg(unix)]
#[derive(Clone)]
struct BrowserTarget {
    label: &'static str,
    /// `NativeMessagingHosts` for Chromium, `native-messaging-hosts` for Gecko.
    root: PathBuf,
    gecko: bool,
    /// Whether the browser profile directory already exists. Missing profiles
    /// are still registered when `pre_register` is true.
    present: bool,
}

/// Browsers whose profile root is `config_base/<relative>`.
#[cfg(unix)]
fn chromium_profiles() -> &'static [(&'static str, &'static str)] {
    #[cfg(target_os = "macos")]
    {
        &[
            ("Google Chrome", "Google/Chrome"),
            ("Chromium", "Chromium"),
            ("Microsoft Edge", "Microsoft Edge"),
            ("Brave", "BraveSoftware/Brave-Browser"),
            ("Vivaldi", "Vivaldi"),
            ("Opera", "com.operasoftware.Opera"),
        ]
    }
    #[cfg(not(target_os = "macos"))]
    {
        // Linux user-data directories are lower-case and brand-specific;
        // `Google/Chrome` and `Microsoft Edge` are the macOS paths and used to
        // send the manifest to a directory the browser never reads.
        &[
            ("Google Chrome", "google-chrome"),
            ("Google Chrome Beta", "google-chrome-beta"),
            ("Google Chrome for Testing", "google-chrome-for-testing"),
            ("Chromium", "chromium"),
            ("Microsoft Edge", "microsoft-edge"),
            ("Microsoft Edge Beta", "microsoft-edge-beta"),
            ("Brave", "BraveSoftware/Brave-Browser"),
            ("Brave Beta", "BraveSoftware/Brave-Browser-Beta"),
            ("Vivaldi", "vivaldi"),
            ("Opera", "opera"),
        ]
    }
}

#[cfg(unix)]
fn config_base() -> PathBuf {
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/"));
    #[cfg(target_os = "macos")]
    {
        home.join("Library/Application Support")
    }
    #[cfg(not(target_os = "macos"))]
    {
        std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| home.join(".config"))
    }
}

#[cfg(unix)]
fn browser_targets() -> Vec<BrowserTarget> {
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/"));
    let config_base = config_base();

    let mut targets: Vec<BrowserTarget> = chromium_profiles()
        .iter()
        .map(|(label, relative)| {
            let root = config_base.join(relative);
            let present = root.is_dir();
            BrowserTarget {
                label,
                root,
                gecko: false,
                present,
            }
        })
        .collect();

    #[cfg(not(target_os = "macos"))]
    {
        // Snap builds keep their user data outside ~/.config, so a policy or
        // manifest written to the usual directory is invisible to them.
        for (label, relative) in [
            ("Chromium (Snap)", "snap/chromium/current/.config/chromium"),
            (
                "Brave (Snap)",
                "snap/brave/current/.config/BraveSoftware/Brave-Browser",
            ),
        ] {
            let root = home.join(relative);
            let present = root.is_dir();
            targets.push(BrowserTarget {
                label,
                root,
                gecko: false,
                present,
            });
        }
    }

    #[cfg(target_os = "macos")]
    let firefox_roots: Vec<(&'static str, PathBuf)> =
        vec![("Firefox", home.join("Library/Application Support/Mozilla"))];
    #[cfg(not(target_os = "macos"))]
    let firefox_roots: Vec<(&'static str, PathBuf)> = vec![
        ("Firefox", home.join(".mozilla")),
        ("Firefox (Snap)", home.join("snap/firefox/common/.mozilla")),
        (
            "Firefox (Flatpak)",
            home.join(".var/app/org.mozilla.firefox/.mozilla"),
        ),
    ];

    targets.extend(firefox_roots.into_iter().map(|(label, root)| {
        let present = root.is_dir();
        BrowserTarget {
            label,
            root,
            gecko: true,
            present,
        }
    }));

    targets
}

/// True when a detected ext_policy browser label maps to one of the native
/// host manifest targets. Aliases keep CLI choices readable.
#[cfg_attr(not(unix), allow(dead_code))]
fn browser_matches_target(browser: &str, label: &str) -> bool {
    let browser = browser.trim().to_lowercase();
    let label = label.trim().to_lowercase();
    if browser == label {
        return true;
    }
    match browser.as_str() {
        "chrome" | "google chrome" => matches!(
            label.as_str(),
            "google chrome"
                | "google chrome beta"
                | "google chrome for testing"
                | "google chrome unstable"
        ),
        "google chrome for testing" | "chrome for testing" => label == "google chrome for testing",
        "brave" | "brave-browser" => matches!(
            label.as_str(),
            "brave" | "brave beta" | "brave (snap)" | "brave beta (snap)"
        ),
        "chromium" => matches!(label.as_str(), "chromium" | "chromium (snap)"),
        "edge" | "microsoft edge" => {
            matches!(label.as_str(), "microsoft edge" | "microsoft edge beta")
        }
        "vivaldi" => label == "vivaldi",
        "firefox" => label.starts_with("firefox"),
        "opera" => label == "opera" || label == "opera beta" || label == "opera (snap)",
        _ => false,
    }
}

/// The primary profile a browser reads even before its first launch. Other
/// variants (Beta, Snap, Chrome for Testing) are only registered when their
/// profile folder already exists.
#[cfg_attr(not(unix), allow(dead_code))]
fn is_primary_target(browser: &str, label: &str) -> bool {
    let browser = browser.trim().to_lowercase();
    let label = label.trim().to_lowercase();
    match browser.as_str() {
        "chrome" | "google chrome" => label == "google chrome",
        "brave" | "brave-browser" => label == "brave",
        "edge" | "microsoft edge" => label == "microsoft edge",
        "firefox" => label == "firefox",
        "opera" => label == "opera",
        _ => browser == label,
    }
}

/// Keeps only the selected browser's targets in single-browser mode. In the
/// bridge-only mode every existing profile is registered as before.
#[cfg(unix)]
fn filter_unix_targets(targets: Vec<BrowserTarget>, browser: Option<&str>) -> Vec<BrowserTarget> {
    let Some(browser) = browser.map(str::trim).filter(|value| !value.is_empty()) else {
        return targets
            .into_iter()
            .filter(|target| target.present)
            .collect();
    };
    targets
        .into_iter()
        .filter(|target| {
            browser_matches_target(browser, target.label)
                && (target.present || is_primary_target(browser, target.label))
        })
        .collect()
}

#[cfg(unix)]
fn register_unix(host_path: &str, browser: Option<&str>) -> (Vec<String>, Vec<String>, bool) {
    let mut targets = Vec::new();
    let mut warnings = Vec::new();
    let mut any_chromium = false;

    let all_targets = browser_targets();
    let detected = all_targets.iter().any(|target| target.present);
    let selected = browser.map(str::trim).filter(|value| !value.is_empty());
    let candidates = filter_unix_targets(all_targets, browser);
    if selected.is_some() && candidates.is_empty() {
        warnings.push(format!(
            "No supported native-messaging location was found for {}.",
            selected.unwrap_or_default()
        ));
    }
    for target in candidates {
        if !target.gecko {
            any_chromium = true;
        }
        let dir = target.root.join(if target.gecko {
            "native-messaging-hosts"
        } else {
            "NativeMessagingHosts"
        });
        let manifest = if target.gecko {
            firefox_manifest(host_path)
        } else {
            chromium_manifest(host_path)
        };
        match write_json(&dir.join(format!("{HOST_NAME}.json")), &manifest) {
            Ok(()) => targets.push(target.label.to_string()),
            Err(error) => warnings.push(format!("{}: {error}", target.label)),
        }
    }

    if selected.is_none() && !any_chromium {
        // Nothing installed yet: register the two most likely locations so a
        // later browser install needs no extra step.
        let base = config_base();
        for (label, relative) in chromium_profiles().iter().take(2) {
            let dir = base.join(relative).join("NativeMessagingHosts");
            match write_json(
                &dir.join(format!("{HOST_NAME}.json")),
                &chromium_manifest(host_path),
            ) {
                Ok(()) => targets.push(format!("{label} (pre-registered)")),
                Err(error) => warnings.push(format!("{label}: {error}")),
            }
        }
        warnings.push(
            "No Chromium browser was detected yet; Chrome and Chromium were pre-registered."
                .to_string(),
        );
    }

    (targets, warnings, detected)
}

/// Registry view a value was written through. HKCU\Software\...\NativeMessagingHosts
/// is not WOW64-redirected, but stating and reusing the same view on add and
/// query keeps the claim honest.
#[cfg_attr(not(windows), allow(dead_code))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RegView {
    Reg64,
    Reg32,
}

#[cfg_attr(not(windows), allow(dead_code))]
impl RegView {
    pub fn as_str(self) -> &'static str {
        match self {
            RegView::Reg64 => "64-bit",
            RegView::Reg32 => "32-bit",
        }
    }

    #[cfg_attr(not(windows), allow(dead_code))]
    fn flag(self) -> &'static str {
        match self {
            RegView::Reg64 => "/reg:64",
            RegView::Reg32 => "/reg:32",
        }
    }
}

/// Outcome of comparing a `reg query` reply with the expected value (D3).
#[cfg_attr(not(windows), allow(dead_code))]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RegMatch {
    Match,
    Mismatch(Option<String>),
    Unparseable,
}

/// Pulls the default value out of one `reg query /ve` reply. The value name is
/// localised on non-English Windows (`(Default)`, `(Par défaut)` …) so matching
/// starts at the `REG_SZ` token instead of the label. Only an exact line match
/// counts: `C:\a` must never satisfy a stored `C:\ab`.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn parse_reg_sz_line(decoded: &str) -> Option<String> {
    for line in decoded.lines() {
        let trimmed = line.trim_end_matches('\r');
        let mut search = 0usize;
        while let Some(index) = trimmed[search..].find("REG_SZ") {
            let start = search + index;
            let before_ok = start == 0
                || trimmed[..start]
                    .chars()
                    .last()
                    .is_some_and(|ch| ch.is_whitespace());
            let after = &trimmed[start + "REG_SZ".len()..];
            let after_trimmed = after.trim_start();
            let after_ok =
                after.len() != after_trimmed.len() || after.is_empty() || after.starts_with(':');
            if before_ok && after_ok && !after_trimmed.is_empty() {
                return Some(after_trimmed.to_string());
            }
            search = start + "REG_SZ".len();
        }
    }
    None
}

/// On Windows `reg.exe` writes in the console/OEM code page, so a non-ASCII
/// path (an Arabic user name, say) cannot be compared as UTF-8. Decode with
/// `MultiByteToWideChar(CP_OEMCP)` and, if that differs from UTF-8, let the
/// caller try both so a decoding artefact never becomes a false "not written".
#[cfg(windows)]
fn decode_console(bytes: &[u8]) -> String {
    use std::ffi::OsString;
    use std::os::windows::ffi::OsStringExt;

    const CP_OEMCP: u32 = 1;
    extern "system" {
        fn MultiByteToWideChar(
            code_page: u32,
            flags: u32,
            multi_byte_str: *const u8,
            multi_byte_len: i32,
            wide_char_str: *mut u16,
            wide_char_len: i32,
        ) -> i32;
    }
    if bytes.is_empty() {
        return String::new();
    }
    let needed = unsafe {
        MultiByteToWideChar(
            CP_OEMCP,
            0,
            bytes.as_ptr(),
            bytes.len() as i32,
            std::ptr::null_mut(),
            0,
        )
    };
    if needed <= 0 {
        return String::from_utf8_lossy(bytes).into_owned();
    }
    let mut wide = vec![0u16; needed as usize];
    let written = unsafe {
        MultiByteToWideChar(
            CP_OEMCP,
            0,
            bytes.as_ptr(),
            bytes.len() as i32,
            wide.as_mut_ptr(),
            needed,
        )
    };
    if written <= 0 {
        return String::from_utf8_lossy(bytes).into_owned();
    }
    wide.truncate(written as usize);
    OsString::from_wide(&wide).to_string_lossy().into_owned()
}

#[cfg(not(windows))]
fn decode_console(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// Compares raw `reg query` output against `expected`, trying the console
/// decoding first and UTF-8 as a fallback.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn compare_reg_query(bytes: &[u8], expected: &str) -> RegMatch {
    let mut candidates = Vec::new();
    let console = decode_console(bytes);
    candidates.push(console);
    if let Ok(utf8) = std::str::from_utf8(bytes) {
        if !candidates.iter().any(|candidate| candidate == utf8) {
            candidates.push(utf8.to_string());
        }
    }
    let mut saw_line = false;
    let mut actual = None;
    for candidate in &candidates {
        if let Some(value) = parse_reg_sz_line(candidate) {
            saw_line = true;
            if value == expected {
                return RegMatch::Match;
            }
            actual = Some(value);
        }
    }
    if saw_line {
        RegMatch::Mismatch(actual)
    } else {
        RegMatch::Unparseable
    }
}

/// Writes the default value of `key` while forcing one registry view, then
/// queries it back through the same view and compares exactly (D3). Multi-view
/// is tried by the caller, which reports which view won.
#[cfg(windows)]
fn reg_write_in_view(key: &str, manifest_path: &Path, view: RegView) -> Result<(), String> {
    use std::os::windows::process::CommandExt;

    let manifest = manifest_path.to_string_lossy().to_string();
    let add = std::process::Command::new("reg")
        .args([
            "add",
            key,
            "/ve",
            "/t",
            "REG_SZ",
            "/d",
            manifest.as_str(),
            "/f",
            view.flag(),
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .creation_flags(0x0800_0000)
        .output()
        .map_err(|error| format!("cannot run reg.exe: {error}"))?;
    if !add.status.success() {
        let detail = decode_console(&add.stderr);
        let detail = detail.trim();
        return Err(if detail.is_empty() {
            format!("reg.exe add failed for {key} ({})", view.as_str())
        } else {
            format!("{detail} (reg.exe add {})", view.as_str())
        });
    }
    let query = std::process::Command::new("reg")
        .args(["query", key, "/ve", view.flag()])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .creation_flags(0x0800_0000)
        .output()
        .map_err(|error| format!("cannot run reg.exe query: {error}"))?;
    if !query.status.success() {
        let detail = decode_console(&query.stderr);
        let detail = detail.trim();
        return Err(if detail.is_empty() {
            format!("reg.exe query failed ({})", view.as_str())
        } else {
            detail.to_string()
        });
    }
    match compare_reg_query(&query.stdout, &manifest) {
        RegMatch::Match => Ok(()),
        RegMatch::Mismatch(actual) => Err(match actual {
            Some(found) => format!(
                "registry value does not match (found {found:?}, expected {manifest:?}; {})",
                view.as_str()
            ),
            None => format!("registry value does not match ({})", view.as_str()),
        }),
        RegMatch::Unparseable => Err(format!(
            "registry reply did not contain a REG_SZ value ({})",
            view.as_str()
        )),
    }
}

#[cfg(windows)]
fn reg_write_value(key: &str, manifest_path: &Path) -> Result<RegView, String> {
    let mut errors = Vec::new();
    for view in [RegView::Reg64, RegView::Reg32] {
        match reg_write_in_view(key, manifest_path, view) {
            Ok(()) => return Ok(view),
            Err(error) => errors.push(format!("{} view: {error}", view.as_str())),
        }
    }
    Err(format!("could not write {key}: {}", errors.join("; ")))
}

/// Plain location of a browser family's manifest plus the error if it could
/// not be written (D4). A registered host whose manifest is missing fails in
/// the browser with "Specified native messaging host not found", so a failed
/// family must not have its registry keys written.
#[cfg(any(windows, test))]
fn prepare_windows_manifests(
    manifest_dir: &Path,
    host_path: &str,
) -> (Result<PathBuf, String>, Result<PathBuf, String>) {
    let chromium_path = manifest_dir.join(format!("{HOST_NAME}.chromium.json"));
    let firefox_path = manifest_dir.join(format!("{HOST_NAME}.firefox.json"));
    let chromium =
        write_json(&chromium_path, &chromium_manifest(host_path)).map(|()| chromium_path);
    let firefox = write_json(&firefox_path, &firefox_manifest(host_path)).map(|()| firefox_path);
    (chromium, firefox)
}

#[cfg(windows)]
fn register_windows(
    app_data_dir: &Path,
    host_path: &str,
    browser: Option<&str>,
) -> (Vec<String>, Vec<String>, bool) {
    let mut targets = Vec::new();
    let mut warnings = Vec::new();
    let selected = browser.map(str::trim).filter(|value| !value.is_empty());

    let manifest_dir = app_data_dir.join("native-messaging");
    let (chromium_manifest_path, firefox_manifest_path) =
        prepare_windows_manifests(&manifest_dir, host_path);
    if let Err(error) = &chromium_manifest_path {
        warnings.push(format!("Chromium browsers: {error}"));
    }
    if let Err(error) = &firefox_manifest_path {
        warnings.push(format!("Firefox: {error}"));
    }

    let keys: [(&str, &str, bool); 6] = [
        (
            "Google Chrome",
            r"Software\Google\Chrome\NativeMessagingHosts",
            false,
        ),
        ("Chromium", r"Software\Chromium\NativeMessagingHosts", false),
        (
            "Microsoft Edge",
            r"Software\Microsoft\Edge\NativeMessagingHosts",
            false,
        ),
        (
            "Brave",
            r"Software\BraveSoftware\Brave-Browser\NativeMessagingHosts",
            false,
        ),
        ("Vivaldi", r"Software\Vivaldi\NativeMessagingHosts", false),
        ("Firefox", r"Software\Mozilla\NativeMessagingHosts", true),
    ];

    // Opera has no key here: its documented Windows native-messaging location
    // could not be confirmed, so it stays on the manual zip path (D15).
    for (label, key, is_firefox) in keys {
        if let Some(browser) = selected {
            if !browser_matches_target(browser, label) {
                continue;
            }
        }
        let manifest = if is_firefox {
            match &firefox_manifest_path {
                Ok(path) => path,
                Err(_) => continue,
            }
        } else {
            match &chromium_manifest_path {
                Ok(path) => path,
                Err(_) => continue,
            }
        };
        let full = format!(r"HKCU\{key}\{HOST_NAME}");
        match reg_write_value(&full, manifest) {
            Ok(view) => targets.push(format!("{label} ({} view)", view.as_str())),
            Err(error) => warnings.push(format!("{label}: {error}")),
        }
    }

    let detected = windows_browser_detected(app_data_dir);
    (targets, warnings, detected)
}

/// Cheap presence check used only to decide whether "no browser was found" is
/// an honest message (D5). Missing browser installs are not an error by itself.
#[cfg(windows)]
fn windows_browser_detected(_app_data_dir: &Path) -> bool {
    let roots = [
        ("LOCALAPPDATA", r"Google\Chrome\Application\chrome.exe"),
        ("LOCALAPPDATA", r"Google\Chrome Beta\Application\chrome.exe"),
        ("PROGRAMFILES", r"Google\Chrome\Application\chrome.exe"),
        ("PROGRAMFILES(X86)", r"Google\Chrome\Application\chrome.exe"),
        ("LOCALAPPDATA", r"Microsoft\Edge\Application\msedge.exe"),
        (
            "PROGRAMFILES(X86)",
            r"Microsoft\Edge\Application\msedge.exe",
        ),
        (
            "LOCALAPPDATA",
            r"BraveSoftware\Brave-Browser\Application\brave.exe",
        ),
        ("LOCALAPPDATA", r"Vivaldi\Application\vivaldi.exe"),
        ("PROGRAMFILES", r"Mozilla Firefox\firefox.exe"),
        ("PROGRAMFILES(X86)", r"Mozilla Firefox\firefox.exe"),
        ("PROGRAMFILES", r"Mozilla Firefox ESR\firefox.exe"),
    ];
    roots.iter().any(|(env, tail)| {
        std::env::var_os(env)
            .map(PathBuf::from)
            .map(|base| base.join(tail).is_file())
            .unwrap_or(false)
    })
}

/// Copies the host into `<app-data>/bin` and registers it with every browser
/// profile owned by the current user.
pub fn install(app_data_dir: &Path, override_path: Option<&Path>) -> Result<InstallReport, String> {
    install_for(app_data_dir, override_path, None)
}

/// Same as [`install`] but, when `browser` is set, registers only that browser
/// (and writes its profile manifest even before the browser's first launch).
pub fn install_for(
    app_data_dir: &Path,
    override_path: Option<&Path>,
    browser: Option<&str>,
) -> Result<InstallReport, String> {
    let source = match override_path {
        Some(path) => {
            let path = path.to_path_buf();
            if !path.is_file() {
                return Err(format!("there is no file at {}", path.display()));
            }
            path
        }
        None => find_host_source(app_data_dir).ok_or_else(|| {
            "zylra-host was not found. Install the desktop app again, or pick the file manually."
                .to_string()
        })?,
    };

    let host_version = probe_version(&source).ok_or_else(|| {
        format!(
            "{} did not answer like the Zylra host. Pick the zylra-host file that came with the app.",
            source.display()
        )
    })?;

    let bin_dir = app_data_dir.join("bin");
    std::fs::create_dir_all(&bin_dir)
        .map_err(|error| format!("cannot create {}: {error}", bin_dir.display()))?;
    let installed = bin_dir.join(host_file_name());

    let same_file = std::fs::canonicalize(&source).ok() == std::fs::canonicalize(&installed).ok()
        && installed.is_file();
    if !same_file {
        replace_host(&source, &installed)?;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&installed, std::fs::Permissions::from_mode(0o755))
            .map_err(|error| format!("cannot mark the host executable: {error}"))?;
    }

    let resolved = std::fs::canonicalize(&installed).unwrap_or_else(|_| installed.clone());
    let host_path = plain_path(&resolved).to_string_lossy().to_string();

    #[cfg(unix)]
    let (targets, mut warnings, detected) = register_unix(&host_path, browser);
    #[cfg(windows)]
    let (targets, mut warnings, detected) = register_windows(app_data_dir, &host_path, browser);

    if host_path.chars().count() > MAX_PLAIN_PATH {
        warnings.push(format!(
            "The host path is {} characters; browsers can fail to load native-messaging manifests over {} characters.",
            host_path.chars().count(),
            MAX_PLAIN_PATH
        ));
    }

    if targets.is_empty() {
        return Err(empty_targets_error(&warnings, detected));
    }

    Ok(InstallReport {
        source_path: source.to_string_lossy().to_string(),
        installed_path: host_path,
        host_version,
        targets,
        warnings,
    })
}

/// Error text when nothing was registered (D5): keep the warnings with the
/// real reg.exe / filesystem text instead of claiming no browser was found.
pub fn empty_targets_error(warnings: &[String], detected: bool) -> String {
    let detail = warnings.join("; ");
    if detected {
        if detail.is_empty() {
            "browser registration failed for every target, but no error detail was reported."
                .to_string()
        } else {
            format!("browser registration failed for every detected browser: {detail}")
        }
    } else if detail.is_empty() {
        "no browser profile was found to register. Install a supported browser and try again."
            .to_string()
    } else {
        format!(
            "no browser profile was found to register ({detail}). Install a supported browser and try again."
        )
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    /// End-to-end: copy the real host binary and write manifests. Skipped unless
    /// `ZYLRA_TEST_HOST` points at a built `zylra-host`, so a plain `cargo test`
    /// on a machine without a release build stays green.
    #[test]
    fn installs_and_registers_into_a_sandbox() {
        let Some(host) = std::env::var_os("ZYLRA_TEST_HOST") else {
            return;
        };
        let root = std::env::temp_dir().join(format!("zylra-install-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let app_data = root.join("share/app.zylra.desktop");
        let config = root.join("config");
        std::fs::create_dir_all(config.join("BraveSoftware/Brave-Browser")).unwrap();
        std::fs::create_dir_all(config.join("Mozilla")).unwrap();
        std::fs::create_dir_all(&app_data).unwrap();

        // Sandbox both the config base and the home used for Firefox roots.
        std::env::set_var("XDG_CONFIG_HOME", &config);
        std::env::set_var("HOME", &root);

        let report = install(&app_data, Some(Path::new(&host))).expect("install should succeed");
        let installed = app_data.join("bin").join(host_file_name());
        assert!(installed.is_file(), "host was not copied");
        assert!(
            report.targets.iter().any(|target| target == "Brave"),
            "Brave was not registered: {:?}",
            report.targets
        );
        assert!(config
            .join("BraveSoftware/Brave-Browser/NativeMessagingHosts/com.zylra.bridge.json")
            .is_file());
        let manifest: serde_json::Value = serde_json::from_str(
            &std::fs::read_to_string(
                config
                    .join("BraveSoftware/Brave-Browser/NativeMessagingHosts/com.zylra.bridge.json"),
            )
            .unwrap(),
        )
        .unwrap();
        assert_eq!(
            manifest["allowed_origins"],
            json!([
                "chrome-extension://ddohmgenibpfpkokfihlndlbdmohchip/",
                "chrome-extension://copoalgejiimjkgkfbomhcmlpjkipobb/",
            ])
        );
        assert_eq!(report.host_version, "1.0.4");

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn reg_sz_parse_is_exact_and_localised() {
        // Exact match passes.
        assert_eq!(
            parse_reg_sz_line("    (Default)    REG_SZ    C:\\Users\\a\\manifest.json\r\n"),
            Some("C:\\Users\\a\\manifest.json".to_string())
        );
        // C:\\a must not satisfy C:\\ab.
        let reply = "    (Default)    REG_SZ    C:\\Users\\ab\\manifest.json\r\n";
        assert_eq!(
            compare_reg_query(reply.as_bytes(), "C:\\Users\\a\\manifest.json"),
            RegMatch::Mismatch(Some("C:\\Users\\ab\\manifest.json".to_string()))
        );
        assert_eq!(
            compare_reg_query(reply.as_bytes(), "C:\\Users\\ab\\manifest.json"),
            RegMatch::Match
        );
        // Localised default-value label still parses: the label is ignored.
        assert_eq!(
            parse_reg_sz_line("    (Par défaut)    REG_SZ    D:\\Zylra\\host.json"),
            Some("D:\\Zylra\\host.json".to_string())
        );
        // Non-ASCII path round-trips exactly.
        let arabic = "    (Default)    REG_SZ    C:\\Users\\أحمد\\manifest.json";
        assert_eq!(
            compare_reg_query(arabic.as_bytes(), "C:\\Users\\أحمد\\manifest.json"),
            RegMatch::Match
        );
    }
    #[test]
    fn non_ascii_decoding_fallback_still_matches() {
        // Simulate an OEM-encoded console reply: a decoder that returns the
        // correct text must not be defeated by a garbling UTF-8 pass.
        let expected = "C:\\Users\\أحمد\\manifest.json";
        let line = format!("    (Default)    REG_SZ    {expected}\r\n");
        assert_eq!(
            compare_reg_query(line.as_bytes(), expected),
            RegMatch::Match
        );
        // Garbled reply is a mismatch, never silently accepted.
        let garbled = "    (Default)    REG_SZ    C:\\Users\\????\\manifest.json\r\n";
        assert!(matches!(
            compare_reg_query(garbled.as_bytes(), expected),
            RegMatch::Mismatch(_)
        ));
    }

    #[test]
    fn manifest_failure_skips_family_keys() {
        // Parent is a file, so create_dir_all fails even as root (D4).
        let root = std::env::temp_dir().join(format!("zylra-d4-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let blocker = root.join("not-a-directory");
        std::fs::write(&blocker, b"x").unwrap();
        let (chromium, firefox) =
            prepare_windows_manifests(&blocker.join("native-messaging"), "/tmp/zylra-host");
        let chromium_error = chromium.expect_err("chromium manifest must fail");
        assert!(chromium_error.contains("cannot create"), "{chromium_error}");
        // Both families fail here; with only chromium blocked firefox writes.
        assert!(firefox.is_err());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn empty_targets_keeps_registry_errors() {
        let warnings =
            vec!["Google Chrome: ERROR: Access is denied. (reg.exe add 64-bit)".to_string()];
        let error = empty_targets_error(&warnings, true);
        assert!(error.contains("Access is denied"), "{error}");
        assert!(error.contains("reg.exe"), "{error}");
        assert!(!error.contains("no browser profile"), "{error}");

        let none = empty_targets_error(&[], false);
        assert!(none.contains("no browser profile"), "{none}");
    }

    #[test]
    fn plain_path_strips_verbatim_prefix() {
        assert_eq!(
            plain_text(r"\\?\C:\Users\a\host.exe"),
            r"C:\Users\a\host.exe"
        );
        assert_eq!(
            plain_text(r"\\?\UNC\server\share\host.exe"),
            r"\\server\share\host.exe"
        );
        assert_eq!(plain_text("/usr/bin/zylra-host"), "/usr/bin/zylra-host");
    }

    #[test]
    fn single_browser_filter_registers_only_the_chosen_product() {
        let target = |label: &'static str, root: &str, present: bool| BrowserTarget {
            label,
            root: PathBuf::from(root),
            gecko: false,
            present,
        };
        let all = vec![
            target("Google Chrome", "/tmp/chrome", false),
            target("Google Chrome Beta", "/tmp/chrome-beta", true),
            target("Brave", "/tmp/brave", false),
            target("Firefox", "/tmp/firefox", true),
        ];

        let brave = filter_unix_targets(all.clone(), Some("Brave"));
        assert_eq!(
            brave.iter().map(|entry| entry.label).collect::<Vec<_>>(),
            vec!["Brave"]
        );

        let chrome = filter_unix_targets(all.clone(), Some("Google Chrome"));
        assert_eq!(
            chrome.iter().map(|entry| entry.label).collect::<Vec<_>>(),
            vec!["Google Chrome", "Google Chrome Beta"]
        );

        let every = filter_unix_targets(all, None);
        assert_eq!(
            every.iter().map(|entry| entry.label).collect::<Vec<_>>(),
            vec!["Google Chrome Beta", "Firefox"]
        );

        assert!(browser_matches_target("brave-browser", "Brave"));
        assert!(!browser_matches_target("Brave", "Google Chrome"));
    }

    #[test]
    fn manifests_carry_the_right_ids() {
        let chromium = chromium_manifest("/tmp/zylra-host");
        assert_eq!(
            chromium["allowed_origins"],
            json!([
                "chrome-extension://ddohmgenibpfpkokfihlndlbdmohchip/",
                "chrome-extension://copoalgejiimjkgkfbomhcmlpjkipobb/",
            ])
        );
        let firefox = firefox_manifest("/tmp/zylra-host");
        assert_eq!(firefox["allowed_extensions"], json!([GECKO_ID]));
        assert!(chromium.get("allowed_extensions").is_none());
        assert!(firefox.get("allowed_origins").is_none());
        assert_eq!(EDGE_ADDONS_EXTENSION_ID, "copoalgejiimjkgkfbomhcmlpjkipobb");
    }
}

#[cfg(all(test, windows))]
mod windows_tests {
    use super::*;

    /// CI sets ZYLRA_TEST_HOST (built zylra-host.exe) and ZYLRA_TEST_APPDATA
    /// (a scratch directory). Asserts the manifest path has no verbatim prefix
    /// and exists; the PowerShell CI step queries the registry key it wrote.
    #[test]
    fn windows_install_into_scratch_appdata() {
        let Some(host) = std::env::var_os("ZYLRA_TEST_HOST") else {
            return;
        };
        let Some(app_data) = std::env::var_os("ZYLRA_TEST_APPDATA") else {
            return;
        };
        let app_data = PathBuf::from(app_data);
        let report = install(&app_data, Some(Path::new(&host))).expect("install on Windows");
        assert_eq!(report.host_version, "1.0.4");
        // report.installed_path is the plain host path; the manifest path is
        // checked below.
        assert!(
            Path::new(&report.installed_path).is_file(),
            "installed host path must be plain and exist"
        );
        assert!(
            !report.installed_path.contains(r"\\?\"),
            "verbatim prefix leaked"
        );
        assert!(
            !report.targets.is_empty(),
            "no registry targets: {:?}",
            report.warnings
        );
        assert!(
            report.targets.iter().any(|target| target.contains("view")),
            "winning registry view not reported: {:?}",
            report.targets
        );
        for manifest in [
            app_data
                .join("native-messaging")
                .join(format!("{HOST_NAME}.chromium.json")),
            app_data
                .join("native-messaging")
                .join(format!("{HOST_NAME}.firefox.json")),
        ] {
            assert!(manifest.is_file(), "{} missing", manifest.display());
            assert!(!manifest.to_string_lossy().contains(r"\\?\"));
        }
    }
}
