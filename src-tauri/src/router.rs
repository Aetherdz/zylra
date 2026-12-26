//! Smart URL router and automatic category selection.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EngineKind {
    Idm,
    Ytdlp,
}

const MEDIA_HOSTS: &[&str] = &[
    "youtube.com",
    "youtu.be",
    "youtube-nocookie.com",
    "tiktok.com",
    "twitter.com",
    "x.com",
    "instagram.com",
    "facebook.com",
    "fb.watch",
    "vimeo.com",
    "twitch.tv",
    "dailymotion.com",
    "soundcloud.com",
    "bandcamp.com",
    "reddit.com",
    "redd.it",
    "bilibili.com",
    "rumble.com",
    "odysee.com",
    "streamable.com",
    "pinterest.com",
    "linkedin.com",
    "snapchat.com",
    "threads.net",
    "vk.com",
    "ok.ru",
    "kick.com",
    "zoom.us",
    "ted.com",
];

const DIRECT_EXTENSIONS: &[&str] = &[
    "iso", "img", "zip", "7z", "rar", "tar", "gz", "xz", "bz2", "zst", "exe", "msi", "dmg", "pkg",
    "deb", "rpm", "apk", "appimage", "mp4", "mkv", "webm", "avi", "mov", "flv", "wmv", "mp3",
    "flac", "wav", "m4a", "aac", "ogg", "opus", "pdf", "epub", "mobi", "doc", "docx", "xls",
    "xlsx", "ppt", "pptx", "csv", "json", "xml", "txt", "bin", "vhd", "vmdk", "qcow2", "jar",
    "whl", "ttf", "otf", "woff2", "jpg", "jpeg", "png", "gif", "webp", "svg", "bmp", "tiff",
];

fn host_matches(host: &str, suffix: &str) -> bool {
    host == suffix || host.ends_with(&format!(".{suffix}"))
}

pub fn is_media_host(url: &str) -> bool {
    let Ok(parsed) = url::Url::parse(url) else {
        return false;
    };
    let host = parsed.host_str().unwrap_or("").to_ascii_lowercase();
    MEDIA_HOSTS.iter().any(|suffix| host_matches(&host, suffix))
}

pub fn url_extension(url: &str) -> Option<String> {
    let parsed = url::Url::parse(url).ok()?;
    let segment = parsed.path_segments()?.next_back()?;
    let (_, extension) = segment.rsplit_once('.')?;
    let extension = extension.trim().to_ascii_lowercase();
    if extension.is_empty() || extension.len() > 8 {
        None
    } else {
        Some(extension)
    }
}

/// Streaming manifests that yt-dlp understands and a plain file download
/// would only save as a playlist. Media hosts and these manifests stay on
/// yt-dlp; every other URL is tried with the multi-connection engine first,
/// because bot/CDN file links often have no extension or put it in a query.
const STREAM_EXTENSIONS: &[&str] = &["m3u8", "m3u", "mpd", "f4m", "ism", "isml"];

pub fn classify(url: &str) -> EngineKind {
    if is_media_host(url) {
        return EngineKind::Ytdlp;
    }
    match url_extension(url) {
        Some(extension) if DIRECT_EXTENSIONS.contains(&extension.as_str()) => EngineKind::Idm,
        Some(extension) if STREAM_EXTENSIONS.contains(&extension.as_str()) => EngineKind::Ytdlp,
        _ => EngineKind::Idm,
    }
}

pub fn resolve_engine(requested: &str, url: &str) -> String {
    match requested.trim().to_ascii_lowercase().as_str() {
        "idm" => "idm".to_string(),
        "ytdlp" | "yt-dlp" => "ytdlp".to_string(),
        _ => match classify(url) {
            EngineKind::Idm => "idm".to_string(),
            EngineKind::Ytdlp => "ytdlp".to_string(),
        },
    }
}

pub fn normalize_engine(raw: &str) -> Result<String, String> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "" | "auto" => Ok("auto".to_string()),
        "idm" => Ok("idm".to_string()),
        "ytdlp" | "yt-dlp" => Ok("ytdlp".to_string()),
        other => Err(format!("unknown engine: {other}")),
    }
}

pub fn category_for(url: &str, content_type: &str) -> String {
    // Media sites have no file extension in the URL; without this they all
    // landed in "Other" even though they are clearly video downloads.
    if is_media_host(url) {
        return "Videos".to_string();
    }
    let content_type = content_type.to_ascii_lowercase();
    if content_type.starts_with("video/") {
        return "Videos".to_string();
    }
    if content_type.starts_with("audio/") {
        return "Audio".to_string();
    }
    if content_type.starts_with("image/") {
        return "Images".to_string();
    }
    if content_type.contains("zip")
        || content_type.contains("compressed")
        || content_type.contains("x-7z")
        || content_type.contains("x-rar")
        || content_type.contains("x-tar")
    {
        return "Compressed".to_string();
    }
    if content_type.contains("pdf")
        || content_type.contains("word")
        || content_type.contains("excel")
        || content_type.contains("spreadsheet")
        || content_type.contains("presentation")
    {
        return "Documents".to_string();
    }
    if let Some(extension) = url_extension(url) {
        match extension.as_str() {
            "mp4" | "mkv" | "webm" | "avi" | "mov" | "flv" | "wmv" => return "Videos".to_string(),
            "mp3" | "flac" | "wav" | "m4a" | "aac" | "ogg" | "opus" => return "Audio".to_string(),
            "zip" | "7z" | "rar" | "tar" | "gz" | "xz" | "bz2" | "zst" => {
                return "Compressed".to_string()
            }
            "exe" | "msi" | "dmg" | "pkg" | "deb" | "rpm" | "apk" | "appimage" => {
                return "Programs".to_string()
            }
            "pdf" | "epub" | "mobi" | "doc" | "docx" | "xls" | "xlsx" | "ppt" | "pptx" | "csv"
            | "txt" => return "Documents".to_string(),
            "jpg" | "jpeg" | "png" | "gif" | "webp" | "svg" | "bmp" | "tiff" => {
                return "Images".to_string()
            }
            _ => {}
        }
    }
    "Other".to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn media_hosts_route_to_ytdlp() {
        assert_eq!(
            classify("https://www.youtube.com/watch?v=abc"),
            EngineKind::Ytdlp
        );
        assert_eq!(classify("https://youtu.be/abc"), EngineKind::Ytdlp);
        assert_eq!(classify("https://vm.tiktok.com/abc"), EngineKind::Ytdlp);
        assert_eq!(
            classify("https://notyoutube.com/clip.m3u8"),
            EngineKind::Ytdlp
        );
    }

    #[test]
    fn direct_files_route_to_idm() {
        assert_eq!(classify("https://example.com/ubuntu.iso"), EngineKind::Idm);
        assert_eq!(
            classify("https://example.com/archive.tar.gz"),
            EngineKind::Idm
        );
        assert_eq!(classify("https://example.com/app.deb"), EngineKind::Idm);
    }

    #[test]
    fn extensionless_and_query_links_try_idm_first() {
        // Bot/CDN links usually have no file extension or carry it in the query.
        assert_eq!(
            classify("https://cdn.example.com/file/abc123"),
            EngineKind::Idm
        );
        assert_eq!(
            classify("https://cdn.example.com/download?id=42"),
            EngineKind::Idm
        );
        assert_eq!(
            classify("https://api.telegram.org/file/bot123/document"),
            EngineKind::Idm
        );
        assert_eq!(
            classify("https://example.com/not-youtube/page"),
            EngineKind::Idm
        );
    }

    #[test]
    fn stream_manifests_stay_on_ytdlp() {
        assert_eq!(
            classify("https://cdn.example.com/live/master.m3u8?token=x"),
            EngineKind::Ytdlp
        );
        assert_eq!(
            classify("https://cdn.example.com/video/manifest.mpd"),
            EngineKind::Ytdlp
        );
    }

    #[test]
    fn explicit_engine_overrides_classification() {
        assert_eq!(
            resolve_engine("idm", "https://youtube.com/watch?v=1"),
            "idm"
        );
        assert_eq!(
            resolve_engine("ytdlp", "https://example.com/a.zip"),
            "ytdlp"
        );
        assert_eq!(resolve_engine("auto", "https://example.com/a.zip"), "idm");
        assert!(normalize_engine("nope").is_err());
    }

    #[test]
    fn categories_follow_content_type_and_extension() {
        assert_eq!(category_for("https://x/a.bin", "video/mp4"), "Videos");
        assert_eq!(category_for("https://x/a.zip", ""), "Compressed");
        assert_eq!(category_for("https://x/setup.exe", ""), "Programs");
        assert_eq!(category_for("https://x/a.pdf", ""), "Documents");
        assert_eq!(category_for("https://x/a.unknownext", ""), "Other");
    }
}
