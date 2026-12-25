use std::collections::{HashSet, VecDeque};
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use tauri::{AppHandle, State};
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

const MAX_URLS_PER_BATCH: usize = 200;

fn emit_queue(app: &AppHandle) {
    crate::emit::emit_main_empty(app, "queue-changed");
}

fn emit_history(app: &AppHandle) {
    crate::emit::emit_main_empty(app, "history-changed");
}

/// After a video finishes, grab one frame from the file in the background when
/// no thumbnail came with the metadata, or schedule the local conversion of a
/// remote HTTPS preview that was not converted yet. The JPEG is kept under the
/// app data thumbnails folder and its path is stored on the queue row and its
/// history entry, then the UI is told to refresh.
fn schedule_thumbnail_enrichment(app: &AppHandle, state: &AppState, id: i64, file_path: &str) {
    let path = PathBuf::from(file_path);
    if !ytdlp::is_video_path(&path) || !path.is_file() {
        return;
    }
    let Ok(Some(row)) = state.db.get_queue_row(id) else {
        return;
    };
    let remote = row.thumbnail_url.trim().to_string();
    if !remote.is_empty() {
        if thumbnails::needs_conversion(&remote) {
            let proxy = if row.proxy.trim().is_empty() {
                state
                    .db
                    .get_settings()
                    .map(|settings| settings.proxy)
                    .unwrap_or_default()
            } else {
                row.proxy.clone()
            };
            thumbnails::schedule_queue(app, &state.db, &state.app_data_dir, &proxy, id, &remote);
        }
        return;
    }
    let app_data_dir = state.app_data_dir.clone();
    let db = state.db.clone();
    let app = app.clone();
    let _ = thread::Builder::new()
        .name(format!("zylra-thumb-{id}"))
        .spawn(move || {
            let Some(thumb_path) = ytdlp::extract_video_thumbnail(&app_data_dir, &path, id) else {
                return;
            };
            let thumb_path_string = thumb_path.to_string_lossy();
            match db.set_completed_thumbnail(id, thumb_path_string.as_ref()) {
                Ok(count) if count > 0 => {
                    emit_queue(&app);
                    emit_history(&app);
                }
                // The queue row (and its history row) disappeared while the
                // frame was extracted: do not leave the preview orphaned.
                _ => {
                    let _ = std::fs::remove_file(&thumb_path);
                }
            }
        });
}

/// Queues local conversion for every queue row that still stores a remote
/// HTTPS preview, bounded by the shared two-worker thumbnail scheduler.
fn schedule_queue_thumbnails<'a>(
    app: &AppHandle,
    state: &AppState,
    items: impl Iterator<Item = (i64, &'a str)>,
) {
    let candidates: Vec<(i64, &str)> = items
        .filter(|(_, url)| thumbnails::needs_conversion(url))
        .collect();
    if candidates.is_empty() {
        return;
    }
    let proxy = state
        .db
        .get_settings()
        .map(|settings| settings.proxy)
        .unwrap_or_default();
    for (id, url) in candidates {
        thumbnails::schedule_queue(app, &state.db, &state.app_data_dir, &proxy, id, url);
    }
}

fn rate_limit_bps(raw: &str) -> u64 {
    let compact: String = raw.chars().filter(|ch| !ch.is_whitespace()).collect();
    if compact.is_empty() {
        return 0;
    }
    let upper = compact.to_ascii_uppercase();
    let (number, unit) = if upper
        .chars()
        .last()
        .is_some_and(|ch| ch.is_ascii_alphabetic())
    {
        upper.split_at(upper.len() - 1)
    } else {
        (upper.as_str(), "")
    };
    let Ok(value) = number.parse::<f64>() else {
        return 0;
    };
    if !value.is_finite() || value <= 0.0 {
        return 0;
    }
    let multiplier: f64 = match unit {
        "K" => 1_000.0,
        "M" => 1_000_000.0,
        "G" => 1_000_000_000.0,
        "T" => 1_000_000_000_000.0,
        _ => 1.0,
    };
    (value * multiplier) as u64
}

fn effective_rate(settings: &Settings) -> u64 {
    if settings.turtle_mode {
        rate_limit_bps(&settings.turtle_rate_limit)
    } else {
        rate_limit_bps(&settings.rate_limit)
    }
}

fn normalize_settings(settings: Settings) -> Result<Settings, String> {
    normalize_settings_inner(settings).map_err(crate::errors::tag)
}

fn normalize_settings_inner(settings: Settings) -> Result<Settings, String> {
    let download_dir = validate::validate_download_dir(&settings.download_dir)?
        .to_string_lossy()
        .into_owned();
    let language = validate::normalize_language(&settings.language)?;
    let preset = validate::validate_preset(&settings.preset)?;
    let template_style = validate::validate_template_style(&settings.template_style)?;
    // Keep the custom template around so switching styles back to Custom does
    // not lose it. The active style is resolved for each queued download.
    let template = if template_style == "custom" {
        validate::sanitize_template(&settings.template)?
    } else if settings.template.trim().is_empty() {
        "%(title)s [%(id)s].%(ext)s".to_string()
    } else {
        validate::sanitize_template(&settings.template)
            .unwrap_or_else(|_| "%(title)s [%(id)s].%(ext)s".to_string())
    };
    let concurrent_fragments =
        validate::validate_concurrent_fragments(settings.concurrent_fragments)?;
    let (sponsorblock_mode, sponsorblock_categories) = validate::validate_sponsorblock(
        settings.sponsorblock_enabled,
        &settings.sponsorblock_mode,
        &settings.sponsorblock_categories,
    )?;
    let proxy = validate::validate_proxy(&settings.proxy)?;
    let rate_limit = validate::validate_rate_limit(&settings.rate_limit)?;
    let (video_codec, video_container) =
        validate::validate_video_preferences(&settings.video_codec, &settings.video_container)?;
    let theme = validate::validate_theme(&settings.theme)?;
    let accent = validate::validate_accent(&settings.accent)?;
    let density = validate::validate_density(&settings.density)?;
    let max_concurrent_downloads =
        validate::validate_max_concurrent(settings.max_concurrent_downloads)?;
    let idm_connections = validate::validate_connections(settings.idm_connections)?;
    let turtle_rate_limit = validate::validate_rate_limit(&settings.turtle_rate_limit)?;
    let archive_default_format =
        validate::validate_archive_format(&settings.archive_default_format)?;
    let archive_default_mode = validate::validate_archive_mode(&settings.archive_default_mode)?;
    let archive_default_level = validate::validate_archive_level(&settings.archive_default_level)?;
    let archive_name_template = validate::sanitize_archive_name(&settings.archive_name_template)?;
    let archive_split_size = validate::validate_split_size(&settings.archive_split_size)?;
    let site_profiles = normalize_site_profiles(&settings.site_profiles)?;
    Ok(Settings {
        download_dir,
        language,
        preset,
        template,
        concurrent_fragments,
        sponsorblock_enabled: settings.sponsorblock_enabled,
        sponsorblock_mode,
        sponsorblock_categories,
        proxy,
        rate_limit,
        theme,
        accent,
        density,
        max_concurrent_downloads,
        idm_connections,
        smart_categories: settings.smart_categories,
        turtle_mode: settings.turtle_mode,
        turtle_rate_limit,
        minimize_to_tray: settings.minimize_to_tray,
        run_in_background: settings.run_in_background,
        notify_on_complete: settings.notify_on_complete,
        auto_check_app_updates: settings.auto_check_app_updates,
        auto_install_tools: settings.auto_install_tools,
        auto_update_tools: settings.auto_update_tools,
        archive_default_format,
        archive_default_mode,
        archive_default_level,
        archive_delete_originals: settings.archive_delete_originals,
        archive_name_template,
        archive_split_size,
        archive_verify: settings.archive_verify,
        site_profiles,
        video_codec,
        video_container,
        template_style,
        embed_metadata: settings.embed_metadata,
        embed_thumbnail: settings.embed_thumbnail,
        paste_starts_download: settings.paste_starts_download,
        cookies_from_browser: validate::validate_cookies_from_browser(
            &settings.cookies_from_browser,
        )?,
        clipboard_watch: settings.clipboard_watch,
    })
}

fn normalize_options(options: DownloadOptions) -> Result<NormalizedOptions, String> {
    normalize_options_inner(options).map_err(crate::errors::tag)
}

fn normalize_options_inner(options: DownloadOptions) -> Result<NormalizedOptions, String> {
    let download_dir = validate::validate_download_dir(&options.download_dir)?
        .to_string_lossy()
        .into_owned();
    let preset = validate::validate_preset(&options.preset)?;
    let template_style = validate::validate_template_style(&options.template_style)?;
    let template = match validate::template_for_style(&template_style) {
        Some(style_template) => validate::sanitize_template(style_template)?,
        None => validate::sanitize_template(&options.template)?,
    };
    let concurrent_fragments =
        validate::validate_concurrent_fragments(options.concurrent_fragments)?;
    let (sponsorblock_mode, sponsorblock_categories) = validate::validate_sponsorblock(
        options.sponsorblock_enabled,
        &options.sponsorblock_mode,
        &options.sponsorblock_categories,
    )?;
    let trim_start = options.trim_start.trim().to_string();
    let trim_end = options.trim_end.trim().to_string();
    validate::build_download_section(&trim_start, &trim_end)?;
    let proxy = validate::validate_proxy(&options.proxy)?;
    let rate_limit = validate::validate_rate_limit(&options.rate_limit)?;
    let engine = router::normalize_engine(&options.engine)?;
    let connections = if options.connections == 0 {
        12
    } else {
        validate::validate_connections(options.connections)?
    };
    let subtitle_langs = validate::validate_subtitle_langs(&options.subtitle_langs)?;
    let video_format_id = validate::validate_format_id(&options.video_format_id)?;
    let audio_format_id = validate::validate_audio_format(&options.audio_format_id)?;
    let download_mode = validate::validate_download_mode(&options.download_mode)?;
    let (video_codec, video_container) =
        validate::validate_video_preferences(&options.video_codec, &options.video_container)?;
    let archive = if options.archive.enabled {
        let format = validate::validate_archive_format(&options.archive.format)?;
        ArchiveOptions {
            enabled: true,
            password: if format == "targz" {
                String::new()
            } else {
                validate::validate_archive_password(&options.archive.password)?
            },
            format,
            mode: validate::validate_archive_mode(&options.archive.mode)?,
            level: validate::validate_archive_level(&options.archive.level)?,
            delete_originals: options.archive.delete_originals,
            name_template: validate::sanitize_archive_name(&options.archive.name_template)?,
            split_size: validate::validate_split_size(&options.archive.split_size)?,
            verify: options.archive.verify,
        }
    } else {
        ArchiveOptions::default()
    };
    let scheduled_at = if options.scheduled_at <= 0 {
        0
    } else {
        let now = db::now_secs();
        options.scheduled_at.clamp(now, now + 60 * 60 * 24 * 365)
    };
    let expected_checksum =
        crate::checksum::parse_expected(&options.expected_checksum, &options.checksum_algorithm)?;
    Ok(NormalizedOptions {
        download_dir,
        preset,
        template,
        concurrent_fragments,
        sponsorblock_enabled: options.sponsorblock_enabled,
        sponsorblock_mode,
        sponsorblock_categories,
        trim_start,
        trim_end,
        proxy,
        rate_limit,
        engine,
        allow_playlist: options.allow_playlist,
        download_subtitles: options.download_subtitles,
        subtitle_langs,
        connections,
        video_format_id,
        audio_format_id,
        archive,
        scheduled_at,
        download_mode,
        video_codec,
        video_container,
        embed_metadata: options.embed_metadata,
        embed_thumbnail: options.embed_thumbnail,
        expected_checksum,
    })
}

/// Site profiles are stored as JSON so the schema stays small. They are
/// validated for shape here; individual values are normalized when applied.
fn normalize_site_profiles(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok("[]".to_string());
    }
    let value: serde_json::Value = serde_json::from_str(trimmed)
        .map_err(|_| "site profiles must be valid JSON".to_string())?;
    let array = value
        .as_array()
        .ok_or_else(|| "site profiles must be a JSON list".to_string())?;
    if array.len() > 200 {
        return Err("too many site profiles (limit 200)".to_string());
    }
    serde_json::to_string(&value).map_err(|error| format!("cannot store site profiles: {error}"))
}

fn new_batch_id() -> String {
    crate::util::new_batch_id()
}

#[allow(clippy::too_many_arguments)]
fn build_queue_item(
    normalized: &NormalizedOptions,
    url: String,
    title: String,
    extractor: String,
    video_id: String,
    engine: &str,
    category: String,
    batch_id: &str,
    group_id: &str,
    playlist_title: String,
    archive_json: &str,
) -> NewQueueItem {
    NewQueueItem {
        url,
        title,
        extractor,
        video_id,
        preset: normalized.preset.clone(),
        template: normalized.template.clone(),
        download_dir: normalized.download_dir.clone(),
        concurrent_fragments: normalized.concurrent_fragments,
        sponsorblock_enabled: normalized.sponsorblock_enabled,
        sponsorblock_mode: normalized.sponsorblock_mode.clone(),
        sponsorblock_categories: normalized.sponsorblock_categories.clone(),
        trim_start: normalized.trim_start.clone(),
        trim_end: normalized.trim_end.clone(),
        proxy: normalized.proxy.clone(),
        rate_limit: normalized.rate_limit.clone(),
        engine: engine.to_string(),
        thumbnail_url: String::new(),
        connections: normalized.connections,
        allow_playlist: normalized.allow_playlist,
        download_subtitles: normalized.download_subtitles,
        subtitle_langs: normalized.subtitle_langs.clone(),
        category,
        video_format_id: normalized.video_format_id.clone(),
        audio_format_id: normalized.audio_format_id.clone(),
        batch_id: batch_id.to_string(),
        group_id: group_id.to_string(),
        playlist_title,
        archive_json: archive_json.to_string(),
        not_before: normalized.scheduled_at,
        download_mode: normalized.download_mode.clone(),
        video_codec: normalized.video_codec.clone(),
        video_container: normalized.video_container.clone(),
        embed_metadata: normalized.embed_metadata,
        embed_thumbnail: normalized.embed_thumbnail,
        expected_sha256: normalized
            .expected_checksum
            .as_ref()
            .map(|checksum| checksum.digest.clone())
            .unwrap_or_default(),
    }
}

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

/// Inserts URLs immediately and probes metadata in the background so adding a
/// batch never blocks the UI.
/// Applies the first matching site profile to a set of normalized options.
/// Matching is a host suffix check (`youtube.com` also matches `m.youtube.com`)
/// so the same profile covers subdomains.
fn apply_site_profile(
    settings: &Settings,
    base: &NormalizedOptions,
    url: &str,
) -> NormalizedOptions {
    let Some(host) = url::Url::parse(url)
        .ok()
        .and_then(|parsed| parsed.host_str().map(str::to_ascii_lowercase))
    else {
        return base.clone();
    };
    let Ok(profiles) = serde_json::from_str::<Vec<serde_json::Value>>(&settings.site_profiles)
    else {
        return base.clone();
    };
    let matched = profiles.into_iter().find(|profile| {
        let Some(raw_host) = profile.get("host").and_then(|value| value.as_str()) else {
            return false;
        };
        let candidate = raw_host.trim().to_ascii_lowercase();
        let candidate = candidate.trim_start_matches("www.");
        if candidate.is_empty() {
            return false;
        }
        host == candidate || host.ends_with(&format!(".{candidate}"))
    });
    let Some(profile) = matched else {
        return base.clone();
    };

    let mut next = base.clone();
    if let Some(preset) = profile.get("preset").and_then(|value| value.as_str()) {
        if let Ok(preset) = validate::validate_preset(preset) {
            next.preset = preset;
        }
    }
    if let Some(engine) = profile.get("engine").and_then(|value| value.as_str()) {
        if matches!(engine, "auto" | "idm" | "ytdlp") {
            next.engine = engine.to_string();
        }
    }
    if let Some(connections) = profile.get("connections").and_then(|value| value.as_u64()) {
        next.connections = (connections as u32).clamp(1, 16);
    }
    if let Some(dir) = profile.get("downloadDir").and_then(|value| value.as_str()) {
        if !dir.trim().is_empty() {
            next.download_dir = dir.to_string();
        }
    }
    if profile
        .get("compress")
        .and_then(|value| value.as_bool())
        .unwrap_or(false)
    {
        // The composer wins: an explicit packaging setup is never overridden.
        if !next.archive.enabled {
            next.archive = ArchiveOptions {
                enabled: true,
                format: profile
                    .get("format")
                    .and_then(|value| value.as_str())
                    .and_then(|value| validate::validate_archive_format(value).ok())
                    .unwrap_or_else(|| "zip".to_string()),
                level: profile
                    .get("level")
                    .and_then(|value| value.as_str())
                    .and_then(|value| validate::validate_archive_level(value).ok())
                    .unwrap_or_else(|| "fast".to_string()),
                delete_originals: profile
                    .get("deleteOriginals")
                    .and_then(|value| value.as_bool())
                    .unwrap_or(false),
                password: String::new(),
                ..next.archive.clone()
            };
        }
    }
    next
}

fn archive_json_for(options: &NormalizedOptions) -> String {
    if options.archive.enabled {
        serde_json::to_string(&crate::models::PersistedArchiveOptions::from(
            &options.archive,
        ))
        .unwrap_or_default()
    } else {
        String::new()
    }
}

/// Contexts are memory-only and keyed either by queue id (active/paused jobs)
/// or by normalized URL (registered before the queue row exists).
fn lookup_request_context(state: &AppState, id: i64, url: &str) -> Option<RequestContext> {
    if let Ok(contexts) = state.request_contexts.lock() {
        if let Some(context) = contexts.get(&id) {
            return Some(context.clone());
        }
    }
    let pending = state
        .pending_contexts
        .lock()
        .ok()
        .and_then(|mut pending| pending.remove(url));
    if let Some(context) = pending {
        if let Ok(mut contexts) = state.request_contexts.lock() {
            contexts.insert(id, context.clone());
        }
        return Some(context);
    }
    None
}

/// Moves a still-pending context to `id` after insertion, or cleans up when
/// the engine already claimed it. Never holds both locks at once.
fn claim_pending_context(state: &AppState, id: i64, url: &str) {
    let pending = state
        .pending_contexts
        .lock()
        .ok()
        .and_then(|mut pending| pending.remove(url));
    if let Some(context) = pending {
        if let Ok(mut contexts) = state.request_contexts.lock() {
            contexts.entry(id).or_insert(context);
        }
    }
}

fn clear_request_context(state: &AppState, id: i64) {
    if let Ok(mut contexts) = state.request_contexts.lock() {
        contexts.remove(&id);
    }
}

/// Shared DownloadOptions baseline for extension requests and browser capture.
pub(crate) fn download_options_from_settings(settings: &Settings) -> DownloadOptions {
    DownloadOptions {
        download_dir: settings.download_dir.clone(),
        preset: "best".to_string(),
        template: settings.template.clone(),
        concurrent_fragments: settings.concurrent_fragments,
        sponsorblock_enabled: settings.sponsorblock_enabled,
        sponsorblock_mode: settings.sponsorblock_mode.clone(),
        sponsorblock_categories: settings.sponsorblock_categories.clone(),
        trim_start: String::new(),
        trim_end: String::new(),
        proxy: String::new(),
        rate_limit: String::new(),
        engine: "auto".to_string(),
        allow_playlist: false,
        download_subtitles: false,
        subtitle_langs: String::new(),
        connections: settings.idm_connections,
        video_format_id: String::new(),
        audio_format_id: String::new(),
        archive: Default::default(),
        scheduled_at: 0,
        download_mode: "auto".to_string(),
        video_codec: settings.video_codec.clone(),
        video_container: settings.video_container.clone(),
        template_style: settings.template_style.clone(),
        embed_metadata: settings.embed_metadata,
        embed_thumbnail: settings.embed_thumbnail,
        expected_checksum: String::new(),
        checksum_algorithm: "auto".to_string(),
    }
}

pub(crate) fn add_urls(
    app: &AppHandle,
    state: &AppState,
    urls: Vec<String>,
    options: DownloadOptions,
) -> Result<AddSummary, String> {
    add_urls_with_context(app, state, urls, options, None, None)
}

/// Adds URLs while registering a browser-captured context for `context_url`
/// before any queue row can be inserted (and before the scheduler can wake).
pub(crate) fn add_urls_with_context(
    app: &AppHandle,
    state: &AppState,
    urls: Vec<String>,
    options: DownloadOptions,
    context_url: Option<String>,
    context: Option<RequestContext>,
) -> Result<AddSummary, String> {
    if let (Some(url), Some(context)) = (context_url.as_deref(), context) {
        if let Ok(parsed) = validate::validate_url(url) {
            if let Ok(mut pending) = state.pending_contexts.lock() {
                pending.insert(parsed.to_string(), context);
            }
        }
    }
    let summary = add_urls_inner(app, state, urls, options).map_err(crate::errors::tag)?;
    if let Some(url) = context_url {
        let normalized = validate::validate_url(&url)
            .map(|parsed| parsed.to_string())
            .unwrap_or(url);
        let added_id = summary
            .results
            .iter()
            .find(|result| result.url == normalized)
            .and_then(|result| result.id);
        match added_id {
            Some(id) => claim_pending_context(state, id, &normalized),
            None => {
                if let Ok(mut pending) = state.pending_contexts.lock() {
                    pending.remove(&normalized);
                }
            }
        }
    }
    Ok(summary)
}

pub(crate) struct CaptureOutcome {
    pub captured: bool,
    pub reason: Option<&'static str>,
    pub job_id: Option<i64>,
    pub duplicate: bool,
    pub file_name: Option<String>,
    pub size_bytes: Option<u64>,
    pub message: Option<String>,
}

impl CaptureOutcome {
    fn rejected(reason: &'static str, message: impl Into<String>) -> Self {
        Self {
            captured: false,
            reason: Some(reason),
            job_id: None,
            duplicate: false,
            file_name: None,
            size_bytes: None,
            message: Some(message.into()),
        }
    }
}

/// Pure probe rejection policy shared with `capture_download`.
pub(crate) fn capture_probe_rejection(
    probe: &idm_engine::ProbeResult,
    min_size_bytes: u64,
) -> Option<&'static str> {
    if idm_engine::is_html_content_type(&probe.content_type) {
        return Some("html");
    }
    if min_size_bytes > 0
        && probe
            .content_length
            .is_some_and(|size| size < min_size_bytes)
    {
        return Some("too_small");
    }
    None
}

pub(crate) fn capture_probe_error_reason(message: &str) -> &'static str {
    let lower = message.to_ascii_lowercase();
    if lower.contains("http status 401") || lower.contains("http status 403") {
        "auth"
    } else {
        "unavailable"
    }
}

/// Probes a browser download with captured request context and queues it only
/// when it is a real, sufficiently large, non-HTML file. Never caches the probe
/// globally and never logs context values.
pub(crate) async fn capture_download(
    app: &AppHandle,
    state: &AppState,
    url: String,
    context: RequestContext,
    filename: String,
    min_size_bytes: u64,
) -> CaptureOutcome {
    let parsed = match validate::validate_url(&url) {
        Ok(parsed) => parsed,
        Err(message) => return CaptureOutcome::rejected("invalid", message),
    };
    let url_text = parsed.to_string();
    if let Ok(Some(_)) = state.db.find_duplicate_url(&url_text) {
        return CaptureOutcome {
            captured: true,
            reason: None,
            job_id: None,
            duplicate: true,
            file_name: None,
            size_bytes: None,
            message: None,
        };
    }
    let settings = match state.db.get_settings() {
        Ok(settings) => settings,
        Err(message) => return CaptureOutcome::rejected("unavailable", message),
    };
    let proxy = if settings.proxy.trim().is_empty() {
        None
    } else {
        Some(settings.proxy.as_str())
    };
    let client = match idm_engine::build_context_client(proxy, &context, settings.idm_connections) {
        Ok(client) => client,
        Err(message) => return CaptureOutcome::rejected("unavailable", message),
    };
    let probe = match idm_engine::probe_direct_url(&client, &url_text).await {
        Ok(probe) => probe,
        Err(message) => {
            return CaptureOutcome::rejected(capture_probe_error_reason(&message), message)
        }
    };
    if let Some(reason) = capture_probe_rejection(&probe, min_size_bytes) {
        let message = match reason {
            "html" => "the server returned an HTML page instead of a file".to_string(),
            "too_small" => {
                format!("file is smaller than the minimum capture size ({min_size_bytes} bytes)")
            }
            _ => String::new(),
        };
        return CaptureOutcome::rejected(reason, message);
    }

    let options = download_options_from_settings(&settings);
    let add_app = app.clone();
    let add_state = state.clone();
    let add_url = url_text.clone();
    let context_url = url_text.clone();
    let summary = tauri::async_runtime::spawn_blocking(move || {
        add_urls_with_context(
            &add_app,
            &add_state,
            vec![add_url],
            options,
            Some(context_url),
            Some(context),
        )
    })
    .await;
    let summary = match summary {
        Ok(Ok(summary)) => summary,
        Ok(Err(message)) => return CaptureOutcome::rejected("unavailable", message),
        Err(error) => {
            return CaptureOutcome::rejected("unavailable", format!("add task failed: {error}"))
        }
    };
    let Some(result) = summary.results.into_iter().next() else {
        return CaptureOutcome::rejected("unavailable", "no result for url".to_string());
    };
    let file_name = if probe.file_name.trim().is_empty() {
        Some(filename.clone())
    } else {
        Some(probe.file_name.clone())
    };
    match result.status.as_str() {
        "added" => {
            if let Some(id) = result.id.filter(|id| *id > 0) {
                let title = filename.trim();
                if !title.is_empty() {
                    let _ = state.db.update_metadata(id, "", "", title);
                }
            }
            CaptureOutcome {
                captured: true,
                reason: None,
                job_id: result.id,
                duplicate: false,
                file_name,
                size_bytes: probe.content_length,
                message: None,
            }
        }
        "duplicate" => CaptureOutcome {
            captured: true,
            reason: None,
            job_id: None,
            duplicate: true,
            file_name,
            size_bytes: probe.content_length,
            message: None,
        },
        _ => {
            let reason = if result.code == "url.invalid" {
                "invalid"
            } else {
                "unavailable"
            };
            CaptureOutcome::rejected(reason, result.message)
        }
    }
}

fn options_target_audio(options: &NormalizedOptions) -> bool {
    options.download_mode == "audio"
        || (options.download_mode != "mute"
            && (options.video_format_id == "audio_only"
                || matches!(
                    options.audio_format_id.as_str(),
                    "mp3" | "m4a" | "opus" | "flac" | "wav"
                )
                || (options.video_format_id.is_empty()
                    && matches!(options.preset.as_str(), "audio_mp3" | "audio_flac"))))
}

fn add_urls_inner(
    app: &AppHandle,
    state: &AppState,
    urls: Vec<String>,
    options: DownloadOptions,
) -> Result<AddSummary, String> {
    let normalized = normalize_options(options)?;
    let settings = state.db.get_settings().ok();

    let mut summary = AddSummary {
        added: 0,
        duplicates: 0,
        invalid: 0,
        results: Vec::new(),
    };

    let batch_id = new_batch_id();
    let mut sequence: u32 = 0;
    let mut expanded_count: usize = 0;

    for raw in urls {
        let candidate = raw.trim();
        if candidate.is_empty() {
            continue;
        }
        let expanded = match crate::batch::expand_url_pattern(candidate) {
            Ok(urls) => urls,
            Err(error) => {
                let (code, detail) = crate::errors::classify(&error);
                summary.invalid += 1;
                summary.results.push(AddResult {
                    url: candidate.to_string(),
                    status: "invalid".to_string(),
                    message: detail,
                    id: None,
                    code,
                });
                continue;
            }
        };
        for candidate_url in expanded {
            if expanded_count >= MAX_URLS_PER_BATCH {
                summary.invalid += 1;
                summary.results.push(AddResult {
                    url: candidate_url,
                    status: "invalid".to_string(),
                    message: "too many URLs in one batch".to_string(),
                    id: None,
                    code: "url.too_many".to_string(),
                });
                continue;
            }
            expanded_count += 1;
            let url = match validate::validate_url(&candidate_url) {
                Ok(url) => url,
                Err(reason) => {
                    let (code, detail) = crate::errors::classify(&reason);
                    summary.invalid += 1;
                    summary.results.push(AddResult {
                        url: candidate_url,
                        status: "invalid".to_string(),
                        message: detail,
                        id: None,
                        code,
                    });
                    continue;
                }
            };
            let url_text = url.to_string();
            if let Some(existing_title) = state.db.find_duplicate_url(&url_text)? {
                summary.duplicates += 1;
                let message = if existing_title.trim().is_empty() {
                    "duplicate download".to_string()
                } else {
                    format!("duplicate of: {existing_title}")
                };
                summary.results.push(AddResult {
                    url: url_text,
                    status: "duplicate".to_string(),
                    message,
                    id: None,
                    code: "queue.duplicate".to_string(),
                });
                continue;
            }

            let options = match settings.as_ref() {
                Some(settings) => apply_site_profile(settings, &normalized, &url_text),
                None => normalized.clone(),
            };
            let archive_json = archive_json_for(&options);
            let engine = if options.download_mode != "auto" {
                // Audio extraction and muting are yt-dlp post-processing features,
                // so they always run through yt-dlp, even for direct media files
                // or when the caller asked for the raw IDM path.
                "ytdlp".to_string()
            } else {
                router::resolve_engine(&options.engine, &url_text)
            };
            sequence += 1;
            let group_id = if normalized.archive.enabled && normalized.archive.mode == "link" {
                format!("{}.{}", batch_id, sequence)
            } else {
                batch_id.clone()
            };

            // Playlist enumeration is a network round-trip (or several). Insert a
            // placeholder immediately and expand it in the background so adding a
            // batch never delays the first download.
            if engine == "ytdlp" && normalized.allow_playlist {
                let category = if options_target_audio(&options) {
                    "Audio".to_string()
                } else {
                    router::category_for(&url_text, "")
                };
                let item = build_queue_item(
                    &options,
                    url_text.clone(),
                    String::new(),
                    String::new(),
                    db::PLAYLIST_PENDING_ID.to_string(),
                    &engine,
                    category,
                    &batch_id,
                    &group_id,
                    String::new(),
                    &archive_json,
                );
                match state.db.insert_queue(&item) {
                    Ok(id) => {
                        if let Err(error) = state.db.mark_expanding(id) {
                            let _ = state.db.delete_queue(id);
                            return Err(error);
                        }
                        summary.added += 1;
                        summary.results.push(AddResult {
                            url: url_text.clone(),
                            status: "added".to_string(),
                            message: "reading playlist".to_string(),
                            id: Some(id),
                            code: String::new(),
                        });
                        spawn_playlist_expansion(app.clone(), state.clone(), id, url_text);
                    }
                    Err(error) if error.contains("UNIQUE constraint failed") => {
                        summary.duplicates += 1;
                        summary.results.push(AddResult {
                            url: url_text,
                            status: "duplicate".to_string(),
                            message: "already in the queue".to_string(),
                            id: None,
                            code: "queue.duplicate".to_string(),
                        });
                    }
                    Err(error) => {
                        let (code, detail) = crate::errors::classify(&error);
                        summary.invalid += 1;
                        summary.results.push(AddResult {
                            url: url_text,
                            status: "invalid".to_string(),
                            message: detail,
                            id: None,
                            code,
                        });
                    }
                }
                continue;
            }

            let title = if engine == "idm" {
                idm_engine::filename_from_url(&url_text)
            } else {
                String::new()
            };
            let category = if options_target_audio(&options) {
                "Audio".to_string()
            } else {
                router::category_for(&url_text, "")
            };
            let item = build_queue_item(
                &options,
                url_text.clone(),
                title,
                String::new(),
                String::new(),
                &engine,
                category,
                &batch_id,
                &group_id,
                String::new(),
                &archive_json,
            );

            match state.db.insert_queue(&item) {
                Ok(id) => {
                    summary.added += 1;
                    summary.results.push(AddResult {
                        url: url_text.clone(),
                        status: "added".to_string(),
                        message: String::new(),
                        id: Some(id),
                        code: String::new(),
                    });
                }
                Err(error) if error.contains("UNIQUE constraint failed") => {
                    // The (extractor, video_id) identity already exists in the queue.
                    summary.duplicates += 1;
                    summary.results.push(AddResult {
                        url: url_text,
                        status: "duplicate".to_string(),
                        message: "already in the queue".to_string(),
                        id: None,
                        code: "queue.duplicate".to_string(),
                    });
                }
                Err(error) => {
                    let (code, detail) = crate::errors::classify(&error);
                    summary.invalid += 1;
                    summary.results.push(AddResult {
                        url: url_text,
                        status: "invalid".to_string(),
                        message: detail,
                        id: None,
                        code,
                    });
                }
            }
        }
    }

    if summary.added > 0 {
        emit_queue(app);
        state.scheduler.notify_one();
    }
    Ok(summary)
}

/// Builds a queue item from an existing row, reusing every normalized option.
fn requeue_from_row(
    row: &crate::models::QueueRow,
    url: String,
    title: String,
    extractor: String,
    video_id: String,
    playlist_title: String,
) -> NewQueueItem {
    NewQueueItem {
        url: url.clone(),
        title,
        extractor,
        video_id,
        preset: row.preset.clone(),
        template: row.template.clone(),
        download_dir: row.download_dir.clone(),
        concurrent_fragments: row.concurrent_fragments,
        sponsorblock_enabled: row.sponsorblock_enabled,
        sponsorblock_mode: row.sponsorblock_mode.clone(),
        sponsorblock_categories: row.sponsorblock_categories.clone(),
        trim_start: row.trim_start.clone(),
        trim_end: row.trim_end.clone(),
        proxy: row.proxy.clone(),
        rate_limit: row.rate_limit.clone(),
        engine: row.engine.clone(),
        thumbnail_url: String::new(),
        connections: row.connections,
        allow_playlist: row.allow_playlist,
        download_subtitles: row.download_subtitles,
        subtitle_langs: row.subtitle_langs.clone(),
        category: if row.download_mode == "audio"
            || (row.download_mode != "mute"
                && (row.video_format_id == "audio_only"
                    || matches!(
                        row.audio_format_id.as_str(),
                        "mp3" | "m4a" | "opus" | "flac" | "wav"
                    )
                    || (row.video_format_id.is_empty()
                        && matches!(row.preset.as_str(), "audio_mp3" | "audio_flac"))))
        {
            "Audio".to_string()
        } else {
            router::category_for(&url, "")
        },
        video_format_id: row.video_format_id.clone(),
        audio_format_id: row.audio_format_id.clone(),
        batch_id: row.batch_id.clone(),
        group_id: row.group_id.clone(),
        playlist_title,
        archive_json: row.archive_json.clone(),
        not_before: row.not_before,
        download_mode: row.download_mode.clone(),
        video_codec: row.video_codec.clone(),
        video_container: row.video_container.clone(),
        embed_metadata: row.embed_metadata,
        embed_thumbnail: row.embed_thumbnail,
        expected_sha256: row.expected_sha256.clone(),
    }
}

fn spawn_playlist_expansion(app: AppHandle, state: AppState, id: i64, url: String) {
    // Only one expansion may run for a placeholder. A quick pause/resume can
    // queue the same row again while the previous probe is still in flight.
    {
        let Ok(mut active) = state.playlist_expansions.lock() else {
            return;
        };
        if !active.insert(id) {
            return;
        }
    }
    tauri::async_runtime::spawn(async move {
        loop {
            expand_playlist(&app, &state, id, url.clone()).await;
            // A pause/resume can re-arm the placeholder while this probe is
            // running. Finish that request before releasing the guard so the
            // row can never be left in `expanding` with no task behind it.
            let rearmed = state
                .db
                .get_queue_row(id)
                .ok()
                .flatten()
                .is_some_and(|row| {
                    row.status == "expanding" && row.video_id == db::PLAYLIST_PENDING_ID
                });
            if !rearmed {
                break;
            }
        }
        if let Ok(mut active) = state.playlist_expansions.lock() {
            active.remove(&id);
        }
        emit_queue(&app);
        state.scheduler.notify_one();
    });
}

async fn expand_playlist(app: &AppHandle, state: &AppState, id: i64, url: String) {
    let app_data_dir = state.app_data_dir.clone();
    let probe_url = url.clone();
    let (playlist_title, entries) = tauri::async_runtime::spawn_blocking(move || {
        ytdlp::resolve_ytdlp(&app_data_dir)
            .map(|binary| ytdlp::probe_playlist_with_title(&binary, &probe_url))
            .unwrap_or_default()
    })
    .await
    .unwrap_or_default();

    let row = match state.db.get_queue_row(id) {
        Ok(Some(row)) => row,
        _ => return,
    };
    // A pause leaves the placeholder paused with its marker intact so the
    // scheduler re-runs expansion on resume instead of downloading the whole
    // playlist in one yt-dlp process.
    if row.status != "expanding" || row.video_id != db::PLAYLIST_PENDING_ID {
        return;
    }

    if entries.len() > 1 {
        let total_entries = entries.len();
        let mut inserted = 0_usize;
        let mut duplicates = 0_usize;
        let mut last_error: Option<String> = None;
        for entry in entries {
            let entry_url = entry.url.clone();
            if state
                .db
                .find_duplicate_url(&entry_url)
                .ok()
                .flatten()
                .is_some()
            {
                duplicates += 1;
                continue;
            }
            let item = requeue_from_row(
                &row,
                entry.url,
                entry.title,
                entry.extractor,
                entry.video_id,
                playlist_title.clone(),
            );
            match state.db.insert_queue(&item) {
                Ok(_) => inserted += 1,
                Err(error) if error.contains("UNIQUE constraint failed") => duplicates += 1,
                Err(error) => last_error = Some(error),
            }
        }
        if inserted > 0 {
            let _ = state.db.delete_queue(id);
            if let Err(error) = crate::archive::on_playlist_expanded(app, state, &row, inserted) {
                crate::logging::error(&format!(
                    "archive expansion update failed for queue item {id}: {error}"
                ));
            }
        } else if let Some(error) = last_error {
            let _ = state
                .db
                .mark_error(id, &format!("could not add playlist items: {error}"));
        } else {
            // Every entry is already queued or in history. Remove the
            // placeholder instead of leaving it queued, which would make
            // yt-dlp download the entire playlist again with --yes-playlist.
            let _ = state.db.delete_queue(id);
            if duplicates == total_entries {
                crate::emit::emit_main(
                    app,
                    "playlist-duplicates",
                    serde_json::json!({ "count": duplicates }),
                );
            }
        }
    } else {
        // Single videos (or a failed enumeration) continue as one ordinary row.
        // Clear the marker first so the scheduler never loops back into
        // expansion for this item.
        if let Err(error) = state.db.clear_playlist_pending(id) {
            let _ = state
                .db
                .mark_error(id, &format!("cannot prepare playlist item: {error}"));
            return;
        }
        let _ = state.db.mark_queued(id);
    }
}

#[tauri::command]
pub async fn add_downloads(
    app: AppHandle,
    state: State<'_, AppState>,
    urls: Vec<String>,
    options: DownloadOptions,
) -> Result<AddSummary, String> {
    let state = state.inner().clone();
    let result =
        tauri::async_runtime::spawn_blocking(move || add_urls(&app, &state, urls, options))
            .await
            .map_err(|error| format!("add task failed: {error}"))?;
    result
}

#[tauri::command]
pub async fn handle_deep_link(
    app: AppHandle,
    state: State<'_, AppState>,
    link: String,
    options: DownloadOptions,
) -> Result<AddSummary, String> {
    let urls = validate::parse_zylra_link(&link)?;
    let state = state.inner().clone();
    let result =
        tauri::async_runtime::spawn_blocking(move || add_urls(&app, &state, urls, options))
            .await
            .map_err(|error| format!("deep link task failed: {error}"))?;
    result
}

/// Sends SIGTERM to the child's process group, waits briefly for the leader to
/// exit, then SIGKILLs the whole group so grandchildren (yt-dlp's ffmpeg) die
/// too even when the leader already exited.
#[cfg(unix)]
fn terminate_process_tree(child: &mut std::process::Child) {
    let pid = child.id() as i32;
    if pid > 0 {
        // The child was spawned as its own process group leader.
        unsafe {
            libc::kill(-pid, libc::SIGTERM);
        }
    }
    // Give yt-dlp/ffmpeg a moment to flush partial files before the hard kill,
    // instead of SIGKILL-ing immediately.
    let deadline = Instant::now() + Duration::from_millis(800);
    let mut exited = false;
    while Instant::now() < deadline {
        match child.try_wait() {
            Ok(Some(_)) => {
                exited = true;
                break;
            }
            Ok(None) => thread::sleep(Duration::from_millis(50)),
            Err(_) => break,
        }
    }
    if pid > 0 {
        unsafe {
            libc::kill(-pid, libc::SIGKILL);
        }
    }
    if !exited {
        let _ = child.kill();
    }
    let _ = child.wait();
}

/// Windows has no process groups for console-less children; taskkill /T walks
/// the process tree, with child.kill() as fallback.
#[cfg(windows)]
fn terminate_process_tree(child: &mut std::process::Child) {
    use std::os::windows::process::CommandExt;
    let pid = child.id();
    let killed = std::process::Command::new("taskkill")
        .args(["/PID", &pid.to_string(), "/T", "/F"])
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .creation_flags(0x0800_0000)
        .status()
        .map(|status| status.success())
        .unwrap_or(false);
    if !killed {
        let _ = child.kill();
    }
    let _ = child.wait();
}

fn kill_child(state: &AppState, id: i64) {
    let handle = state
        .children
        .lock()
        .ok()
        .and_then(|children| children.get(&id).cloned());
    if let Some(handle) = handle {
        if let Ok(mut child) = handle.lock() {
            terminate_process_tree(&mut child);
        }
    }
}

/// Terminates every tracked child process. Called on application exit so no
/// yt-dlp/ffmpeg process survives the window closing.
pub fn kill_all_children(state: &AppState) {
    let ids: Vec<i64> = state
        .children
        .lock()
        .map(|children| children.keys().copied().collect())
        .unwrap_or_default();
    for id in ids {
        kill_child(state, id);
    }
}

fn cancel_idm(state: &AppState, id: i64) {
    let flag = state
        .idm_cancels
        .lock()
        .ok()
        .and_then(|cancels| cancels.get(&id).cloned());
    if let Some(flag) = flag {
        flag.store(true, Ordering::Relaxed);
    }
}

#[tauri::command]
pub fn pause_download(app: AppHandle, state: State<'_, AppState>, id: i64) -> Result<(), String> {
    pause_download_internal(&app, &state, id)
}

/// Shared by the Tauri command and the loopback RPC bridge.
pub(crate) fn pause_download_internal(
    app: &AppHandle,
    state: &AppState,
    id: i64,
) -> Result<(), String> {
    let id = validate::validate_id(id)?;
    let row = state
        .db
        .get_queue_row(id)?
        .ok_or_else(|| "download not found".to_string())?;
    match row.status.as_str() {
        status if db::pausable(status) => {
            // Mark paused before signaling the worker. Both the yt-dlp and IDM
            // workers re-check the stored status before they start writing, so
            // a pause that lands while the process is still starting cannot be
            // lost and leave an orphan download running in the background.
            state.db.mark_paused(id)?;
            cancel_idm(state, id);
            kill_child(state, id);
            emit_queue(app);
            Ok(())
        }
        "paused" => Ok(()),
        _ => Err("only queued or active downloads can be paused".to_string()),
    }
}

#[tauri::command]
pub fn resume_download(app: AppHandle, state: State<'_, AppState>, id: i64) -> Result<(), String> {
    resume_download_internal(&app, &state, id)
}

/// Shared by the Tauri command and the loopback RPC bridge.
pub(crate) fn resume_download_internal(
    app: &AppHandle,
    state: &AppState,
    id: i64,
) -> Result<(), String> {
    let id = validate::validate_id(id)?;
    let row = state
        .db
        .get_queue_row(id)?
        .ok_or_else(|| "download not found".to_string())?;
    if db::resume_target(&row.status) == Some("queued") {
        state.db.mark_queued(id)?;
        state.scheduler.notify_one();
        emit_queue(app);
        Ok(())
    } else if row.status == "queued" || row.status == "downloading" {
        Ok(())
    } else {
        Err("this download cannot be resumed".to_string())
    }
}

#[tauri::command]
pub fn retry_download(app: AppHandle, state: State<'_, AppState>, id: i64) -> Result<(), String> {
    retry_download_internal(&app, &state, id)
}

/// Shared by the Tauri command and the loopback RPC bridge.
pub(crate) fn retry_download_internal(
    app: &AppHandle,
    state: &AppState,
    id: i64,
) -> Result<(), String> {
    let id = validate::validate_id(id)?;
    let row = state
        .db
        .get_queue_row(id)?
        .ok_or_else(|| "download not found".to_string())?;
    if row.status == "error" || row.status == "canceled" {
        state.db.mark_retry(id)?;
        state.scheduler.notify_one();
        emit_queue(app);
        Ok(())
    } else {
        Err("only failed or canceled downloads can be retried".to_string())
    }
}

/// Restarts an interrupted download from zero: stops any worker, deletes the
/// partial files left on disk, resets the queue row and wakes the scheduler.
/// Unlike retry, this also applies to paused items and discards every byte the
/// previous attempt wrote, so a server-rejected range cannot repeat.
#[tauri::command]
pub fn restart_download(app: AppHandle, state: State<'_, AppState>, id: i64) -> Result<(), String> {
    let id = validate::validate_id(id)?;
    let row = state
        .db
        .get_queue_row(id)?
        .ok_or_else(|| "download not found".to_string())?;
    if !restartable_status(&row.status) {
        return Err(
            "only failed, canceled or paused downloads can be restarted from zero".to_string(),
        );
    }
    cancel_idm(&state, id);
    kill_child(&state, id);
    if !row.file_path.trim().is_empty() {
        cleanup_partial_files(Path::new(&row.file_path));
    }
    idm_engine::forget_probe(&row.url);
    state.db.mark_retry(id)?;
    state.scheduler.notify_one();
    emit_queue(&app);
    Ok(())
}

fn cleanup_partial_files(dest: &Path) {
    if dest.as_os_str().is_empty() {
        return;
    }
    let _ = std::fs::remove_file(idm_engine::single_part_path(dest));
    let _ = std::fs::remove_file(idm_engine::segment_store_path(dest));
    for index in 0..64_u32 {
        let _ = std::fs::remove_file(idm_engine::segmented_part_path(dest, index));
    }
}

fn restartable_status(status: &str) -> bool {
    matches!(status, "error" | "canceled" | "paused")
}

#[tauri::command]
pub fn remove_download(app: AppHandle, state: State<'_, AppState>, id: i64) -> Result<(), String> {
    remove_download_internal(&app, &state, id)
}

/// Shared by the Tauri command and the browser-extension bridge.
pub(crate) fn remove_download_internal(
    app: &AppHandle,
    state: &AppState,
    id: i64,
) -> Result<(), String> {
    let id = validate::validate_id(id)?;
    if state.db.queue_has_archive_job(id)? {
        return Err("this download is currently part of an archive job".to_string());
    }
    cancel_idm(state, id);
    kill_child(state, id);
    // Flush and forget any active progress entry before the row disappears so
    // a later batch can never touch a deleted queue id.
    state.progress.finish(&state.db, id);
    if let Ok(Some(row)) = state.db.get_queue_row(id) {
        if !row.file_path.trim().is_empty() {
            cleanup_partial_files(Path::new(&row.file_path));
        }
        crate::player::clear_cached_item(&state.app_data_dir, id);
    }
    state.db.delete_queue(id)?;
    clear_request_context(state, id);
    emit_queue(app);
    Ok(())
}

#[tauri::command]
pub fn clear_finished(app: AppHandle, state: State<'_, AppState>) -> Result<usize, String> {
    let count = state.db.clear_finished()?;
    crate::player::clear_cached_kind(&state.app_data_dir, "queue");
    emit_queue(&app);
    Ok(count)
}

#[tauri::command]
pub fn clear_history(state: State<'_, AppState>) -> Result<usize, String> {
    let removed = state.db.clear_history()?;
    crate::player::clear_cached_kind(&state.app_data_dir, "history");
    Ok(removed)
}

#[tauri::command]
pub fn open_history_file(state: State<'_, AppState>, id: i64) -> Result<(), String> {
    let id = validate::validate_id(id)?;
    let item = state
        .db
        .get_history(id)?
        .ok_or_else(|| "history entry not found".to_string())?;
    if item.file_path.trim().is_empty() || !Path::new(&item.file_path).exists() {
        return Err("the downloaded file no longer exists on disk".to_string());
    }
    crate::system_open::open_with_system_default(Path::new(&item.file_path))
}

#[tauri::command]
pub fn reveal_history_item(
    app: AppHandle,
    state: State<'_, AppState>,
    id: i64,
) -> Result<(), String> {
    let id = validate::validate_id(id)?;
    let item = state
        .db
        .get_history(id)?
        .ok_or_else(|| "history entry not found".to_string())?;
    if item.file_path.trim().is_empty() || !Path::new(&item.file_path).exists() {
        return Err("the downloaded file no longer exists on disk".to_string());
    }
    app.opener()
        .reveal_item_in_dir(&item.file_path)
        .map_err(|error| format!("cannot reveal item: {error}"))
}

/// Deletes one history record only; the downloaded file on disk is left intact.
#[tauri::command]
pub fn delete_history_entry(
    _app: AppHandle,
    state: State<'_, AppState>,
    id: i64,
) -> Result<bool, String> {
    let id = validate::validate_id(id)?;
    let removed = state.db.delete_history(id)?;
    if removed {
        crate::player::clear_cached_item(&state.app_data_dir, id);
    }
    Ok(removed)
}

pub fn pause_all_internal(app: &AppHandle, state: &AppState) -> Result<usize, String> {
    let items = state.db.list_queue()?;
    let mut paused = 0;
    for item in items {
        if db::pausable(&item.status) {
            state.db.mark_paused(item.id)?;
            cancel_idm(state, item.id);
            kill_child(state, item.id);
            paused += 1;
        }
    }
    emit_queue(app);
    Ok(paused)
}

#[tauri::command]
pub fn pause_all(app: AppHandle, state: State<'_, AppState>) -> Result<usize, String> {
    pause_all_internal(&app, &state)
}

pub fn resume_all_internal(app: &AppHandle, state: &AppState) -> Result<usize, String> {
    let items = state.db.list_queue()?;
    let mut resumed = 0;
    for item in items {
        // "Resume all" only brings paused transfers back. Failed and canceled
        // rows stay visible as errors until the user retries them explicitly,
        // so a bulk resume never silently restarts a known-bad download.
        if item.status == "paused" {
            state.db.mark_queued(item.id)?;
            resumed += 1;
        }
    }
    state.scheduler.notify_one();
    emit_queue(app);
    Ok(resumed)
}

#[tauri::command]
pub fn resume_all(app: AppHandle, state: State<'_, AppState>) -> Result<usize, String> {
    resume_all_internal(&app, &state)
}

#[tauri::command]
pub async fn toggle_turtle_mode(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<bool, String> {
    let state = state.inner().clone();
    let mut settings = state.db.get_settings()?;
    settings.turtle_mode = !settings.turtle_mode;
    state.turtle.store(settings.turtle_mode, Ordering::Relaxed);
    state
        .rate
        .store(effective_rate(&settings), Ordering::Relaxed);
    state.db.save_settings(&settings)?;
    crate::emit::emit_main_empty(&app, "settings-changed");
    Ok(settings.turtle_mode)
}

#[tauri::command]
pub async fn pick_download_folder(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<Option<String>, String> {
    let picked = app.dialog().file().blocking_pick_folder();
    let Some(path) = picked else {
        return Ok(None);
    };
    let path = path
        .into_path()
        .map_err(|error| format!("cannot resolve chosen folder: {error}"))?;
    let canonical = validate::validate_download_dir(&path.to_string_lossy())?;
    let value = canonical.to_string_lossy().into_owned();
    state.db.update_download_dir(&value)?;
    Ok(Some(value))
}

#[tauri::command]
pub fn open_downloaded_file(state: State<'_, AppState>, id: i64) -> Result<(), String> {
    let id = validate::validate_id(id)?;
    let row = state
        .db
        .get_queue_row(id)?
        .ok_or_else(|| "download not found".to_string())?;
    if row.file_path.trim().is_empty() || !Path::new(&row.file_path).exists() {
        return Err("the downloaded file does not exist on disk".to_string());
    }
    crate::system_open::open_with_system_default(Path::new(&row.file_path))
}

#[tauri::command]
pub fn reveal_in_folder(app: AppHandle, state: State<'_, AppState>, id: i64) -> Result<(), String> {
    reveal_in_folder_internal(&app, &state, id)
}

pub(crate) fn reveal_in_folder_internal(
    app: &AppHandle,
    state: &AppState,
    id: i64,
) -> Result<(), String> {
    let id = validate::validate_id(id)?;
    let row = state
        .db
        .get_queue_row(id)?
        .ok_or_else(|| "download not found".to_string())?;
    let target = if !row.file_path.trim().is_empty() {
        row.file_path
    } else {
        row.download_dir
    };
    if !Path::new(&target).exists() {
        return Err("the download location does not exist on disk".to_string());
    }
    app.opener()
        .reveal_item_in_dir(&target)
        .map_err(|error| format!("cannot reveal item: {error}"))
}

/// Stores alternate source URLs for a download. Mirrors are tried, in order,
/// when the primary link stops working; they must serve the same file to reuse
/// partial data.
#[tauri::command]
pub fn set_download_mirrors(
    app: AppHandle,
    state: State<'_, AppState>,
    id: i64,
    mirrors: Vec<String>,
) -> Result<Vec<String>, String> {
    let id = validate::validate_id(id)?;
    let row = state
        .db
        .get_queue_row(id)?
        .ok_or_else(|| crate::errors::raise("download.not_found", "download not found"))?;
    let cleaned = normalize_mirrors(&row.url, mirrors)?;
    let json = serde_json::to_string(&cleaned)
        .map_err(|error| format!("cannot encode mirror links: {error}"))?;
    state.db.set_queue_mirrors(id, &json)?;
    emit_queue(&app);
    Ok(cleaned)
}

/// Replaces an expired or revoked download URL while keeping checkpointed
/// segments. The new URL must probe to the same size and validator as the
/// saved file when progress exists; otherwise the row is left untouched.
#[tauri::command]
pub async fn replace_download_url(
    app: AppHandle,
    state: State<'_, AppState>,
    id: i64,
    url: String,
) -> Result<(), String> {
    let id = validate::validate_id(id)?;
    let row = state
        .db
        .get_queue_row(id)?
        .ok_or_else(|| crate::errors::raise("download.not_found", "download not found"))?;
    if !matches!(
        row.status.as_str(),
        "error" | "paused" | "canceled" | "queued" | "scheduled"
    ) {
        return Err(crate::errors::raise(
            "download.link_not_replaceable",
            "only queued, paused, canceled or failed downloads can change their link",
        ));
    }
    let parsed = validate::validate_url(&url).map_err(crate::errors::tag)?;
    let new_url = parsed.to_string();
    let settings = state.db.get_settings()?;
    let proxy = settings.proxy.trim();
    let client =
        idm_engine::build_client_with_proxy(if proxy.is_empty() { None } else { Some(proxy) })?;
    let probe = idm_engine::probe_direct_url(&client, &new_url)
        .await
        .map_err(crate::errors::tag)?;
    let resume = state.db.load_segments(id)?;
    let progressed = resume.iter().any(|segment| segment.downloaded > 0);
    if progressed
        && !mirror_probe_compatible(row.total_bytes, &row.etag, &row.last_modified, &probe)
    {
        return Err(crate::errors::raise(
            "download.link_mismatch",
            "the new link does not serve the same file; existing progress was kept",
        ));
    }
    idm_engine::remember_probe(&probe);
    state.db.replace_queue_link(
        id,
        &new_url,
        &probe.final_url,
        &probe.etag,
        &probe.last_modified,
        probe.content_length.unwrap_or(row.total_bytes),
        row.connections,
    )?;
    emit_queue(&app);
    state.scheduler.notify_one();
    Ok(())
}

#[tauri::command]
pub async fn probe_url_preview(
    state: State<'_, AppState>,
    url: String,
) -> Result<UrlPreview, String> {
    probe_preview(state.inner(), url).await
}

pub(crate) async fn probe_preview(state: &AppState, url: String) -> Result<UrlPreview, String> {
    let parsed = validate::validate_url(&url)?;
    let url = parsed.to_string();
    let engine = router::resolve_engine("auto", &url);
    if engine == "idm" {
        let settings = state.db.get_settings()?;
        let proxy = settings.proxy;
        // Use the same pooled download client class as the transfer so the
        // drained one-byte probe connection stays warm for the opener.
        let client = idm_engine::build_download_client(
            if proxy.trim().is_empty() {
                None
            } else {
                Some(proxy.as_str())
            },
            settings.idm_connections.clamp(1, 16),
        )?;
        match idm_engine::probe_direct_url(&client, &url).await {
            Ok(probe) => {
                idm_engine::remember_probe(&probe);
                return Ok(UrlPreview {
                    kind: "file".to_string(),
                    url,
                    engine,
                    title: probe.file_name.clone(),
                    extractor: String::new(),
                    thumbnail_url: String::new(),
                    file_name: probe.file_name,
                    content_type: probe.content_type,
                    duration: String::new(),
                    size_bytes: probe.content_length.unwrap_or(0),
                    accepts_ranges: probe.accepts_ranges,
                    requires_https: probe.requires_https,
                    formats: Vec::new(),
                });
            }
            Err(_) => {
                let file_name = idm_engine::filename_from_url(&url);
                return Ok(UrlPreview {
                    kind: "file".to_string(),
                    url: url.clone(),
                    engine,
                    title: file_name.clone(),
                    extractor: String::new(),
                    thumbnail_url: String::new(),
                    file_name,
                    content_type: String::new(),
                    duration: String::new(),
                    size_bytes: 0,
                    accepts_ranges: false,
                    requires_https: url.starts_with("https"),
                    formats: Vec::new(),
                });
            }
        }
    }

    let app_data_dir = state.app_data_dir.clone();
    let probe_url = url.clone();
    let probed = tauri::async_runtime::spawn_blocking(move || {
        let binary = ytdlp::resolve_ytdlp(&app_data_dir)
            .or_else(|| update::ensure_ytdlp(&app_data_dir).ok())?;
        ytdlp::probe_url_with_formats(&binary, &app_data_dir, &probe_url)
    })
    .await
    .ok()
    .flatten();

    match probed {
        Some((metadata, formats)) => Ok(UrlPreview {
            kind: "media".to_string(),
            url: url.clone(),
            engine,
            title: metadata.title,
            extractor: metadata.extractor,
            thumbnail_url: metadata.thumbnail,
            file_name: String::new(),
            content_type: String::new(),
            duration: metadata.duration,
            size_bytes: 0,
            accepts_ranges: false,
            requires_https: url.starts_with("https"),
            formats,
        }),
        None => Ok(UrlPreview {
            kind: "media".to_string(),
            url: url.clone(),
            engine,
            title: String::new(),
            extractor: String::new(),
            thumbnail_url: String::new(),
            file_name: String::new(),
            content_type: String::new(),
            duration: String::new(),
            size_bytes: 0,
            accepts_ranges: false,
            requires_https: url.starts_with("https"),
            formats: Vec::new(),
        }),
    }
}

#[tauri::command]
pub async fn ensure_missing_tools(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<ToolsBootstrapReport, String> {
    let app_data_dir = state.app_data_dir.clone();
    let report =
        tauri::async_runtime::spawn_blocking(move || update::ensure_missing_tools(&app_data_dir))
            .await
            .map_err(|error| format!("tool installation task failed: {error}"))?;
    crate::emit::emit_main(&app, "tools-updated", &report);
    Ok(report)
}

#[tauri::command]
pub async fn update_all_tools(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<ToolsBootstrapReport, String> {
    let app_data_dir = state.app_data_dir.clone();
    let report =
        tauri::async_runtime::spawn_blocking(move || update::update_all_tools(&app_data_dir))
            .await
            .map_err(|error| format!("tool update task failed: {error}"))?;
    crate::emit::emit_main(&app, "tools-updated", &report);
    Ok(report)
}

#[tauri::command]
pub async fn prepare_media_playback(
    app: AppHandle,
    state: State<'_, AppState>,
    kind: String,
    id: i64,
) -> Result<MediaStreamInfo, String> {
    let id = validate::validate_id(id)?;
    if kind != "queue" && kind != "history" {
        return Err("unknown media source".to_string());
    }
    let Some((title, raw_path, thumbnail)) = state.db.get_playable_item(&kind, id)? else {
        return Err("media item not found".to_string());
    };
    let source = PathBuf::from(&raw_path);
    if !source.is_file() {
        return Err("downloaded file is missing on disk".to_string());
    }
    if !crate::player::is_playable_extension(&source) {
        return Err("this file format is not playable as audio or video".to_string());
    }
    let bridge_port = state.bridge_port.load(std::sync::atomic::Ordering::Relaxed);
    if bridge_port == 0 {
        return Err("media server is not ready yet".to_string());
    }
    let key = format!("{kind}:{id}");
    let cancel = Arc::new(AtomicBool::new(false));
    if let Ok(mut cancels) = state.media_prep_cancels.lock() {
        if let Some(previous) = cancels.insert(key.clone(), cancel.clone()) {
            previous.store(true, Ordering::Relaxed);
        }
    }
    let app_data_dir = state.app_data_dir.clone();
    let kind_clone = kind.clone();
    let source_clone = source.clone();
    let cancel_flag = cancel.clone();
    let player_children = state.player_children.clone();
    let progress_app = app.clone();
    let progress_kind = kind.clone();
    let mut last_percent: Option<u8> = None;
    let prepared = tauri::async_runtime::spawn_blocking(move || {
        crate::player::prepare_remux_if_needed(
            &app_data_dir,
            &kind_clone,
            id,
            &source_clone,
            Some(cancel_flag.as_ref()),
            Some(&player_children),
            move |percent| {
                if last_percent == percent {
                    return;
                }
                last_percent = percent;
                crate::emit::emit_main(
                    &progress_app,
                    "player-remux-progress",
                    serde_json::json!({
                        "kind": progress_kind,
                        "id": id,
                        "percent": percent,
                    }),
                );
            },
        )
    })
    .await;
    if let Ok(mut cancels) = state.media_prep_cancels.lock() {
        if let Some(current) = cancels.get(&key) {
            if Arc::ptr_eq(current, &cancel) {
                cancels.remove(&key);
            }
        }
    }
    let (served_path, transcoded) =
        prepared.map_err(|error| format!("playback preparation failed: {error}"))?;

    let (mime, is_audio) = crate::player::mime_for_path(&served_path);
    let subtitles = if is_audio {
        Vec::new()
    } else {
        crate::player::discover_subtitles(&source)
    };
    let token = state.bridge_token.as_str();
    let encoded_token: String = url::form_urlencoded::byte_serialize(token.as_bytes()).collect();
    let remux_flag = if transcoded { "&remux=1" } else { "" };
    let url = format!(
        "http://127.0.0.1:{bridge_port}/media?kind={kind}&id={id}&token={encoded_token}{remux_flag}"
    );
    Ok(MediaStreamInfo {
        url,
        mime: mime.to_string(),
        title,
        is_audio,
        transcoded,
        file_path: raw_path,
        thumbnail,
        subtitles,
    })
}

#[tauri::command]
pub fn cancel_media_preparation(
    state: State<'_, AppState>,
    kind: String,
    id: i64,
) -> Result<(), String> {
    let _ = validate::validate_id(id)?;
    if kind != "queue" && kind != "history" {
        return Err("unknown media source".to_string());
    }
    let key = format!("{kind}:{id}");
    if let Ok(cancels) = state.media_prep_cancels.lock() {
        if let Some(flag) = cancels.get(&key) {
            flag.store(true, Ordering::Relaxed);
        }
    }
    Ok(())
}

#[tauri::command]
pub fn clear_playback_cache(state: State<'_, AppState>) -> Result<u64, String> {
    Ok(crate::player::clear_cache(&state.app_data_dir))
}

#[tauri::command]
pub async fn check_ytdlp_update(state: State<'_, AppState>) -> Result<UpdateCheck, String> {
    let app_data_dir = state.app_data_dir.clone();
    tauri::async_runtime::spawn_blocking(move || update::check_update(&app_data_dir))
        .await
        .map_err(|error| format!("update check task failed: {error}"))?
}

#[tauri::command]
pub async fn update_ytdlp(state: State<'_, AppState>) -> Result<UpdateResult, String> {
    let app_data_dir = state.app_data_dir.clone();
    tauri::async_runtime::spawn_blocking(move || update::update(&app_data_dir))
        .await
        .map_err(|error| format!("update task failed: {error}"))?
}

#[tauri::command]
pub async fn check_app_update(app: AppHandle) -> Result<AppUpdateInfo, String> {
    app_updater::check(&app).await
}

#[tauri::command]
pub async fn install_app_update(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<AppUpdateInstallResult, String> {
    app_updater::install(&app, &state.app_data_dir).await
}

fn notify_complete(app: &AppHandle, state: &AppState, title: &str) {
    let Ok(settings) = state.db.get_settings() else {
        return;
    };
    if !settings.notify_on_complete {
        return;
    }
    let text = crate::native_text::for_language(&settings.language);
    let body = if title.trim().is_empty() {
        text.download_complete
    } else {
        title.to_string()
    };
    let _ = app
        .notification()
        .builder()
        .title("Zylra")
        .body(body)
        .show();
}

/// Maximum number of yt-dlp jobs that may run at once. A yt-dlp process can
/// spawn its own ffmpeg children and uses more memory than an IDM transfer, so
/// it gets its own cap inside the total concurrency limit.
const YTDLP_MAX_CONCURRENT: usize = 2;

/// Picks queued rows that fit both the total and the yt-dlp concurrency
/// budgets. IDM rows are still admitted while yt-dlp slots are full.
fn select_startable(
    queued: &[(i64, String)],
    running_total: usize,
    running_ytdlp: usize,
    max_total: usize,
    max_ytdlp: usize,
) -> Vec<i64> {
    let mut picked = Vec::new();
    let mut total = running_total;
    let mut ytdlp = running_ytdlp;
    for (id, engine) in queued {
        if total >= max_total {
            break;
        }
        if engine == "ytdlp" {
            if ytdlp >= max_ytdlp {
                continue;
            }
            ytdlp += 1;
        }
        total += 1;
        picked.push(*id);
    }
    picked
}

pub fn start_scheduler(app: AppHandle, state: AppState) {
    tauri::async_runtime::spawn(async move {
        loop {
            // Wake immediately when work is queued; otherwise poll slowly as a
            // safety net so idle CPU stays at zero.
            tokio::select! {
                _ = tokio::time::sleep(Duration::from_secs(3)) => {}
                _ = state.scheduler.notified() => {}
            }
            let settings = match state.db.get_settings() {
                Ok(settings) => settings,
                Err(_) => continue,
            };
            let max = validate::validate_max_concurrent(settings.max_concurrent_downloads)
                .unwrap_or(3) as usize;
            let running_snapshot: HashSet<i64> = state
                .running
                .lock()
                .map(|running| running.clone())
                .unwrap_or_default();
            if running_snapshot.len() >= max {
                continue;
            }
            let running_ytdlp = running_snapshot
                .iter()
                .filter(|id| {
                    state
                        .db
                        .get_queue_row(**id)
                        .ok()
                        .flatten()
                        .is_some_and(|row| router::resolve_engine(&row.engine, &row.url) == "ytdlp")
                })
                .count();
            let queued = match state.db.list_queued_ids() {
                Ok(queued) => queued,
                Err(_) => continue,
            };
            let candidates: Vec<(i64, String)> = queued
                .iter()
                .map(|id| {
                    let engine = state
                        .db
                        .get_queue_row(*id)
                        .ok()
                        .flatten()
                        .map(|row| router::resolve_engine(&row.engine, &row.url))
                        .unwrap_or_else(|| "idm".to_string());
                    (*id, engine)
                })
                .collect();
            let planned: HashSet<i64> = select_startable(
                &candidates,
                running_snapshot.len(),
                running_ytdlp,
                max,
                YTDLP_MAX_CONCURRENT,
            )
            .into_iter()
            .collect();
            for id in queued {
                if running_snapshot.contains(&id) {
                    continue;
                }
                let Some(row) = state.db.get_queue_row(id).ok().flatten() else {
                    continue;
                };
                if row.video_id == db::PLAYLIST_PENDING_ID {
                    // A placeholder restored from a previous run or resumed
                    // after a pause must expand again; sending it to yt-dlp
                    // would download the whole playlist as a single item.
                    if state.db.mark_expanding(id).is_ok() {
                        emit_queue(&app);
                        spawn_playlist_expansion(app.clone(), state.clone(), id, row.url);
                    }
                    continue;
                }
                if !planned.contains(&id) {
                    continue;
                }
                if state.db.mark_downloading(id).is_err() {
                    continue;
                }
                if let Ok(mut running) = state.running.lock() {
                    running.insert(id);
                }
                let app = app.clone();
                let state = state.clone();
                emit_queue(&app);
                tauri::async_runtime::spawn(async move {
                    let result = run_download_task(&app, &state, id).await;
                    // Pause, completion and failure paths flush and forget the
                    // item themselves; this covers early task errors as well.
                    state.progress.finish(&state.db, id);
                    if let Err(error) = result {
                        if let Ok(Some(row)) = state.db.get_queue_row(id) {
                            if row.status == "queued" || row.status == "downloading" {
                                let _ = state.db.mark_error(id, &error);
                            }
                        }
                    }
                    // Keep captured context while paused (for resume) or
                    // re-queued (retries); drop it for every terminal status.
                    let final_status = state
                        .db
                        .get_queue_row(id)
                        .ok()
                        .flatten()
                        .map(|row| row.status);
                    if !matches!(final_status.as_deref(), Some("paused") | Some("queued")) {
                        clear_request_context(&state, id);
                    }
                    // Archiving starts only once the whole batch settled; the
                    // check is a no-op for items that are not packaging.
                    crate::archive::on_download_finished(&app, &state, id);
                    // Clear the cancel flag before releasing the running slot;
                    // releasing it first would let the scheduler start a
                    // resumed job whose fresh cancel flag we then delete.
                    if let Ok(mut cancels) = state.idm_cancels.lock() {
                        cancels.remove(&id);
                    }
                    if let Ok(mut running) = state.running.lock() {
                        running.remove(&id);
                    }
                    emit_queue(&app);
                    state.scheduler.notify_one();
                });
            }
        }
    });
}

async fn run_download_task(app: &AppHandle, state: &AppState, id: i64) -> Result<(), String> {
    let row = state
        .db
        .get_queue_row(id)?
        .ok_or_else(|| "download not found".to_string())?;
    if row.status != "downloading" {
        return Ok(());
    }
    let engine = router::resolve_engine(&row.engine, &row.url);
    state.db.set_engine_info(
        id,
        &db::EngineInfo {
            engine: &engine,
            etag: &row.etag,
            last_modified: &row.last_modified,
            source_url: &row.source_url,
            total_bytes: row.total_bytes,
            connections: row.connections,
        },
    )?;

    if engine == "idm" {
        run_idm(app, state, id, row).await
    } else {
        let app = app.clone();
        let state = state.clone();
        tauri::async_runtime::spawn_blocking(move || run_ytdlp(&app, &state, id))
            .await
            .map_err(|error| format!("download task failed: {error}"))?
    }
}

/// Checks that the target volume can hold `needed` more bytes before a
/// destination name is reserved or a transfer starts. `fs2::available_space`
/// reports the volume, not this process, so concurrent downloads on the same
/// disk all see the same headroom.
fn ensure_free_space(dir: &Path, needed: u64) -> Result<(), String> {
    if needed == 0 {
        return Ok(());
    }
    match fs2::available_space(dir) {
        Ok(available) if available < needed => Err(crate::errors::raise(
            "disk.full",
            format!(
                "not enough free space: need {needed} bytes but only {available} bytes are available"
            ),
        )),
        _ => Ok(()),
    }
}

/// Bytes still to fetch for a transfer with a persisted segment plan. Bytes
/// already checkpointed are on disk and do not need to be reserved again.
fn remaining_bytes(total: u64, resume: &[crate::models::SegmentRecord]) -> u64 {
    let durable = resume
        .iter()
        .map(|segment| segment.downloaded)
        .fold(0u64, u64::saturating_add);
    total.saturating_sub(durable)
}

/// Claims a destination name atomically. The final path is never created here;
/// instead the engine's temporary file for the chosen mode is created with
/// `create_new`, so two rows downloading `setup.exe` at once cannot share
/// `.part` / `.part.seg` bytes, and every queue row's reserved path is checked.
fn allocate_destination(
    db: &db::Db,
    queue_id: i64,
    dir: &Path,
    file_name: &str,
    segmented: bool,
) -> Result<PathBuf, String> {
    let path = Path::new(file_name);
    let stem = path
        .file_stem()
        .map(|value| value.to_string_lossy().into_owned())
        .unwrap_or_else(|| "download".to_string());
    let extension = path
        .extension()
        .map(|value| value.to_string_lossy().into_owned())
        .unwrap_or_default();
    for counter in 0..1000 {
        let name = if counter == 0 {
            file_name.to_string()
        } else if extension.is_empty() {
            format!("{stem} ({counter})")
        } else {
            format!("{stem} ({counter}).{extension}")
        };
        let candidate = dir.join(&name);
        let single = idm_engine::single_part_path(&candidate);
        let store = idm_engine::segment_store_path(&candidate);
        if candidate.exists() || single.exists() || store.exists() {
            continue;
        }
        if db
            .path_in_use(&candidate.to_string_lossy(), queue_id)?
            .is_some()
        {
            continue;
        }
        let reservation = if segmented { &store } else { &single };
        match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(reservation)
        {
            Ok(_) => return Ok(candidate),
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(error) => {
                return Err(format!(
                    "cannot reserve destination file {}: {error}",
                    candidate.display()
                ))
            }
        }
    }
    Err("cannot find a free destination file name".to_string())
}

/// Rebuilds the stored transfer metadata when a fresh probe fails
/// transiently. The saved validator keeps If-Range working instead of
/// collapsing a segmented resume into a single-stream restart from zero.
fn stored_probe(row: &crate::models::QueueRow) -> idm_engine::ProbeResult {
    let file_name = if !row.file_path.trim().is_empty() {
        Path::new(&row.file_path)
            .file_name()
            .map(|value| value.to_string_lossy().into_owned())
            .unwrap_or_else(|| idm_engine::filename_from_url(&row.url))
    } else {
        idm_engine::filename_from_url(&row.url)
    };
    idm_engine::ProbeResult {
        url: row.url.clone(),
        final_url: if row.source_url.trim().is_empty() {
            row.url.clone()
        } else {
            row.source_url.clone()
        },
        content_length: (row.total_bytes > 0).then_some(row.total_bytes),
        accepts_ranges: row.total_bytes > 0 && row.connections > 1,
        etag: row.etag.clone(),
        last_modified: row.last_modified.clone(),
        content_type: String::new(),
        file_name,
        requires_https: row.url.starts_with("https://"),
    }
}

/// True when authoritative headers prove the remote file changed since the
/// partial data was written: different size, different ETag, different
/// Last-Modified, or a previously present validator that disappeared.
fn probe_invalidates_resume(
    row: &crate::models::QueueRow,
    probe: &idm_engine::ProbeResult,
) -> bool {
    if row.total_bytes > 0
        && probe.content_length.unwrap_or(0) > 0
        && row.total_bytes != probe.content_length.unwrap_or(0)
    {
        return true;
    }
    let saved_etag = row.etag.trim();
    let new_etag = probe.etag.trim();
    let saved_lm = row.last_modified.trim();
    let new_lm = probe.last_modified.trim();
    let saved_has = !saved_etag.is_empty() || !saved_lm.is_empty();
    let new_has = !new_etag.is_empty() || !new_lm.is_empty();
    if saved_has && !new_has {
        return true;
    }
    if !saved_etag.is_empty() && !new_etag.is_empty() {
        return !saved_etag.eq_ignore_ascii_case(new_etag);
    }
    if !saved_lm.is_empty() && !new_lm.is_empty() {
        return !saved_lm.eq_ignore_ascii_case(new_lm);
    }
    false
}

/// Upper bound on stored alternate links per download.
const MAX_MIRRORS: usize = 8;

fn parse_mirror_list(raw: &str) -> Vec<String> {
    serde_json::from_str::<Vec<String>>(raw).unwrap_or_default()
}

/// Validates and deduplicates a mirror list. The primary URL is never kept
/// as its own mirror and only HTTP(S) URLs without embedded credentials pass.
fn normalize_mirrors(primary: &str, raw: Vec<String>) -> Result<Vec<String>, String> {
    let mut cleaned: Vec<String> = Vec::new();
    for candidate in raw {
        let trimmed = candidate.trim();
        if trimmed.is_empty() {
            continue;
        }
        let parsed = validate::validate_url(trimmed).map_err(crate::errors::tag)?;
        let text = parsed.to_string();
        if text == primary.trim() || cleaned.iter().any(|existing| existing == &text) {
            continue;
        }
        if cleaned.len() >= MAX_MIRRORS {
            return Err(crate::errors::raise(
                "url.too_many",
                format!("at most {MAX_MIRRORS} mirror links are allowed"),
            ));
        }
        cleaned.push(text);
    }
    Ok(cleaned)
}

/// Ordered source URLs for an IDM transfer: the URL that last worked, the
/// queue's primary link, then configured mirrors.
fn source_candidates(row: &crate::models::QueueRow) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut push = |raw: &str| {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            return;
        }
        if !out.iter().any(|existing| existing == trimmed) {
            out.push(trimmed.to_string());
        }
    };
    push(&row.source_url);
    push(&row.url);
    for mirror in parse_mirror_list(&row.mirrors) {
        push(&mirror);
    }
    if out.is_empty() {
        out.push(row.url.trim().to_string());
    }
    out
}

/// True when a mirror or replacement probe describes the same file as the
/// saved metadata. Partial bytes are only reused when the size and the saved
/// validator agree: a different strong validator cannot prove it serves the
/// same revision, so the candidate is skipped instead of mixing bytes.
fn mirror_probe_compatible(
    total_bytes: u64,
    etag: &str,
    last_modified: &str,
    probe: &idm_engine::ProbeResult,
) -> bool {
    if total_bytes > 0 {
        match probe.content_length {
            Some(length) if length == total_bytes => {}
            _ => return false,
        }
    }
    let saved_etag = etag.trim();
    let saved_lm = last_modified.trim();
    if !saved_etag.is_empty() {
        return !probe.etag.trim().is_empty() && probe.etag.trim().eq_ignore_ascii_case(saved_etag);
    }
    if !saved_lm.is_empty() {
        return !probe.last_modified.trim().is_empty()
            && probe.last_modified.trim().eq_ignore_ascii_case(saved_lm);
    }
    // No saved validator: a matching size is all that can be checked here;
    // the engine still verifies tail bytes before trusting a resume.
    true
}

/// HTTP statuses that usually mean an expiring or revoked link went stale.
fn is_link_expired_error(message: &str) -> bool {
    let lower = message.to_ascii_lowercase();
    [
        "http status 401",
        "http status 403",
        "http status 404",
        "http status 410",
        "http status 451",
    ]
    .iter()
    .any(|needle| lower.contains(needle))
}

async fn run_idm(
    app: &AppHandle,
    state: &AppState,
    id: i64,
    row: crate::models::QueueRow,
) -> Result<(), String> {
    let settings = state.db.get_settings()?;
    let ctx = lookup_request_context(state, id, &row.url);
    let proxy = if settings.proxy.trim().is_empty() {
        None
    } else {
        Some(settings.proxy.as_str())
    };
    let client = match ctx.as_ref() {
        Some(context) => idm_engine::build_context_client(proxy, context, row.connections)
            .map_err(|error| {
                crate::errors::raise(
                    "download.failed",
                    format!("cannot use captured context: {error}"),
                )
            })?,
        None => idm_engine::build_download_client(proxy, row.connections)?,
    };
    // Register the cancel flag before the network probe. A pause or removal
    // that lands while the probe is still in flight must be remembered so the
    // download never starts afterwards for a paused or deleted row.
    let cancel = Arc::new(AtomicBool::new(false));
    if let Ok(mut cancels) = state.idm_cancels.lock() {
        cancels.insert(id, cancel.clone());
    }
    // The preview already asked once; reuse it so the first byte does not wait
    // behind metadata the app already knows. A resumed row asks fresh headers
    // so validator changes are detected, and if the probe fails transiently the
    // last saved ETag/Last-Modified/size are kept instead of being wiped.
    let has_saved =
        !row.etag.trim().is_empty() || !row.last_modified.trim().is_empty() || row.total_bytes > 0;
    let initial_resume = state.db.load_segments(id)?;
    let has_progress = initial_resume.iter().any(|segment| segment.downloaded > 0);
    let candidates = source_candidates(&row);
    let primary = row.url.trim().to_string();

    // Choose the first usable source. The single-source zero-copy path keeps
    // consuming the `Range: bytes=0-` opening response as segment zero. When a
    // saved plan or mirrors exist, metadata probes decide which source matches
    // the saved file so a dead primary link never blocks or corrupts progress.
    let (mut probe, authoritative, mut opening, mut next_candidate) =
        if !has_saved && candidates.len() == 1 {
            // Context jobs never touch the global probe cache.
            let (probe, opening) = if ctx.is_some() {
                match idm_engine::open_probe(&client, &row.url).await {
                    Ok(result) => result,
                    Err(_) => (idm_engine::minimal_probe(&row.url), None),
                }
            } else {
                idm_engine::open_or_start(&client, &row.url).await
            };
            (probe, true, opening, candidates.len())
        } else {
            let mut chosen: Option<(usize, idm_engine::ProbeResult)> = None;
            for (index, candidate) in candidates.iter().enumerate() {
                let mut attempt = 0_u32;
                let probed = loop {
                    match idm_engine::probe_direct_url(&client, candidate).await {
                        Ok(probe) => break Ok(probe),
                        Err(_) if attempt == 0 => {
                            attempt = 1;
                            tokio::time::sleep(Duration::from_millis(250)).await;
                        }
                        Err(error) => break Err(error),
                    }
                };
                let Ok(candidate_probe) = probed else {
                    continue;
                };
                let is_primary = candidate.trim() == primary;
                if !is_primary
                    && has_progress
                    && !mirror_probe_compatible(
                        row.total_bytes,
                        &row.etag,
                        &row.last_modified,
                        &candidate_probe,
                    )
                {
                    continue;
                }
                if ctx.is_none() {
                    idm_engine::remember_probe(&candidate_probe);
                }
                chosen = Some((index, candidate_probe));
                break;
            }
            match chosen {
                Some((index, probe)) => (probe, true, None, index + 1),
                None => {
                    let probe = if has_saved {
                        stored_probe(&row)
                    } else {
                        idm_engine::minimal_probe(&row.url)
                    };
                    (probe, false, None, candidates.len())
                }
            }
        };

    // A captured browser download must never turn a login/HTML page into a
    // saved file. Reject before reserving a destination on disk.
    if ctx.is_some() && idm_engine::is_html_content_type(&probe.content_type) {
        state.db.mark_error(
            id,
            &crate::errors::raise(
                "download.html_page",
                "the server returned an HTML page instead of a file",
            ),
        )?;
        emit_queue(app);
        clear_request_context(state, id);
        return Ok(());
    }

    let still_wanted = !cancel.load(Ordering::Relaxed)
        && state
            .db
            .get_queue_row(id)
            .ok()
            .flatten()
            .is_some_and(|current| current.status == "downloading");
    if !still_wanted {
        if let Ok(mut cancels) = state.idm_cancels.lock() {
            cancels.remove(&id);
        }
        return Ok(());
    }

    let file_name = if row.template.contains("%(") {
        probe.file_name.clone()
    } else {
        validate::sanitize_template(&row.template)?
    };
    let mut dir = PathBuf::from(&row.download_dir);
    if settings.smart_categories && !row.category.trim().is_empty() {
        dir = dir.join(&row.category);
    }
    tokio::fs::create_dir_all(&dir)
        .await
        .map_err(|error| format!("cannot create download category folder: {error}"))?;
    let connections = row.connections.clamp(1, 16);
    let segmented =
        probe.accepts_ranges && probe.content_length.unwrap_or(0) > 0 && connections > 1;

    // A changed validator or size invalidates any partial data from an older
    // revision. When the probe failed transiently, keep the stored metadata so
    // the transfer can still resume with its saved If-Range validator. Decide
    // this before reserving a destination so the free-space check counts only
    // the bytes that are still going to be fetched.
    let mut resume = if has_progress {
        initial_resume
    } else {
        state.db.load_segments(id)?
    };
    let changed = authoritative && probe_invalidates_resume(&row, &probe);
    let expected_total = probe.content_length.unwrap_or(row.total_bytes);
    let needed = if changed {
        expected_total
    } else {
        remaining_bytes(expected_total, &resume)
    };
    ensure_free_space(&dir, needed)?;

    // Reuse the path fixed on the first attempt so a resume lands on the same
    // `.part` files instead of a `name (1).ext` duplicate. A legacy duplicate
    // (two rows carrying the same path) gets a fresh name instead.
    let dest =
        if row.file_path.trim().is_empty() || state.db.path_in_use(&row.file_path, id)?.is_some() {
            allocate_destination(&state.db, id, &dir, &file_name, segmented)?
        } else {
            PathBuf::from(&row.file_path)
        };
    if let Err(error) = state.db.set_file_path(id, &dest.to_string_lossy()) {
        if row.file_path.trim().is_empty() {
            cleanup_partial_files(&dest);
        }
        return Err(error);
    }

    if resume.iter().any(|segment| segment.downloaded > 0) {
        // An opening response always starts at byte zero; resume bytes need
        // their own ranged requests from the persisted offsets.
        opening = None;
    }
    if changed {
        state.db.clear_segments(id)?;
        cleanup_partial_files(&dest);
        resume.clear();
        opening = None;
        if ctx.is_none() {
            idm_engine::forget_probe(&row.url);
        }
    }
    let fresh_metadata = authoritative
        || (row.etag.trim().is_empty()
            && row.last_modified.trim().is_empty()
            && row.total_bytes == 0);
    if fresh_metadata {
        state.db.set_engine_info(
            id,
            &db::EngineInfo {
                engine: "idm",
                etag: &probe.etag,
                last_modified: &probe.last_modified,
                source_url: &probe.final_url,
                total_bytes: probe.content_length.unwrap_or(row.total_bytes),
                connections: row.connections,
            },
        )?;
    }

    let expected = crate::checksum::parse_expected(&row.expected_sha256, "auto")
        .map_err(crate::errors::tag)?;
    let app_for_warning = app.clone();
    let warn: idm_engine::WarnHandle = Arc::new(move |code: &str| {
        crate::emit::emit_main(
            &app_for_warning,
            "download-warning",
            serde_json::json!({ "id": id, "code": code }),
        );
    });

    let outcome: Result<IdmOutcome, String> = loop {
        let request = IdmRequest {
            dest: dest.clone(),
            probe: probe.clone(),
            connections,
            rate: state.rate.clone(),
            proxy: settings.proxy.clone(),
            expected_checksum: expected.clone(),
            resume: resume.clone(),
            cancel: cancel.clone(),
            warn: Some(warn.clone()),
            context: ctx.clone(),
        };

        let hub = state.progress.clone();
        let progress = move |progress: idm_engine::IdmProgress| {
            // Offsets in engine callbacks are durable checkpoints; the hub
            // batches both the UI event and the SQLite upsert.
            hub.record_idm(id, &progress);
        };

        match idm_engine::download_started_with_client(
            request,
            opening.take(),
            Some(client.clone()),
            progress,
        )
        .await
        {
            Ok(outcome) => break Ok(outcome),
            Err(error) => {
                // Persist the last durable checkpoints so a mirror attempt
                // continues from them instead of byte zero.
                state.progress.finish(&state.db, id);
                let paused = state
                    .db
                    .get_queue_row(id)
                    .ok()
                    .flatten()
                    .is_some_and(|current| current.status == "paused");
                if paused || cancel.load(Ordering::Relaxed) || !is_link_expired_error(&error) {
                    break Err(error);
                }
                let mut switched = false;
                let mut last_mismatch: Option<String> = None;
                while next_candidate < candidates.len() && !cancel.load(Ordering::Relaxed) {
                    let candidate = &candidates[next_candidate];
                    next_candidate += 1;
                    if candidate.trim() == probe.url.trim()
                        || candidate.trim() == probe.final_url.trim()
                    {
                        continue;
                    }
                    let next_probe = match idm_engine::probe_direct_url(&client, candidate).await {
                        Ok(probe)
                            if !(ctx.is_some()
                                && idm_engine::is_html_content_type(&probe.content_type)) =>
                        {
                            probe
                        }
                        _ => continue,
                    };
                    let last_segments = state.db.load_segments(id)?;
                    let progressed = last_segments.iter().any(|segment| segment.downloaded > 0);
                    let saved_total = probe.content_length.unwrap_or(row.total_bytes);
                    if progressed
                        && !mirror_probe_compatible(
                            saved_total,
                            &probe.etag,
                            &probe.last_modified,
                            &next_probe,
                        )
                    {
                        last_mismatch = Some(crate::errors::raise(
                            "download.link_mismatch",
                            format!("mirror does not serve the same file: {candidate}"),
                        ));
                        continue;
                    }
                    let total_bytes = next_probe.content_length.unwrap_or(saved_total);
                    state.db.set_engine_info(
                        id,
                        &db::EngineInfo {
                            engine: "idm",
                            etag: &next_probe.etag,
                            last_modified: &next_probe.last_modified,
                            source_url: &next_probe.final_url,
                            total_bytes,
                            connections: row.connections,
                        },
                    )?;
                    if ctx.is_none() {
                        idm_engine::remember_probe(&next_probe);
                    }
                    probe = next_probe;
                    opening = None;
                    resume = last_segments;
                    switched = true;
                    break;
                }
                if switched {
                    continue;
                }
                break Err(last_mismatch.unwrap_or(error));
            }
        }
    };
    let _ = state
        .idm_cancels
        .lock()
        .map(|mut cancels| cancels.remove(&id));

    match outcome {
        Ok(IdmOutcome::Completed {
            path: final_path,
            bytes,
            checksum,
            resumed,
        }) => {
            cleanup_partial_files(&dest);
            state.progress.finish(&state.db, id);
            if let Some(digest) = checksum {
                let _ = state.db.set_verified_sha256(id, &digest);
            }
            let path = final_path.to_string_lossy().into_owned();
            state.db.mark_completed(id, &path)?;
            if let Ok(Some(history_row)) = state.db.get_queue_row(id) {
                let _ = state.db.insert_history(id, &history_row);
                emit_history(app);
                schedule_thumbnail_enrichment(app, state, id, &path);
                notify_complete(app, state, &history_row.title);
            }
            crate::emit::emit_main(
                app,
                "download-completed",
                serde_json::json!({ "id": id, "path": path, "bytes": bytes, "resumed": resumed }),
            );
            emit_queue(app);
            Ok(())
        }
        Ok(IdmOutcome::Paused { segments }) => {
            state.progress.finish(&state.db, id);
            let _ = state.db.update_segments(id, &segments);
            if let Ok(Some(current)) = state.db.get_queue_row(id) {
                if current.status == "downloading" {
                    state.db.mark_paused(id)?;
                }
            }
            emit_queue(app);
            Ok(())
        }
        Err(error) => {
            state.progress.finish(&state.db, id);
            if let Ok(Some(current)) = state.db.get_queue_row(id) {
                if current.status == "paused" {
                    return Ok(());
                }
            }
            state.db.mark_error(id, &error)?;
            emit_queue(app);
            Ok(())
        }
    }
}

/// yt-dlp can exit unhappily after the media itself is complete: thumbnail,
/// subtitle and metadata post-processing all run once the bytes are on disk.
/// Keep the finished file instead of discarding a full download because its
/// cover image could not be fetched.
fn looks_final_media(path: &Path) -> bool {
    let name = path
        .file_name()
        .and_then(|value| value.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    if name.ends_with(".part") || name.ends_with(".ytdl") || name.contains(".temp.") {
        return false;
    }
    let mut parts = name.rsplitn(2, '.');
    let extension = parts.next().unwrap_or("");
    let stem = parts.next().unwrap_or("");
    // Before merging, yt-dlp keeps stream-only files such as
    // "Title [id].f137.mp4"; those are not the finished download.
    let last_chunk = stem.rsplit('.').next().unwrap_or("");
    if last_chunk.len() > 1
        && last_chunk.starts_with('f')
        && last_chunk[1..].chars().all(|ch| ch.is_ascii_digit())
    {
        return false;
    }
    matches!(
        extension,
        "mp4"
            | "m4v"
            | "mkv"
            | "webm"
            | "mov"
            | "avi"
            | "flv"
            | "ts"
            | "mp3"
            | "m4a"
            | "aac"
            | "ogg"
            | "opus"
            | "flac"
            | "wav"
    )
}

fn salvage_completed_file(row: &crate::models::QueueRow, produced_final: bool) -> Option<PathBuf> {
    if !produced_final {
        let finished = row.total_bytes > 0 && row.downloaded_bytes >= row.total_bytes;
        if !finished {
            return None;
        }
    }
    let recorded = row.file_path.trim();
    if recorded.is_empty() {
        return None;
    }
    let path = PathBuf::from(recorded);
    let metadata = std::fs::metadata(&path).ok()?;
    if !metadata.is_file() || metadata.len() == 0 || !looks_final_media(&path) {
        return None;
    }
    Some(path)
}

/// True when the queue row was paused, canceled or removed while a blocking
/// post-processing step was running; such a step must not mark it completed or
/// failed afterwards.
fn queue_stopped_or_missing(state: &AppState, id: i64) -> bool {
    match state.db.get_queue_row(id) {
        Ok(Some(row)) => row.status == "paused" || row.status == "canceled",
        Ok(None) => true,
        Err(_) => false,
    }
}

fn finalize_muted_download(
    state: &AppState,
    row: &crate::models::QueueRow,
    file_path: &str,
) -> Result<(), String> {
    if row.download_mode.trim().eq_ignore_ascii_case("mute") {
        ytdlp::strip_audio_tracked(
            &state.app_data_dir,
            Path::new(file_path),
            Some(&state.children),
            row.id,
        )?;
    }
    Ok(())
}

/// Verifies a finished yt-dlp file when the queue row requested a checksum.
/// Returns the digest on success, `None` when no checksum was requested, or a
/// tagged `checksum.mismatch` error after removing the rejected file.
fn verify_expected_checksum(
    row: &crate::models::QueueRow,
    file_path: &str,
) -> Result<Option<String>, String> {
    let expected = crate::checksum::parse_expected(&row.expected_sha256, "auto")
        .map_err(crate::errors::tag)?;
    let Some(expected) = expected else {
        return Ok(None);
    };
    if file_path.trim().is_empty() {
        return Err(crate::errors::raise(
            "checksum.mismatch",
            "download finished without a file to verify",
        ));
    }
    match crate::checksum::verify_file(Path::new(file_path), &expected) {
        Ok(digest) => Ok(Some(digest)),
        Err(error) => {
            // A retry must fetch the bytes again instead of keeping a file
            // whose content failed verification.
            if crate::errors::parse(&error).is_some_and(|(code, _)| code == "checksum.mismatch") {
                let _ = std::fs::remove_file(file_path);
            }
            Err(crate::errors::tag(error))
        }
    }
}

/// Shared completion path for a yt-dlp job whose media file is on disk: mute
/// post-processing, optional checksum verification, then history/notification.
fn finish_ytdlp_completion(
    app: &AppHandle,
    state: &AppState,
    id: i64,
    row: crate::models::QueueRow,
    file_path: &str,
) -> Result<(), String> {
    if let Err(error) = finalize_muted_download(state, &row, file_path) {
        if queue_stopped_or_missing(state, id) {
            return Ok(());
        }
        state.db.mark_error(id, &error)?;
        emit_queue(app);
        return Ok(());
    }
    if queue_stopped_or_missing(state, id) {
        return Ok(());
    }
    match verify_expected_checksum(&row, file_path) {
        Ok(Some(digest)) => {
            let _ = state.db.set_verified_sha256(id, &digest);
        }
        Ok(None) => {}
        Err(error) => {
            if queue_stopped_or_missing(state, id) {
                return Ok(());
            }
            state.db.mark_error(id, &error)?;
            emit_queue(app);
            return Ok(());
        }
    }
    state.db.mark_completed(id, file_path)?;
    let mut history_row = row;
    history_row.file_path = file_path.to_string();
    let _ = state.db.insert_history(id, &history_row);
    emit_history(app);
    schedule_thumbnail_enrichment(app, state, id, &history_row.file_path);
    notify_complete(app, state, &history_row.title);
    Ok(())
}

fn run_ytdlp(app: &AppHandle, state: &AppState, id: i64) -> Result<(), String> {
    run_ytdlp_with_cache(app, state, id, true)
}

fn run_ytdlp_with_cache(
    app: &AppHandle,
    state: &AppState,
    id: i64,
    use_cache: bool,
) -> Result<(), String> {
    let mut row = state
        .db
        .get_queue_row(id)?
        .ok_or_else(|| "download not found".to_string())?;
    if row.status != "downloading" {
        return Ok(());
    }

    // Apply live settings so turtle mode and a proxy changed after the item was
    // queued still affect the running yt-dlp process.
    let settings = state.db.get_settings()?;
    let ctx = lookup_request_context(state, id, &row.url);
    // RAII temp cookie jar: removed on every exit path, including the retry.
    let cookie_guard = match ctx.as_ref() {
        Some(context) if !context.cookie.trim().is_empty() => {
            match ytdlp::write_temp_cookies(&state.app_data_dir, &row.url, &context.cookie) {
                Ok(guard) => Some(guard),
                Err(error) => {
                    state.db.mark_error(
                        id,
                        &crate::errors::raise(
                            "download.failed",
                            format!("cannot prepare captured cookies: {error}"),
                        ),
                    )?;
                    emit_queue(app);
                    return Ok(());
                }
            }
        }
        _ => None,
    };
    if settings.turtle_mode && !settings.turtle_rate_limit.trim().is_empty() {
        row.rate_limit = settings.turtle_rate_limit.clone();
    }
    if row.proxy.trim().is_empty() {
        row.proxy = settings.proxy.clone();
    }
    let mut base_dir = PathBuf::from(&row.download_dir);
    if settings.smart_categories && !row.category.trim().is_empty() {
        base_dir = base_dir.join(&row.category);
    }
    std::fs::create_dir_all(&base_dir)
        .map_err(|error| format!("cannot create download category folder: {error}"))?;

    let binary = ytdlp::resolve_ytdlp(&state.app_data_dir)
        .or_else(|| update::ensure_ytdlp(&state.app_data_dir).ok())
        .ok_or_else(|| "yt-dlp was not found and automatic installation failed".to_string())?;
    let output_path = validate::build_output_path(&base_dir.to_string_lossy(), &row.template)?;
    let mut args = ytdlp::build_download_args_with_context(
        &row,
        &output_path,
        Some(&state.app_data_dir),
        ctx.as_ref(),
        cookie_guard.as_ref().map(|guard| guard.path()),
        &settings.cookies_from_browser,
    )?;
    // A probe from the last few hours already contains every format URL. Feed
    // it back to yt-dlp so the click does not pay for a second extraction.
    // Captured contexts have their own headers/cookies, so never reuse a cache.
    let cache = if ctx.is_some() {
        None
    } else {
        use_cache
            .then(|| ytdlp::fresh_probe_cache(&state.app_data_dir, &row.url))
            .flatten()
    };
    if let Some(cache) = cache.as_ref() {
        let position = args.len().saturating_sub(2);
        args.insert(position, "--load-info-json".to_string());
        args.insert(position + 1, cache.to_string_lossy().into_owned());
    }

    let mut command = ytdlp::hidden_command(&binary);
    command
        .args(&args)
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped());
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        command.process_group(0);
    }
    let mut child = command
        .spawn()
        .map_err(|error| format!("cannot start yt-dlp: {error}"))?;
    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| "cannot capture yt-dlp stdout".to_string())?;
    let stderr = child
        .stderr
        .take()
        .ok_or_else(|| "cannot capture yt-dlp stderr".to_string())?;
    let child_handle = Arc::new(Mutex::new(child));

    {
        let mut children = state
            .children
            .lock()
            .map_err(|_| "child process lock poisoned".to_string())?;
        children.insert(id, child_handle.clone());
    }
    // Close the race where a pause or removal lands between the initial status
    // check and the child becoming visible to `kill_child`.
    let still_active = state
        .db
        .get_queue_row(id)
        .ok()
        .flatten()
        .is_some_and(|current| current.status == "downloading");
    if !still_active {
        kill_child(state, id);
        if let Ok(mut children) = state.children.lock() {
            children.remove(&id);
        }
        return Ok(());
    }

    let db = state.db.clone();
    let hub_for_stdout = state.progress.clone();
    let app_for_stdout = app.clone();
    let thumbnail_data_dir = state.app_data_dir.clone();
    let thumbnail_proxy = row.proxy.clone();
    let ytdlp_connections = row.connections;
    let saw_final = Arc::new(AtomicBool::new(false));
    let saw_final_writer = saw_final.clone();
    let saw_postprocess = Arc::new(AtomicBool::new(false));
    let saw_postprocess_writer = saw_postprocess.clone();
    let stdout_thread = thread::spawn(move || {
        let reader = BufReader::new(stdout);
        let mut aggregator = ytdlp::ProgressAggregator::new();
        for line in reader.lines().map_while(Result::ok) {
            if let Some(metadata) = ytdlp::parse_metadata_line(&line) {
                if db
                    .update_metadata_extended(
                        id,
                        &metadata.extractor,
                        &metadata.id,
                        &metadata.title,
                        &metadata.thumbnail,
                    )
                    .is_ok()
                {
                    // Title/thumbnail changes are structural queue updates.
                    crate::emit::emit_main_empty(&app_for_stdout, "queue-changed");
                    if !metadata.thumbnail.trim().is_empty() {
                        thumbnails::schedule_queue(
                            &app_for_stdout,
                            &db,
                            &thumbnail_data_dir,
                            &thumbnail_proxy,
                            id,
                            &metadata.thumbnail,
                        );
                    }
                }
                continue;
            }
            if let Some(plan) = ytdlp::parse_plan_line(&line) {
                aggregator.set_plan(plan);
                continue;
            }
            if let Some(path) = ytdlp::parse_file_line(&line) {
                saw_final_writer.store(true, Ordering::Relaxed);
                if db.set_file_path(id, &path).is_ok() {
                    crate::emit::emit_main_empty(&app_for_stdout, "queue-changed");
                }
                continue;
            }
            if let Some(path) = ytdlp::parse_postprocess_file_line(&line) {
                // Post-processing produced the final media path. Keep it even
                // when a later step (cover embedding) aborts the process; it is
                // only reported complete after salvage verifies the bytes.
                saw_postprocess_writer.store(true, Ordering::Relaxed);
                if db.set_file_path(id, &path).is_ok() {
                    crate::emit::emit_main_empty(&app_for_stdout, "queue-changed");
                }
                continue;
            }
            if let Some(path) = ytdlp::parse_destination_line(&line) {
                if db.set_file_path(id, &path).is_ok() {
                    crate::emit::emit_main_empty(&app_for_stdout, "queue-changed");
                }
                continue;
            }
            if let Some(progress) =
                ytdlp::parse_progress_marker(&line).or_else(|| ytdlp::parse_progress_line(&line))
            {
                let progress = aggregator.push(progress);
                // Progress goes through the hub: no per-line SQLite write and
                // no queue-changed event that would refetch the whole list.
                hub_for_stdout.record_ytdlp(id, &progress, ytdlp_connections);
            }
        }
    });

    let stderr_tail = Arc::new(Mutex::new(VecDeque::<String>::new()));
    let stderr_tail_writer = stderr_tail.clone();
    let stderr_thread = thread::spawn(move || {
        let reader = BufReader::new(stderr);
        for line in reader.lines().map_while(Result::ok) {
            if let Ok(mut tail) = stderr_tail_writer.lock() {
                if tail.len() >= 40 {
                    tail.pop_front();
                }
                tail.push_back(line);
            }
        }
    });

    let exit_status = loop {
        let status = {
            let mut child = match child_handle.lock() {
                Ok(child) => child,
                Err(_) => break None,
            };
            match child.try_wait() {
                Ok(status) => status,
                Err(_) => break None,
            }
        };
        if let Some(status) = status {
            break Some(status);
        }
        thread::sleep(Duration::from_millis(200));
    };

    let _ = stdout_thread.join();
    let _ = stderr_thread.join();
    if let Ok(mut children) = state.children.lock() {
        children.remove(&id);
    }
    state.progress.finish(&state.db, id);

    let current = match state.db.get_queue_row(id)? {
        Some(current) => current,
        None => return Ok(()),
    };
    if current.status == "paused" || current.status == "canceled" {
        return Ok(());
    }

    let exit_status = match exit_status {
        Some(status) => status,
        None => {
            state
                .db
                .mark_error(id, "could not wait for yt-dlp process")?;
            return Ok(());
        }
    };

    if exit_status.success() {
        let file_path = current.file_path.clone();
        finish_ytdlp_completion(app, state, id, current, &file_path)?;
    } else if let Some(path) = salvage_completed_file(
        &current,
        saw_final.load(Ordering::Relaxed) || saw_postprocess.load(Ordering::Relaxed),
    ) {
        // The media finished; only a post-processing step failed.
        let path_text = path.to_string_lossy().into_owned();
        finish_ytdlp_completion(app, state, id, current, &path_text)?;
    } else if let Some(cache) = cache.as_ref() {
        // The cached info can expire or reference a moved format. Drop it and
        // let yt-dlp extract fresh once instead of failing the download.
        let _ = std::fs::remove_file(cache);
        drop(cookie_guard);
        emit_queue(app);
        return run_ytdlp_with_cache(app, state, id, false);
    } else {
        let code = exit_status
            .code()
            .map(|value| value.to_string())
            .unwrap_or_else(|| "signal".to_string());
        let tail = stderr_tail
            .lock()
            .map(|values| values.iter().cloned().collect::<Vec<_>>().join("\n"))
            .unwrap_or_default();
        let mut message = if tail.trim().is_empty() {
            format!("yt-dlp exited with status {code}")
        } else {
            format!("yt-dlp exited with status {code}\n{tail}")
        };
        message = message.chars().take(4000).collect();
        state.db.mark_error(id, &message)?;
    }

    emit_queue(app);
    Ok(())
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

/// Snapshot for the in-app "Browser integration" card.
#[tauri::command]
pub fn extension_status(
    state: State<'_, AppState>,
    force: Option<bool>,
) -> Result<serde_json::Value, String> {
    let clients = crate::ext_bridge::client_count();
    // Background polls pass force=false and spawn no process (D12); only the
    // manual "Check again" sets force=true to rescan the process list.
    let installed = crate::ext_policy::installed_versions(force.unwrap_or(false));
    let available_browsers = crate::ext_policy::detected_labels();
    let default_browser = available_browsers.first().cloned();
    let host_source = crate::ext_install::find_host_source(&state.app_data_dir)
        .map(|path| path.to_string_lossy().to_string());
    Ok(serde_json::json!({
        "connected": clients > 0,
        "clients": clients,
        "installed": installed,
        "availableBrowsers": available_browsers,
        "defaultBrowser": default_browser,
        "socket": crate::ext_bridge::socket_description(&state.app_data_dir),
        "appDataDir": state.app_data_dir.to_string_lossy(),
        "extensionId": crate::ext_install::CHROME_EXTENSION_ID,
        "edgeExtensionId": crate::ext_install::EDGE_ADDONS_EXTENSION_ID,
        "geckoId": crate::ext_install::GECKO_ID,
        "hostInstalled": crate::ext_bridge::host_binary_present(&state.app_data_dir),
        "hostSource": host_source,
        "latestExtensionVersion": crate::ext_policy::latest_version(),
    }))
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
    let browser = browser
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string);
    let force_policy = force_policy.unwrap_or(false);
    tauri::async_runtime::spawn_blocking(move || {
        // Resolve the one browser before touching the machine so the host
        // manifest and the extension policy always target the same product.
        let selected = crate::ext_policy::select_browser(browser.as_deref());
        let (host, host_error) = match selected.as_deref() {
            Ok(label) => match crate::ext_install::install_for(&app_data_dir, None, Some(label)) {
                Ok(report) => (Some(report), None),
                Err(error) => (None, Some(error)),
            },
            Err(error) => (None, Some(error.clone())),
        };
        let policy = match selected.as_deref() {
            Ok(label) => {
                crate::ext_policy::install_extension(&app_data_dir, Some(label), force_policy)
            }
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
mod salvage_tests {
    use super::looks_final_media;
    use std::path::Path;

    #[test]
    fn finished_media_is_accepted() {
        assert!(looks_final_media(Path::new("/tmp/Song [abc].mp4")));
        assert!(looks_final_media(Path::new("/tmp/Talk [abc].mkv")));
        assert!(looks_final_media(Path::new("/tmp/Album [abc].flac")));
    }

    #[test]
    fn temporary_and_stream_files_are_rejected() {
        assert!(!looks_final_media(Path::new("/tmp/Song [abc].mp4.part")));
        assert!(!looks_final_media(Path::new("/tmp/Song [abc].f137.mp4")));
        assert!(!looks_final_media(Path::new("/tmp/Song [abc].f251.webm")));
        assert!(!looks_final_media(Path::new("/tmp/Song [abc].ytdl")));
    }
}

#[cfg(test)]
mod restart_tests {
    use super::{
        allocate_destination, cleanup_partial_files, ensure_free_space, is_link_expired_error,
        mirror_probe_compatible, normalize_mirrors, restartable_status, source_candidates,
        MAX_MIRRORS,
    };
    use crate::db::Db;
    use crate::idm_engine::{segment_store_path, segmented_part_path, single_part_path};
    use std::path::Path;

    fn test_queue_item(url: &str) -> crate::models::NewQueueItem {
        crate::models::NewQueueItem {
            url: url.to_string(),
            title: String::new(),
            extractor: String::new(),
            video_id: String::new(),
            preset: "best".to_string(),
            template: "%(title)s.%(ext)s".to_string(),
            download_dir: "/tmp/zylra-downloads".to_string(),
            concurrent_fragments: 4,
            sponsorblock_enabled: false,
            sponsorblock_mode: "mark".to_string(),
            sponsorblock_categories: String::new(),
            trim_start: String::new(),
            trim_end: String::new(),
            proxy: String::new(),
            rate_limit: String::new(),
            engine: "idm".to_string(),
            thumbnail_url: String::new(),
            connections: 4,
            allow_playlist: false,
            download_subtitles: false,
            subtitle_langs: String::new(),
            category: String::new(),
            video_format_id: String::new(),
            audio_format_id: String::new(),
            batch_id: String::new(),
            group_id: String::new(),
            playlist_title: String::new(),
            archive_json: String::new(),
            not_before: 0,
            download_mode: "auto".to_string(),
            video_codec: "auto".to_string(),
            video_container: "auto".to_string(),
            embed_metadata: false,
            embed_thumbnail: false,
            expected_sha256: String::new(),
        }
    }

    #[test]
    fn restartable_statuses_cover_failed_canceled_and_paused() {
        assert!(restartable_status("error"));
        assert!(restartable_status("canceled"));
        assert!(restartable_status("paused"));
        assert!(!restartable_status("downloading"));
        assert!(!restartable_status("queued"));
        assert!(!restartable_status("completed"));
    }

    #[test]
    fn restart_cleanup_removes_every_partial_file() {
        let dir =
            std::env::temp_dir().join(format!("zylra-restart-cleanup-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let dest = dir.join("movie.mp4");
        std::fs::write(single_part_path(&dest), b"partial").unwrap();
        std::fs::write(segment_store_path(&dest), b"segments").unwrap();
        std::fs::write(segmented_part_path(&dest, 0), b"old").unwrap();
        std::fs::write(segmented_part_path(&dest, 63), b"old").unwrap();
        std::fs::write(&dest, b"complete file must survive").unwrap();

        cleanup_partial_files(Path::new(&dest));

        assert!(!single_part_path(&dest).exists());
        assert!(!segment_store_path(&dest).exists());
        assert!(!segmented_part_path(&dest, 0).exists());
        assert!(!segmented_part_path(&dest, 63).exists());
        assert!(dest.exists());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn destination_allocation_reserves_unique_names() {
        let db = Db::in_memory().unwrap();
        db.init("/tmp/zylra-downloads").unwrap();
        let dir = std::env::temp_dir().join(format!("zylra-allocation-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let first = allocate_destination(&db, 1, &dir, "setup.exe", true).unwrap();
        let second = allocate_destination(&db, 2, &dir, "setup.exe", true).unwrap();
        assert_eq!(first, dir.join("setup.exe"));
        assert_eq!(second, dir.join("setup (1).exe"));
        assert!(segment_store_path(&first).exists());
        assert!(segment_store_path(&second).exists());
        // A final file that appears later also forces a new name.
        std::fs::write(&first, b"already here").unwrap();
        let third = allocate_destination(&db, 3, &dir, "setup.exe", false).unwrap();
        assert_eq!(third, dir.join("setup (2).exe"));
        assert!(single_part_path(&third).exists());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn free_space_check_rejects_impossible_reservations() {
        let dir = std::env::temp_dir().join(format!("zylra-space-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let available = fs2::available_space(&dir).unwrap();
        ensure_free_space(&dir, 0).unwrap();
        ensure_free_space(&dir, available).unwrap();
        let error = ensure_free_space(&dir, available.saturating_add(1)).unwrap_err();
        assert!(error.starts_with("disk.full:"), "unexpected error: {error}");
        assert!(error.contains("not enough free space"));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn remaining_bytes_subtracts_checkpointed_segments() {
        use crate::models::SegmentRecord;
        let resume = vec![
            SegmentRecord {
                index: 0,
                start: 0,
                end: 99,
                downloaded: 40,
            },
            SegmentRecord {
                index: 1,
                start: 100,
                end: 199,
                downloaded: 100,
            },
        ];
        assert_eq!(super::remaining_bytes(200, &resume), 60);
        assert_eq!(super::remaining_bytes(200, &[]), 200);
        assert_eq!(super::remaining_bytes(50, &resume), 0);
    }

    #[test]
    fn mirror_lists_are_validated_and_deduplicated() {
        let primary = "https://example.com/file.bin";
        let cleaned = normalize_mirrors(
            primary,
            vec![
                " https://mirror.example.com/file.bin ".to_string(),
                "https://mirror.example.com/file.bin".to_string(),
                primary.to_string(),
                "".to_string(),
            ],
        )
        .unwrap();
        assert_eq!(cleaned, vec!["https://mirror.example.com/file.bin"]);
        assert!(
            normalize_mirrors(primary, vec!["ftp://example.com/file.bin".to_string()]).is_err()
        );
        assert!(normalize_mirrors(primary, vec!["file:///etc/passwd".to_string()]).is_err());
        let many: Vec<String> = (0..(MAX_MIRRORS + 1))
            .map(|index| format!("https://mirror{index}.example.com/file.bin"))
            .collect();
        let error = normalize_mirrors(primary, many).unwrap_err();
        assert!(
            error.starts_with("url.too_many:"),
            "unexpected error: {error}"
        );
    }

    #[test]
    fn source_candidates_order_working_then_primary_then_mirrors() {
        let db = Db::in_memory().unwrap();
        db.init("/tmp/zylra-downloads").unwrap();
        let id = db
            .insert_queue(&test_queue_item("https://example.com/file.bin"))
            .unwrap();
        db.set_engine_info(
            id,
            &crate::db::EngineInfo {
                engine: "idm",
                etag: "\"abc\"",
                last_modified: "",
                source_url: "https://working.example.com/file.bin",
                total_bytes: 10,
                connections: 4,
            },
        )
        .unwrap();
        db.set_queue_mirrors(
            id,
            r#"["https://mirror1.example.com/file.bin","https://mirror2.example.com/file.bin"]"#,
        )
        .unwrap();
        let row = db.get_queue_row(id).unwrap().unwrap();
        assert_eq!(
            source_candidates(&row),
            vec![
                "https://working.example.com/file.bin",
                "https://example.com/file.bin",
                "https://mirror1.example.com/file.bin",
                "https://mirror2.example.com/file.bin",
            ]
        );
    }

    #[test]
    fn mirror_probe_requires_matching_size_and_validator_for_progress() {
        let probe = crate::idm_engine::ProbeResult {
            url: "https://mirror.example.com/file.bin".to_string(),
            final_url: "https://mirror.example.com/file.bin".to_string(),
            content_length: Some(100),
            accepts_ranges: true,
            etag: "\"v1\"".to_string(),
            last_modified: String::new(),
            content_type: String::new(),
            file_name: "file.bin".to_string(),
            requires_https: true,
        };
        assert!(mirror_probe_compatible(100, "\"v1\"", "", &probe));
        assert!(!mirror_probe_compatible(100, "\"v2\"", "", &probe));
        assert!(!mirror_probe_compatible(101, "\"v1\"", "", &probe));
        assert!(mirror_probe_compatible(100, "", "", &probe));
        let mut no_length = probe.clone();
        no_length.content_length = None;
        assert!(!mirror_probe_compatible(100, "", "", &no_length));
        assert!(mirror_probe_compatible(0, "\"v1\"", "", &no_length));
        // Last-Modified is used only when no ETag was saved.
        let by_date = crate::idm_engine::ProbeResult {
            etag: String::new(),
            last_modified: "Wed, 01 Jan 2026 00:00:00 GMT".to_string(),
            ..probe.clone()
        };
        assert!(mirror_probe_compatible(
            100,
            "",
            "Wed, 01 Jan 2026 00:00:00 GMT",
            &by_date
        ));
    }

    #[test]
    fn expired_link_error_matches_http_statuses() {
        assert!(is_link_expired_error(
            "download failed with HTTP status 403"
        ));
        assert!(is_link_expired_error(
            "segment 2 failed with http status 410"
        ));
        assert!(!is_link_expired_error(
            "download failed with HTTP status 500"
        ));
        assert!(!is_link_expired_error("disk full"));
    }
}

#[cfg(test)]
mod capture_tests {
    use super::{
        capture_probe_error_reason, capture_probe_rejection, clear_request_context,
        download_options_from_settings, lookup_request_context,
    };
    use crate::db::Db;
    use crate::models::Settings;
    use crate::AppState;

    fn probe(content_type: &str, content_length: Option<u64>) -> crate::idm_engine::ProbeResult {
        crate::idm_engine::ProbeResult {
            url: "https://site.example/file.bin".to_string(),
            final_url: "https://site.example/file.bin".to_string(),
            content_length,
            accepts_ranges: false,
            etag: String::new(),
            last_modified: String::new(),
            content_type: content_type.to_string(),
            file_name: "file.bin".to_string(),
            requires_https: true,
        }
    }

    #[test]
    fn capture_probe_rejects_html_and_too_small_files() {
        assert_eq!(
            capture_probe_rejection(&probe("text/html; charset=utf-8", Some(999_999)), 1024),
            Some("html")
        );
        assert_eq!(
            capture_probe_rejection(&probe("application/xhtml+xml", None), 1024),
            Some("html")
        );
        assert_eq!(
            capture_probe_rejection(&probe("application/octet-stream", Some(500)), 1024),
            Some("too_small")
        );
        assert_eq!(
            capture_probe_rejection(&probe("application/octet-stream", Some(1024)), 1024),
            None
        );
        assert_eq!(
            capture_probe_rejection(&probe("application/octet-stream", None), 1024),
            None
        );
        assert_eq!(
            capture_probe_rejection(&probe("application/octet-stream", Some(10)), 0),
            None
        );
    }

    #[test]
    fn capture_probe_errors_classify_auth_failures() {
        assert_eq!(
            capture_probe_error_reason("URL probe failed with HTTP status 401"),
            "auth"
        );
        assert_eq!(
            capture_probe_error_reason("URL probe failed with HTTP status 403"),
            "auth"
        );
        assert_eq!(
            capture_probe_error_reason("URL probe failed with HTTP status 404"),
            "unavailable"
        );
        assert_eq!(
            capture_probe_error_reason("URL probe failed: connection refused"),
            "unavailable"
        );
    }

    #[test]
    fn download_options_from_settings_uses_expected_defaults() {
        let mut settings = Settings::defaults("/tmp/downloads".to_string());
        settings.preset = "audio_mp3".to_string();
        let options = download_options_from_settings(&settings);
        assert_eq!(options.preset, "best");
        assert!(!options.allow_playlist);
        assert_eq!(options.engine, "auto");
        assert_eq!(options.download_mode, "auto");
        assert_eq!(options.scheduled_at, 0);
        assert!(options.proxy.is_empty());
        assert!(options.trim_start.is_empty());
        assert!(options.video_format_id.is_empty());
    }

    #[test]
    fn request_context_moves_from_pending_to_queue_and_clears() {
        let dir = std::env::temp_dir().join(format!("zylra-ctx-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let db = Db::open(&dir.join("test.db")).unwrap();
        db.init(&dir.to_string_lossy()).unwrap();
        let state = AppState {
            db: std::sync::Arc::new(db),
            app_data_dir: dir.clone(),
            default_download_dir: dir.clone(),
            bridge_token: std::sync::Arc::new("test".to_string()),
            bridge_port: std::sync::Arc::new(std::sync::atomic::AtomicU16::new(0)),
            running: Default::default(),
            children: Default::default(),
            idm_cancels: Default::default(),
            turtle: Default::default(),
            rate: Default::default(),
            scheduler: Default::default(),
            archive_notify: Default::default(),
            archive_busy: Default::default(),
            archive_cancels: Default::default(),
            playlist_expansions: Default::default(),
            media_prep_cancels: Default::default(),
            player_children: Default::default(),
            progress: Default::default(),
            request_contexts: Default::default(),
            pending_contexts: Default::default(),
            quit_prompt_open: std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
        };
        let url = "https://site.example/file.bin";
        state.pending_contexts.lock().unwrap().insert(
            url.to_string(),
            crate::models::RequestContext {
                referrer: "https://site.example/".to_string(),
                user_agent: "UA".to_string(),
                cookie: "a=b".to_string(),
            },
        );
        let context = lookup_request_context(&state, 42, url).unwrap();
        assert_eq!(context.cookie, "a=b");
        assert!(state.pending_contexts.lock().unwrap().is_empty());
        assert_eq!(
            lookup_request_context(&state, 42, url).unwrap().cookie,
            "a=b"
        );
        clear_request_context(&state, 42);
        assert!(lookup_request_context(&state, 42, url).is_none());
        let _ = std::fs::remove_dir_all(dir);
    }
}

#[cfg(test)]
mod scheduler_tests {
    use super::*;

    #[test]
    fn ytdlp_default_cap_is_two() {
        assert_eq!(YTDLP_MAX_CONCURRENT, 2);
    }

    #[test]
    fn ytdlp_cap_allows_idm_when_ytdlp_slots_full() {
        let queued = vec![
            (1, "ytdlp".to_string()),
            (2, "ytdlp".to_string()),
            (3, "ytdlp".to_string()),
            (4, "idm".to_string()),
        ];
        assert_eq!(select_startable(&queued, 0, 0, 5, 2), vec![1, 2, 4]);
        assert_eq!(select_startable(&queued, 2, 2, 5, 2), vec![4]);
        let idm_first = vec![(10, "idm".to_string()), (11, "ytdlp".to_string())];
        assert_eq!(select_startable(&idm_first, 3, 2, 5, 2), vec![10]);
        assert_eq!(select_startable(&queued, 0, 0, 2, 2), vec![1, 2]);
    }
}

#[cfg(all(test, target_os = "linux"))]
mod process_tree_tests {
    use super::*;
    use std::os::unix::process::CommandExt;
    use std::process::{Command, Stdio};

    fn alive(pid: i32) -> bool {
        if unsafe { libc::kill(pid, 0) } != 0 {
            return false;
        }
        match std::fs::read_to_string(format!("/proc/{pid}/stat")) {
            Ok(stat) => {
                let state = stat
                    .rsplit_once(')')
                    .and_then(|(_, rest)| rest.trim_start().chars().next());
                state != Some('Z')
            }
            Err(_) => false,
        }
    }

    #[test]
    fn kill_child_terminates_grandchildren() {
        let dir = std::env::temp_dir().join(format!("zylra-kill-tree-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let pid_file = dir.join("grandchild.pid");
        let mut command = Command::new("sh");
        command
            .arg("-c")
            .arg(format!(
                "sleep 30 & echo $! > '{}'; wait",
                pid_file.display()
            ))
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        command.process_group(0);
        let mut child = command.spawn().unwrap();
        let deadline = Instant::now() + Duration::from_secs(3);
        let grandchild = loop {
            if let Ok(text) = std::fs::read_to_string(&pid_file) {
                if let Ok(pid) = text.trim().parse::<i32>() {
                    break pid;
                }
            }
            assert!(Instant::now() < deadline, "grandchild pid not written");
            thread::sleep(Duration::from_millis(20));
        };
        assert!(alive(grandchild));
        terminate_process_tree(&mut child);
        let deadline = Instant::now() + Duration::from_secs(2);
        while alive(grandchild) {
            assert!(Instant::now() < deadline, "grandchild survived");
            thread::sleep(Duration::from_millis(20));
        }
        assert!(!alive(child.id() as i32));
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[cfg(test)]
mod checksum_tests {
    use super::*;
    use crate::checksum::ChecksumAlgorithm;
    use crate::db::Db;

    #[test]
    fn options_validate_checksums_and_store_the_digest() {
        let dir = std::env::temp_dir().join(format!("zylra-checksum-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let settings = Settings::defaults(dir.to_string_lossy().into_owned());
        let base = download_options_from_settings(&settings);
        assert!(base.expected_checksum.is_empty());
        assert_eq!(base.checksum_algorithm, "auto");

        let sha1 = "da39a3ee5e6b4b0d3255bfef95601890afd80709";
        let mut explicit = base.clone();
        explicit.expected_checksum = sha1.to_string();
        explicit.checksum_algorithm = "sha1".to_string();
        let normalized = normalize_options(explicit).unwrap();
        let expected = normalized.expected_checksum.clone().unwrap();
        assert_eq!(expected.algorithm, ChecksumAlgorithm::Sha1);
        assert_eq!(expected.digest, sha1);

        let item = build_queue_item(
            &normalized,
            "https://example.com/payload.bin".to_string(),
            "payload.bin".to_string(),
            String::new(),
            String::new(),
            "idm",
            "Programs".to_string(),
            "b1",
            "b1",
            String::new(),
            "{}",
        );
        assert_eq!(item.expected_sha256, sha1);

        let mut auto = base.clone();
        auto.expected_checksum = sha1.to_ascii_uppercase();
        let normalized = normalize_options(auto).unwrap();
        assert_eq!(normalized.expected_checksum.unwrap().digest, sha1);

        let mut wrong_algorithm = base.clone();
        wrong_algorithm.expected_checksum = sha1.to_string();
        wrong_algorithm.checksum_algorithm = "md5".to_string();
        let error = normalize_options(wrong_algorithm).unwrap_err();
        assert!(
            error.starts_with("checksum.invalid:"),
            "unexpected: {error}"
        );

        let mut bad_hex = base;
        bad_hex.expected_checksum = "zzzz".to_string();
        let error = normalize_options(bad_hex).unwrap_err();
        assert!(
            error.starts_with("checksum.invalid:"),
            "unexpected: {error}"
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn ytdlp_checksum_verification_accepts_and_removes_mismatched_files() {
        let dir = std::env::temp_dir().join(format!("zylra-ytdlp-check-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let db = Db::open(&dir.join("test.db")).unwrap();
        db.init(&dir.to_string_lossy()).unwrap();
        let settings = Settings::defaults(dir.to_string_lossy().into_owned());
        let normalized = normalize_options(download_options_from_settings(&settings)).unwrap();
        let body = b"checksum payload";
        let digest = crate::checksum::hash_bytes(ChecksumAlgorithm::Md5, body);

        let mut item = build_queue_item(
            &normalized,
            "https://example.com/payload.bin".to_string(),
            "payload.bin".to_string(),
            String::new(),
            String::new(),
            "ytdlp",
            "Programs".to_string(),
            "b1",
            "b1",
            String::new(),
            "{}",
        );
        item.expected_sha256 = digest.clone();
        let id = db.insert_queue(&item).unwrap();
        let row = db.get_queue_row(id).unwrap().unwrap();
        assert_eq!(row.expected_sha256, digest);

        let good_file = dir.join("payload.bin");
        std::fs::write(&good_file, body).unwrap();
        let verified = verify_expected_checksum(&row, &good_file.to_string_lossy()).unwrap();
        assert_eq!(verified.as_deref(), Some(digest.as_str()));
        db.set_verified_sha256(id, &digest).unwrap();
        let listed = db.list_queue().unwrap();
        assert_eq!(listed[0].verified_checksum, digest);

        let bad_row = crate::models::QueueRow {
            expected_sha256: "0000000000000000000000000000000000000000".to_string(),
            ..row
        };
        let bad_file = dir.join("bad.bin");
        std::fs::write(&bad_file, body).unwrap();
        let error = verify_expected_checksum(&bad_row, &bad_file.to_string_lossy()).unwrap_err();
        assert!(
            error.starts_with("checksum.mismatch:"),
            "unexpected: {error}"
        );
        assert!(!bad_file.exists());

        let no_checksum = crate::models::QueueRow {
            expected_sha256: String::new(),
            ..bad_row
        };
        assert_eq!(
            verify_expected_checksum(&no_checksum, &good_file.to_string_lossy()).unwrap(),
            None
        );
        let _ = std::fs::remove_dir_all(dir);
    }
}
