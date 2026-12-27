use std::fs::{self, File};
use std::io::{self, BufReader, BufWriter, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use reqwest::header::ACCEPT;
use serde_json::Value;
use url::Url;

use crate::downloader::{self, is_sha256_hex};
use crate::models::{ToolInstallOutcome, ToolsBootstrapReport, UpdateCheck, UpdateResult};
use crate::ytdlp::{
    managed_deno_path, managed_ffmpeg_path, managed_tool_path, managed_ytdlp_path, resolve_deno,
    resolve_ffmpeg, resolve_ytdlp, version_of,
};

const RELEASE_API: &str = "https://api.github.com/repos/yt-dlp/yt-dlp/releases/latest";
const RELEASE_PAGE: &str = "https://github.com/yt-dlp/yt-dlp/releases/latest";
const DOWNLOAD_BASE: &str = "https://github.com/yt-dlp/yt-dlp/releases/latest/download/";
const CHECKSUM_ASSET: &str = "SHA2-256SUMS";

const DENO_RELEASE_API: &str = "https://api.github.com/repos/denoland/deno/releases/latest";
const DENO_DOWNLOAD_BASE: &str = "https://github.com/denoland/deno/releases/latest/download/";

const FFMPEG_DOWNLOAD_BASE: &str =
    "https://github.com/yt-dlp/FFmpeg-Builds/releases/latest/download/";
const FFMPEG_CHECKSUMS: &str = "checksums.sha256";
// Version-pinned macOS builds from ffmpeg-static. The SHA-256 digests are the
// ones published by the GitHub Releases API for the b6.1.1 assets.
const FFMPEG_STATIC_RELEASE_BASE: &str =
    "https://github.com/eugeneware/ffmpeg-static/releases/download/b6.1.1/";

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
    let payload: Value = tauri::async_runtime::block_on(async {
        let client = downloader::build_client(true)?;
        let response = client
            .get(RELEASE_API)
            .header(ACCEPT, "application/vnd.github+json")
            .timeout(Duration::from_secs(30))
            .send()
            .await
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
        response
            .json()
            .await
            .map_err(|error| format!("cannot parse release metadata: {error}"))
    })?;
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
    downloader::download_blocking(&sums_url, &sums_path, None, true)?;
    let sums = fs::read_to_string(&sums_path)
        .map_err(|error| format!("cannot read checksum file: {error}"))?;
    let expected = parse_sha256sums(&sums, asset)
        .ok_or_else(|| format!("checksum file has no entry for {asset}"))?;

    let binary_url = format!("{DOWNLOAD_BASE}{asset}");
    let temp_binary = update_dir.join(asset);
    downloader::download_blocking(&binary_url, &temp_binary, Some(&expected), true)?;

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

pub fn deno_asset_name(os: &str, arch: &str) -> Option<&'static str> {
    match (os, arch) {
        ("linux", "x86_64") => Some("deno-x86_64-unknown-linux-gnu.zip"),
        ("linux", "aarch64") => Some("deno-aarch64-unknown-linux-gnu.zip"),
        ("windows", "x86_64") => Some("deno-x86_64-pc-windows-msvc.zip"),
        ("macos", "x86_64") => Some("deno-x86_64-apple-darwin.zip"),
        ("macos", "aarch64") => Some("deno-aarch64-apple-darwin.zip"),
        _ => None,
    }
}

pub fn ffmpeg_asset_name(os: &str, arch: &str) -> Option<&'static str> {
    match (os, arch) {
        ("linux", "x86_64") => Some("ffmpeg-master-latest-linux64-gpl.tar.xz"),
        ("linux", "aarch64") => Some("ffmpeg-master-latest-linuxarm64-gpl.tar.xz"),
        ("windows", "x86_64") => Some("ffmpeg-master-latest-win64-gpl.zip"),
        ("windows", "aarch64") => Some("ffmpeg-master-latest-winarm64-gpl.zip"),
        _ => None,
    }
}

pub fn macos_ffmpeg_asset(arch: &str) -> Option<(&'static str, &'static str)> {
    match arch {
        "x86_64" => Some((
            "ffmpeg-darwin-x64",
            "ebdddc936f61e14049a2d4b549a412b8a40deeff6540e58a9f2a2da9e6b18894",
        )),
        "aarch64" => Some((
            "ffmpeg-darwin-arm64",
            "a90e3db6a3fd35f6074b013f948b1aa45b31c6375489d39e572bea3f18336584",
        )),
        _ => None,
    }
}

pub fn macos_ffmpeg_url(asset: &str) -> String {
    format!("{FFMPEG_STATIC_RELEASE_BASE}{asset}")
}

pub fn parse_first_sha256(text: &str) -> Option<String> {
    for token in text.split_whitespace() {
        let lower = token.trim().to_ascii_lowercase();
        if is_sha256_hex(&lower) {
            return Some(lower);
        }
    }
    None
}

pub fn parse_deno_semver(version_line: &str) -> String {
    version_line
        .split_whitespace()
        .nth(1)
        .unwrap_or(version_line.trim())
        .trim_start_matches('v')
        .to_string()
}

fn install_binary_atomic(temp_binary: &Path, dest: &Path) -> Result<(), String> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let permissions = fs::Permissions::from_mode(0o755);
        fs::set_permissions(temp_binary, permissions)
            .map_err(|error| format!("cannot make binary executable: {error}"))?;
    }

    let bin_dir = dest
        .parent()
        .ok_or_else(|| "invalid destination path".to_string())?;
    fs::create_dir_all(bin_dir).map_err(|error| format!("cannot create bin directory: {error}"))?;

    let backup = if dest.exists() {
        let backup = backup_path_for(dest);
        if backup.exists() {
            let _ = fs::remove_file(&backup);
        }
        fs::rename(dest, &backup)
            .map_err(|error| format!("cannot move current binary to backup: {error}"))?;
        Some(backup)
    } else {
        None
    };

    if let Err(error) = fs::rename(temp_binary, dest) {
        if let Some(backup) = &backup {
            let _ = fs::rename(backup, dest);
        }
        return Err(format!("cannot install binary: {error}"));
    }

    if let Some(backup) = backup {
        let _ = fs::remove_file(backup);
    }
    Ok(())
}

fn extract_from_zip(
    archive_path: &Path,
    target_names: &[&str],
    out_dir: &Path,
) -> Result<Vec<(String, PathBuf)>, String> {
    let file =
        File::open(archive_path).map_err(|error| format!("cannot open zip archive: {error}"))?;
    let mut archive = zip::ZipArchive::new(BufReader::new(file))
        .map_err(|error| format!("cannot read zip archive: {error}"))?;
    let mut extracted = Vec::new();
    for index in 0..archive.len() {
        let mut entry = archive
            .by_index(index)
            .map_err(|error| format!("cannot read zip entry: {error}"))?;
        if entry.is_dir() {
            continue;
        }
        let Some(name) = Path::new(entry.name())
            .file_name()
            .and_then(|value| value.to_str())
            .map(ToOwned::to_owned)
        else {
            continue;
        };
        if !target_names.iter().any(|target| *target == name) {
            continue;
        }
        let dest = out_dir.join(format!("{name}.tmp"));
        let mut out_file = File::create(&dest)
            .map_err(|error| format!("cannot create extracted file: {error}"))?;
        io::copy(&mut entry, &mut out_file)
            .map_err(|error| format!("cannot extract {name}: {error}"))?;
        extracted.push((name, dest));
    }
    Ok(extracted)
}

fn extract_from_tar_xz(
    archive_path: &Path,
    target_names: &[&str],
    out_dir: &Path,
) -> Result<Vec<(String, PathBuf)>, String> {
    let file =
        File::open(archive_path).map_err(|error| format!("cannot open tar.xz archive: {error}"))?;
    let mut reader = BufReader::new(file);
    // Stream to a temporary tar file instead of materializing the whole archive
    // in RAM; the ffmpeg bundle is hundreds of megabytes.
    let tar_path = archive_path.with_extension("tar");
    {
        let tar_file = File::create(&tar_path)
            .map_err(|error| format!("cannot create temporary tar: {error}"))?;
        let mut tar_writer = BufWriter::new(tar_file);
        lzma_rs::xz_decompress(&mut reader, &mut tar_writer)
            .map_err(|error| format!("cannot decompress xz archive: {error}"))?;
        tar_writer
            .flush()
            .map_err(|error| format!("cannot flush temporary tar: {error}"))?;
    }
    let tar_file =
        File::open(&tar_path).map_err(|error| format!("cannot reopen temporary tar: {error}"))?;
    let mut archive = tar::Archive::new(BufReader::new(tar_file));
    let mut extracted = Vec::new();
    let entries = archive
        .entries()
        .map_err(|error| format!("cannot read tar entries: {error}"))?;
    for entry in entries {
        let mut entry = entry.map_err(|error| format!("cannot read tar entry: {error}"))?;
        if !entry.header().entry_type().is_file() {
            continue;
        }
        let path = entry
            .path()
            .map_err(|error| format!("cannot read tar path: {error}"))?;
        let Some(name) = path
            .file_name()
            .and_then(|value| value.to_str())
            .map(ToOwned::to_owned)
        else {
            continue;
        };
        if !target_names.iter().any(|target| *target == name) {
            continue;
        }
        let dest = out_dir.join(format!("{name}.tmp"));
        let mut out_file = File::create(&dest)
            .map_err(|error| format!("cannot create extracted file: {error}"))?;
        io::copy(&mut entry, &mut out_file)
            .map_err(|error| format!("cannot extract {name}: {error}"))?;
        extracted.push((name, dest));
    }
    drop(archive);
    let _ = std::fs::remove_file(&tar_path);
    Ok(extracted)
}

fn fetch_latest_github_tag(api_url: &str) -> Result<String, String> {
    let payload: Value = tauri::async_runtime::block_on(async {
        let client = downloader::build_client(true)?;
        let response = client
            .get(api_url)
            .header(ACCEPT, "application/vnd.github+json")
            .timeout(Duration::from_secs(30))
            .send()
            .await
            .map_err(|error| format!("cannot check latest tag: {error}"))?;
        if !response.status().is_success() {
            return Err(format!("release API returned HTTP {}", response.status()));
        }
        response
            .json()
            .await
            .map_err(|error| format!("cannot parse release API JSON: {error}"))
    })?;
    payload
        .get("tag_name")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty() && value.len() <= 120)
        .map(ToOwned::to_owned)
        .ok_or_else(|| "release metadata has no tag_name".to_string())
}

pub fn update_deno(app_data_dir: &Path, force: bool) -> Result<ToolInstallOutcome, String> {
    let asset = deno_asset_name(std::env::consts::OS, std::env::consts::ARCH)
        .ok_or_else(|| "no official Deno release binary for this platform".to_string())?;
    let managed = managed_deno_path(app_data_dir);
    let current = if managed.exists() {
        version_of(&managed, &["--version"])
            .map(|line| parse_deno_semver(&line))
            .unwrap_or_default()
    } else {
        String::new()
    };

    let latest_tag = fetch_latest_github_tag(DENO_RELEASE_API)?;
    let latest_ver = latest_tag.trim_start_matches('v').to_string();
    if !force && !current.is_empty() && current == latest_ver {
        return Ok(ToolInstallOutcome {
            name: "deno".to_string(),
            status: "up-to-date".to_string(),
            version: current,
            path: managed.to_string_lossy().into_owned(),
            message: "already up to date".to_string(),
        });
    }

    let update_dir = app_data_dir.join("update").join("deno");
    fs::create_dir_all(&update_dir)
        .map_err(|error| format!("cannot create deno update dir: {error}"))?;
    let sum_url = format!("{DENO_DOWNLOAD_BASE}{asset}.sha256sum");
    let sum_path = update_dir.join("deno.sha256sum");
    downloader::download_blocking(&sum_url, &sum_path, None, true)?;
    let sum_text = fs::read_to_string(&sum_path)
        .map_err(|error| format!("cannot read deno checksum: {error}"))?;
    let expected = parse_first_sha256(&sum_text)
        .ok_or_else(|| "deno checksum file did not contain a SHA-256 digest".to_string())?;

    let zip_url = format!("{DENO_DOWNLOAD_BASE}{asset}");
    let zip_path = update_dir.join(asset);
    downloader::download_blocking(&zip_url, &zip_path, Some(&expected), true)?;

    let bin_name = if cfg!(windows) { "deno.exe" } else { "deno" };
    let extracted = extract_from_zip(&zip_path, &[bin_name], &update_dir)?;
    let Some((_, temp_bin)) = extracted.into_iter().next() else {
        return Err("deno binary not found inside archive".to_string());
    };
    install_binary_atomic(&temp_bin, &managed)?;
    let _ = fs::remove_file(&zip_path);

    let installed_ver = version_of(&managed, &["--version"])
        .map(|line| parse_deno_semver(&line))
        .unwrap_or(latest_ver);

    Ok(ToolInstallOutcome {
        name: "deno".to_string(),
        status: if current.is_empty() {
            "installed"
        } else {
            "updated"
        }
        .to_string(),
        version: installed_ver,
        path: managed.to_string_lossy().into_owned(),
        message: format!("verified SHA-256 {expected}"),
    })
}

pub fn update_ffmpeg(app_data_dir: &Path, force: bool) -> Result<ToolInstallOutcome, String> {
    let managed = managed_ffmpeg_path(app_data_dir);
    let bin_dir = app_data_dir.join("bin");
    let hash_marker = bin_dir.join(".ffmpeg-sha256");

    let Some(asset) = ffmpeg_asset_name(std::env::consts::OS, std::env::consts::ARCH) else {
        if cfg!(target_os = "macos") {
            let Some((mac_asset, expected)) = macos_ffmpeg_asset(std::env::consts::ARCH) else {
                return Err(
                    "no pinned FFmpeg build configured for this macOS architecture".to_string(),
                );
            };
            let existing_hash = fs::read_to_string(&hash_marker)
                .unwrap_or_default()
                .trim()
                .to_ascii_lowercase();
            if !force && managed.exists() && existing_hash == expected {
                let version = version_of(&managed, &["-version"]).unwrap_or_default();
                return Ok(ToolInstallOutcome {
                    name: "ffmpeg".to_string(),
                    status: "up-to-date".to_string(),
                    version,
                    path: managed.to_string_lossy().into_owned(),
                    message: "already up to date".to_string(),
                });
            }
            let update_dir = app_data_dir.join("update").join("ffmpeg");
            fs::create_dir_all(&update_dir)
                .map_err(|error| format!("cannot create ffmpeg update dir: {error}"))?;
            let download_url = macos_ffmpeg_url(mac_asset);
            let download_path = update_dir.join(mac_asset);
            downloader::download_blocking(&download_url, &download_path, Some(expected), true)?;
            let had_existing = managed.exists();
            install_binary_atomic(&download_path, &managed)?;
            let _ = fs::write(&hash_marker, expected);
            let version = version_of(&managed, &["-version"]).unwrap_or_default();
            return Ok(ToolInstallOutcome {
                name: "ffmpeg".to_string(),
                status: if had_existing { "updated" } else { "installed" }.to_string(),
                version,
                path: managed.to_string_lossy().into_owned(),
                message: format!("verified SHA-256 {expected}"),
            });
        }
        return Err("no automatic FFmpeg build configured for this platform".to_string());
    };

    let update_dir = app_data_dir.join("update").join("ffmpeg");
    fs::create_dir_all(&update_dir)
        .map_err(|error| format!("cannot create ffmpeg update dir: {error}"))?;
    let sums_url = format!("{FFMPEG_DOWNLOAD_BASE}{FFMPEG_CHECKSUMS}");
    let sums_path = update_dir.join(FFMPEG_CHECKSUMS);
    downloader::download_blocking(&sums_url, &sums_path, None, true)?;
    let sums_text = fs::read_to_string(&sums_path)
        .map_err(|error| format!("cannot read ffmpeg checksums: {error}"))?;
    let expected = parse_sha256sums(&sums_text, asset)
        .ok_or_else(|| format!("ffmpeg checksum file has no entry for {asset}"))?;

    let existing_hash = fs::read_to_string(&hash_marker)
        .unwrap_or_default()
        .trim()
        .to_ascii_lowercase();
    if !force && managed.exists() && existing_hash == expected {
        let version = version_of(&managed, &["-version"]).unwrap_or_default();
        return Ok(ToolInstallOutcome {
            name: "ffmpeg".to_string(),
            status: "up-to-date".to_string(),
            version,
            path: managed.to_string_lossy().into_owned(),
            message: "already up to date".to_string(),
        });
    }

    let had_existing = managed.exists();
    let archive_url = format!("{FFMPEG_DOWNLOAD_BASE}{asset}");
    let archive_path = update_dir.join(asset);
    downloader::download_blocking(&archive_url, &archive_path, Some(&expected), true)?;

    let target_names: &[&str] = if cfg!(windows) {
        &["ffmpeg.exe", "ffprobe.exe"]
    } else {
        &["ffmpeg", "ffprobe"]
    };
    let extracted = if asset.ends_with(".zip") {
        extract_from_zip(&archive_path, target_names, &update_dir)?
    } else {
        extract_from_tar_xz(&archive_path, target_names, &update_dir)?
    };
    let mut installed_main = false;
    for (name, temp_bin) in extracted {
        let bare = name.trim_end_matches(".exe");
        let dest = managed_tool_path(app_data_dir, bare);
        install_binary_atomic(&temp_bin, &dest)?;
        if bare == "ffmpeg" {
            installed_main = true;
        }
    }
    let _ = fs::remove_file(&archive_path);
    if !installed_main {
        return Err("ffmpeg binary not found inside archive".to_string());
    }
    let _ = fs::write(&hash_marker, &expected);
    let version = version_of(&managed, &["-version"]).unwrap_or_default();

    Ok(ToolInstallOutcome {
        name: "ffmpeg".to_string(),
        status: if had_existing { "updated" } else { "installed" }.to_string(),
        version,
        path: managed.to_string_lossy().into_owned(),
        message: format!("verified SHA-256 {expected}"),
    })
}

pub fn ensure_ytdlp(app_data_dir: &Path) -> Result<PathBuf, String> {
    if let Some(existing) = resolve_ytdlp(app_data_dir) {
        return Ok(existing);
    }
    let _ = update(app_data_dir)?;
    resolve_ytdlp(app_data_dir)
        .ok_or_else(|| "yt-dlp installation completed but binary is missing".to_string())
}

pub fn ensure_missing_tools(app_data_dir: &Path) -> ToolsBootstrapReport {
    let mut results = Vec::new();
    let mut any_updated = false;

    if let Some(path) = resolve_ytdlp(app_data_dir) {
        results.push(ToolInstallOutcome {
            name: "yt-dlp".to_string(),
            status: "present".to_string(),
            version: version_of(&path, &["--version"]).unwrap_or_default(),
            path: path.to_string_lossy().into_owned(),
            message: "available".to_string(),
        });
    } else {
        match update(app_data_dir) {
            Ok(outcome) => {
                any_updated |= outcome.updated;
                results.push(ToolInstallOutcome {
                    name: "yt-dlp".to_string(),
                    status: if outcome.updated {
                        "installed"
                    } else {
                        "present"
                    }
                    .to_string(),
                    version: outcome.version,
                    path: outcome.path,
                    message: outcome.message,
                });
            }
            Err(error) => results.push(ToolInstallOutcome {
                name: "yt-dlp".to_string(),
                status: "error".to_string(),
                version: String::new(),
                path: String::new(),
                message: error,
            }),
        }
    }

    if let Some(path) = resolve_ffmpeg(app_data_dir) {
        results.push(ToolInstallOutcome {
            name: "ffmpeg".to_string(),
            status: "present".to_string(),
            version: version_of(&path, &["-version"]).unwrap_or_default(),
            path: path.to_string_lossy().into_owned(),
            message: "available".to_string(),
        });
    } else {
        match update_ffmpeg(app_data_dir, false) {
            Ok(outcome) => {
                any_updated |= outcome.status == "installed" || outcome.status == "updated";
                results.push(outcome);
            }
            Err(error) => results.push(ToolInstallOutcome {
                name: "ffmpeg".to_string(),
                status: "error".to_string(),
                version: String::new(),
                path: String::new(),
                message: error,
            }),
        }
    }

    if let Some(path) = resolve_deno(app_data_dir) {
        results.push(ToolInstallOutcome {
            name: "deno".to_string(),
            status: "present".to_string(),
            version: version_of(&path, &["--version"]).unwrap_or_default(),
            path: path.to_string_lossy().into_owned(),
            message: "available".to_string(),
        });
    } else {
        match update_deno(app_data_dir, false) {
            Ok(outcome) => {
                any_updated |= outcome.status == "installed" || outcome.status == "updated";
                results.push(outcome);
            }
            Err(error) => results.push(ToolInstallOutcome {
                name: "deno".to_string(),
                status: "error".to_string(),
                version: String::new(),
                path: String::new(),
                message: error,
            }),
        }
    }

    ToolsBootstrapReport {
        results,
        any_updated,
    }
}

pub fn update_all_tools(app_data_dir: &Path) -> ToolsBootstrapReport {
    let mut results = Vec::new();
    let mut any_updated = false;

    match update(app_data_dir) {
        Ok(outcome) => {
            any_updated |= outcome.updated;
            results.push(ToolInstallOutcome {
                name: "yt-dlp".to_string(),
                status: if outcome.updated {
                    "updated"
                } else {
                    "up-to-date"
                }
                .to_string(),
                version: outcome.version,
                path: outcome.path,
                message: outcome.message,
            });
        }
        Err(error) => results.push(ToolInstallOutcome {
            name: "yt-dlp".to_string(),
            status: "error".to_string(),
            version: String::new(),
            path: String::new(),
            message: error,
        }),
    }

    match update_ffmpeg(app_data_dir, false) {
        Ok(outcome) => {
            any_updated |= outcome.status == "installed" || outcome.status == "updated";
            results.push(outcome);
        }
        Err(error) => results.push(ToolInstallOutcome {
            name: "ffmpeg".to_string(),
            status: "error".to_string(),
            version: String::new(),
            path: String::new(),
            message: error,
        }),
    }

    match update_deno(app_data_dir, false) {
        Ok(outcome) => {
            any_updated |= outcome.status == "installed" || outcome.status == "updated";
            results.push(outcome);
        }
        Err(error) => results.push(ToolInstallOutcome {
            name: "deno".to_string(),
            status: "error".to_string(),
            version: String::new(),
            path: String::new(),
            message: error,
        }),
    }

    ToolsBootstrapReport {
        results,
        any_updated,
    }
}

pub fn update_managed_only(app_data_dir: &Path) -> ToolsBootstrapReport {
    let mut results = Vec::new();
    let mut any_updated = false;

    if managed_ytdlp_path(app_data_dir).exists() {
        if let Ok(outcome) = update(app_data_dir) {
            any_updated |= outcome.updated;
            results.push(ToolInstallOutcome {
                name: "yt-dlp".to_string(),
                status: if outcome.updated {
                    "updated"
                } else {
                    "up-to-date"
                }
                .to_string(),
                version: outcome.version,
                path: outcome.path,
                message: outcome.message,
            });
        }
    }
    if managed_ffmpeg_path(app_data_dir).exists() {
        if let Ok(outcome) = update_ffmpeg(app_data_dir, false) {
            any_updated |= outcome.status == "updated" || outcome.status == "installed";
            results.push(outcome);
        }
    }
    if managed_deno_path(app_data_dir).exists() {
        if let Ok(outcome) = update_deno(app_data_dir, false) {
            any_updated |= outcome.status == "updated" || outcome.status == "installed";
            results.push(outcome);
        }
    }

    ToolsBootstrapReport {
        results,
        any_updated,
    }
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

    #[test]
    fn deno_and_ffmpeg_asset_selection_and_checksums() {
        assert_eq!(
            deno_asset_name("linux", "x86_64"),
            Some("deno-x86_64-unknown-linux-gnu.zip")
        );
        assert_eq!(
            ffmpeg_asset_name("windows", "x86_64"),
            Some("ffmpeg-master-latest-win64-gpl.zip")
        );
        let hex = "b".repeat(64);
        assert_eq!(
            parse_first_sha256(&format!("{hex}  deno-x86_64-unknown-linux-gnu.zip\n")),
            Some(hex)
        );
        assert_eq!(parse_deno_semver("deno 2.9.8 (release, x86_64)"), "2.9.8");
    }

    #[test]
    fn macos_ffmpeg_assets_are_version_pinned_and_checksummed() {
        let (arm_asset, arm_hash) = macos_ffmpeg_asset("aarch64").expect("arm64 macOS asset");
        assert_eq!(arm_asset, "ffmpeg-darwin-arm64");
        assert_eq!(
            arm_hash,
            "a90e3db6a3fd35f6074b013f948b1aa45b31c6375489d39e572bea3f18336584"
        );
        assert!(is_sha256_hex(arm_hash));
        let arm_url = macos_ffmpeg_url(arm_asset);
        assert_eq!(
            arm_url,
            "https://github.com/eugeneware/ffmpeg-static/releases/download/b6.1.1/ffmpeg-darwin-arm64"
        );
        assert!(https_url(&arm_url));

        let (x64_asset, x64_hash) = macos_ffmpeg_asset("x86_64").expect("x64 macOS asset");
        assert_eq!(x64_asset, "ffmpeg-darwin-x64");
        assert_eq!(
            x64_hash,
            "ebdddc936f61e14049a2d4b549a412b8a40deeff6540e58a9f2a2da9e6b18894"
        );
        assert!(is_sha256_hex(x64_hash));
        assert_ne!(arm_hash, x64_hash);
        assert_eq!(
            macos_ffmpeg_url(x64_asset),
            "https://github.com/eugeneware/ffmpeg-static/releases/download/b6.1.1/ffmpeg-darwin-x64"
        );

        assert_eq!(macos_ffmpeg_asset("riscv64"), None);
    }
}
