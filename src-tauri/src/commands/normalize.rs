use super::*;

pub(super) const MAX_URLS_PER_BATCH: usize = 200;

pub(super) fn emit_queue(app: &AppHandle) {
    crate::emit::emit_main_empty(app, "queue-changed");
}

pub(super) fn emit_history(app: &AppHandle) {
    crate::emit::emit_main_empty(app, "history-changed");
}

/// After a video finishes, grab one frame from the file in the background when
/// no thumbnail came with the metadata, or schedule the local conversion of a
/// remote HTTPS preview that was not converted yet. The JPEG is kept under the
/// app data thumbnails folder and its path is stored on the queue row and its
/// history entry, then the UI is told to refresh.
pub(super) fn schedule_thumbnail_enrichment(
    app: &AppHandle,
    state: &AppState,
    id: i64,
    file_path: &str,
) {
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
pub(super) fn schedule_queue_thumbnails<'a>(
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

pub(super) fn rate_limit_bps(raw: &str) -> u64 {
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

pub(super) fn effective_rate(settings: &Settings) -> u64 {
    if settings.turtle_mode {
        rate_limit_bps(&settings.turtle_rate_limit)
    } else {
        rate_limit_bps(&settings.rate_limit)
    }
}

pub(super) fn normalize_settings(settings: Settings) -> Result<Settings, String> {
    normalize_settings_inner(settings).map_err(crate::errors::tag)
}

pub(super) fn normalize_settings_inner(settings: Settings) -> Result<Settings, String> {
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
        memory_saving_mode: settings.memory_saving_mode,
    })
}

pub(super) fn normalize_options(options: DownloadOptions) -> Result<NormalizedOptions, String> {
    normalize_options_inner(options).map_err(crate::errors::tag)
}

pub(super) fn normalize_options_inner(
    options: DownloadOptions,
) -> Result<NormalizedOptions, String> {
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
pub(super) fn normalize_site_profiles(raw: &str) -> Result<String, String> {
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

pub(super) fn new_batch_id() -> String {
    crate::util::new_batch_id()
}

#[allow(clippy::too_many_arguments)]
pub(super) fn build_queue_item(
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
