use std::path::{Component, Path, PathBuf};

use url::Url;

const SPONSOR_CATEGORIES: &[&str] = &[
    "sponsor",
    "selfpromo",
    "interaction",
    "intro",
    "outro",
    "preview",
    "music_offtopic",
    "filler",
    "poi_highlight",
];

pub fn normalize_language(raw: &str) -> Result<String, String> {
    let normalized = raw.trim().to_ascii_lowercase().replace('_', "-");
    match normalized.as_str() {
        "en" => Ok("en".to_string()),
        "ar" => Ok("ar".to_string()),
        "ru" => Ok("ru".to_string()),
        "zh" | "zh-cn" | "zh-hans" => Ok("zh-CN".to_string()),
        "fr" => Ok("fr".to_string()),
        "hi" => Ok("hi".to_string()),
        _ => Err("language must be one of en, ar, ru, zh-CN, fr or hi".to_string()),
    }
}

pub fn validate_preset(raw: &str) -> Result<String, String> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "best" => Ok("best".to_string()),
        "audio" | "audio_mp3" => Ok("audio_mp3".to_string()),
        "audio_flac" => Ok("audio_flac".to_string()),
        "360p" => Ok("360p".to_string()),
        "480p" => Ok("480p".to_string()),
        "720p" => Ok("720p".to_string()),
        "1080p" => Ok("1080p".to_string()),
        "1440p" => Ok("1440p".to_string()),
        "4k" => Ok("4k".to_string()),
        _ => Err(format!("unknown preset: {}", raw.trim())),
    }
}

/// Ready-made filename styles offered by the composer and settings. Each one
/// resolves to a yt-dlp output template; `custom` keeps the user's template.
const TEMPLATE_STYLES: &[(&str, &str)] = &[
    ("classic", "%(title)s [%(id)s].%(ext)s"),
    ("clean", "%(title)s.%(ext)s"),
    ("creator", "%(uploader)s - %(title)s.%(ext)s"),
    ("dated", "%(upload_date)s - %(title)s.%(ext)s"),
];

pub fn validate_template_style(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim().to_ascii_lowercase();
    if trimmed.is_empty() {
        return Ok("custom".to_string());
    }
    if trimmed == "custom" || TEMPLATE_STYLES.iter().any(|(name, _)| *name == trimmed) {
        Ok(trimmed)
    } else {
        Err(format!("unknown filename style: {}", raw.trim()))
    }
}

pub fn template_for_style(style: &str) -> Option<&'static str> {
    TEMPLATE_STYLES
        .iter()
        .find(|(name, _)| *name == style.trim().to_ascii_lowercase())
        .map(|(_, template)| *template)
}

pub fn validate_download_mode(raw: &str) -> Result<String, String> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "" | "auto" => Ok("auto".to_string()),
        "audio" => Ok("audio".to_string()),
        "mute" => Ok("mute".to_string()),
        _ => Err("download mode must be auto, audio or mute".to_string()),
    }
}

pub fn validate_video_codec(raw: &str) -> Result<String, String> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "" | "auto" => Ok("auto".to_string()),
        "h264" | "avc" => Ok("h264".to_string()),
        "av1" | "av01" => Ok("av1".to_string()),
        _ => Err("video codec must be auto, h264 or av1".to_string()),
    }
}

pub fn validate_video_container(raw: &str) -> Result<String, String> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "" | "auto" => Ok("auto".to_string()),
        "mp4" => Ok("mp4".to_string()),
        "mkv" => Ok("mkv".to_string()),
        "webm" => Ok("webm".to_string()),
        _ => Err("video container must be auto, mp4, mkv or webm".to_string()),
    }
}

pub fn validate_video_preferences(
    codec_raw: &str,
    container_raw: &str,
) -> Result<(String, String), String> {
    let codec = validate_video_codec(codec_raw)?;
    let container = validate_video_container(container_raw)?;
    if container == "webm" && codec == "h264" {
        return Err("H.264 video cannot be stored in WebM; choose MP4 or MKV".to_string());
    }
    Ok((codec, container))
}

pub fn validate_format_id(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok(String::new());
    }
    if trimmed.len() > 64
        || trimmed.starts_with('-')
        || !trimmed
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '_' | '-' | '+' | '.'))
    {
        return Err("invalid media format selector".to_string());
    }
    Ok(trimmed.to_string())
}

pub fn validate_audio_format(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("auto") {
        return Ok(String::new());
    }
    match trimmed.to_ascii_lowercase().as_str() {
        "mp3" | "m4a" | "opus" | "flac" | "wav" => Ok(trimmed.to_ascii_lowercase()),
        _ => validate_format_id(trimmed),
    }
}

/// Upper bound for parallel range connections on direct downloads. Automatic
/// mode (`0`) resolves to this ceiling; the engine ramps up from four and backs
/// off per host when a server pushes back.
pub const MAX_CONNECTIONS: u32 = 32;

/// Turns the stored connection preference into the worker ceiling. `0` means
/// automatic (up to `MAX_CONNECTIONS`); explicit values stay within 1..=32.
pub fn resolve_connections(value: u32) -> u32 {
    if value == 0 {
        MAX_CONNECTIONS
    } else {
        value.clamp(1, MAX_CONNECTIONS)
    }
}

pub fn validate_connections(value: u32) -> Result<u32, String> {
    if value <= MAX_CONNECTIONS {
        Ok(value)
    } else {
        Err(format!(
            "IDM connections must be between 0 (auto) and {MAX_CONNECTIONS}"
        ))
    }
}

pub fn validate_max_concurrent(value: u32) -> Result<u32, String> {
    if (1..=6).contains(&value) {
        Ok(value)
    } else {
        Err("concurrent downloads must be between 1 and 6".to_string())
    }
}

pub fn validate_theme(raw: &str) -> Result<String, String> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "" | "dark" => Ok("dark".to_string()),
        "light" => Ok("light".to_string()),
        "system" => Ok("system".to_string()),
        _ => Err("theme must be light, dark or system".to_string()),
    }
}

pub fn validate_density(raw: &str) -> Result<String, String> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "" | "comfortable" => Ok("comfortable".to_string()),
        "compact" => Ok("compact".to_string()),
        _ => Err("density must be comfortable or compact".to_string()),
    }
}

pub fn validate_accent(raw: &str) -> Result<String, String> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "" | "coral" | "mint" | "amber" | "hum" | "brass" | "cobalt" | "folio" | "emerald"
        | "tenth" | "vermilion" | "argot" | "sky" => Ok("coral".to_string()),
        _ => Err("palette must be coral".to_string()),
    }
}

pub fn validate_subtitle_langs(raw: &str) -> Result<String, String> {
    let mut langs = Vec::new();
    for piece in raw.split(',') {
        let code = piece.trim();
        if code.is_empty() {
            continue;
        }
        if code.len() > 16
            || !code
                .chars()
                .all(|ch| ch.is_ascii_alphanumeric() || ch == '-' || ch == '_')
        {
            return Err("subtitle languages must be comma separated language codes".to_string());
        }
        if !langs.contains(&code.to_string()) {
            langs.push(code.to_string());
        }
    }
    Ok(langs.join(","))
}

pub fn validate_concurrent_fragments(value: u32) -> Result<u32, String> {
    if (1..=32).contains(&value) {
        Ok(value)
    } else {
        Err("concurrent fragments must be between 1 and 32".to_string())
    }
}

pub fn validate_id(id: i64) -> Result<i64, String> {
    if id > 0 {
        Ok(id)
    } else {
        Err("invalid download id".to_string())
    }
}

pub fn validate_download_dir(raw: &str) -> Result<PathBuf, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("download folder is empty".to_string());
    }
    let candidate = PathBuf::from(trimmed);
    if !candidate.is_absolute() {
        return Err("download folder must be an absolute path".to_string());
    }
    std::fs::create_dir_all(&candidate)
        .map_err(|error| format!("cannot create download folder: {error}"))?;
    let canonical = std::fs::canonicalize(&candidate)
        .map_err(|error| format!("cannot resolve download folder: {error}"))?;
    if !canonical.is_dir() {
        return Err("download folder is not a directory".to_string());
    }
    Ok(canonical)
}

/// File systems commonly cap a single name at 255 bytes. Reserve room for a
/// duplicate suffix (` (999)`) and the segmented temporary suffix
/// (`.part.seg`) so those can still be appended without overflowing.
const MAX_FILENAME_BYTES: usize = 255;
const DUPLICATE_SUFFIX_BYTES: usize = " (999)".len();
const PART_SUFFIX_BYTES: usize = ".part.seg".len();
const MAX_TEMPLATE_BYTES: usize = MAX_FILENAME_BYTES - DUPLICATE_SUFFIX_BYTES - PART_SUFFIX_BYTES;

/// Longest prefix of `text` that fits in `max_bytes` without splitting a
/// UTF-8 character.
fn truncate_utf8_bytes(text: &str, max_bytes: usize) -> &str {
    if text.len() <= max_bytes {
        return text;
    }
    let mut end = max_bytes;
    while end > 0 && !text.is_char_boundary(end) {
        end -= 1;
    }
    &text[..end]
}

/// Splits `name` into its stem and final extension (dot included). A leading
/// dot or a trailing dot with no extension is treated as part of the stem.
fn split_extension(name: &str) -> (&str, &str) {
    match name.rfind('.') {
        Some(index) if index > 0 && index + 1 < name.len() => (&name[..index], &name[index..]),
        _ => (name, ""),
    }
}

/// Truncates `name` to at most `max_bytes` of UTF-8, keeping the extension
/// when it fits with room for at least one stem character.
fn truncate_name_bytes(name: &str, max_bytes: usize) -> String {
    if name.len() <= max_bytes {
        return name.to_string();
    }
    let (stem, extension) = split_extension(name);
    if !extension.is_empty() && extension.len() < max_bytes {
        let stem_budget = max_bytes - extension.len();
        let truncated_stem = truncate_utf8_bytes(stem, stem_budget)
            .trim_end_matches(|ch: char| ch == '.' || ch.is_whitespace());
        if !truncated_stem.is_empty() {
            return format!("{truncated_stem}{extension}");
        }
    }
    truncate_utf8_bytes(name, max_bytes)
        .trim_end_matches(|ch: char| ch == '.' || ch.is_whitespace())
        .to_string()
}

pub fn sanitize_template(raw: &str) -> Result<String, String> {
    let raw_trimmed = raw.trim();
    if raw_trimmed.is_empty()
        || raw_trimmed
            .chars()
            .all(|ch| ch == '.' || ch.is_whitespace())
    {
        return Err("filename template is empty".to_string());
    }
    let mut output = String::with_capacity(raw.len());
    for ch in raw.chars() {
        if ch.is_control() {
            continue;
        }
        match ch {
            '/' | '\\' => output.push('-'),
            '<' | '>' | ':' | '"' | '|' | '?' | '*' => output.push('_'),
            _ => output.push(ch),
        }
    }
    while output.contains("..") {
        output = output.replace("..", "_");
    }
    // Strip any mix of dots and whitespace from both ends; trimming only one
    // class at a time can leave a trailing dot after the other is removed.
    let mut cleaned = output
        .trim_matches(|ch: char| ch == '.' || ch.is_whitespace())
        .to_string();
    // Windows refuses CON/NUL/COM1-style device names; prefixing keeps the
    // file name recognizable instead of dropping the whole transfer to a
    // fallback. Checked before truncation so a long extension cannot hide it.
    let stem = cleaned.split('.').next().unwrap_or(&cleaned).to_string();
    if is_reserved_windows_name(&stem) {
        cleaned.insert(0, '_');
    }
    if cleaned.len() > MAX_TEMPLATE_BYTES {
        cleaned = truncate_name_bytes(&cleaned, MAX_TEMPLATE_BYTES);
    }
    // A boundary cut can surface a reserved stem (for example `CONx` cut to
    // `CON`); prefix it again and stay inside the byte budget.
    let stem = cleaned.split('.').next().unwrap_or(&cleaned).to_string();
    if is_reserved_windows_name(&stem) {
        cleaned.insert(0, '_');
        if cleaned.len() > MAX_TEMPLATE_BYTES {
            // Drop bytes from the end so the reserved stem and its `_` prefix
            // stay intact instead of re-splitting a huge synthetic extension.
            cleaned = truncate_utf8_bytes(&cleaned, MAX_TEMPLATE_BYTES)
                .trim_end_matches(|ch: char| ch == '.' || ch.is_whitespace())
                .to_string();
        }
    }
    if cleaned.is_empty() {
        return Err("filename template is empty".to_string());
    }
    if cleaned.contains('/') || cleaned.contains('\\') {
        return Err("filename template contains a path separator".to_string());
    }
    let mut components = Path::new(&cleaned).components();
    match (components.next(), components.next()) {
        (Some(Component::Normal(_)), None) => Ok(cleaned),
        _ => Err("filename template must be a single file name".to_string()),
    }
}

pub fn build_output_path(download_dir: &str, template: &str) -> Result<PathBuf, String> {
    let base = Path::new(download_dir);
    if !base.is_absolute() {
        return Err("download folder must be absolute".to_string());
    }
    let name = sanitize_template(template)?;
    let path = base.join(&name);
    if path.parent() != Some(base) {
        return Err("filename template escapes the download folder".to_string());
    }
    Ok(path)
}

#[allow(dead_code)]
pub struct TemplateContext<'a> {
    pub title: &'a str,
    pub id: &'a str,
    pub extractor: &'a str,
    pub uploader: &'a str,
    pub ext: &'a str,
    pub resolution: &'a str,
    pub playlist: &'a str,
    pub date: &'a str,
    pub batch: &'a str,
}

#[allow(dead_code)]
pub fn render_template(template: &str, context: &TemplateContext<'_>) -> String {
    let replacements = [
        ("%(title)s", context.title),
        ("%(id)s", context.id),
        ("%(extractor)s", context.extractor),
        ("%(uploader)s", context.uploader),
        ("%(ext)s", context.ext),
        ("%(resolution)s", context.resolution),
        ("%(playlist)s", context.playlist),
        ("%(date)s", context.date),
        ("%(batch)s", context.batch),
    ];
    let mut rendered = template.to_string();
    for (token, value) in replacements {
        rendered = rendered.replace(token, value);
    }
    rendered
}

/// Archive formats the packaging pipeline can write without external tools.
pub fn validate_archive_format(raw: &str) -> Result<String, String> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "zip" => Ok("zip".to_string()),
        "7z" | "sevenz" => Ok("sevenz".to_string()),
        "tar.gz" | "targz" | "tgz" => Ok("targz".to_string()),
        other => Err(format!("unknown archive format: {other}")),
    }
}

pub fn validate_archive_mode(raw: &str) -> Result<String, String> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "batch" => Ok("batch".to_string()),
        "link" => Ok("link".to_string()),
        other => Err(format!("unknown archive mode: {other}")),
    }
}

pub fn validate_archive_level(raw: &str) -> Result<String, String> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "store" => Ok("store".to_string()),
        "fast" => Ok("fast".to_string()),
        "normal" => Ok("normal".to_string()),
        "maximum" => Ok("maximum".to_string()),
        other => Err(format!("unknown compression level: {other}")),
    }
}

pub fn validate_archive_password(raw: &str) -> Result<String, String> {
    if raw.chars().count() > 128 {
        return Err("archive password is too long".to_string());
    }
    if raw.chars().any(|ch| ch.is_control()) {
        return Err("archive password contains control characters".to_string());
    }
    Ok(raw.to_string())
}

/// Parses a human size such as `500MB`, `1.5G` or `2 GiB` into bytes.
/// An empty string means "no split".
pub fn parse_size_bytes(raw: &str) -> Result<u64, String> {
    let compact: String = raw.chars().filter(|ch| !ch.is_whitespace()).collect();
    if compact.is_empty() {
        return Ok(0);
    }
    let upper = compact.to_ascii_uppercase();
    let trimmed = upper
        .trim_end_matches("IB")
        .trim_end_matches('B')
        .to_string();
    let split_at = trimmed
        .find(|ch: char| ch.is_ascii_alphabetic())
        .unwrap_or(trimmed.len());
    let (number, unit) = trimmed.split_at(split_at);
    let value: f64 = number
        .parse()
        .map_err(|_| "split size must look like 500MB or 2GB".to_string())?;
    if !value.is_finite() || value <= 0.0 {
        return Err("split size must be greater than zero".to_string());
    }
    let multiplier: f64 = match unit {
        "" | "K" => 1_000.0,
        "M" => 1_000_000.0,
        "G" => 1_000_000_000.0,
        "T" => 1_000_000_000_000.0,
        _ => return Err("split size unit must be KB, MB, GB or TB".to_string()),
    };
    let bytes = value * multiplier;
    if bytes < 64.0 * 1024.0 {
        return Err("split size must be at least 64KB".to_string());
    }
    Ok(bytes as u64)
}

pub fn validate_split_size(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    parse_size_bytes(trimmed)?;
    Ok(trimmed.to_string())
}

pub(crate) fn is_reserved_windows_name(stem: &str) -> bool {
    let upper = stem.trim_end_matches(['.', ' ']).to_ascii_uppercase();
    if matches!(upper.as_str(), "CON" | "PRN" | "AUX" | "NUL") {
        return true;
    }
    let bytes = upper.as_bytes();
    // Compare raw bytes: `upper[..3]` would panic when a 4-byte name is not
    // ASCII at a char boundary (for example an emoji or replacement glyph).
    bytes.len() == 4
        && (bytes.starts_with(b"COM") || bytes.starts_with(b"LPT"))
        && matches!(bytes[3], b'1'..=b'9')
}

/// Archive names are single file names with no path components. Tokens such as
/// `%(playlist)s` survive this pass and are expanded later; the expanded value
/// goes through the same function again before it touches the filesystem.
pub fn sanitize_archive_name(raw: &str) -> Result<String, String> {
    let raw_trimmed = raw.trim();
    if raw_trimmed.is_empty()
        || raw_trimmed
            .chars()
            .all(|ch| ch == '.' || ch.is_whitespace())
    {
        return Err("archive name is empty".to_string());
    }
    let mut output = String::with_capacity(raw.len());
    for ch in raw.chars() {
        if ch.is_control() {
            continue;
        }
        match ch {
            '/' | '\\' => output.push('-'),
            '<' | '>' | ':' | '"' | '|' | '?' | '*' => output.push('_'),
            _ => output.push(ch),
        }
    }
    while output.contains("..") {
        output = output.replace("..", "_");
    }
    let mut cleaned = output
        .trim_matches(|ch: char| ch == '.' || ch.is_whitespace())
        .to_string();
    if cleaned.chars().count() > 120 {
        cleaned = cleaned.chars().take(120).collect();
        cleaned = cleaned
            .trim_end_matches(|ch: char| ch == '.' || ch.is_whitespace())
            .to_string();
    }
    if cleaned.is_empty() {
        return Err("archive name is empty".to_string());
    }
    let stem = cleaned.split('.').next().unwrap_or(&cleaned).to_string();
    if is_reserved_windows_name(&stem) {
        return Err("archive name is reserved on Windows".to_string());
    }
    if cleaned.contains('/') || cleaned.contains('\\') {
        return Err("archive name contains a path separator".to_string());
    }
    let mut components = Path::new(&cleaned).components();
    match (components.next(), components.next()) {
        (Some(Component::Normal(_)), None) => Ok(cleaned),
        _ => Err("archive name must be a single file name".to_string()),
    }
}

pub fn validate_url(raw: &str) -> Result<Url, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("URL is empty".to_string());
    }
    if trimmed.len() > 8192 {
        return Err("URL is too long".to_string());
    }
    if trimmed
        .get(..5)
        .is_some_and(|prefix| prefix.eq_ignore_ascii_case("file:"))
    {
        return Err("file:// URLs are blocked".to_string());
    }
    let url = Url::parse(trimmed).map_err(|_| "URL is not valid".to_string())?;
    let scheme = url.scheme().to_ascii_lowercase();
    if scheme == "file" {
        return Err("file:// URLs are blocked".to_string());
    }
    if scheme != "http" && scheme != "https" {
        return Err("only http:// and https:// URLs are allowed".to_string());
    }
    if url.host_str().is_none() {
        return Err("URL has no host".to_string());
    }
    if !url.username().is_empty() || url.password().is_some() {
        return Err("URLs with embedded credentials are not allowed".to_string());
    }
    Ok(url)
}

pub fn parse_zylra_link(raw: &str) -> Result<Vec<String>, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("deep link is empty".to_string());
    }
    let url = Url::parse(trimmed).map_err(|_| "deep link is not a valid URL".to_string())?;
    if !url.scheme().eq_ignore_ascii_case("zylra") {
        return Err("deep link must use the zylra:// scheme".to_string());
    }
    let host = url.host_str().unwrap_or("").trim().to_ascii_lowercase();
    let path_action = url
        .path()
        .trim_matches('/')
        .split('/')
        .next()
        .unwrap_or("")
        .to_ascii_lowercase();
    let action = if host.is_empty() { path_action } else { host };
    if action != "add" && action != "download" {
        return Err("unsupported zylra:// action".to_string());
    }
    let mut urls: Vec<String> = Vec::new();
    for (key, value) in url.query_pairs() {
        if key != "url" {
            continue;
        }
        let candidate = value.trim().to_string();
        if candidate.is_empty() {
            continue;
        }
        validate_url(&candidate)?;
        if !urls.contains(&candidate) {
            urls.push(candidate);
        }
    }
    if urls.is_empty() {
        return Err("deep link contains no url parameter".to_string());
    }
    if urls.len() > 50 {
        return Err("deep link contains too many URLs".to_string());
    }
    Ok(urls)
}

pub fn validate_sponsorblock(
    enabled: bool,
    mode: &str,
    categories: &str,
) -> Result<(String, String), String> {
    let normalized_mode = match mode.trim().to_ascii_lowercase().as_str() {
        "" if !enabled => "mark".to_string(),
        "mark" => "mark".to_string(),
        "remove" => "remove".to_string(),
        _ => return Err("SponsorBlock mode must be mark or remove".to_string()),
    };
    let mut normalized = Vec::new();
    for piece in categories.split(',') {
        let category = piece.trim().to_ascii_lowercase();
        if category.is_empty() {
            continue;
        }
        if !SPONSOR_CATEGORIES.contains(&category.as_str()) {
            return Err(format!("unknown SponsorBlock category: {category}"));
        }
        if !normalized.contains(&category) {
            normalized.push(category);
        }
    }
    if enabled && normalized.is_empty() {
        return Err("at least one SponsorBlock category is required".to_string());
    }
    Ok((normalized_mode, normalized.join(",")))
}

/// Allowlisted browsers yt-dlp can read saved cookies from. The strict match
/// prevents arbitrary strings from reaching `--cookies-from-browser`.
pub fn validate_cookies_from_browser(value: &str) -> Result<String, String> {
    let normalized = value.trim().to_ascii_lowercase();
    if normalized.is_empty() {
        return Ok(String::new());
    }
    match normalized.as_str() {
        "brave" | "chrome" | "chromium" | "edge" | "firefox" | "opera" | "safari" | "vivaldi"
        | "whale" => Ok(normalized),
        _ => Err(format!("unsupported browser for cookies: {}", value.trim())),
    }
}

pub fn validate_proxy(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok(String::new());
    }
    if trimmed.chars().any(|ch| ch.is_control()) {
        return Err("proxy contains control characters".to_string());
    }
    let url = Url::parse(trimmed).map_err(|_| "proxy URL is not valid".to_string())?;
    match url.scheme().to_ascii_lowercase().as_str() {
        "http" | "https" | "socks4" | "socks4a" | "socks5" | "socks5h" => {}
        _ => return Err("proxy scheme is not supported".to_string()),
    }
    if url.host_str().is_none() {
        return Err("proxy URL has no host".to_string());
    }
    Ok(url.to_string())
}

pub fn validate_rate_limit(raw: &str) -> Result<String, String> {
    let compact: String = raw.chars().filter(|ch| !ch.is_whitespace()).collect();
    if compact.is_empty() {
        return Ok(String::new());
    }
    let upper = compact.to_ascii_uppercase();
    let (number, unit) = if upper
        .chars()
        .last()
        .is_some_and(|ch| ch.is_ascii_alphabetic())
    {
        let split_at = upper.len() - 1;
        (&upper[..split_at], &upper[split_at..])
    } else {
        (upper.as_str(), "")
    };
    if !matches!(unit, "" | "K" | "M" | "G" | "T") {
        return Err("speed limit unit must be K, M, G or T".to_string());
    }
    let value: f64 = number
        .parse()
        .map_err(|_| "speed limit must start with a number".to_string())?;
    if !value.is_finite() || value <= 0.0 {
        return Err("speed limit must be greater than zero".to_string());
    }
    Ok(upper)
}

pub fn parse_time_seconds(raw: &str) -> Result<f64, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("time is empty".to_string());
    }
    let parts: Vec<&str> = trimmed.split(':').collect();
    if parts.len() > 3 {
        return Err("time has too many parts".to_string());
    }
    let mut total = 0.0_f64;
    for (index, part) in parts.iter().enumerate() {
        if part.is_empty() {
            return Err("time contains an empty part".to_string());
        }
        let value: f64 = part
            .parse()
            .map_err(|_| "time must contain numbers".to_string())?;
        if !value.is_finite() || value < 0.0 {
            return Err("time must be a finite positive value".to_string());
        }
        if index > 0 && value >= 60.0 {
            return Err("minutes and seconds must be below 60".to_string());
        }
        total = total * 60.0 + value;
    }
    Ok(total)
}

fn format_time(seconds: f64) -> String {
    let total_ms = (seconds * 1000.0).round() as u64;
    let millis = total_ms % 1000;
    let total_seconds = total_ms / 1000;
    let secs = total_seconds % 60;
    let mins = (total_seconds / 60) % 60;
    let hours = total_seconds / 3600;
    if millis > 0 {
        format!("{hours:02}:{mins:02}:{secs:02}.{millis:03}")
    } else {
        format!("{hours:02}:{mins:02}:{secs:02}")
    }
}

pub fn build_download_section(start: &str, end: &str) -> Result<Option<String>, String> {
    let start = start.trim();
    let end = end.trim();
    if start.is_empty() && end.is_empty() {
        return Ok(None);
    }
    if start.is_empty() || end.is_empty() {
        return Err("both trim start and end are required".to_string());
    }
    let start_seconds = parse_time_seconds(start)?;
    let end_seconds = parse_time_seconds(end)?;
    if start_seconds >= end_seconds {
        return Err("trim start must be before trim end".to_string());
    }
    Ok(Some(format!(
        "*{}-{}",
        format_time(start_seconds),
        format_time(end_seconds)
    )))
}

#[allow(dead_code)]
pub fn duplicate_decision(
    existing_extractor: &str,
    existing_id: &str,
    extractor: &str,
    video_id: &str,
) -> bool {
    !existing_extractor.is_empty()
        && !existing_id.is_empty()
        && !extractor.is_empty()
        && !video_id.is_empty()
        && existing_extractor.eq_ignore_ascii_case(extractor)
        && existing_id == video_id
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn language_codes_normalize() {
        assert_eq!(normalize_language("en").unwrap(), "en");
        assert_eq!(normalize_language(" AR ").unwrap(), "ar");
        assert_eq!(normalize_language("ru").unwrap(), "ru");
        assert_eq!(normalize_language("zh-cn").unwrap(), "zh-CN");
        assert_eq!(normalize_language("zh_CN").unwrap(), "zh-CN");
        assert_eq!(normalize_language("zh").unwrap(), "zh-CN");
        assert_eq!(normalize_language("fr").unwrap(), "fr");
        assert_eq!(normalize_language("hi").unwrap(), "hi");
        assert!(normalize_language("de").is_err());
        assert!(normalize_language("zh-TW").is_err());
    }

    #[test]
    fn accent_validation_ships_only_coral() {
        for raw in [
            "",
            "coral",
            " Coral ",
            "mint",
            "amber",
            "hum",
            "brass",
            "cobalt",
            "folio",
            "emerald",
            "tenth",
            "vermilion",
            "argot",
            "sky",
        ] {
            assert_eq!(validate_accent(raw).unwrap(), "coral");
        }
        assert_eq!(
            validate_accent("rainbow").unwrap_err(),
            "palette must be coral"
        );
    }

    #[test]
    fn theme_validation_defaults_to_dark() {
        assert_eq!(validate_theme("").unwrap(), "dark");
        assert_eq!(validate_theme(" DARK ").unwrap(), "dark");
        assert_eq!(validate_theme("light").unwrap(), "light");
        assert_eq!(validate_theme("system").unwrap(), "system");
        assert_eq!(
            validate_theme("sepia").unwrap_err(),
            "theme must be light, dark or system"
        );
    }

    #[test]
    fn video_and_mode_preferences_normalize() {
        assert_eq!(validate_download_mode("Audio").unwrap(), "audio");
        assert_eq!(validate_download_mode("mute").unwrap(), "mute");
        assert!(validate_download_mode("silent").is_err());
        assert_eq!(validate_video_codec("H264").unwrap(), "h264");
        assert_eq!(validate_video_codec("av01").unwrap(), "av1");
        assert!(validate_video_codec("h265").is_err());
        assert_eq!(validate_video_container("MP4").unwrap(), "mp4");
        assert!(validate_video_container("avi").is_err());
        assert!(validate_video_preferences("h264", "webm").is_err());
        assert_eq!(
            validate_video_preferences("av1", "mp4").unwrap(),
            ("av1".to_string(), "mp4".to_string())
        );
        assert_eq!(validate_template_style("Creator").unwrap(), "creator");
        assert_eq!(validate_template_style("").unwrap(), "custom");
        assert!(validate_template_style("chaos").is_err());
        assert_eq!(
            template_for_style("classic").unwrap(),
            "%(title)s [%(id)s].%(ext)s"
        );
        assert!(template_for_style("custom").is_none());
    }

    #[test]
    fn sanitize_strips_separators_and_traversal() {
        let cleaned = sanitize_template("../evil/path/%(title)s?.mp4").unwrap();
        assert!(!cleaned.contains('/'));
        assert!(!cleaned.contains('\\'));
        assert!(!cleaned.contains(".."));
        assert!(cleaned.contains("%(title)s"));
        assert!(!cleaned.contains('?'));
    }

    #[test]
    fn sanitize_limits_length() {
        let cleaned = sanitize_template(&"a".repeat(500)).unwrap();
        assert_eq!(cleaned.len(), MAX_TEMPLATE_BYTES);
        assert_eq!(cleaned.chars().count(), MAX_TEMPLATE_BYTES);
    }

    #[test]
    fn sanitize_long_name_keeps_extension_and_reserves_suffixes() {
        let cleaned = sanitize_template(&format!("{}.mp4", "a".repeat(500))).unwrap();
        assert_eq!(cleaned.len(), MAX_TEMPLATE_BYTES);
        assert!(cleaned.ends_with(".mp4"));
        let stem = cleaned.strip_suffix(".mp4").unwrap();
        let duplicate = format!("{stem} (999).mp4.part.seg");
        assert_eq!(duplicate.len(), 255);
        assert!(duplicate.len() <= MAX_FILENAME_BYTES);

        let no_ext = sanitize_template(&"a".repeat(500)).unwrap();
        assert_eq!(format!("{no_ext} (999).part.seg").len(), 255);
    }

    #[test]
    fn sanitize_truncates_multibyte_names_on_char_boundary() {
        let cleaned = sanitize_template(&format!("{}.mp4", "ع".repeat(200))).unwrap();
        assert_eq!(cleaned.len(), MAX_TEMPLATE_BYTES);
        assert!(cleaned.ends_with(".mp4"));
        assert_eq!(cleaned.matches('ع').count(), 118);
        assert_eq!(sanitize_template(&cleaned).unwrap(), cleaned);

        // 3-byte characters cannot exactly fill the remaining budget; the
        // result must stay on a boundary and below the byte limit.
        let cleaned = sanitize_template(&format!("{}.webm", "文".repeat(200))).unwrap();
        assert_eq!(cleaned.len(), 239);
        assert!(cleaned.len() <= MAX_TEMPLATE_BYTES);
        assert!(cleaned.ends_with(".webm"));
        assert_eq!(cleaned.matches('文').count(), 78);
        assert_eq!(sanitize_template(&cleaned).unwrap(), cleaned);

        // 4-byte characters with no extension.
        let cleaned = sanitize_template(&"😀".repeat(200)).unwrap();
        assert_eq!(cleaned.len(), MAX_TEMPLATE_BYTES);
        assert_eq!(cleaned.matches('😀').count(), 60);
        assert_eq!(sanitize_template(&cleaned).unwrap(), cleaned);
    }

    #[test]
    fn sanitize_truncation_does_not_create_reserved_device_name() {
        // The stem budget is 3 bytes, so `CONx` would truncate to the
        // reserved Windows device name `CON`.
        let cleaned = sanitize_template(&format!("CONx.{}", "x".repeat(236))).unwrap();
        assert!(cleaned.len() <= MAX_TEMPLATE_BYTES);
        let stem = cleaned.split('.').next().unwrap();
        assert!(!is_reserved_windows_name(stem));
        assert!(stem.starts_with('_'));
        assert_eq!(sanitize_template(&cleaned).unwrap(), cleaned);
    }

    #[test]
    fn sanitize_rejects_empty_template() {
        assert!(sanitize_template("   ").is_err());
        assert!(sanitize_template("...").is_err());
    }

    #[test]
    fn sanitize_prefixes_windows_reserved_names() {
        assert_eq!(sanitize_template("CON").unwrap(), "_CON");
        assert_eq!(sanitize_template("nul.txt").unwrap(), "_nul.txt");
        assert_eq!(sanitize_template("com1").unwrap(), "_com1");
        assert_eq!(sanitize_template("COM0.txt").unwrap(), "COM0.txt");
        let long_reserved = sanitize_template(&format!("CON.{}", "x".repeat(300))).unwrap();
        assert_eq!(long_reserved.len(), MAX_TEMPLATE_BYTES);
        assert!(long_reserved.starts_with("_CON."));
        // Four-byte multibyte names must not be sliced at a non-char boundary.
        assert_eq!(sanitize_template("😀").unwrap(), "😀");
        assert_eq!(sanitize_template("abé").unwrap(), "abé");
    }

    #[test]
    fn sanitize_strips_mixed_trailing_dots_and_spaces() {
        assert_eq!(sanitize_template("report. .").unwrap(), "report");
        assert_eq!(sanitize_template("report . .").unwrap(), "report");
        assert_eq!(sanitize_template("report.\u{00a0}").unwrap(), "report");
        assert_eq!(sanitize_archive_name("archive. .").unwrap(), "archive");
        let long = sanitize_template(&format!("{}. .", "a".repeat(179))).unwrap();
        assert_eq!(long, "a".repeat(179));
    }

    #[test]
    fn output_path_stays_inside_download_folder() {
        let dir = if cfg!(windows) { "C:\\tmp" } else { "/tmp" };
        let path = build_output_path(dir, "../../etc/passwd").unwrap();
        assert_eq!(path.parent(), Some(Path::new(dir)));
        let name = path.file_name().unwrap().to_string_lossy();
        assert!(!name.contains('/'));
        assert!(!name.contains('\\'));
    }

    #[test]
    fn template_render_replaces_known_tokens() {
        let rendered = render_template(
            "%(title)s [%(id)s] (%(extractor)s).%(ext)s",
            &TemplateContext {
                title: "A video",
                id: "abc123",
                extractor: "youtube",
                uploader: "Someone",
                ext: "mp4",
                resolution: "1080p",
                playlist: "Series",
                date: "2026-12-09",
                batch: "b1",
            },
        );
        assert_eq!(rendered, "A video [abc123] (youtube).mp4");
    }

    #[test]
    fn archive_name_blocks_traversal_and_reserved_names() {
        let cleaned = sanitize_archive_name("../../etc/batch_%(date)s").unwrap();
        assert!(!cleaned.contains('/'));
        assert!(!cleaned.contains(".."));
        assert!(sanitize_archive_name("CON.zip").is_err());
        assert!(sanitize_archive_name("com1").is_err());
        assert!(sanitize_archive_name("...").is_err());
        assert!(
            sanitize_archive_name(&"x".repeat(400))
                .unwrap()
                .chars()
                .count()
                <= 120
        );
    }

    #[test]
    fn archive_options_are_normalized() {
        assert_eq!(validate_archive_format("ZIP").unwrap(), "zip");
        assert_eq!(validate_archive_format("7z").unwrap(), "sevenz");
        assert_eq!(validate_archive_format("tar.gz").unwrap(), "targz");
        assert!(validate_archive_format("rar").is_err());
        assert_eq!(validate_archive_mode("link").unwrap(), "link");
        assert!(validate_archive_mode("nope").is_err());
        assert_eq!(validate_archive_level("Maximum").unwrap(), "maximum");
        assert!(validate_archive_level("ultra").is_err());
        assert!(validate_archive_password("ok").is_ok());
        assert!(validate_archive_password("bad\u{0}pass").is_err());
    }

    #[test]
    fn split_sizes_parse_to_bytes() {
        assert_eq!(parse_size_bytes("").unwrap(), 0);
        assert_eq!(parse_size_bytes("2GB").unwrap(), 2_000_000_000);
        assert_eq!(parse_size_bytes("500 MB").unwrap(), 500_000_000);
        assert_eq!(parse_size_bytes("1.5GiB").unwrap(), 1_500_000_000);
        assert!(parse_size_bytes("2XB").is_err());
        assert!(parse_size_bytes("abc").is_err());
        assert!(parse_size_bytes("1KB").is_err());
    }

    #[test]
    fn url_validation_allows_http_and_https() {
        assert!(validate_url("https://example.com/watch?v=1").is_ok());
        assert!(validate_url("http://example.com/a").is_ok());
    }

    #[test]
    fn url_validation_blocks_file_and_other_schemes() {
        assert!(validate_url("file:///etc/passwd").is_err());
        assert!(validate_url("FILE:///etc/passwd").is_err());
        assert!(validate_url("javascript:alert(1)").is_err());
        assert!(validate_url("ftp://example.com/a").is_err());
        assert!(validate_url("https://user:pass@example.com/a").is_err());
    }

    #[test]
    fn deep_link_parses_and_validates() {
        let urls =
            parse_zylra_link("zylra://add?url=https%3A%2F%2Fexample.com%2Fwatch%3Fv%3D1").unwrap();
        assert_eq!(urls, vec!["https://example.com/watch?v=1".to_string()]);
        let urls = parse_zylra_link(
            "zylra://download?url=https://example.com/a&url=https://example.com/b",
        )
        .unwrap();
        assert_eq!(urls.len(), 2);
    }

    #[test]
    fn deep_link_rejects_bad_input() {
        assert!(parse_zylra_link("zylra://add?url=file%3A%2F%2F%2Fetc%2Fpasswd").is_err());
        assert!(parse_zylra_link("zylra://remove?url=https://example.com").is_err());
        assert!(parse_zylra_link("https://example.com").is_err());
        assert!(parse_zylra_link("zylra://add").is_err());
    }

    #[test]
    fn duplicate_detection_uses_extractor_and_id() {
        assert!(duplicate_decision("youtube", "abc", "YouTube", "abc"));
        assert!(!duplicate_decision("youtube", "abc", "youtube", "def"));
        assert!(!duplicate_decision("", "", "youtube", "abc"));
        assert!(!duplicate_decision("vimeo", "abc", "youtube", "abc"));
    }

    #[test]
    fn connections_are_automatic_up_to_32() {
        assert_eq!(validate_connections(0).unwrap(), 0);
        assert_eq!(validate_connections(1).unwrap(), 1);
        assert_eq!(validate_connections(32).unwrap(), 32);
        assert!(validate_connections(33).is_err());
        assert_eq!(resolve_connections(0), 32);
        assert_eq!(resolve_connections(16), 16);
        assert_eq!(resolve_connections(32), 32);
        assert_eq!(resolve_connections(64), 32);
    }

    #[test]
    fn rate_limit_validation() {
        assert_eq!(validate_rate_limit("2m").unwrap(), "2M");
        assert_eq!(validate_rate_limit("500K").unwrap(), "500K");
        assert_eq!(validate_rate_limit("").unwrap(), "");
        assert!(validate_rate_limit("0M").is_err());
        assert!(validate_rate_limit("2X").is_err());
        assert!(validate_rate_limit("fast").is_err());
    }

    #[test]
    fn cookies_from_browser_validation() {
        assert_eq!(validate_cookies_from_browser("").unwrap(), "");
        assert_eq!(validate_cookies_from_browser("   ").unwrap(), "");
        assert_eq!(
            validate_cookies_from_browser(" Firefox ").unwrap(),
            "firefox"
        );
        for browser in [
            "brave", "chrome", "chromium", "edge", "firefox", "opera", "safari", "vivaldi", "whale",
        ] {
            assert_eq!(
                validate_cookies_from_browser(&browser.to_ascii_uppercase()).unwrap(),
                browser
            );
        }
        assert_eq!(
            validate_cookies_from_browser("lynx").unwrap_err(),
            "unsupported browser for cookies: lynx"
        );
        assert!(validate_cookies_from_browser("firefox --profile /tmp").is_err());
        assert!(validate_cookies_from_browser("firefox\r\n--evil").is_err());
    }

    #[test]
    fn proxy_validation() {
        assert_eq!(validate_proxy("").unwrap(), "");
        assert!(validate_proxy("socks5://127.0.0.1:1080").is_ok());
        assert!(validate_proxy("http://proxy.example:8080").is_ok());
        assert!(validate_proxy("ftp://proxy.example:21").is_err());
        assert!(validate_proxy("not a url").is_err());
    }

    #[test]
    fn sponsorblock_validation() {
        let (mode, categories) =
            validate_sponsorblock(true, "remove", "sponsor, intro,sponsor").unwrap();
        assert_eq!(mode, "remove");
        assert_eq!(categories, "sponsor,intro");
        assert!(validate_sponsorblock(true, "mark", "").is_err());
        assert!(validate_sponsorblock(true, "mark", "unknown").is_err());
    }

    #[test]
    fn time_and_sections_validation() {
        assert_eq!(parse_time_seconds("90").unwrap(), 90.0);
        assert_eq!(parse_time_seconds("1:30").unwrap(), 90.0);
        assert_eq!(parse_time_seconds("01:01:01").unwrap(), 3661.0);
        assert!(parse_time_seconds("1:99").is_err());
        assert_eq!(
            build_download_section("00:00:10", "00:01:00")
                .unwrap()
                .unwrap(),
            "*00:00:10-00:01:00"
        );
        assert!(build_download_section("", "00:01:00").is_err());
        assert!(build_download_section("00:02:00", "00:01:00").is_err());
        assert!(build_download_section("", "").unwrap().is_none());
    }
}
