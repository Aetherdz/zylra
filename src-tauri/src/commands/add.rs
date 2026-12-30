use super::*;

/// Inserts URLs immediately and probes metadata in the background so adding a
/// batch never blocks the UI.
/// Applies the first matching site profile to a set of normalized options.
/// Matching is a host suffix check (`youtube.com` also matches `m.youtube.com`)
/// so the same profile covers subdomains.
pub(super) fn apply_site_profile(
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
        if let Ok(valid) = validate::validate_connections(connections as u32) {
            next.connections = validate::resolve_connections(valid);
        }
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

pub(super) fn archive_json_for(options: &NormalizedOptions) -> String {
    if options.archive.enabled {
        serde_json::to_string(&crate::models::PersistedArchiveOptions::from(
            &options.archive,
        ))
        .unwrap_or_default()
    } else {
        String::new()
    }
}

/// Contexts are cached in memory while the app runs and backed by an encrypted
/// row so jobs survive restarts and failed attempts without plaintext cookies
/// in the database. Lookup falls back to that encrypted row.
pub(super) fn lookup_request_context(
    state: &AppState,
    id: i64,
    url: &str,
) -> Option<RequestContext> {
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
        persist_request_context(state, id, &context);
        if let Ok(mut contexts) = state.request_contexts.lock() {
            contexts.insert(id, context.clone());
        }
        return Some(context);
    }
    let blob = state.db.load_request_context(id).ok().flatten()?;
    let context = crate::request_context_store::open(&state.app_data_dir, &blob)?;
    if let Ok(mut contexts) = state.request_contexts.lock() {
        contexts.insert(id, context.clone());
    }
    Some(context)
}

/// Encrypts and stores a captured context for a queue row. Failures only log a
/// generic warning (never context values) so a download can still proceed.
fn persist_request_context(state: &AppState, id: i64, context: &RequestContext) {
    let result = crate::request_context_store::seal(&state.app_data_dir, context)
        .and_then(|blob| state.db.save_request_context(id, &blob));
    if let Err(error) = result {
        crate::logging::warn(&format!(
            "cannot persist captured request context for job {id}: {error}"
        ));
    }
}

/// Moves a still-pending context to `id` after insertion, or cleans up when
/// the engine already claimed it. Never holds both locks at once.
pub(super) fn claim_pending_context(state: &AppState, id: i64, url: &str) {
    let pending = state
        .pending_contexts
        .lock()
        .ok()
        .and_then(|mut pending| pending.remove(url));
    if let Some(context) = pending {
        persist_request_context(state, id, &context);
        if let Ok(mut contexts) = state.request_contexts.lock() {
            contexts.entry(id).or_insert(context);
        }
    }
}

/// Drops the in-memory copy only; the encrypted row remains so a retry after
/// an error or an app restart still has the captured headers. Permanent
/// removal happens with the queue row (completion, removal or clear).
pub(super) fn clear_request_context(state: &AppState, id: i64) {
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
        proxy: settings.proxy.clone(),
        rate_limit: settings.rate_limit.clone(),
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

/// Manual adds treat any queued row or a history file on disk as a duplicate.
/// Browser capture only treats URLs with active queue work as duplicates so a
/// failed or completed URL can be captured again.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum DuplicatePolicy {
    Manual,
    Capture,
}

impl DuplicatePolicy {
    pub(crate) fn find_url_duplicate(
        self,
        db: &db::Db,
        url: &str,
    ) -> Result<Option<String>, String> {
        match self {
            Self::Manual => db.find_duplicate_url(url),
            Self::Capture => db.find_active_duplicate_url(url),
        }
    }
}

pub(crate) fn add_urls(
    app: &AppHandle,
    state: &AppState,
    urls: Vec<String>,
    options: DownloadOptions,
) -> Result<AddSummary, String> {
    add_urls_with_context(
        app,
        state,
        urls,
        options,
        None,
        None,
        DuplicatePolicy::Manual,
    )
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
    duplicate_policy: DuplicatePolicy,
) -> Result<AddSummary, String> {
    if let (Some(url), Some(context)) = (context_url.as_deref(), context) {
        if let Ok(parsed) = validate::validate_url(url) {
            if let Ok(mut pending) = state.pending_contexts.lock() {
                pending.insert(parsed.to_string(), context);
            }
        }
    }
    let summary =
        add_urls_inner(app, state, urls, options, duplicate_policy).map_err(crate::errors::tag)?;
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
    let mut context = context;
    // The normalized capture URL is the only origin that may receive these
    // headers; pin it here so every code path sees the same value.
    context.captured_url = url_text.clone();
    if let Ok(Some(_)) = state.db.find_active_duplicate_url(&url_text) {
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
    let client = match idm_engine::build_context_client(
        proxy,
        &context,
        validate::resolve_connections(settings.idm_connections),
    ) {
        Ok(client) => client,
        Err(message) => return CaptureOutcome::rejected("unavailable", message),
    };
    let probe =
        match idm_engine::probe_direct_url_with_context(&client, &url_text, Some(&context)).await {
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
            DuplicatePolicy::Capture,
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

pub(super) fn options_target_audio(options: &NormalizedOptions) -> bool {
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

/// Inserts a queue row; browser capture may drop an extractor/video_id
/// identity that only a failed or completed row still holds, because such
/// rows must not block a new capture.
fn insert_queue_for_policy(
    state: &AppState,
    item: &NewQueueItem,
    duplicate_policy: DuplicatePolicy,
) -> Result<i64, String> {
    match state.db.insert_queue(item) {
        Ok(id) => Ok(id),
        Err(error)
            if duplicate_policy == DuplicatePolicy::Capture
                && error.contains("UNIQUE constraint failed") =>
        {
            if state
                .db
                .find_active_duplicate_identity(&item.extractor, &item.video_id)?
                .is_some()
            {
                return Err(error);
            }
            let mut direct = item.clone();
            direct.extractor.clear();
            direct.video_id.clear();
            state.db.insert_queue(&direct)
        }
        Err(error) => Err(error),
    }
}

pub(super) fn add_urls_inner(
    app: &AppHandle,
    state: &AppState,
    urls: Vec<String>,
    options: DownloadOptions,
    duplicate_policy: DuplicatePolicy,
) -> Result<AddSummary, String> {
    let settings = state.db.get_settings().ok();
    let options = match (options.connections, settings.as_ref()) {
        (0, Some(settings)) => {
            let mut options = options;
            options.connections = settings.idm_connections;
            options
        }
        _ => options,
    };
    let normalized = normalize_options(options)?;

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
            if let Some(existing_title) =
                duplicate_policy.find_url_duplicate(&state.db, &url_text)?
            {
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
                match insert_queue_for_policy(state, &item, duplicate_policy) {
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

            match insert_queue_for_policy(state, &item, duplicate_policy) {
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
pub(super) fn requeue_from_row(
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

pub(super) fn spawn_playlist_expansion(app: AppHandle, state: AppState, id: i64, url: String) {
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
            let outcome = crate::util::isolate_async("playlist expansion", async {
                expand_playlist(&app, &state, id, url.clone()).await;
                Ok::<(), String>(())
            })
            .await;
            if let Err(error) = outcome {
                crate::logging::error(&format!(
                    "playlist expansion panicked for queue item {id}: {error}"
                ));
                if let Ok(Some(row)) = state.db.get_queue_row(id) {
                    if row.status == "expanding" && row.video_id == db::PLAYLIST_PENDING_ID {
                        let _ = state.db.mark_error(id, &error);
                    }
                }
            }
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

pub(super) async fn expand_playlist(app: &AppHandle, state: &AppState, id: i64, url: String) {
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
