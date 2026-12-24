//! Zylra app self-updater.
//!
//! Primary path: the signed Tauri updater endpoint (`latest.json`).
//! Fallback path: the GitHub Releases API, used to surface updates before the
//! signing key is configured, and to hand `.deb`/other packages to the system
//! installer with a SHA-256 check.

use std::path::{Path, PathBuf};
use std::time::Duration;

use serde_json::Value;
use tauri::AppHandle;
use tauri_plugin_updater::UpdaterExt;

use crate::models::{AppUpdateInfo, AppUpdateInstallResult};
use crate::util::sha256_file;

pub const REPO: &str = "Aetherdz/zylra";
#[allow(dead_code)]
pub const LATEST_JSON_ENDPOINT: &str =
    "https://github.com/Aetherdz/zylra/releases/latest/download/latest.json";
pub const RELEASE_PAGE: &str = "https://github.com/Aetherdz/zylra/releases/latest";

fn github_client() -> Result<reqwest::Client, String> {
    reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(20))
        .timeout(Duration::from_secs(60))
        .user_agent(concat!("Zylra/", env!("CARGO_PKG_VERSION")))
        .build()
        .map_err(|error| format!("cannot build update client: {error}"))
}

pub fn parse_version(raw: &str) -> Option<semver::Version> {
    let cleaned = raw.trim().trim_start_matches('v').trim();
    semver::Version::parse(cleaned).ok()
}

pub fn is_newer(current: &str, latest: &str) -> bool {
    match (parse_version(current), parse_version(latest)) {
        (Some(current), Some(latest)) => latest > current,
        _ => false,
    }
}

fn platform_asset(assets: &[Value]) -> Option<(String, String)> {
    let mut candidates: Vec<(String, String)> = Vec::new();
    for asset in assets {
        let name = asset.get("name")?.as_str()?.to_string();
        let url = asset.get("browser_download_url")?.as_str()?.to_string();
        candidates.push((name, url));
    }

    let preferred: &[&str] = if cfg!(windows) {
        &[".exe", ".msi"]
    } else if cfg!(target_os = "macos") {
        &[".dmg", ".app.tar.gz", ".tar.gz"]
    } else {
        &[".appimage", ".deb", ".rpm"]
    };

    for suffix in preferred {
        if let Some(found) = candidates.iter().find(|(name, _)| {
            name.to_ascii_lowercase().ends_with(suffix)
                && !name.to_ascii_lowercase().contains("sha256")
        }) {
            return Some(found.clone());
        }
    }
    None
}

struct GithubRelease {
    latest_version: String,
    notes: String,
    published_at: String,
    asset_name: String,
    asset_url: String,
    assets: Vec<Value>,
}

async fn github_release(client: &reqwest::Client) -> Result<GithubRelease, String> {
    let url = format!("https://api.github.com/repos/{REPO}/releases/latest");
    let response = client
        .get(url)
        .header("Accept", "application/vnd.github+json")
        .send()
        .await
        .map_err(|error| format!("GitHub release check failed: {error}"))?;
    if !response.status().is_success() {
        return Err(format!(
            "GitHub release check failed with HTTP status {}",
            response.status()
        ));
    }
    let body: Value = response
        .json()
        .await
        .map_err(|error| format!("cannot parse GitHub release response: {error}"))?;
    let tag = body
        .get("tag_name")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let notes = body
        .get("body")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let published_at = body
        .get("published_at")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let assets = body
        .get("assets")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let selected = platform_asset(&assets)
        .ok_or_else(|| "the latest release has no asset for this platform".to_string())?;
    Ok(GithubRelease {
        latest_version: tag,
        notes,
        published_at,
        asset_name: selected.0,
        asset_url: selected.1,
        assets,
    })
}

fn current_version(app: &AppHandle) -> String {
    app.package_info().version.to_string()
}

/// Checks for an app update: signed Tauri endpoint first, GitHub API fallback.
pub async fn check(app: &AppHandle) -> Result<AppUpdateInfo, String> {
    let current = current_version(app);

    let plugin_error: Option<String> = if let Ok(updater) = app.updater() {
        match updater.check().await {
            Ok(Some(update)) => {
                let notes = update.body.clone().unwrap_or_default();
                let published = update.date.map(|date| date.to_string()).unwrap_or_default();
                return Ok(AppUpdateInfo {
                    current_version: current.clone(),
                    latest_version: update.version.clone(),
                    update_available: is_newer(&current, &update.version),
                    release_notes: notes,
                    published_at: published,
                    can_auto_install: true,
                    asset_url: update.download_url.to_string(),
                    asset_name: update.target.clone(),
                    release_url: RELEASE_PAGE.to_string(),
                });
            }
            Ok(None) => Some("updater endpoint returned no release".to_string()),
            Err(error) => Some(format!("signed updater unavailable: {error}")),
        }
    } else {
        Some("updater plugin is not configured".to_string())
    };

    let client = github_client()?;
    match github_release(&client).await {
        Ok(release) => Ok(AppUpdateInfo {
            current_version: current.clone(),
            latest_version: release.latest_version.clone(),
            update_available: is_newer(&current, &release.latest_version),
            release_notes: release.notes,
            published_at: release.published_at,
            can_auto_install: false,
            asset_url: release.asset_url,
            asset_name: release.asset_name,
            release_url: RELEASE_PAGE.to_string(),
        }),
        Err(error) => Err(format!(
            "{error}{}",
            plugin_error
                .map(|reason| format!(" ({reason})"))
                .unwrap_or_default()
        )),
    }
}

async fn fetch_sha256sums(
    client: &reqwest::Client,
    assets: &[Value],
) -> Result<Option<String>, String> {
    let sums = assets.iter().find_map(|asset| {
        let name = asset.get("name")?.as_str()?;
        if name.to_ascii_lowercase().contains("sha256") {
            asset
                .get("browser_download_url")?
                .as_str()
                .map(str::to_string)
        } else {
            None
        }
    });
    let Some(url) = sums else {
        return Ok(None);
    };
    let response = client
        .get(url)
        .send()
        .await
        .map_err(|error| format!("cannot download SHA256SUMS: {error}"))?;
    if !response.status().is_success() {
        return Ok(None);
    }
    response
        .text()
        .await
        .map(Some)
        .map_err(|error| format!("cannot read SHA256SUMS: {error}"))
}

fn expected_hash_for(sums: &str, asset_name: &str) -> Option<String> {
    for line in sums.lines() {
        let mut parts = line.split_whitespace();
        let hash = parts.next()?;
        let name = parts.next().unwrap_or("").trim_start_matches('*');
        if name == asset_name && hash.len() == 64 {
            return Some(hash.to_ascii_lowercase());
        }
    }
    None
}

/// Downloads an unsigned fallback package (e.g. `.deb`) and opens it with the
/// system installer. Returns after the file has been verified.
pub async fn install_fallback(
    app: &AppHandle,
    app_data_dir: &Path,
    info: &AppUpdateInfo,
) -> Result<AppUpdateInstallResult, String> {
    let client = github_client()?;
    let release = github_release(&client).await?;
    let updates_dir = app_data_dir.join("updates");
    std::fs::create_dir_all(&updates_dir)
        .map_err(|error| format!("cannot create updates folder: {error}"))?;
    let file_name = if info.asset_name.is_empty() {
        release.asset_name.clone()
    } else {
        info.asset_name.clone()
    };
    let safe_name = crate::validate::sanitize_template(&file_name)
        .unwrap_or_else(|_| "zylra-update.bin".to_string());
    let dest: PathBuf = updates_dir.join(&safe_name);

    let mut response = client
        .get(&release.asset_url)
        .send()
        .await
        .map_err(|error| format!("cannot download update package: {error}"))?;
    if !response.status().is_success() {
        return Err(format!(
            "update package download failed with HTTP status {}",
            response.status()
        ));
    }
    let total = response.content_length().unwrap_or(0);
    let mut file = std::fs::File::create(&dest)
        .map_err(|error| format!("cannot create update package: {error}"))?;
    use std::io::Write;
    let mut downloaded: u64 = 0;
    while let Some(chunk) = response
        .chunk()
        .await
        .map_err(|error| format!("update download interrupted: {error}"))?
    {
        file.write_all(&chunk)
            .map_err(|error| format!("cannot write update package: {error}"))?;
        downloaded += chunk.len() as u64;
        crate::emit::emit_main(
            &app,
            "app-update-progress",
            serde_json::json!({ "downloaded": downloaded, "total": total }),
        );
    }
    file.flush()
        .map_err(|error| format!("cannot flush update package: {error}"))?;
    drop(file);

    // Never install an unverified package: a missing checksum file is a hard
    // failure, not a silent bypass.
    let sums = fetch_sha256sums(&client, &release.assets)
        .await?
        .ok_or_else(|| "release is missing SHA256SUMS; refusing to install".to_string())?;
    let expected = expected_hash_for(&sums, &release.asset_name).ok_or_else(|| {
        format!(
            "SHA256SUMS has no entry for {}; refusing to install",
            release.asset_name
        )
    })?;
    let actual = tokio::task::spawn_blocking({
        let path = dest.clone();
        move || sha256_file(&path)
    })
    .await
    .map_err(|error| format!("checksum task failed: {error}"))??;
    if actual != expected {
        let _ = std::fs::remove_file(&dest);
        return Err(format!(
            "update package SHA-256 mismatch: expected {expected}, got {actual}"
        ));
    }

    crate::system_open::open_with_system_default(&dest)
        .map_err(|error| format!("cannot open the update package: {error}"))?;

    Ok(AppUpdateInstallResult {
        installed: false,
        version: release.latest_version,
        message: format!("Update package downloaded and opened: {}", dest.display()),
    })
}

/// Emits a stage so the update dialog can explain what is happening.
fn emit_update_stage(app: &AppHandle, stage: &str) {
    crate::emit::emit_main(
        &app,
        "app-update-stage",
        serde_json::json!({ "stage": stage }),
    );
}

/// The package manager command for the bundle Zylra was installed from.
///
/// `None` means the app is not running from a `.deb`/`.rpm`, so the signed
/// updater's normal AppImage/other path is used.
#[cfg(target_os = "linux")]
fn system_package_tool() -> Option<(&'static str, &'static str, &'static str)> {
    use tauri::utils::config::BundleType;
    match tauri::utils::platform::bundle_type()? {
        BundleType::Deb => Some(("dpkg", "-i", "deb")),
        BundleType::Rpm => Some(("rpm", "-U", "rpm")),
        _ => None,
    }
}

/// Finds a root-owned, non-writable system binary in the standard sbin/bin
/// directories so the elevated install never resolves a command through a
/// user-controlled `PATH`.
#[cfg(target_os = "linux")]
fn find_system_binary(name: &str) -> Option<std::path::PathBuf> {
    use std::os::unix::fs::MetadataExt;
    use std::os::unix::fs::PermissionsExt;
    for dir in ["/usr/bin", "/usr/sbin", "/bin", "/sbin"] {
        let candidate = std::path::Path::new(dir).join(name);
        let Ok(metadata) = std::fs::metadata(&candidate) else {
            continue;
        };
        let mode = metadata.permissions().mode();
        if metadata.is_file() && metadata.uid() == 0 && mode & 0o111 != 0 && mode & 0o022 == 0 {
            return Some(candidate);
        }
    }
    None
}

#[cfg(target_os = "linux")]
struct SystemPackage<'a> {
    pkexec: &'a Path,
    tool: &'a Path,
    arg: &'static str,
    extension: &'static str,
}

/// Installs a verified `.deb`/`.rpm` through the desktop's polkit dialog.
///
/// `pkexec` keeps the password inside the system authentication agent; the app
/// never receives it. The install runs on a blocking thread so the window keeps
/// responding while the dialog is open.
#[cfg(target_os = "linux")]
async fn install_system_package(
    app: &AppHandle,
    app_data_dir: &Path,
    update: &tauri_plugin_updater::Update,
    bytes: &[u8],
    package_install: &SystemPackage<'_>,
) -> Result<(), String> {
    let pkexec = package_install.pkexec;
    let tool = package_install.tool;
    let arg = package_install.arg;
    let extension = package_install.extension;
    let updates_dir = app_data_dir.join("updates");
    tokio::fs::create_dir_all(&updates_dir)
        .await
        .map_err(|error| format!("cannot create updates folder: {error}"))?;
    let file_name =
        crate::validate::sanitize_template(&format!("zylra-{}.{}", update.version, extension))
            .unwrap_or_else(|_| format!("zylra-update.{extension}"));
    let package = updates_dir.join(file_name);
    tokio::fs::write(&package, bytes)
        .await
        .map_err(|error| format!("cannot write update package: {error}"))?;

    emit_update_stage(app, "authorizing");
    let package_for_task = package.clone();
    let pkexec = pkexec.to_path_buf();
    let tool = tool.to_path_buf();
    let arg = arg.to_string();
    let result = tokio::task::spawn_blocking(move || {
        std::process::Command::new(&pkexec)
            .arg("--disable-internal-agent")
            .arg(&tool)
            .arg(&arg)
            .arg(&package_for_task)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .output()
    })
    .await
    .map_err(|error| format!("update install task failed: {error}"))?;

    let _ = tokio::fs::remove_file(&package).await;
    let output = result.map_err(|error| format!("cannot start the system installer: {error}"))?;
    if output.status.success() {
        return Ok(());
    }
    let detail = String::from_utf8_lossy(&output.stderr);
    let detail = detail.trim();
    let lower = detail.to_ascii_lowercase();
    if lower.contains("no authentication agent") || lower.contains("error getting authority") {
        return Err(
            "this update needs administrator permission, but no system authorization dialog is available. Install the latest package from the release page."
                .to_string(),
        );
    }
    let reason = if detail.is_empty() {
        format!("the installer exited with {}", output.status)
    } else {
        detail.to_string()
    };
    Err(format!(
        "the update was not installed. The system authorization prompt was cancelled or refused ({reason})."
    ))
}

/// Downloads, verifies and installs a signed update, then restarts Zylra.
pub async fn install(
    app: &AppHandle,
    app_data_dir: &Path,
) -> Result<AppUpdateInstallResult, String> {
    let updater = app
        .updater()
        .map_err(|error| format!("signed updater unavailable: {error}"))?;
    match updater.check().await {
        Ok(Some(update)) => install_update(app, app_data_dir, &update).await,
        Ok(None) => {
            let info = check(app).await?;
            install_fallback(app, app_data_dir, &info).await
        }
        Err(error) => {
            let info = check(app).await?;
            if info.can_auto_install {
                return Err(format!("update installation failed: {error}"));
            }
            install_fallback(app, app_data_dir, &info).await
        }
    }
}

async fn install_update(
    app: &AppHandle,
    app_data_dir: &Path,
    update: &tauri_plugin_updater::Update,
) -> Result<AppUpdateInstallResult, String> {
    #[cfg(target_os = "linux")]
    {
        let package_tool = system_package_tool();
        let package = match package_tool {
            Some((tool, arg, extension)) => {
                let Some(binary) = find_system_binary(tool) else {
                    return Err(format!(
                        "this copy of Zylra was installed with {tool}, but {tool} is not available. Install the latest package from the release page."
                    ));
                };
                let Some(pkexec) = find_system_binary("pkexec") else {
                    return Err(
                        "this update needs administrator permission, but no system authorization dialog is available. Install the latest package from the release page."
                            .to_string(),
                    );
                };
                Some((binary, pkexec, arg, extension))
            }
            None => None,
        };

        let mut downloaded: u64 = 0;
        let progress = app.clone();
        let bytes = update
            .download(
                move |chunk, total| {
                    downloaded += chunk as u64;
                    crate::emit::emit_main(
                        &progress,
                        "app-update-progress",
                        serde_json::json!({ "downloaded": downloaded, "total": total }),
                    );
                },
                || {},
            )
            .await
            .map_err(|error| format!("update download failed: {error}"))?;

        match package {
            Some((binary, pkexec, arg, extension)) => {
                install_system_package(
                    app,
                    app_data_dir,
                    update,
                    &bytes,
                    &SystemPackage {
                        pkexec: &pkexec,
                        tool: &binary,
                        arg,
                        extension,
                    },
                )
                .await?;
            }
            None => {
                emit_update_stage(app, "installing");
                update
                    .install(&bytes)
                    .map_err(|error| format!("update installation failed: {error}"))?;
            }
        }

        emit_update_stage(app, "restarting");
        app.restart();
    }

    #[cfg(not(target_os = "linux"))]
    {
        let _ = app_data_dir;
        let mut downloaded: u64 = 0;
        let progress = app.clone();
        let stage = app.clone();
        update
            .download_and_install(
                move |chunk, total| {
                    downloaded += chunk as u64;
                    crate::emit::emit_main(
                        &progress,
                        "app-update-progress",
                        serde_json::json!({ "downloaded": downloaded, "total": total }),
                    );
                },
                move || emit_update_stage(&stage, "installing"),
            )
            .await
            .map_err(|error| format!("update installation failed: {error}"))?;
        emit_update_stage(app, "restarting");
        app.restart();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_comparison_ignores_v_prefix() {
        assert!(is_newer("0.1.0", "v0.2.0"));
        assert!(is_newer("0.2.0", "0.2.1"));
        assert!(!is_newer("0.2.0", "0.2.0"));
        assert!(!is_newer("0.3.0", "0.2.9"));
        assert!(!is_newer("garbage", "0.2.0"));
    }

    #[test]
    fn sha256sums_lookup_matches_asset() {
        let sums = "abc123  file-one.deb\n\
                    dddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddd  Zylra_0.2.0_amd64.deb\n";
        assert_eq!(
            expected_hash_for(sums, "Zylra_0.2.0_amd64.deb").as_deref(),
            Some("dddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddd")
        );
        assert!(expected_hash_for(sums, "missing.deb").is_none());
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn system_binary_lookup_uses_trusted_dirs() {
        let shell = find_system_binary("sh").expect("sh exists in /bin or /usr/bin");
        assert!(shell.is_absolute());
        assert!(find_system_binary("zylra-no-such-binary").is_none());
    }

    #[test]
    fn platform_asset_skips_checksum_files() {
        let assets = vec![
            serde_json::json!({"name": "SHA256SUMS", "browser_download_url": "https://x/sums"}),
            serde_json::json!({"name": "zylra_0.2.0.deb", "browser_download_url": "https://x/deb"}),
            serde_json::json!({"name": "zylra_0.2.0.AppImage", "browser_download_url": "https://x/app"}),
            serde_json::json!({"name": "zylra_0.2.0.exe", "browser_download_url": "https://x/exe"}),
            serde_json::json!({"name": "zylra_0.2.0.dmg", "browser_download_url": "https://x/dmg"}),
        ];
        let selected = platform_asset(&assets).expect("one asset for every target");
        let name = selected.0.to_ascii_lowercase();
        if cfg!(windows) {
            assert!(name.ends_with(".exe") || name.ends_with(".msi"));
        } else if cfg!(target_os = "macos") {
            assert!(name.ends_with(".dmg"));
        } else {
            assert!(name.ends_with(".appimage") || name.ends_with(".deb"));
        }
    }
}
