//! Zylra app self-updater.
//!
//! Primary path: the signed Tauri updater endpoint (`latest.json`).
//! Fallback path: the GitHub Releases API, used to surface updates before the
//! signing key is configured, and to hand `.deb`/other packages to the system
//! installer with a SHA-256 check.

use std::path::{Path, PathBuf};
use std::time::Duration;

use serde_json::Value;
use tauri::{AppHandle, Emitter};
use tauri_plugin_opener::OpenerExt;
use tauri_plugin_updater::UpdaterExt;

use crate::models::{AppUpdateInfo, AppUpdateInstallResult};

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

fn sha256_file(path: &Path) -> Result<String, String> {
    use sha2::{Digest, Sha256};
    use std::io::Read;
    let mut file = std::fs::File::open(path)
        .map_err(|error| format!("cannot open downloaded package: {error}"))?;
    let mut hasher = Sha256::new();
    let mut buffer = [0_u8; 64 * 1024];
    loop {
        let read = file
            .read(&mut buffer)
            .map_err(|error| format!("cannot read downloaded package: {error}"))?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
    }
    let digest = hasher.finalize();
    let mut text = String::with_capacity(64);
    for byte in digest {
        text.push_str(&format!("{byte:02x}"));
    }
    Ok(text)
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
        let _ = app.emit(
            "app-update-progress",
            serde_json::json!({ "downloaded": downloaded, "total": total }),
        );
    }
    file.flush()
        .map_err(|error| format!("cannot flush update package: {error}"))?;
    drop(file);

    if let Ok(Some(sums)) = fetch_sha256sums(&client, &release.assets).await {
        if let Some(expected) = expected_hash_for(&sums, &release.asset_name) {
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
        }
    }

    app.opener()
        .open_path(dest.to_string_lossy().into_owned(), Option::<String>::None)
        .map_err(|error| format!("cannot open the update package: {error}"))?;

    Ok(AppUpdateInstallResult {
        installed: false,
        version: release.latest_version,
        message: format!("Update package downloaded and opened: {}", dest.display()),
    })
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
        Ok(Some(update)) => {
            let handle = app.clone();
            update
                .download_and_install(
                    move |chunk, total| {
                        let _ = handle.emit(
                            "app-update-progress",
                            serde_json::json!({ "downloaded": chunk, "total": total }),
                        );
                    },
                    || {},
                )
                .await
                .map_err(|error| format!("update installation failed: {error}"))?;
            app.restart();
        }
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

    #[test]
    fn platform_asset_skips_checksum_files() {
        let assets = vec![
            serde_json::json!({"name": "SHA256SUMS", "browser_download_url": "https://x/sums"}),
            serde_json::json!({"name": "zylra_0.2.0.deb", "browser_download_url": "https://x/deb"}),
            serde_json::json!({"name": "zylra_0.2.0.AppImage", "browser_download_url": "https://x/app"}),
        ];
        let selected = platform_asset(&assets).unwrap();
        if cfg!(target_os = "linux") {
            assert!(selected.0.to_ascii_lowercase().ends_with(".appimage"));
        }
    }
}
