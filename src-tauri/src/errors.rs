//! One error vocabulary shared by the desktop UI, the queue database and the
//! extension bridge.
//!
//! Backend results keep their human-readable detail (useful in logs and
//! tooltips) and prefix it with a stable dotted code:
//!
//! `url.invalid: only http:// and https:// URLs are allowed`
//!
//! The frontend translates the code to the active language while keeping the
//! detail for the tooltip. New callers (including a future local API) can rely
//! on the exact same codes and [`classify`] fallback.

/// Builds the shared `code: detail` representation.
pub fn raise(code: &str, detail: impl AsRef<str>) -> String {
    format!("{code}: {}", detail.as_ref().trim())
}

/// Splits a tagged error back into `(code, detail)`. Untagged legacy strings
/// return `None`.
pub fn parse(raw: &str) -> Option<(&str, &str)> {
    let (code, detail) = raw.split_once(':')?;
    if code.is_empty() || code.len() > 48 {
        return None;
    }
    let mut chars = code.chars();
    let first = chars.next()?;
    if !first.is_ascii_lowercase() {
        return None;
    }
    if !chars.all(|ch| ch.is_ascii_lowercase() || ch.is_ascii_digit() || ch == '_' || ch == '.') {
        return None;
    }
    if !code.contains('.') {
        return None;
    }
    let detail = detail.trim_start();
    Some((code, detail))
}

/// Returns a tagged error, classifying legacy plain messages on the way.
pub fn tag(raw: impl Into<String>) -> String {
    let raw = raw.into();
    if parse(&raw).is_some() {
        return raw;
    }
    let (code, detail) = classify(&raw);
    raise(&code, detail)
}

/// Maps backend, yt-dlp and IDM messages onto the stable code set. Tagged
/// `code: detail` input is returned split without re-classifying.
pub fn classify(raw: &str) -> (String, String) {
    if let Some((code, detail)) = parse(raw) {
        return (code.to_string(), detail.to_string());
    }
    let trimmed = raw.trim();
    let lower = trimmed.to_ascii_lowercase();

    let code = if lower.contains("html_page")
        || lower.contains("html page")
        || lower.contains("html instead of")
    {
        "download.html_page"
    } else if lower.contains("backend-unavailable") || lower.contains("backend is not available") {
        "backend.unavailable"
    } else if lower.contains("rejected the download range")
        || lower.contains("rejected a segment range")
        || lower.contains("range not satisfiable")
        || lower.contains("range_not_satisfiable")
        || lower.contains("download range rejected")
    {
        "download.range_rejected"
    } else if lower.contains("yt-dlp was not found") || lower.contains("yt-dlp is not available") {
        "tool.ytdlp_missing"
    } else if lower.contains("cannot start yt-dlp") || lower.contains("spawn yt-dlp") {
        "tool.spawn_failed"
    } else if lower.contains("no space left") {
        "disk.full"
    } else if lower.contains("http status 401")
        || lower.contains("http status 403")
        || lower.contains("http status 410")
        || lower.contains("http status 451")
        // Chunk responses are reported as `... with HTTP 403 Forbidden`
        // (no "status" word) and must still map to an expired/revoked link.
        || lower.contains("with http 401")
        || lower.contains("with http 403")
        || lower.contains("with http 410")
        || lower.contains("with http 451")
    {
        "download.link_expired"
    } else if lower.contains("yt-dlp exited")
        || lower.contains("could not wait for yt-dlp")
        || lower.contains("cannot capture yt-dlp")
    {
        if lower.contains("ffmpeg")
            || lower.contains("postprocess")
            || lower.contains("post-process")
            || lower.contains("remux")
            || lower.contains("embed")
            || lower.contains("merg")
        {
            "download.postprocess_failed"
        } else if lower.contains("unsupported url")
            || lower.contains("no video formats")
            || lower.contains("unable to extract")
            || lower.contains("is not a valid url")
            || lower.contains("video unavailable")
            || lower.contains("private video")
            || lower.contains("sign in")
            || lower.contains("http error 404")
        {
            "extractor.failed"
        } else if lower.contains("timed out")
            || lower.contains("timeout")
            || lower.contains("connection")
            || lower.contains("network")
            || lower.contains("getaddrinfo")
            || lower.contains("name resolution")
            || lower.contains("ssl")
            || lower.contains("proxy")
        {
            "network.failed"
        } else {
            "download.failed"
        }
    } else if lower.contains("network")
        || lower.contains("timed out")
        || lower.contains("timeout")
        || lower.contains("connection refused")
        || lower.contains("name resolution")
        || lower.contains("getaddrinfo")
        || lower.contains("ssl")
    {
        "network.failed"
    } else if lower.contains("unsupported url")
        || lower.contains("unable to extract")
        || lower.contains("no video formats")
        || lower.contains("video unavailable")
        || lower.contains("private video")
    {
        "extractor.failed"
    } else if lower.contains("too many urls") {
        "url.too_many"
    } else if lower.contains("duplicate") || lower.contains("already in the queue") {
        "queue.duplicate"
    } else if lower.contains("only queued or active")
        || lower.contains("can be paused")
        || lower.contains("cannot be paused")
    {
        "download.not_pausable"
    } else if lower.contains("cannot be resumed") {
        "download.not_resumable"
    } else if lower.contains("can be retried") {
        "download.not_retryable"
    } else if lower.contains("can be restarted")
        || lower.contains("cannot be restarted")
        || lower.contains("restarted from zero")
    {
        "download.not_restartable"
    } else if lower.contains("not found") || lower.contains("no longer in the queue") {
        "download.not_found"
    } else if lower.contains("download folder")
        || lower.contains("download directory")
        || lower.contains("download location")
    {
        "setting.download_dir"
    } else if lower.contains("proxy") {
        "setting.proxy"
    } else if lower.contains("archive") || lower.contains("packaging") {
        "archive.failed"
    } else if lower.contains("template") || lower.contains("filename") {
        "setting.template"
    } else if lower.contains("video codec")
        || lower.contains("video container")
        || (lower.contains("h.264") && lower.contains("webm"))
        || lower.contains("cannot be stored in webm")
    {
        "setting.video"
    } else if lower.contains("post-processing")
        || lower.contains("postprocessing")
        || lower.contains("post-processor")
        || lower.contains("ffmpeg")
    {
        "download.postprocess_failed"
    } else if lower.contains("url")
        || lower.contains("http://")
        || lower.contains("https://")
        || lower.contains("deep link")
    {
        "url.invalid"
    } else if lower.contains("setting")
        || lower.contains("preset")
        || lower.contains("language")
        || lower.contains("theme")
        || lower.contains("palette")
        || lower.contains("density")
        || lower.contains("concurrency")
        || lower.contains("connections")
        || lower.contains("sponsorblock")
        || lower.contains("speed limit")
        || lower.contains("split size")
        || lower.contains("trim")
        || lower.contains("subtitle")
        || lower.contains("download mode")
        || lower.contains("format selector")
        || lower.contains("unknown engine")
        || lower.contains("site profiles")
    {
        "setting.invalid"
    } else {
        "error.generic"
    };

    (code.to_string(), trimmed.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tagged_errors_round_trip() {
        let tagged = raise("url.invalid", "only http:// and https:// URLs are allowed");
        assert_eq!(
            parse(&tagged),
            Some(("url.invalid", "only http:// and https:// URLs are allowed"))
        );
        assert_eq!(
            tag("https://example.com"),
            "url.invalid: https://example.com"
        );
        // Already tagged values are never classified twice.
        assert_eq!(tag(tagged.clone()), tagged);
    }

    #[test]
    fn legacy_messages_map_to_stable_codes() {
        assert_eq!(
            classify("yt-dlp was not found and automatic installation failed").0,
            "tool.ytdlp_missing"
        );
        assert_eq!(
            classify("yt-dlp exited with status 1\nERROR: Unsupported URL: https://example.com").0,
            "extractor.failed"
        );
        assert_eq!(
            classify("yt-dlp exited with status 1\nffmpeg postprocessing failed").0,
            "download.postprocess_failed"
        );
        assert_eq!(
            classify("only failed or canceled downloads can be retried").0,
            "download.not_retryable"
        );
        assert_eq!(
            classify("only failed, canceled or paused downloads can be restarted from zero").0,
            "download.not_restartable"
        );
        assert_eq!(
            classify("server rejected a segment range").0,
            "download.range_rejected"
        );
        assert_eq!(
            classify("download.range_rejected: server rejected the download range (HTTP 416)").0,
            "download.range_rejected"
        );
        assert_eq!(classify("unknown preset: ultra").0, "setting.invalid");
        assert_eq!(classify("download not found").0, "download.not_found");
        assert_eq!(
            classify("download failed with HTTP status 410").0,
            "download.link_expired"
        );
        assert_eq!(
            classify("segment failed with HTTP 403 Forbidden").0,
            "download.link_expired"
        );
        assert_eq!(
            classify("download failed with HTTP 403 Forbidden").0,
            "download.link_expired"
        );
        assert_eq!(
            classify("segment 2 failed with HTTP 451 Unavailable For Legal Reasons").0,
            "download.link_expired"
        );
        assert_eq!(
            classify("The proxy scheme is not supported").0,
            "setting.proxy"
        );
        assert_eq!(
            classify("video codec must be auto, h264 or av1").0,
            "setting.video"
        );
        assert_eq!(
            classify("H.264 video cannot be stored in WebM; choose MP4 or MKV").0,
            "setting.video"
        );
        assert_eq!(
            classify("download mode must be auto, audio or mute").0,
            "setting.invalid"
        );
        assert_eq!(
            classify("invalid media format selector").0,
            "setting.invalid"
        );
        assert_eq!(classify("unknown engine: xyz").0, "setting.invalid");
        assert_eq!(
            classify("archive name template is empty").0,
            "archive.failed"
        );
        assert_eq!(
            classify("download.postprocess_failed: ffmpeg is required to remove audio").0,
            "download.postprocess_failed"
        );
        assert_eq!(
            classify("tool.ffmpeg_missing: ffmpeg is required to remove audio").0,
            "tool.ffmpeg_missing"
        );
        assert_eq!(
            classify("the server returned an HTML page instead of a file").0,
            "download.html_page"
        );
        assert_eq!(
            classify("server answered with an html_page").0,
            "download.html_page"
        );
        assert_eq!(
            tag("the server returned an HTML page instead of a file"),
            "download.html_page: the server returned an HTML page instead of a file"
        );
        assert_eq!(
            classify("download.html_page: the server returned an HTML page instead of a file").0,
            "download.html_page"
        );
        assert_eq!(
            classify("something completely unexpected").0,
            "error.generic"
        );
        assert!(parse("cannot open database: disk error").is_none());
        assert!(parse("http://example.com").is_none());
    }
}
