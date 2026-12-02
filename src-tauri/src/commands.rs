use std::collections::VecDeque;
use std::io::{BufRead, BufReader};
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use tauri::{AppHandle, Emitter, State};

use crate::db;
use crate::models::{
    AddResult, AddSummary, BinariesReport, DownloadItem, DownloadOptions, HistoryItem,
    NewQueueItem, NormalizedOptions, RuntimeInfo, Settings, ToolInfo, UpdateCheck, UpdateResult,
};
use crate::update;
use crate::validate;
use crate::ytdlp;
use crate::AppState;

const MAX_URLS_PER_BATCH: usize = 200;
const MAX_METADATA_PROBES: usize = 50;

fn emit_queue(app: &AppHandle) {
    let _ = app.emit("queue-changed", ());
}

fn normalize_settings(settings: Settings) -> Result<Settings, String> {
    let download_dir = validate::validate_download_dir(&settings.download_dir)?
        .to_string_lossy()
        .into_owned();
    let language = validate::normalize_language(&settings.language)?;
    let preset = validate::validate_preset(&settings.preset)?;
    let template = validate::sanitize_template(&settings.template)?;
    let concurrent_fragments =
        validate::validate_concurrent_fragments(settings.concurrent_fragments)?;
    let (sponsorblock_mode, sponsorblock_categories) = validate::validate_sponsorblock(
        settings.sponsorblock_enabled,
        &settings.sponsorblock_mode,
        &settings.sponsorblock_categories,
    )?;
    let proxy = validate::validate_proxy(&settings.proxy)?;
    let rate_limit = validate::validate_rate_limit(&settings.rate_limit)?;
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
    })
}

fn normalize_options(options: DownloadOptions) -> Result<NormalizedOptions, String> {
    let download_dir = validate::validate_download_dir(&options.download_dir)?
        .to_string_lossy()
        .into_owned();
    let preset = validate::validate_preset(&options.preset)?;
    let template = validate::sanitize_template(&options.template)?;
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
    })
}

#[tauri::command]
pub fn get_settings(state: State<'_, AppState>) -> Result<Settings, String> {
    state.db.get_settings()
}

#[tauri::command]
pub fn save_settings(state: State<'_, AppState>, settings: Settings) -> Result<Settings, String> {
    let normalized = normalize_settings(settings)?;
    state.db.save_settings(&normalized)?;
    Ok(normalized)
}

#[tauri::command]
pub fn runtime_info(state: State<'_, AppState>) -> Result<RuntimeInfo, String> {
    let default_download_dir = state.app_data_dir.join("Downloads");
    Ok(RuntimeInfo {
        app_data_dir: state.app_data_dir.to_string_lossy().into_owned(),
        managed_yt_dlp_path: ytdlp::managed_ytdlp_path(&state.app_data_dir)
            .to_string_lossy()
            .into_owned(),
        default_download_dir: default_download_dir.to_string_lossy().into_owned(),
    })
}

#[tauri::command]
pub fn list_queue(state: State<'_, AppState>) -> Result<Vec<DownloadItem>, String> {
    state.db.list_queue()
}

#[tauri::command]
pub fn list_history(state: State<'_, AppState>) -> Result<Vec<HistoryItem>, String> {
    state.db.list_history()
}

#[tauri::command]
pub fn search_history(
    state: State<'_, AppState>,
    query: String,
) -> Result<Vec<HistoryItem>, String> {
    state.db.search_history(&query)
}

fn detect_binaries_sync(app_data_dir: &Path) -> BinariesReport {
    let managed = ytdlp::managed_ytdlp_path(app_data_dir);
    let mut yt_dlp = ytdlp::detect_tool("yt-dlp", "yt-dlp", &["--version"]);
    if !yt_dlp.found && managed.exists() {
        yt_dlp = ToolInfo {
            name: "yt-dlp".to_string(),
            found: true,
            path: Some(managed.to_string_lossy().into_owned()),
            version: ytdlp::version_of(&managed, &["--version"]),
        };
    }
    BinariesReport {
        yt_dlp,
        ffmpeg: ytdlp::detect_tool("ffmpeg", "ffmpeg", &["-version"]),
        deno: ytdlp::detect_tool("deno", "Deno", &["--version"]),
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

fn add_urls(
    app: &AppHandle,
    state: &AppState,
    urls: Vec<String>,
    options: DownloadOptions,
) -> Result<AddSummary, String> {
    let normalized = normalize_options(options)?;
    let binary = ytdlp::resolve_ytdlp(&state.app_data_dir);

    let mut list = urls;
    let mut summary = AddSummary {
        added: 0,
        duplicates: 0,
        invalid: 0,
        results: Vec::new(),
    };

    if list.len() > MAX_URLS_PER_BATCH {
        for extra in list.split_off(MAX_URLS_PER_BATCH) {
            summary.invalid += 1;
            summary.results.push(AddResult {
                url: extra,
                status: "invalid".to_string(),
                message: "too many URLs in one batch".to_string(),
                id: None,
            });
        }
    }

    let probe_enabled = list.len() <= MAX_METADATA_PROBES;

    for raw in list {
        let candidate = raw.trim();
        if candidate.is_empty() {
            continue;
        }
        let url = match validate::validate_url(candidate) {
            Ok(url) => url,
            Err(reason) => {
                summary.invalid += 1;
                summary.results.push(AddResult {
                    url: candidate.to_string(),
                    status: "invalid".to_string(),
                    message: reason,
                    id: None,
                });
                continue;
            }
        };
        let url_text = url.to_string();
        let metadata = if probe_enabled {
            binary
                .as_ref()
                .and_then(|path| ytdlp::probe_url(path, &url_text))
        } else {
            None
        };
        let extractor = metadata
            .as_ref()
            .map(|meta| meta.extractor.clone())
            .unwrap_or_default();
        let video_id = metadata
            .as_ref()
            .map(|meta| meta.id.clone())
            .unwrap_or_default();
        let title = metadata
            .as_ref()
            .map(|meta| meta.title.clone())
            .unwrap_or_default();

        let duplicate = if !extractor.is_empty() && !video_id.is_empty() {
            state.db.find_duplicate_metadata(&extractor, &video_id)?
        } else {
            state.db.find_duplicate_url(&url_text)?
        };

        if let Some(existing_title) = duplicate {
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
            });
            continue;
        }

        let item = NewQueueItem {
            url: url_text.clone(),
            title: title.clone(),
            extractor: extractor.clone(),
            video_id: video_id.clone(),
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
        };

        match state.db.insert_queue(&item) {
            Ok(id) => {
                summary.added += 1;
                summary.results.push(AddResult {
                    url: url_text,
                    status: "added".to_string(),
                    message: String::new(),
                    id: Some(id),
                });
            }
            Err(error) => {
                summary.invalid += 1;
                summary.results.push(AddResult {
                    url: url_text,
                    status: "invalid".to_string(),
                    message: error,
                    id: None,
                });
            }
        }
    }

    if summary.added > 0 {
        emit_queue(app);
    }
    Ok(summary)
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

fn kill_child(state: &AppState, id: i64) {
    if let Ok(children) = state.children.lock() {
        if let Some(handle) = children.get(&id) {
            if let Ok(mut child) = handle.lock() {
                let _ = child.kill();
            }
        }
    }
}

#[tauri::command]
pub fn pause_download(app: AppHandle, state: State<'_, AppState>, id: i64) -> Result<(), String> {
    let id = validate::validate_id(id)?;
    let row = state
        .db
        .get_queue_row(id)?
        .ok_or_else(|| "download not found".to_string())?;
    match row.status.as_str() {
        "queued" | "downloading" => {
            state.db.mark_paused(id)?;
            kill_child(&state, id);
            emit_queue(&app);
            Ok(())
        }
        "paused" => Ok(()),
        _ => Err("only queued or active downloads can be paused".to_string()),
    }
}

#[tauri::command]
pub fn resume_download(app: AppHandle, state: State<'_, AppState>, id: i64) -> Result<(), String> {
    let id = validate::validate_id(id)?;
    let row = state
        .db
        .get_queue_row(id)?
        .ok_or_else(|| "download not found".to_string())?;
    if db::resume_target(&row.status) == Some("queued") {
        state.db.mark_queued(id)?;
        emit_queue(&app);
        Ok(())
    } else if row.status == "queued" || row.status == "downloading" {
        Ok(())
    } else {
        Err("this download cannot be resumed".to_string())
    }
}

#[tauri::command]
pub fn retry_download(app: AppHandle, state: State<'_, AppState>, id: i64) -> Result<(), String> {
    let id = validate::validate_id(id)?;
    let row = state
        .db
        .get_queue_row(id)?
        .ok_or_else(|| "download not found".to_string())?;
    if row.status == "error" || row.status == "canceled" {
        state.db.mark_retry(id)?;
        emit_queue(&app);
        Ok(())
    } else {
        Err("only failed or canceled downloads can be retried".to_string())
    }
}

#[tauri::command]
pub fn remove_download(app: AppHandle, state: State<'_, AppState>, id: i64) -> Result<(), String> {
    let id = validate::validate_id(id)?;
    kill_child(&state, id);
    state.db.delete_queue(id)?;
    emit_queue(&app);
    Ok(())
}

#[tauri::command]
pub fn clear_finished(app: AppHandle, state: State<'_, AppState>) -> Result<usize, String> {
    let count = state.db.clear_finished()?;
    emit_queue(&app);
    Ok(count)
}

#[tauri::command]
pub fn clear_history(state: State<'_, AppState>) -> Result<usize, String> {
    state.db.clear_history()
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

pub fn start_scheduler(app: AppHandle, state: AppState) {
    thread::spawn(move || loop {
        thread::sleep(Duration::from_millis(500));
        let busy = state
            .running
            .lock()
            .map(|running| running.is_some())
            .unwrap_or(true);
        if busy {
            continue;
        }
        let next = match state.db.next_queued_id() {
            Ok(next) => next,
            Err(_) => continue,
        };
        if let Some(id) = next {
            start_download(app.clone(), state.clone(), id);
        }
    });
}

fn start_download(app: AppHandle, state: AppState, id: i64) {
    {
        let mut running = match state.running.lock() {
            Ok(running) => running,
            Err(_) => return,
        };
        if running.is_some() {
            return;
        }
        *running = Some(id);
    }

    let result = run_download(&app, &state, id);
    if let Err(error) = result {
        if let Ok(Some(row)) = state.db.get_queue_row(id) {
            if row.status == "queued" || row.status == "downloading" {
                let _ = state.db.mark_error(id, &error);
            }
        }
    }
    if let Ok(mut running) = state.running.lock() {
        *running = None;
    }
    emit_queue(&app);
}

fn run_download(app: &AppHandle, state: &AppState, id: i64) -> Result<(), String> {
    let row = state
        .db
        .get_queue_row(id)?
        .ok_or_else(|| "download not found".to_string())?;
    if row.status != "queued" {
        return Ok(());
    }
    state.db.mark_downloading(id)?;
    emit_queue(app);

    let binary = ytdlp::resolve_ytdlp(&state.app_data_dir).ok_or_else(|| {
        "yt-dlp was not found on PATH or in Zylra's managed app-data location".to_string()
    })?;
    let output_path = validate::build_output_path(&row.download_dir, &row.template)?;
    let args = ytdlp::build_download_args(&row, &output_path)?;

    let mut command = ytdlp::hidden_command(&binary);
    command
        .args(&args)
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped());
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

    let db = state.db.clone();
    let app_for_stdout = app.clone();
    let stdout_thread = thread::spawn(move || {
        let reader = BufReader::new(stdout);
        let mut last_emit = Instant::now() - Duration::from_secs(1);
        for line in reader.lines().map_while(Result::ok) {
            if let Some(metadata) = ytdlp::parse_metadata_line(&line) {
                let _ = db.update_metadata(id, &metadata.extractor, &metadata.id, &metadata.title);
                continue;
            }
            if let Some(path) = ytdlp::parse_file_line(&line) {
                let _ = db.set_file_path(id, &path);
                continue;
            }
            if let Some(path) = ytdlp::parse_destination_line(&line) {
                let _ = db.set_file_path(id, &path);
                continue;
            }
            if let Some(progress) =
                ytdlp::parse_progress_marker(&line).or_else(|| ytdlp::parse_progress_line(&line))
            {
                let _ = db.update_progress(id, &progress);
                if last_emit.elapsed() >= Duration::from_millis(350) {
                    let _ = app_for_stdout.emit("queue-changed", ());
                    last_emit = Instant::now();
                }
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
        state.db.mark_completed(id, &file_path)?;
        let mut history_row = current;
        history_row.file_path = file_path;
        let _ = state.db.insert_history(id, &history_row);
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
