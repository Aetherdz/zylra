use std::collections::{HashSet, VecDeque};
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use tauri::{AppHandle, Manager, State};
use tauri_plugin_dialog::DialogExt;
use tauri_plugin_notification::NotificationExt;
use tauri_plugin_opener::OpenerExt;

use crate::app_updater;
use crate::db;
use crate::idm_engine::{self, IdmOutcome, IdmRequest};
use crate::models::{
    AddResult, AddSummary, AppUpdateInfo, AppUpdateInstallResult, ArchiveJob, ArchiveOptions,
    BinariesReport, DiskUsage, DownloadItem, DownloadOptions, HistoryCursor, HistoryPage,
    MediaStreamInfo, NewQueueItem, NormalizedOptions, RequestContext, RuntimeInfo, SegmentRecord,
    Settings, Telemetry, ToolInfo, ToolsBootstrapReport, UpdateCheck, UpdateResult, UrlPreview,
};
use crate::router;
use crate::thumbnails;
use crate::update;
use crate::validate;
use crate::ytdlp;
use crate::AppState;

mod add;
mod control;
mod download;
mod normalize;

pub use add::*;
pub use control::*;
pub use download::*;
use normalize::*;

#[tauri::command]
pub fn get_settings(state: State<'_, AppState>) -> Result<Settings, String> {
    state.db.get_settings()
}
#[tauri::command]
pub fn save_settings(
    app: AppHandle,
    state: State<'_, AppState>,
    settings: Settings,
) -> Result<Settings, String> {
    let normalized = normalize_settings(settings)?;
    state.db.save_settings(&normalized)?;
    if let Err(error) = crate::autostart::apply(normalized.run_in_background) {
        crate::logging::warn(&format!(
            "cannot update the background startup entry: {error}"
        ));
    }
    state
        .turtle
        .store(normalized.turtle_mode, Ordering::Relaxed);
    state
        .rate
        .store(effective_rate(&normalized), Ordering::Relaxed);
    if let Err(error) = crate::refresh_tray_menu(&app, &normalized.language) {
        crate::logging::warn(&format!("cannot refresh tray menu: {error}"));
    }
    state.scheduler.notify_one();
    Ok(normalized)
}

/// Toggles native fullscreen for the main window on behalf of the built-in
/// player modal. Normal bounds are persisted before entering fullscreen and
/// bounds saving is skipped while fullscreen, so the last windowed geometry is
/// never replaced by the monitor-sized fullscreen rectangle.
#[tauri::command]
pub fn set_player_fullscreen(app: AppHandle, fullscreen: bool) -> Result<(), String> {
    let Some(window) = app.get_webview_window("main") else {
        return Ok(());
    };
    if window.is_fullscreen().unwrap_or(false) == fullscreen {
        return Ok(());
    }
    if fullscreen {
        crate::save_webview_window_bounds(&window);
    }
    window
        .set_fullscreen(fullscreen)
        .map_err(|error| format!("cannot toggle fullscreen: {error}"))
}

#[tauri::command]
pub fn runtime_info(app: AppHandle, state: State<'_, AppState>) -> Result<RuntimeInfo, String> {
    Ok(RuntimeInfo {
        app_data_dir: state.app_data_dir.to_string_lossy().into_owned(),
        managed_yt_dlp_path: ytdlp::managed_ytdlp_path(&state.app_data_dir)
            .to_string_lossy()
            .into_owned(),
        default_download_dir: state.default_download_dir.to_string_lossy().into_owned(),
        version: app.package_info().version.to_string(),
    })
}

/// Free and total bytes for the volume that holds `path`. The path itself may
/// not exist yet, so walk up to the nearest existing parent the way the
/// downloader would create the folder.
#[tauri::command]
pub fn disk_usage(path: String) -> Result<DiskUsage, String> {
    let trimmed = path.trim();
    if trimmed.is_empty() {
        return Err("the download folder is empty".to_string());
    }
    let mut probe = PathBuf::from(trimmed);
    loop {
        if probe.exists() {
            break;
        }
        match probe.parent().map(Path::to_path_buf) {
            Some(parent) if parent != probe => probe = parent,
            _ => return Err("the download folder does not exist".to_string()),
        }
    }
    let total_bytes = fs2::total_space(&probe).map_err(|error| error.to_string())?;
    let available_bytes = fs2::available_space(&probe)
        .map_err(|error| error.to_string())?
        .min(total_bytes);
    Ok(DiskUsage {
        total_bytes,
        available_bytes,
    })
}

#[tauri::command(async)]
pub fn list_queue(app: AppHandle, state: State<'_, AppState>) -> Result<Vec<DownloadItem>, String> {
    let items = state.db.list_queue()?;
    schedule_queue_thumbnails(
        &app,
        &state,
        items
            .iter()
            .map(|item| (item.id, item.thumbnail_url.as_str())),
    );
    Ok(items)
}

/// One page of history (100 rows by default) with keyset cursor
/// `(completed_at, id)`. The frontend fetches only while the history tab is
/// open and clears the loaded pages when leaving it.
#[tauri::command(async)]
pub fn list_history_page(
    app: AppHandle,
    state: State<'_, AppState>,
    query: String,
    cursor: Option<HistoryCursor>,
    limit: Option<u32>,
) -> Result<HistoryPage, String> {
    let cursor = cursor.map(|value| (value.completed_at, value.id));
    let page = state
        .db
        .history_page(&query, cursor, limit.unwrap_or(100) as usize)?;
    if page
        .items
        .iter()
        .any(|item| thumbnails::needs_conversion(&item.thumbnail_url))
    {
        let proxy = state
            .db
            .get_settings()
            .map(|settings| settings.proxy)
            .unwrap_or_default();
        for item in &page.items {
            if !thumbnails::needs_conversion(&item.thumbnail_url) {
                continue;
            }
            match state.db.history_queue_id(item.id).ok().flatten() {
                Some(queue_id) => thumbnails::schedule_queue(
                    &app,
                    &state.db,
                    &state.app_data_dir,
                    &proxy,
                    queue_id,
                    &item.thumbnail_url,
                ),
                None => thumbnails::schedule_history(
                    &app,
                    &state.db,
                    &state.app_data_dir,
                    &proxy,
                    item.id,
                    &item.thumbnail_url,
                ),
            }
        }
    }
    Ok(page)
}

#[tauri::command(async)]
pub fn get_telemetry(state: State<'_, AppState>) -> Result<Telemetry, String> {
    state.db.telemetry()
}

/// Tracks whether the page is hidden so the progress timer sends nothing to
/// an invisible WebView and emits one full snapshot when it becomes visible.
#[tauri::command]
pub fn set_window_hidden(state: State<'_, AppState>, hidden: bool) {
    state.progress.set_hidden(hidden);
}

/// Title-bar minimize. Honours the saved `minimize_to_tray` setting: when it
/// is on and a tray exists the window is destroyed (reopenable from the tray,
/// same as close-to-tray); otherwise a normal minimize is used.
#[tauri::command]
pub fn minimize_window(app: AppHandle, state: State<'_, AppState>) -> Result<(), String> {
    let window = app
        .get_webview_window("main")
        .ok_or_else(|| "main window is not available".to_string())?;
    let minimize_to_tray = state
        .db
        .get_settings()
        .map(|settings| settings.minimize_to_tray)
        .unwrap_or(false);
    let tray_available = app.tray_by_id("main").is_some();
    match crate::minimize_action(minimize_to_tray, tray_available) {
        crate::MinimizeAction::MinimizeToTray => {
            crate::save_webview_window_bounds(&window);
            window
                .destroy()
                .map_err(|error| format!("could not minimize to tray: {error}"))?;
            crate::memory::trim_allocator();
        }
        crate::MinimizeAction::Minimize => window
            .minimize()
            .map_err(|error| format!("could not minimize the window: {error}"))?,
    }
    Ok(())
}

#[tauri::command]
pub fn get_segments(state: State<'_, AppState>, id: i64) -> Result<Vec<SegmentRecord>, String> {
    let id = validate::validate_id(id)?;
    state.db.load_segments(id)
}

fn detect_binaries_sync(app_data_dir: &Path) -> BinariesReport {
    let managed = ytdlp::managed_ytdlp_path(app_data_dir);
    let resolve_info = |name: &str, path: Option<PathBuf>, args: &[&str]| -> ToolInfo {
        match path {
            Some(bin) => ToolInfo {
                name: name.to_string(),
                found: true,
                path: Some(bin.to_string_lossy().into_owned()),
                version: ytdlp::version_of(&bin, args),
            },
            None => ToolInfo {
                name: name.to_string(),
                found: false,
                path: None,
                version: None,
            },
        }
    };
    BinariesReport {
        yt_dlp: resolve_info("yt-dlp", ytdlp::resolve_ytdlp(app_data_dir), &["--version"]),
        ffmpeg: resolve_info("ffmpeg", ytdlp::resolve_ffmpeg(app_data_dir), &["-version"]),
        deno: resolve_info("deno", ytdlp::resolve_deno(app_data_dir), &["--version"]),
        managed_yt_dlp_path: managed.to_string_lossy().into_owned(),
    }
}

#[tauri::command]
pub async fn detect_binaries(state: State<'_, AppState>) -> Result<BinariesReport, String> {
    let app_data_dir = state.app_data_dir.clone();
    tauri::async_runtime::spawn_blocking(move || detect_binaries_sync(&app_data_dir))
        .await
        .map_err(|error| format!("detection task failed: {error}"))
}

/// Packaging jobs newest first, for the archive panel and batch chips.
#[tauri::command]
pub fn list_archive_jobs(state: State<'_, AppState>) -> Result<Vec<ArchiveJob>, String> {
    state.db.list_archive_jobs()
}

#[tauri::command]
pub fn cancel_archive_job(state: State<'_, AppState>, id: i64) -> Result<(), String> {
    let id = validate::validate_id(id)?;
    crate::archive::cancel_job(&state, id)
}

/// Packs a batch immediately even when some members are still paused.
#[tauri::command]
pub fn pack_now(state: State<'_, AppState>, id: i64) -> Result<i64, String> {
    let id = validate::validate_id(id)?;
    crate::archive::pack_now(&state, id)
}

/// Opens any absolute path that the app itself produced (an archive part, for
/// example). Paths are canonicalized and must exist.
#[tauri::command]
pub fn open_path(path: String) -> Result<(), String> {
    let path = existing_path(&path)?;
    crate::system_open::open_with_system_default(&path)
}

#[tauri::command]
pub fn reveal_path(app: AppHandle, path: String) -> Result<(), String> {
    let path = existing_path(&path)?;
    app.opener()
        .reveal_item_in_dir(path.to_string_lossy().into_owned())
        .map_err(|error| format!("cannot reveal item: {error}"))
}

fn existing_path(raw: &str) -> Result<PathBuf, String> {
    let path = PathBuf::from(raw.trim());
    if !path.is_absolute() {
        return Err("path must be absolute".to_string());
    }
    if !path.exists() {
        return Err("file does not exist on disk".to_string());
    }
    path.canonicalize()
        .map_err(|error| format!("cannot resolve path: {error}"))
}

/// Starts any previously queued work after runtime settings are loaded.
pub fn prime_rate(state: &AppState) {
    if let Ok(settings) = state.db.get_settings() {
        state.turtle.store(settings.turtle_mode, Ordering::Relaxed);
        state
            .rate
            .store(effective_rate(&settings), Ordering::Relaxed);
    }
}

/// Snapshot shared by the in-app "Browser integration" card and the bridge RPC
/// `ext_status` method. Needs only the app data directory so both callers can
/// use the exact same values.
pub fn extension_status_value(app_data_dir: &Path, force: bool) -> serde_json::Value {
    let clients = crate::ext_bridge::client_count();
    // Background polls pass force=false and spawn no process (D12); only the
    // manual "Check again" sets force=true to rescan the process list.
    let installed = crate::ext_policy::installed_versions(force);
    let available_browsers = crate::ext_policy::detected_labels();
    let default_browser = available_browsers.first().cloned();
    let host_source = crate::ext_install::find_host_source(app_data_dir)
        .map(|path| path.to_string_lossy().to_string());
    serde_json::json!({
        "connected": clients > 0,
        "clients": clients,
        "installed": installed,
        "availableBrowsers": available_browsers,
        "defaultBrowser": default_browser,
        "socket": crate::ext_bridge::socket_description(app_data_dir),
        "appDataDir": app_data_dir.to_string_lossy(),
        "extensionId": crate::ext_install::CHROME_EXTENSION_ID,
        "edgeExtensionId": crate::ext_install::EDGE_ADDONS_EXTENSION_ID,
        "geckoId": crate::ext_install::GECKO_ID,
        "hostInstalled": crate::ext_bridge::host_binary_present(app_data_dir),
        "hostSource": host_source,
        "latestExtensionVersion": crate::ext_policy::latest_version(),
    })
}

/// Snapshot for the in-app "Browser integration" card.
#[tauri::command]
pub fn extension_status(
    state: State<'_, AppState>,
    force: Option<bool>,
) -> Result<serde_json::Value, String> {
    Ok(extension_status_value(
        &state.app_data_dir,
        force.unwrap_or(false),
    ))
}

/// Registers the bundled native host for every browser on this computer.
/// `path` overrides auto-detection for unusual layouts.
#[tauri::command]
pub async fn install_extension_host(
    state: State<'_, AppState>,
    path: Option<String>,
) -> Result<crate::ext_install::InstallReport, String> {
    let app_data_dir = state.app_data_dir.clone();
    let override_path = path
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(PathBuf::from);
    // Copying the binary and writing registry keys blocks; keep the window
    // responsive while it runs.
    tauri::async_runtime::spawn_blocking(move || {
        crate::ext_install::install(&app_data_dir, override_path.as_deref())
    })
    .await
    .map_err(|error| format!("install task failed: {error}"))?
}

/// Everything the Extension page needs for the one-button install: the native
/// bridge, the browser policy that force-installs and pins the extension, and
/// the browser that was opened afterwards.
#[derive(Debug, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BrowserSetupReport {
    pub host: Option<crate::ext_install::InstallReport>,
    pub host_error: Option<String>,
    pub policy: crate::ext_policy::PolicyReport,
}

/// Does the work of `install_browser_extension`: resolves one browser, installs
/// the native-messaging host for it, prepares the extension (unpacked folder
/// unless `force_policy` is set) and reports both results. Plain function so
/// the bridge RPC can share it with the Tauri command.
pub fn browser_setup_report(
    app_data_dir: &Path,
    browser: Option<String>,
    force_policy: bool,
) -> BrowserSetupReport {
    let browser = browser
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string);
    // Resolve the one browser before touching the machine so the host
    // manifest and the extension policy always target the same product.
    let selected = crate::ext_policy::select_browser(browser.as_deref());
    let (host, host_error) = match selected.as_deref() {
        Ok(label) => match crate::ext_install::install_for(app_data_dir, None, Some(label)) {
            Ok(report) => (Some(report), None),
            Err(error) => (None, Some(error)),
        },
        Err(error) => (None, Some(error.clone())),
    };
    let policy = match selected.as_deref() {
        Ok(label) => crate::ext_policy::install_extension(app_data_dir, Some(label), force_policy),
        Err(error) => Err(error.clone()),
    }
    .unwrap_or_else(|error| crate::ext_policy::PolicyReport {
        warnings: vec![error],
        ..Default::default()
    });
    BrowserSetupReport {
        host,
        host_error,
        policy,
    }
}

/// Installs the bridge and prepares the browser extension for one browser.
///
/// By default (`force_policy` false/omitted) no machine/admin policy is
/// written: the bundled signed extension is staged as an unpacked folder and
/// the chosen browser opens its extensions page so the user can pick "Load
/// unpacked". An explicit `force_policy: true` keeps the managed force-install
/// path (HKLM on Windows, /etc on Linux, a configuration profile on macOS) for
/// administrators who want the extension auto-installed and pinned.
#[tauri::command]
pub async fn install_browser_extension(
    state: State<'_, AppState>,
    browser: Option<String>,
    force_policy: Option<bool>,
) -> Result<BrowserSetupReport, String> {
    let app_data_dir = state.app_data_dir.clone();
    let force_policy = force_policy.unwrap_or(false);
    tauri::async_runtime::spawn_blocking(move || {
        browser_setup_report(&app_data_dir, browser, force_policy)
    })
    .await
    .map_err(|error| format!("install task failed: {error}"))
}

/// Removes any Zylra force-install browser policy written by this app.
///
/// Idempotent and independent of the selected browser: it only touches policy
/// files/registry keys named after Zylra. Used by the "Remove policy" button
/// and by the uninstall instructions.
#[tauri::command]
pub async fn uninstall_browser_extension(
    state: State<'_, AppState>,
) -> Result<crate::ext_policy::RemovePolicyReport, String> {
    let app_data_dir = state.app_data_dir.clone();
    tauri::async_runtime::spawn_blocking(move || crate::ext_policy::remove_policy(&app_data_dir))
        .await
        .map_err(|error| format!("policy removal task failed: {error}"))?
}

/// Text for the "Copy diagnostics" button: versions, platform, bridge state
/// and the redacted tail of the rotating log.
#[tauri::command]
pub fn diagnostics_info(app: AppHandle, state: State<'_, AppState>) -> Result<String, String> {
    let version = app.package_info().version.to_string();
    let language = state
        .db
        .get_settings()
        .map(|settings| settings.language)
        .unwrap_or_else(|_| "en".to_string());
    let host_installed = crate::ext_bridge::host_binary_present(&state.app_data_dir);
    Ok(crate::diagnostics::collect(
        &version,
        &language,
        &state.app_data_dir.to_string_lossy(),
        host_installed,
        crate::ext_bridge::client_count(),
    ))
}

/// Opens a browser that the setup just configured.
#[tauri::command]
pub fn launch_browser(launcher: String) -> Result<(), String> {
    crate::ext_policy::launch(&launcher)
}

/// Opens the detected browser straight on its extensions page so the user can
/// finish a "Load unpacked" install.
#[tauri::command]
pub fn open_extension_page(launcher: String) -> Result<(), String> {
    crate::ext_policy::open_extension_page(&launcher)
}

#[cfg(test)]
mod capture_tests;
#[cfg(test)]
mod checksum_tests;
#[cfg(test)]
mod download_tests;
#[cfg(all(test, target_os = "linux"))]
mod process_tree_tests;
#[cfg(test)]
mod restart_tests;
#[cfg(test)]
mod salvage_tests;
#[cfg(test)]
mod scheduler_tests;
