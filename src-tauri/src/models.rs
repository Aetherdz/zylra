use serde::{Deserialize, Serialize};

/// Persisted user settings. The frontend and database both use camelCase.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    pub download_dir: String,
    pub language: String,
    pub preset: String,
    pub template: String,
    pub concurrent_fragments: u32,
    pub sponsorblock_enabled: bool,
    pub sponsorblock_mode: String,
    pub sponsorblock_categories: String,
    pub proxy: String,
    pub rate_limit: String,
    pub theme: String,
    pub accent: String,
    pub max_concurrent_downloads: u32,
    pub idm_connections: u32,
    pub smart_categories: bool,
    pub turtle_mode: bool,
    pub turtle_rate_limit: String,
    pub minimize_to_tray: bool,
    #[serde(default = "default_true")]
    pub run_in_background: bool,
    pub notify_on_complete: bool,
    pub auto_check_app_updates: bool,
    #[serde(default = "default_true")]
    pub auto_install_tools: bool,
    #[serde(default = "default_true")]
    pub auto_update_tools: bool,
    #[serde(default = "default_archive_format")]
    pub archive_default_format: String,
    #[serde(default = "default_archive_mode")]
    pub archive_default_mode: String,
    #[serde(default = "default_archive_level")]
    pub archive_default_level: String,
    #[serde(default)]
    pub archive_delete_originals: bool,
    #[serde(default = "default_archive_name")]
    pub archive_name_template: String,
    #[serde(default)]
    pub archive_split_size: String,
    #[serde(default = "default_true")]
    pub archive_verify: bool,
    #[serde(default = "default_site_profiles")]
    pub site_profiles: String,
    #[serde(default = "default_density")]
    pub density: String,
    #[serde(default = "default_video_option")]
    pub video_codec: String,
    #[serde(default = "default_video_option")]
    pub video_container: String,
    #[serde(default = "default_custom_template_style")]
    pub template_style: String,
    #[serde(default)]
    pub embed_metadata: bool,
    #[serde(default)]
    pub embed_thumbnail: bool,
    #[serde(default)]
    pub paste_starts_download: bool,
    /// Browser to pull cookies from for manually pasted yt-dlp links (`--cookies-from-browser`).
    #[serde(default)]
    pub cookies_from_browser: String,
    /// Opt-in clipboard polling for copied links; never starts downloads silently.
    #[serde(default)]
    pub clipboard_watch: bool,
    /// Linux memory saving mode: disable WebKitGTK's DMA-BUF renderer (default on).
    #[serde(default = "default_true")]
    pub memory_saving_mode: bool,
}

fn default_video_option() -> String {
    "auto".to_string()
}

fn default_custom_template_style() -> String {
    "custom".to_string()
}

fn default_true() -> bool {
    true
}

fn default_archive_format() -> String {
    "zip".to_string()
}

fn default_archive_mode() -> String {
    "batch".to_string()
}

fn default_archive_level() -> String {
    "fast".to_string()
}

fn default_archive_name() -> String {
    "batch_%(date)s".to_string()
}

fn default_site_profiles() -> String {
    "[]".to_string()
}

fn default_density() -> String {
    "comfortable".to_string()
}

/// Per-download packaging options. `password` is request-only; persisted
/// options use the password-free representation below.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ArchiveOptions {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default = "default_archive_format")]
    pub format: String,
    #[serde(default = "default_archive_mode")]
    pub mode: String,
    #[serde(default = "default_archive_level")]
    pub level: String,
    #[serde(default)]
    pub delete_originals: bool,
    #[serde(default = "default_archive_name")]
    pub name_template: String,
    /// Request-only password; the durable type excludes it entirely.
    #[serde(default, skip_serializing, skip_deserializing)]
    pub password: String,
    #[serde(default)]
    pub split_size: String,
    #[serde(default = "default_true")]
    pub verify: bool,
}

/// Durable archive settings stored alongside a queue row. The request-time
/// password is deliberately excluded from this representation.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PersistedArchiveOptions {
    pub enabled: bool,
    pub format: String,
    pub mode: String,
    pub level: String,
    pub delete_originals: bool,
    pub name_template: String,
    pub split_size: String,
    #[serde(default = "default_true")]
    pub verify: bool,
}

impl From<&ArchiveOptions> for PersistedArchiveOptions {
    fn from(options: &ArchiveOptions) -> Self {
        Self {
            enabled: options.enabled,
            format: options.format.clone(),
            mode: options.mode.clone(),
            level: options.level.clone(),
            delete_originals: options.delete_originals,
            name_template: options.name_template.clone(),
            split_size: options.split_size.clone(),
            verify: options.verify,
        }
    }
}

impl Default for ArchiveOptions {
    fn default() -> Self {
        Self {
            enabled: false,
            format: default_archive_format(),
            mode: default_archive_mode(),
            level: default_archive_level(),
            delete_originals: false,
            name_template: default_archive_name(),
            password: String::new(),
            split_size: String::new(),
            verify: true,
        }
    }
}

impl Settings {
    pub fn defaults(download_dir: String) -> Self {
        Self {
            download_dir,
            language: "en".to_string(),
            preset: "best".to_string(),
            template: "%(title)s [%(id)s].%(ext)s".to_string(),
            concurrent_fragments: 16,
            sponsorblock_enabled: false,
            sponsorblock_mode: "mark".to_string(),
            sponsorblock_categories: "sponsor,selfpromo,interaction".to_string(),
            proxy: String::new(),
            rate_limit: String::new(),
            theme: "dark".to_string(),
            accent: "coral".to_string(),
            max_concurrent_downloads: 3,
            idm_connections: 12,
            smart_categories: true,
            turtle_mode: false,
            turtle_rate_limit: "256K".to_string(),
            minimize_to_tray: false,
            run_in_background: true,
            notify_on_complete: true,
            auto_check_app_updates: true,
            auto_install_tools: true,
            auto_update_tools: true,
            archive_default_format: "zip".to_string(),
            archive_default_mode: "batch".to_string(),
            archive_default_level: "fast".to_string(),
            archive_delete_originals: false,
            archive_name_template: "batch_%(date)s".to_string(),
            archive_split_size: String::new(),
            archive_verify: true,
            site_profiles: "[]".to_string(),
            density: "comfortable".to_string(),
            video_codec: "auto".to_string(),
            video_container: "auto".to_string(),
            template_style: "classic".to_string(),
            embed_metadata: false,
            embed_thumbnail: false,
            paste_starts_download: false,
            cookies_from_browser: String::new(),
            clipboard_watch: false,
            memory_saving_mode: true,
        }
    }
}

/// Browser request context captured with a download from the extension.
/// Never logged or serialized; only stored encrypted at rest (see
/// `request_context_store`) so retries and restarts keep working.
#[derive(Clone)]
pub struct RequestContext {
    pub referrer: String,
    pub user_agent: String,
    pub cookie: String,
    /// Normalized URL the context was captured for. Headers are only attached
    /// to requests whose origin matches this URL.
    pub captured_url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadOptions {
    pub download_dir: String,
    pub preset: String,
    pub template: String,
    pub concurrent_fragments: u32,
    pub sponsorblock_enabled: bool,
    pub sponsorblock_mode: String,
    pub sponsorblock_categories: String,
    pub trim_start: String,
    pub trim_end: String,
    pub proxy: String,
    pub rate_limit: String,
    #[serde(default = "default_engine")]
    pub engine: String,
    #[serde(default)]
    pub allow_playlist: bool,
    #[serde(default)]
    pub download_subtitles: bool,
    #[serde(default)]
    pub subtitle_langs: String,
    #[serde(default)]
    pub connections: u32,
    #[serde(default)]
    pub video_format_id: String,
    #[serde(default)]
    pub audio_format_id: String,
    #[serde(default)]
    pub archive: ArchiveOptions,
    /// Unix seconds before which the queue must not start. `0` means immediately.
    #[serde(default)]
    pub scheduled_at: i64,
    #[serde(default = "default_video_option")]
    pub download_mode: String,
    #[serde(default = "default_video_option")]
    pub video_codec: String,
    #[serde(default = "default_video_option")]
    pub video_container: String,
    #[serde(default = "default_custom_template_style")]
    pub template_style: String,
    #[serde(default)]
    pub embed_metadata: bool,
    #[serde(default)]
    pub embed_thumbnail: bool,
    /// Expected file digest for verification after download (hex).
    #[serde(default)]
    pub expected_checksum: String,
    /// `auto` infers the algorithm from the digest length; `sha256`, `sha1`
    /// and `md5` require a matching digest.
    #[serde(default = "default_checksum_algorithm")]
    pub checksum_algorithm: String,
}

fn default_checksum_algorithm() -> String {
    "auto".to_string()
}

fn default_engine() -> String {
    "auto".to_string()
}

#[derive(Debug, Clone)]
pub struct NormalizedOptions {
    pub download_dir: String,
    pub preset: String,
    pub template: String,
    pub concurrent_fragments: u32,
    pub sponsorblock_enabled: bool,
    pub sponsorblock_mode: String,
    pub sponsorblock_categories: String,
    pub trim_start: String,
    pub trim_end: String,
    pub proxy: String,
    pub rate_limit: String,
    pub engine: String,
    pub allow_playlist: bool,
    pub download_subtitles: bool,
    pub subtitle_langs: String,
    pub connections: u32,
    pub video_format_id: String,
    pub audio_format_id: String,
    pub archive: ArchiveOptions,
    pub scheduled_at: i64,
    pub download_mode: String,
    pub video_codec: String,
    pub video_container: String,
    pub embed_metadata: bool,
    pub embed_thumbnail: bool,
    pub expected_checksum: Option<crate::checksum::ExpectedChecksum>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadItem {
    pub id: i64,
    pub url: String,
    pub title: String,
    pub extractor: String,
    pub video_id: String,
    pub status: String,
    pub progress: f64,
    pub speed: String,
    pub eta: String,
    pub fragment_index: Option<u32>,
    pub fragment_count: Option<u32>,
    pub file_path: String,
    pub error: String,
    pub preset: String,
    pub created_at: i64,
    pub updated_at: i64,
    pub retry_count: u32,
    pub engine: String,
    pub thumbnail_url: String,
    pub total_bytes: u64,
    pub downloaded_bytes: u64,
    pub connections: u32,
    pub speed_bps: u64,
    pub category: String,
    pub allow_playlist: bool,
    pub download_subtitles: bool,
    pub subtitle_langs: String,
    pub video_format_id: String,
    pub audio_format_id: String,
    pub batch_id: String,
    pub group_id: String,
    pub playlist_title: String,
    pub archive_state: String,
    pub archive_path: String,
    pub not_before: i64,
    #[serde(default)]
    pub scheduled: bool,
    #[serde(default)]
    pub error_code: String,
    #[serde(default)]
    pub mirrors: Vec<String>,
    /// Lowercase hex digest recorded after checksum verification succeeded.
    #[serde(default)]
    pub verified_checksum: String,
}

#[derive(Debug, Clone)]
pub struct QueueRow {
    pub id: i64,
    pub url: String,
    pub title: String,
    pub extractor: String,
    pub video_id: String,
    pub status: String,
    pub progress: f64,
    pub speed: String,
    pub eta: String,
    pub fragment_index: Option<u32>,
    pub fragment_count: Option<u32>,
    pub file_path: String,
    pub error: String,
    pub preset: String,
    pub template: String,
    pub download_dir: String,
    pub concurrent_fragments: u32,
    pub sponsorblock_enabled: bool,
    pub sponsorblock_mode: String,
    pub sponsorblock_categories: String,
    pub trim_start: String,
    pub trim_end: String,
    pub proxy: String,
    pub rate_limit: String,
    pub retry_count: u32,
    pub created_at: i64,
    pub updated_at: i64,
    pub engine: String,
    pub thumbnail_url: String,
    pub total_bytes: u64,
    pub downloaded_bytes: u64,
    pub connections: u32,
    pub speed_bps: u64,
    pub expected_sha256: String,
    pub verified_sha256: String,
    pub allow_playlist: bool,
    pub download_subtitles: bool,
    pub subtitle_langs: String,
    pub category: String,
    pub etag: String,
    pub last_modified: String,
    pub source_url: String,
    pub video_format_id: String,
    pub audio_format_id: String,
    pub batch_id: String,
    pub group_id: String,
    pub playlist_title: String,
    pub archive_json: String,
    pub archive_state: String,
    pub archive_path: String,
    pub not_before: i64,
    pub download_mode: String,
    pub video_codec: String,
    pub video_container: String,
    pub embed_metadata: bool,
    pub embed_thumbnail: bool,
    /// JSON array of alternative source URLs, normalized by the backend.
    pub mirrors: String,
}

#[derive(Debug, Clone)]
pub struct NewQueueItem {
    pub url: String,
    pub title: String,
    pub extractor: String,
    pub video_id: String,
    pub preset: String,
    pub template: String,
    pub download_dir: String,
    pub concurrent_fragments: u32,
    pub sponsorblock_enabled: bool,
    pub sponsorblock_mode: String,
    pub sponsorblock_categories: String,
    pub trim_start: String,
    pub trim_end: String,
    pub proxy: String,
    pub rate_limit: String,
    pub engine: String,
    pub thumbnail_url: String,
    pub connections: u32,
    pub allow_playlist: bool,
    pub download_subtitles: bool,
    pub subtitle_langs: String,
    pub category: String,
    pub video_format_id: String,
    pub audio_format_id: String,
    pub batch_id: String,
    pub group_id: String,
    pub playlist_title: String,
    pub archive_json: String,
    pub not_before: i64,
    pub download_mode: String,
    pub video_codec: String,
    pub video_container: String,
    pub embed_metadata: bool,
    pub embed_thumbnail: bool,
    pub expected_sha256: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SegmentRecord {
    pub index: u32,
    pub start: u64,
    pub end: u64,
    pub downloaded: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AddResult {
    pub url: String,
    pub status: String,
    pub message: String,
    pub id: Option<i64>,
    #[serde(default)]
    pub code: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AddSummary {
    pub added: usize,
    pub duplicates: usize,
    pub invalid: usize,
    pub results: Vec<AddResult>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryItem {
    pub id: i64,
    pub url: String,
    pub title: String,
    pub extractor: String,
    pub video_id: String,
    pub file_path: String,
    pub completed_at: i64,
    pub thumbnail_url: String,
}

/// Keyset cursor for history pages: the last row of the previous page in
/// `(completed_at DESC, id DESC)` order.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryCursor {
    pub completed_at: i64,
    pub id: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryPage {
    pub items: Vec<HistoryItem>,
    pub next_cursor: Option<HistoryCursor>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolInfo {
    pub name: String,
    pub found: bool,
    pub path: Option<String>,
    pub version: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BinariesReport {
    pub yt_dlp: ToolInfo,
    pub ffmpeg: ToolInfo,
    pub deno: ToolInfo,
    pub managed_yt_dlp_path: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateCheck {
    pub current_version: String,
    pub latest_version: String,
    pub update_available: bool,
    pub release_url: String,
    pub asset_name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateResult {
    pub updated: bool,
    pub version: String,
    pub path: String,
    pub backup_path: String,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppUpdateInfo {
    pub current_version: String,
    pub latest_version: String,
    pub update_available: bool,
    pub release_notes: String,
    pub published_at: String,
    pub can_auto_install: bool,
    pub asset_url: String,
    pub asset_name: String,
    pub release_url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppUpdateInstallResult {
    pub installed: bool,
    pub version: String,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeInfo {
    pub app_data_dir: String,
    pub managed_yt_dlp_path: String,
    pub default_download_dir: String,
    pub version: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DiskUsage {
    pub total_bytes: u64,
    pub available_bytes: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TelemetryItem {
    pub id: i64,
    pub speed_bps: u64,
    pub downloaded_bytes: u64,
    pub total_bytes: u64,
    pub connections: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Telemetry {
    pub total_speed_bps: u64,
    pub active_count: u32,
    pub downloaded_bytes: u64,
    pub total_bytes: u64,
    pub items: Vec<TelemetryItem>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MediaFormatOption {
    pub format_id: String,
    pub label: String,
    pub kind: String,
    pub height: Option<u32>,
    pub ext: String,
    pub vcodec: String,
    pub acodec: String,
    pub tbr_kbps: Option<u32>,
    pub filesize_bytes: Option<u64>,
    pub language: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UrlPreview {
    pub kind: String,
    pub url: String,
    pub engine: String,
    pub title: String,
    pub extractor: String,
    pub thumbnail_url: String,
    pub file_name: String,
    pub content_type: String,
    pub duration: String,
    pub size_bytes: u64,
    pub accepts_ranges: bool,
    pub requires_https: bool,
    #[serde(default)]
    pub formats: Vec<MediaFormatOption>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolInstallOutcome {
    pub name: String,
    pub status: String,
    pub version: String,
    pub path: String,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolsBootstrapReport {
    pub results: Vec<ToolInstallOutcome>,
    pub any_updated: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SubtitleTrack {
    pub label: String,
    pub language: String,
    pub vtt: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PlaybackBackend {
    Mpv,
    Html5,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MediaSourceKind {
    Queue,
    History,
}

impl MediaSourceKind {
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "queue" => Some(Self::Queue),
            "history" => Some(Self::History),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Queue => "queue",
            Self::History => "history",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MediaSourceRef {
    pub kind: MediaSourceKind,
    pub id: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MediaStreamInfo {
    pub url: String,
    pub mime: String,
    pub title: String,
    pub is_audio: bool,
    pub transcoded: bool,
    pub file_path: String,
    pub thumbnail: String,
    pub subtitles: Vec<SubtitleTrack>,
    pub backend: PlaybackBackend,
    pub source: Option<MediaSourceRef>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MpvStartOptions {
    #[serde(default)]
    pub start_seconds: f64,
    #[serde(default = "default_mpv_volume")]
    pub volume: f64,
    #[serde(default)]
    pub muted: bool,
    #[serde(default = "default_mpv_speed")]
    pub speed: f64,
    #[serde(default, rename = "loop")]
    pub loop_playback: bool,
}

fn default_mpv_volume() -> f64 {
    100.0
}

fn default_mpv_speed() -> f64 {
    1.0
}

impl Default for MpvStartOptions {
    fn default() -> Self {
        Self {
            start_seconds: 0.0,
            volume: 100.0,
            muted: false,
            speed: 1.0,
            loop_playback: false,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MpvSessionStatus {
    Starting,
    Playing,
    Paused,
    Ended,
    Error,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MpvSessionState {
    pub session_id: String,
    pub source: MediaSourceRef,
    pub is_audio: bool,
    pub has_window: bool,
    pub status: MpvSessionStatus,
    pub position: f64,
    pub duration: f64,
    pub volume: f64,
    pub muted: bool,
    pub speed: f64,
    #[serde(rename = "loop")]
    pub loop_playback: bool,
    pub fullscreen: bool,
    pub buffering: bool,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MpvExitReason {
    Stopped,
    Quit,
    Eof,
    Error,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MpvExitInfo {
    pub session_id: String,
    pub reason: MpvExitReason,
    pub position: f64,
    pub duration: f64,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MpvStatus {
    pub available: bool,
    pub path: Option<String>,
    pub version: Option<String>,
    pub session: Option<MpvSessionState>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum MpvControlAction {
    SetPaused {
        paused: bool,
    },
    Seek {
        seconds: f64,
    },
    SetVolume {
        volume: f64,
    },
    SetMuted {
        muted: bool,
    },
    SetSpeed {
        speed: f64,
    },
    SetLoop {
        #[serde(rename = "loop")]
        loop_playback: bool,
    },
    SetFullscreen {
        fullscreen: bool,
    },
    Replay {},
    ShowWindow {},
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SegmentTelemetry {
    pub index: u32,
    pub start: u64,
    pub end: u64,
    pub downloaded: u64,
    pub active: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadTelemetry {
    pub id: i64,
    pub downloaded_bytes: u64,
    pub total_bytes: u64,
    pub percent: f64,
    pub speed_bps: u64,
    pub eta: String,
    pub connections_active: u32,
    pub fragment_index: Option<u32>,
    pub fragment_count: Option<u32>,
}

/// One compression job. A batch job can span several queue rows; a link job
/// spans every item that came from the same source URL (playlist included).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ArchiveJob {
    pub id: i64,
    pub batch_id: String,
    pub group_id: String,
    pub name: String,
    pub format: String,
    pub state: String,
    pub progress: f64,
    pub total_bytes: u64,
    pub done_bytes: u64,
    pub entry_count: u32,
    pub path: String,
    pub error: String,
    pub failures: Vec<String>,
    pub created_at: i64,
    pub updated_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ArchiveProgress {
    pub job_id: i64,
    pub percent: f64,
    pub done_bytes: u64,
    pub total_bytes: u64,
    pub state: String,
    pub entries: u32,
    pub failures: Vec<String>,
}

#[cfg(test)]
mod archive_option_tests {
    use super::*;

    #[test]
    fn archive_password_is_neither_persisted_nor_loaded() {
        let value = ArchiveOptions {
            enabled: true,
            password: "private-secret".to_string(),
            ..ArchiveOptions::default()
        };
        let encoded = serde_json::to_string(&PersistedArchiveOptions::from(&value)).unwrap();
        assert!(!encoded.contains("password"));
        assert!(!encoded.contains("private-secret"));

        let loaded: ArchiveOptions = serde_json::from_str(
            r#"{"enabled":true,"format":"zip","mode":"batch","level":"fast","deleteOriginals":false,"nameTemplate":"x","splitSize":"","password":"from-old-db"}"#,
        )
        .unwrap();
        assert!(loaded.password.is_empty());
    }
}
