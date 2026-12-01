use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use reqwest::header::ACCEPT;
use serde_json::Value;
use url::Url;

use crate::downloader::{self, is_sha256_hex};
use crate::models::{UpdateCheck, UpdateResult};
use crate::ytdlp::{managed_ytdlp_path, version_of};

const RELEASE_API: &str = "https://api.github.com/repos/yt-dlp/yt-dlp/releases/latest";
const RELEASE_PAGE: &str = "https://github.com/yt-dlp/yt-dlp/releases/latest";
const DOWNLOAD_BASE: &str = "https://github.com/yt-dlp/yt-dlp/releases/latest/download/";
const CHECKSUM_ASSET: &str = "SHA2-256SUMS";

pub fn asset_name_for_os(os: &str) -> &'static str {
    if os.eq_ignore_ascii_case("windows") {
        "yt-dlp.exe"
    } else if os.eq_ignore_ascii_case("macos") {
        "yt-dlp_macos"
    } else {
        "yt-dlp"
    }
}

pub fn current_asset_name() -> &'static str {
    asset_name_for_os(std::env::consts::OS)
}

pub fn parse_sha256sums(text: &str, filename: &str) -> Option<String> {
    for line in text.lines() {
        let mut parts = line.split_whitespace();
        let Some(hash) = parts.next() else {
            continue;
        };
        let Some(name) = parts.next() else {
            continue;
        };
        let name = name.trim_start_matches('*');
        if name != filename {
            continue;
        }
        let hash = hash.to_ascii_lowercase();
        if is_sha256_hex(&hash) {
            return Some(hash);
        }
    }
    None
}

fn managed_version(app_data_dir: &Path) -> String {
    let path = managed_ytdlp_path(app_data_dir);
    if !path.exists() {
        return String::new();
    }
    version_of(&path, &["--version"]).unwrap_or_default()
}

fn https_url(raw: &str) -> bool {
    Url::parse(raw)
        .map(|url| url.scheme() == "https")
        .unwrap_or(false)
}

pub fn check_update(app_data_dir: &Path) -> Result<UpdateCheck, String> {
    let client = downloader::build_client(true)?;
    let response = client
        .get(RELEASE_API)
        .header(ACCEPT, "application/vnd.github+json")
        .timeout(Duration::from_secs(30))
        .send()
        .map_err(|error| format!("cannot check for updates: {error}"))?;
    if !response.status().is_success() {
        return Err(format!(
            "update check failed with HTTP status {}",
            response.status()
        ));
    }
    if response.url().scheme() != "https" {
        return Err("update check response was not HTTPS".to_string());
    }
    let payload: Value = response
        .json()
        .map_err(|error| format!("cannot parse release metadata: {error}"))?;
    let latest = payload
        .get("tag_name")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty() && value.len() <= 120)
        .ok_or_else(|| "release metadata has no tag_name".to_string())?
        .to_string();
    let release_url = payload
        .get("html_url")
        .and_then(Value::as_str)
        .filter(|value| https_url(value))
        .unwrap_or(RELEASE_PAGE)
        .to_string();

    let current = managed_version(app_data_dir);
    let update_available = current.is_empty() || current != latest;
    Ok(UpdateCheck {
        current_version: current,
        latest_version: latest,
        update_available,
        release_url,
        asset_name: current_asset_name().to_string(),
    })
}

fn backup_path_for(managed: &Path) -> PathBuf {
    let mut name = managed
        .file_name()
        .map(|value| value.to_os_string())
        .unwrap_or_default();
    name.push(".bak");
    managed.with_file_name(name)
}

pub fn update(app_data_dir: &Path) -> Result<UpdateResult, String> {
    let check = check_update(app_data_dir)?;
    let managed = managed_ytdlp_path(app_data_dir);
    if !check.update_available && managed.exists() {
        return Ok(UpdateResult {
            updated: false,
            version: check.current_version,
            path: managed.to_string_lossy().into_owned(),
            backup_path: String::new(),
            message: "already up to date".to_string(),
        });
    }

    let asset = current_asset_name();
    let update_dir = app_data_dir.join("update");
    fs::create_dir_all(&update_dir)
        .map_err(|error| format!("cannot create update directory: {error}"))?;

    let sums_url = format!("{DOWNLOAD_BASE}{CHECKSUM_ASSET}");
    let sums_path = update_dir.join(CHECKSUM_ASSET);
    downloader::download(&sums_url, &sums_path, None, true)?;
    let sums = fs::read_to_string(&sums_path)
        .map_err(|error| format!("cannot read checksum file: {error}"))?;
    let expected = parse_sha256sums(&sums, asset)
        .ok_or_else(|| format!("checksum file has no entry for {asset}"))?;

    let binary_url = format!("{DOWNLOAD_BASE}{asset}");
    let temp_binary = update_dir.join(asset);
    downloader::download(&binary_url, &temp_binary, Some(&expected), true)?;

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let permissions = fs::Permissions::from_mode(0o755);
        fs::set_permissions(&temp_binary, permissions)
            .map_err(|error| format!("cannot make yt-dlp executable: {error}"))?;
    }

    let bin_dir = managed
        .parent()
        .ok_or_else(|| "invalid managed path".to_string())?;
    fs::create_dir_all(bin_dir).map_err(|error| format!("cannot create bin directory: {error}"))?;

    let backup = if managed.exists() {
        let backup = backup_path_for(&managed);
        if backup.exists() {
            fs::remove_file(&backup)
                .map_err(|error| format!("cannot replace old backup: {error}"))?;
        }
        fs::rename(&managed, &backup)
            .map_err(|error| format!("cannot move current yt-dlp to backup: {error}"))?;
        Some(backup)
    } else {
        None
    };

    if let Err(error) = fs::rename(&temp_binary, &managed) {
        if let Some(backup) = &backup {
            let _ = fs::rename(backup, &managed);
        }
        return Err(format!("cannot install new yt-dlp: {error}"));
    }

    Ok(UpdateResult {
        updated: true,
        version: check.latest_version,
        path: managed.to_string_lossy().into_owned(),
        backup_path: backup
            .map(|path| path.to_string_lossy().into_owned())
            .unwrap_or_default(),
        message: format!("verified SHA-256 {expected}"),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chooses_platform_asset() {
        assert_eq!(asset_name_for_os("windows"), "yt-dlp.exe");
        assert_eq!(asset_name_for_os("linux"), "yt-dlp");
        assert_eq!(asset_name_for_os("macos"), "yt-dlp_macos");
    }

    #[test]
    fn parses_official_checksum_format() {
        let hash = "a".repeat(64);
        let text = format!(
            "0000000000000000000000000000000000000000000000000000000000000000  other\n{hash} *yt-dlp\n"
        );
        assert_eq!(parse_sha256sums(&text, "yt-dlp"), Some(hash.clone()));
        assert_eq!(parse_sha256sums(&text, "yt-dlp.exe"), None);
    }

    #[test]
    fn rejects_invalid_checksum_lines() {
        assert_eq!(parse_sha256sums("not-a-hash  yt-dlp\n", "yt-dlp"), None);
        assert_eq!(parse_sha256sums("", "yt-dlp"), None);
    }

    #[test]
    fn backup_name_appends_suffix() {
        let backup = backup_path_for(Path::new("/tmp/bin/yt-dlp"));
        assert_eq!(backup, Path::new("/tmp/bin/yt-dlp.bak"));
    }

    #[test]
    fn https_url_check() {
        assert!(https_url("https://github.com/yt-dlp/yt-dlp"));
        assert!(!https_url("http://github.com/yt-dlp/yt-dlp"));
        assert!(!https_url("not a url"));
    }
}
