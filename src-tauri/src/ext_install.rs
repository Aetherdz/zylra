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
pub const GECKO_ID: &str = "zylra@zylra.app";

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
        "allowed_origins": [format!("chrome-extension://{CHROME_EXTENSION_ID}/")],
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

#[cfg(unix)]
fn register_unix(host_path: &str) -> (Vec<String>, Vec<String>) {
    let mut targets = Vec::new();
    let mut warnings = Vec::new();
    let mut any_chromium = false;

    for target in browser_targets() {
        if !target.present {
            continue;
        }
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

    if !any_chromium {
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

    (targets, warnings)
}

#[cfg(windows)]
fn register_windows(app_data_dir: &Path, host_path: &str) -> (Vec<String>, Vec<String>) {
    let mut targets = Vec::new();
    let mut warnings = Vec::new();

    let manifest_dir = app_data_dir.join("native-messaging");

    let chromium_path = manifest_dir.join(format!("{HOST_NAME}.chromium.json"));
    let firefox_path = manifest_dir.join(format!("{HOST_NAME}.firefox.json"));

    if let Err(error) = write_json(&chromium_path, &chromium_manifest(host_path)) {
        warnings.push(error);
    }
    if let Err(error) = write_json(&firefox_path, &firefox_manifest(host_path)) {
        warnings.push(error);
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

    for (label, key, is_firefox) in keys {
        let manifest = if is_firefox {
            &firefox_path
        } else {
            &chromium_path
        };
        let full = format!(r"HKCU\{key}\{HOST_NAME}");
        let mut command = std::process::Command::new("reg");
        command
            .args([
                "add",
                &full,
                "/ve",
                "/t",
                "REG_SZ",
                "/d",
                &manifest.to_string_lossy(),
                "/f",
            ])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        {
            use std::os::windows::process::CommandExt;
            command.creation_flags(0x0800_0000);
        }
        let status = command.status();
        match status {
            Ok(status) if status.success() => targets.push(label.to_string()),
            _ => warnings.push(format!("{label}: could not write the registry key")),
        }
    }

    (targets, warnings)
}

/// Copies the host into `<app-data>/bin` and registers it with every browser
/// profile owned by the current user.
pub fn install(app_data_dir: &Path, override_path: Option<&Path>) -> Result<InstallReport, String> {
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

    let host_path = std::fs::canonicalize(&installed)
        .unwrap_or_else(|_| installed.clone())
        .to_string_lossy()
        .to_string();

    #[cfg(unix)]
    let (targets, warnings) = register_unix(&host_path);
    #[cfg(windows)]
    let (targets, warnings) = register_windows(app_data_dir, &host_path);

    if targets.is_empty() {
        return Err(
            "no browser profile was found to register. Install a supported browser and try again."
                .to_string(),
        );
    }

    Ok(InstallReport {
        source_path: source.to_string_lossy().to_string(),
        installed_path: host_path,
        host_version,
        targets,
        warnings,
    })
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
            manifest["allowed_origins"][0],
            format!("chrome-extension://{CHROME_EXTENSION_ID}/")
        );
        assert_eq!(report.host_version, "1.0.1");

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn manifests_carry_the_right_ids() {
        let chromium = chromium_manifest("/tmp/zylra-host");
        assert_eq!(
            chromium["allowed_origins"][0],
            format!("chrome-extension://{CHROME_EXTENSION_ID}/")
        );
        let firefox = firefox_manifest("/tmp/zylra-host");
        assert_eq!(firefox["allowed_extensions"][0], GECKO_ID);
        assert!(chromium.get("allowed_extensions").is_none());
    }
}
