use super::*;

/// Sends SIGTERM to the child's process group, waits briefly for the leader to
/// exit, then SIGKILLs the whole group so grandchildren (yt-dlp's ffmpeg) die
/// too even when the leader already exited.
#[cfg(unix)]
pub(super) fn terminate_process_tree(child: &mut std::process::Child) {
    use std::time::Instant;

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
pub(super) fn terminate_process_tree(child: &mut std::process::Child) {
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

pub(super) fn kill_child(state: &AppState, id: i64) {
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

pub(super) fn cancel_idm(state: &AppState, id: i64) {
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

/// Re-queues a failed or canceled row without discarding its saved progress,
/// segment plan or destination. The engine resumes from the saved part when
/// the server still supports it and restarts from zero on its own when it
/// does not. Shared by the Tauri command and loopback bridge.
pub(crate) fn requeue_for_retry(
    db: &crate::db::Db,
    row: &crate::models::QueueRow,
) -> Result<(), String> {
    if row.status == "error" || row.status == "canceled" {
        db.mark_queued(row.id)?;
        Ok(())
    } else {
        Err("only failed or canceled downloads can be retried".to_string())
    }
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
    requeue_for_retry(state.db.as_ref(), &row)?;
    state.scheduler.notify_one();
    emit_queue(app);
    Ok(())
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

pub(super) fn cleanup_partial_files(dest: &Path) {
    if dest.as_os_str().is_empty() {
        return;
    }
    let _ = std::fs::remove_file(idm_engine::single_part_path(dest));
    let _ = std::fs::remove_file(idm_engine::segment_store_path(dest));
    for index in 0..64_u32 {
        let _ = std::fs::remove_file(idm_engine::segmented_part_path(dest, index));
    }
}

pub(super) fn restartable_status(status: &str) -> bool {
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
    if new_url != row.url {
        // The captured cookies belonged to the old link; never let them follow
        // a replacement URL to another origin. A protected new link needs a
        // fresh browser capture.
        clear_request_context(&state, id);
        state.db.delete_request_context(id)?;
    }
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
    backend: Option<String>,
    force_html5: Option<bool>,
) -> Result<MediaStreamInfo, String> {
    let id = validate::validate_id(id)?;
    let source_kind = crate::models::MediaSourceKind::parse(&kind)
        .ok_or_else(|| "unknown media source".to_string())?;
    let mpv = Arc::clone(&state.mpv);
    let app_data_dir = state.app_data_dir.clone();
    let mpv_available =
        tauri::async_runtime::spawn_blocking(move || mpv.is_available(&app_data_dir))
            .await
            .map_err(|error| format!("player.mpv_failed: mpv detection failed: {error}"))?;
    let playback_backend = crate::mpv::choose_backend(
        backend.as_deref(),
        force_html5.unwrap_or(false),
        mpv_available,
    )?;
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
    let source_ref = crate::models::MediaSourceRef {
        kind: source_kind,
        id,
    };
    if playback_backend == crate::models::PlaybackBackend::Mpv {
        // mpv reads the downloaded file directly: no remux, no loopback
        // stream, no WebView decoder and no subtitle conversion.
        let (mime, is_audio) = crate::player::mime_for_path(&source);
        return Ok(MediaStreamInfo {
            url: String::new(),
            mime: mime.to_string(),
            title,
            is_audio,
            transcoded: false,
            file_path: raw_path,
            thumbnail,
            subtitles: Vec::new(),
            backend: crate::models::PlaybackBackend::Mpv,
            source: Some(source_ref),
        });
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
        backend: crate::models::PlaybackBackend::Html5,
        source: Some(source_ref),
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

pub(super) fn notify_complete(app: &AppHandle, state: &AppState, title: &str) {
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
