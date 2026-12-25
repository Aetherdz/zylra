use super::*;

pub(super) const SETTINGS_SELECT: &str =
    "SELECT download_dir, language, preset, template, concurrent_fragments,
            sponsorblock_enabled, sponsorblock_mode, sponsorblock_categories,
            proxy, rate_limit, theme, accent, max_concurrent_downloads, idm_connections,
            smart_categories, turtle_mode, turtle_rate_limit, minimize_to_tray,
            notify_on_complete, auto_check_app_updates, auto_install_tools, auto_update_tools,
            archive_default_format, archive_default_mode, archive_default_level,
            archive_delete_originals, archive_name_template, archive_split_size,
            archive_verify, site_profiles, run_in_background, density,
            video_codec, video_container, template_style, embed_metadata,
            embed_thumbnail, paste_starts_download, cookies_from_browser, clipboard_watch,
            memory_saving_mode
     FROM settings WHERE id = 1";

pub(super) const SETTINGS_WRITE: &str = "INSERT OR REPLACE INTO settings
     (id, download_dir, language, preset, template, concurrent_fragments,
      sponsorblock_enabled, sponsorblock_mode, sponsorblock_categories,
      proxy, rate_limit, theme, accent, max_concurrent_downloads, idm_connections,
      smart_categories, turtle_mode, turtle_rate_limit, minimize_to_tray,
      notify_on_complete, auto_check_app_updates, auto_install_tools, auto_update_tools,
      archive_default_format, archive_default_mode, archive_default_level,
      archive_delete_originals, archive_name_template, archive_split_size,
      archive_verify, site_profiles, run_in_background, density,
      video_codec, video_container, template_style, embed_metadata,
      embed_thumbnail, paste_starts_download, cookies_from_browser, clipboard_watch,
      memory_saving_mode)
     VALUES (1, ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14,
             ?15, ?16, ?17, ?18, ?19, ?20, ?21, ?22, ?23, ?24, ?25, ?26, ?27,
             ?28, ?29, ?30, ?31, ?32, ?33, ?34, ?35, ?36, ?37, ?38, ?39, ?40, ?41)";

pub(super) fn read_settings(row: &Row<'_>) -> rusqlite::Result<Settings> {
    Ok(Settings {
        download_dir: row.get(0)?,
        language: row.get(1)?,
        preset: row.get(2)?,
        template: row.get(3)?,
        concurrent_fragments: row.get(4)?,
        sponsorblock_enabled: row.get(5)?,
        sponsorblock_mode: row.get(6)?,
        sponsorblock_categories: row.get(7)?,
        proxy: row.get(8)?,
        rate_limit: row.get(9)?,
        theme: row.get(10)?,
        accent: row.get(11)?,
        max_concurrent_downloads: row.get(12)?,
        idm_connections: row.get(13)?,
        smart_categories: row.get(14)?,
        turtle_mode: row.get(15)?,
        turtle_rate_limit: row.get(16)?,
        minimize_to_tray: row.get(17)?,
        notify_on_complete: row.get(18)?,
        auto_check_app_updates: row.get(19)?,
        auto_install_tools: row.get(20)?,
        auto_update_tools: row.get(21)?,
        archive_default_format: row.get(22)?,
        archive_default_mode: row.get(23)?,
        archive_default_level: row.get(24)?,
        archive_delete_originals: row.get(25)?,
        archive_name_template: row.get(26)?,
        archive_split_size: row.get(27)?,
        archive_verify: row.get(28)?,
        site_profiles: row.get(29)?,
        run_in_background: row.get(30)?,
        density: row.get(31)?,
        video_codec: row.get(32)?,
        video_container: row.get(33)?,
        template_style: row.get(34)?,
        embed_metadata: row.get(35)?,
        embed_thumbnail: row.get(36)?,
        paste_starts_download: row.get(37)?,
        cookies_from_browser: row.get(38)?,
        clipboard_watch: row.get(39)?,
        memory_saving_mode: row.get(40)?,
    })
}

pub(super) fn write_settings_params(settings: &Settings) -> [&dyn rusqlite::ToSql; 41] {
    [
        &settings.download_dir,
        &settings.language,
        &settings.preset,
        &settings.template,
        &settings.concurrent_fragments,
        &settings.sponsorblock_enabled,
        &settings.sponsorblock_mode,
        &settings.sponsorblock_categories,
        &settings.proxy,
        &settings.rate_limit,
        &settings.theme,
        &settings.accent,
        &settings.max_concurrent_downloads,
        &settings.idm_connections,
        &settings.smart_categories,
        &settings.turtle_mode,
        &settings.turtle_rate_limit,
        &settings.minimize_to_tray,
        &settings.notify_on_complete,
        &settings.auto_check_app_updates,
        &settings.auto_install_tools,
        &settings.auto_update_tools,
        &settings.archive_default_format,
        &settings.archive_default_mode,
        &settings.archive_default_level,
        &settings.archive_delete_originals,
        &settings.archive_name_template,
        &settings.archive_split_size,
        &settings.archive_verify,
        &settings.site_profiles,
        &settings.run_in_background,
        &settings.density,
        &settings.video_codec,
        &settings.video_container,
        &settings.template_style,
        &settings.embed_metadata,
        &settings.embed_thumbnail,
        &settings.paste_starts_download,
        &settings.cookies_from_browser,
        &settings.clipboard_watch,
        &settings.memory_saving_mode,
    ]
}

/// Metadata written back after a probe: the validator pair, final source URL
/// and the transfer shape the engine should reuse on resume.
pub struct EngineInfo<'a> {
    pub engine: &'a str,
    pub etag: &'a str,
    pub last_modified: &'a str,
    pub source_url: &'a str,
    pub total_bytes: u64,
    pub connections: u32,
}

/// One row of the batched progress flush. `final_write` relaxes the status
/// guard so a pause that already updated the row still persists its last
/// pending progress.
pub struct ProgressWrite {
    pub id: i64,
    pub downloaded_bytes: u64,
    pub total_bytes: u64,
    pub percent: f64,
    pub speed_bps: u64,
    pub speed_label: String,
    pub eta: String,
    pub fragment_index: Option<u32>,
    pub fragment_count: Option<u32>,
    pub connections: Option<u32>,
    pub segments: Option<Vec<SegmentRecord>>,
    pub final_write: bool,
}
