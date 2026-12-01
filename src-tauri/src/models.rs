use serde::{Deserialize, Serialize};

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
pub struct RuntimeInfo {
    pub app_data_dir: String,
    pub managed_yt_dlp_path: String,
    pub default_download_dir: String,
}
