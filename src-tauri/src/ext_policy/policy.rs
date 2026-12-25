use super::*;

/// Reads the managed-policy directory out of a browser's own verbose log.
/// Kept for the opt-in end-to-end test and diagnostics; normal installs use
/// the known per-product directories and never probe a browser.
#[cfg(test)]
pub(super) fn parse_policy_dir(text: &str) -> Option<PathBuf> {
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
pub(super) fn probe_policy_dir(binary: &Path, scratch: &Path, stem: &str) -> Option<PathBuf> {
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
pub(super) fn installed_in(roots: &[PathBuf], id: &str) -> Option<String> {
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
pub(super) const PROFILE_EXTENSION_IDS: [&str; 2] = [CHROME_EXTENSION_ID, EDGE_ADDONS_EXTENSION_ID];

/// Highest extension version in `roots` across both published Chromium ids, so
/// status and installed-version detection also sees an Edge Add-ons install.
/// Policy verification and purge still inspect only the pinned CRX id.
#[cfg_attr(
    not(any(target_os = "linux", target_os = "windows", target_os = "macos")),
    allow(dead_code)
)]
pub(super) fn installed_for_detection(roots: &[PathBuf]) -> Option<String> {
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
pub(super) fn stale_version_dirs(
    roots: &[PathBuf],
    id: &str,
    latest: &str,
) -> Vec<(String, PathBuf)> {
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
pub(super) fn remove_stale_versions(roots: &[PathBuf], id: &str, latest: &str) -> Vec<String> {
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
pub(super) fn purge_stale_for(
    updates: &mut Vec<BrowserUpdate>,
    label: &str,
    roots: &[PathBuf],
    latest: &str,
) {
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
pub(super) fn wait_for_extension(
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
pub(super) fn extension_location(roots: &[PathBuf], id: &str) -> Option<i64> {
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
pub(super) fn version_parts(value: &str) -> Vec<u64> {
    let base = value.split('_').next().unwrap_or(value);
    base.split('.')
        .map(|part| part.parse::<u64>().unwrap_or(0))
        .collect()
}

/// User-facing version with Chrome's folder suffix removed.
pub(super) fn clean_version(value: &str) -> String {
    value
        .split_once('_')
        .filter(|(_, suffix)| !suffix.is_empty() && suffix.chars().all(|ch| ch.is_ascii_digit()))
        .map(|(base, _)| base.to_string())
        .unwrap_or_else(|| value.to_string())
}

pub(super) fn version_newer(candidate: &str, current: &str) -> bool {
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
