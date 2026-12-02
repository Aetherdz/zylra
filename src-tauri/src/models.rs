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
    pub notify_on_complete: bool,
    pub auto_check_app_updates: bool,
    #[serde(default = "default_true")]
    pub auto_install_tools: bool,
    #[serde(default = "default_true")]
    pub auto_update_tools: bool,
}

fn default_true() -> bool {
    true
}

impl Settings {
    pub fn defaults(download_dir: String) -> Self {
        Self {
            download_dir,
            language: "en".to_string(),
            preset: "best".to_string(),
            template: "%(title)s [%(id)s].%(ext)s".to_string(),
            concurrent_fragments: 4,
            sponsorblock_enabled: false,
            sponsorblock_mode: "mark".to_string(),
            sponsorblock_categories: "sponsor,selfpromo,interaction".to_string(),
            proxy: String::new(),
            rate_limit: String::new(),
            theme: "dark".to_string(),
            accent: "emerald".to_string(),
            max_concurrent_downloads: 3,
            idm_connections: 8,
            smart_categories: true,
            turtle_mode: false,
            turtle_rate_limit: "256K".to_string(),
            minimize_to_tray: false,
            notify_on_complete: true,
            auto_check_app_updates: true,
            auto_install_tools: true,
            auto_update_tools: true,
        }
    }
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
    pub source_url: String,
    pub video_format_id: String,
    pub audio_format_id: String,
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
pub struct MediaStreamInfo {
    pub url: String,
    pub mime: String,
    pub title: String,
    pub is_audio: bool,
    pub transcoded: bool,
    pub file_path: String,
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

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadTelemetry {
    pub id: i64,
    pub downloaded_bytes: u64,
    pub total_bytes: u64,
    pub speed_bps: u64,
    pub connections_active: u32,
    pub segments: Vec<SegmentTelemetry>,
}
