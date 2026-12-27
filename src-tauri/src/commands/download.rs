use super::*;

/// Maximum number of yt-dlp jobs that may run at once. A yt-dlp process can
/// spawn its own ffmpeg children and uses more memory than an IDM transfer, so
/// it gets its own cap inside the total concurrency limit.
pub(super) const YTDLP_MAX_CONCURRENT: usize = 2;

/// Picks queued rows that fit both the total and the yt-dlp concurrency
/// budgets. IDM rows are still admitted while yt-dlp slots are full.
pub(super) fn select_startable(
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
                    // Isolate the worker: with `panic = "unwind"`, a panic is
                    // converted to an error so cleanup still frees the running
                    // slot and marks the row failed instead of aborting the app.
                    let result = crate::util::isolate_async(
                        "download task",
                        run_download_task(&app, &state, id),
                    )
                    .await;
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

pub(super) async fn run_download_task(
    app: &AppHandle,
    state: &AppState,
    id: i64,
) -> Result<(), String> {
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
            .map_err(|error| crate::util::join_error_message("download task", error))?
    }
}

/// Checks that the target volume can hold `needed` more bytes before a
/// destination name is reserved or a transfer starts. `fs2::available_space`
/// reports the volume, not this process, so concurrent downloads on the same
/// disk all see the same headroom.
pub(super) fn ensure_free_space(dir: &Path, needed: u64) -> Result<(), String> {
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
pub(super) fn remaining_bytes(total: u64, resume: &[crate::models::SegmentRecord]) -> u64 {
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
pub(super) fn allocate_destination(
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
pub(super) fn stored_probe(row: &crate::models::QueueRow) -> idm_engine::ProbeResult {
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
pub(super) fn probe_invalidates_resume(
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
pub(super) const MAX_MIRRORS: usize = 8;

pub(super) fn parse_mirror_list(raw: &str) -> Vec<String> {
    serde_json::from_str::<Vec<String>>(raw).unwrap_or_default()
}

/// Validates and deduplicates a mirror list. The primary URL is never kept
/// as its own mirror and only HTTP(S) URLs without embedded credentials pass.
pub(super) fn normalize_mirrors(primary: &str, raw: Vec<String>) -> Result<Vec<String>, String> {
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
pub(super) fn source_candidates(row: &crate::models::QueueRow) -> Vec<String> {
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
pub(super) fn mirror_probe_compatible(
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
/// Matches both `HTTP status 403` (probe/probe-style errors) and
/// `HTTP 403 Forbidden` (segment/chunk `Refused` responses) so a 403 during a
/// segmented transfer switches to the next mirror instead of failing.
pub(super) fn is_link_expired_error(message: &str) -> bool {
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
        || [
            "with http 401",
            "with http 403",
            "with http 404",
            "with http 410",
            "with http 451",
        ]
        .iter()
        .any(|needle| lower.contains(needle))
}

/// Effective proxy for a direct download: the row's per-download proxy wins
/// when set, otherwise the global setting applies. The chosen value is always
/// validated, so an invalid proxy fails the job instead of silently connecting
/// directly (or falling back to the other proxy).
pub(super) fn effective_download_proxy(
    row_proxy: &str,
    settings_proxy: &str,
) -> Result<String, String> {
    let chosen = if row_proxy.trim().is_empty() {
        settings_proxy
    } else {
        row_proxy
    };
    validate::validate_proxy(chosen)
}

/// Effective speed limit for a direct download. Without a row limit the shared
/// global handle is reused so live turtle/global updates keep applying. With a
/// row limit the job gets its own handle capped by the current global limit
/// (zero means unlimited).
pub(super) fn effective_download_rate(
    global: &idm_engine::RateHandle,
    row_rate_limit: &str,
) -> Result<idm_engine::RateHandle, String> {
    if row_rate_limit.trim().is_empty() {
        return Ok(global.clone());
    }
    let normalized = validate::validate_rate_limit(row_rate_limit)?;
    let row_bps = rate_limit_bps(&normalized);
    let global_bps = global.load(Ordering::Relaxed);
    let combined = if global_bps == 0 {
        row_bps
    } else {
        global_bps.min(row_bps)
    };
    Ok(Arc::new(std::sync::atomic::AtomicU64::new(combined)))
}

/// Builds the direct-download client for one job, routing every probe and
/// transfer request through the validated effective proxy.
pub(super) fn build_direct_client(
    proxy: &str,
    context: Option<&crate::models::RequestContext>,
    connections: u32,
) -> Result<reqwest::Client, String> {
    let proxy = proxy.trim();
    let proxy = if proxy.is_empty() { None } else { Some(proxy) };
    match context {
        Some(context) => {
            idm_engine::build_context_client(proxy, context, connections).map_err(|error| {
                crate::errors::raise(
                    "download.failed",
                    format!("cannot use captured context: {error}"),
                )
            })
        }
        None => idm_engine::build_download_client(proxy, connections),
    }
}

pub(super) async fn run_idm(
    app: &AppHandle,
    state: &AppState,
    id: i64,
    row: crate::models::QueueRow,
) -> Result<(), String> {
    let settings = state.db.get_settings()?;
    let ctx = lookup_request_context(state, id, &row.url);
    let effective_proxy = effective_download_proxy(&row.proxy, &settings.proxy)?;
    let client = build_direct_client(&effective_proxy, ctx.as_ref(), row.connections)?;
    let rate = effective_download_rate(&state.rate, &row.rate_limit)?;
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
    let (mut probe, authoritative, mut opening, mut next_candidate) = if !has_saved
        && candidates.len() == 1
    {
        // Context jobs never touch the global probe cache.
        let (probe, opening) = if ctx.is_some() {
            match idm_engine::open_probe_with_retry(&client, &row.url, ctx.as_ref()).await {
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
                match idm_engine::probe_direct_url_with_context(&client, candidate, ctx.as_ref())
                    .await
                {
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
            rate: rate.clone(),
            proxy: effective_proxy.clone(),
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
                    let next_probe = match idm_engine::probe_direct_url_with_context(
                        &client,
                        candidate,
                        ctx.as_ref(),
                    )
                    .await
                    {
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
pub(super) fn looks_final_media(path: &Path) -> bool {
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

pub(super) fn salvage_completed_file(
    row: &crate::models::QueueRow,
    produced_final: bool,
) -> Option<PathBuf> {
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
pub(super) fn queue_stopped_or_missing(state: &AppState, id: i64) -> bool {
    match state.db.get_queue_row(id) {
        Ok(Some(row)) => row.status == "paused" || row.status == "canceled",
        Ok(None) => true,
        Err(_) => false,
    }
}

pub(super) fn finalize_muted_download(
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
pub(super) fn verify_expected_checksum(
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
pub(super) fn finish_ytdlp_completion(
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

pub(super) fn run_ytdlp(app: &AppHandle, state: &AppState, id: i64) -> Result<(), String> {
    run_ytdlp_with_cache(app, state, id, true)
}

pub(super) fn run_ytdlp_with_cache(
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
    } else if row.rate_limit.trim().is_empty() {
        row.rate_limit = settings.rate_limit.clone();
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
