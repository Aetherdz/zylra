use super::*;

#[cfg(test)]
pub fn build_download_args(item: &QueueRow, output_path: &Path) -> Result<Vec<String>, String> {
    build_download_args_with_tools(item, output_path, None)
}

#[cfg(test)]
pub fn build_download_args_with_tools(
    item: &QueueRow,
    output_path: &Path,
    app_data_dir: Option<&Path>,
) -> Result<Vec<String>, String> {
    build_download_args_with_context(item, output_path, app_data_dir, None, None, "")
}

/// Builds yt-dlp download arguments, optionally attaching request context
/// captured from the browser extension. Browser-cookie integration is only
/// allowed for manually pasted links, which have no captured request context.
pub fn build_download_args_with_context(
    item: &QueueRow,
    output_path: &Path,
    app_data_dir: Option<&Path>,
    context: Option<&crate::models::RequestContext>,
    cookies_file: Option<&Path>,
    cookies_from_browser: &str,
) -> Result<Vec<String>, String> {
    let mut args: Vec<String> = vec![
        "--ignore-config".to_string(),
        "--no-color".to_string(),
        "--newline".to_string(),
        "--progress-template".to_string(),
        PROGRESS_TEMPLATE.to_string(),
        "--no-quiet".to_string(),
        "--progress".to_string(),
        "--continue".to_string(),
        "--windows-filenames".to_string(),
        "--trim-filenames".to_string(),
        "180".to_string(),
        "--retries".to_string(),
        "10".to_string(),
        "--fragment-retries".to_string(),
        "10".to_string(),
        // yt-dlp reads in 1 KiB blocks by default, which caps throughput on
        // high-latency links. 1 MiB costs nothing and keeps the pipe full.
        "--buffer-size".to_string(),
        "1M".to_string(),
        "--socket-timeout".to_string(),
        "15".to_string(),
        // Abort and retry a format that the host is throttling instead of
        // crawling along at a few KB/s.
        "--throttled-rate".to_string(),
        "100K".to_string(),
        "--concurrent-fragments".to_string(),
        item.concurrent_fragments.to_string(),
        "--print".to_string(),
        "before_dl:ZYLRAMETA:%(extractor)s\t%(id)s\t%(title)s\t%(thumbnail)s".to_string(),
        "--print".to_string(),
        PLAN_TEMPLATE.to_string(),
        "--print".to_string(),
        "after_move:ZYLRAFILE:%(filepath)s".to_string(),
        "--no-simulate".to_string(),
        // The probe already resolved the formats; skip the extra availability
        // round-trip before the first byte.
        "--no-check-formats".to_string(),
    ];

    if let Some(dir) = app_data_dir {
        if let Some(ffmpeg) = resolve_ffmpeg(dir) {
            args.push("--ffmpeg-location".to_string());
            args.push(ffmpeg.to_string_lossy().into_owned());
        }
        if let Some(deno) = resolve_deno(dir) {
            args.push("--js-runtimes".to_string());
            args.push(format!("deno:{}", deno.to_string_lossy()));
        }
    }

    let video_fmt = item.video_format_id.trim();
    let audio_fmt = item.audio_format_id.trim();
    let is_audio_extract = matches!(
        audio_fmt.to_ascii_lowercase().as_str(),
        "mp3" | "m4a" | "opus" | "flac" | "wav"
    );
    let download_mode = item.download_mode.trim().to_ascii_lowercase();
    let mute = download_mode == "mute";
    let force_audio = download_mode == "audio";
    let explicit_video = !video_fmt.is_empty() && video_fmt != "audio_only";
    let mut audio_target: Option<String> = None;

    if explicit_video && !force_audio {
        args.push("-f".to_string());
        let selector = if mute {
            // A muted download needs no companion audio stream; if the chosen
            // video stream disappears, fall back to the best single format and
            // strip its audio afterwards.
            format!("{video_fmt}/b")
        } else if !audio_fmt.is_empty() && !is_audio_extract {
            // Never fall back to the video-only stream alone: that yields a
            // silent file. The fallback pairs the chosen video with the best
            // audio stream before trying the best combined format.
            format!("{video_fmt}+{audio_fmt}/{video_fmt}+ba/b")
        } else {
            format!("{video_fmt}+ba/b")
        };
        args.push(selector);
    } else if !mute && (force_audio || video_fmt == "audio_only" || is_audio_extract) {
        let target = if is_audio_extract {
            audio_fmt.to_ascii_lowercase()
        } else {
            "mp3".to_string()
        };
        args.push("-f".to_string());
        if !audio_fmt.is_empty() && !is_audio_extract {
            args.push(format!("{audio_fmt}/ba/b"));
        } else {
            args.push("ba/b".to_string());
        }
        args.push("-x".to_string());
        args.push("--audio-format".to_string());
        args.push(target.clone());
        args.push("--audio-quality".to_string());
        args.push("0".to_string());
        audio_target = Some(target);
    } else {
        let preset = if mute && matches!(item.preset.as_str(), "audio" | "audio_mp3" | "audio_flac")
        {
            "best"
        } else {
            item.preset.as_str()
        };
        match preset {
            "best" => {
                let selector = if mute {
                    "bv*/b".to_string()
                } else if !audio_fmt.is_empty() {
                    format!("bv*+{audio_fmt}/bv*+ba/b")
                } else {
                    "bv*+ba/b".to_string()
                };
                args.push("-f".to_string());
                args.push(selector);
            }
            "audio" | "audio_mp3" => {
                let selector = if !audio_fmt.is_empty() {
                    format!("{audio_fmt}/ba/b")
                } else {
                    "ba/b".to_string()
                };
                args.push("-f".to_string());
                args.push(selector);
                args.push("-x".to_string());
                args.push("--audio-format".to_string());
                args.push("mp3".to_string());
                args.push("--audio-quality".to_string());
                args.push("0".to_string());
                audio_target = Some("mp3".to_string());
            }
            "audio_flac" => {
                let selector = if !audio_fmt.is_empty() {
                    format!("{audio_fmt}/ba/b")
                } else {
                    "ba/b".to_string()
                };
                args.push("-f".to_string());
                args.push(selector);
                args.push("-x".to_string());
                args.push("--audio-format".to_string());
                args.push("flac".to_string());
                audio_target = Some("flac".to_string());
            }
            "360p" | "480p" | "720p" | "1080p" | "1440p" | "4k" => {
                let height = match preset {
                    "360p" => "360",
                    "480p" => "480",
                    "720p" => "720",
                    "1080p" => "1080",
                    "1440p" => "1440",
                    _ => "2160",
                };
                let selector = if mute {
                    format!("bv*[height<={height}]/b[height<={height}]/b")
                } else if !audio_fmt.is_empty() {
                    format!("bv*[height<={height}]+{audio_fmt}/bv*[height<={height}]+ba/b[height<={height}]/b")
                } else {
                    format!("bv*[height<={height}]+ba/b[height<={height}]/b")
                };
                args.push("-f".to_string());
                args.push(selector);
            }
            other => return Err(format!("unknown preset: {other}")),
        }
    }

    let audio_output = audio_target.is_some();
    let video_codec = item.video_codec.trim().to_ascii_lowercase();
    let video_container = item.video_container.trim().to_ascii_lowercase();
    let container = if audio_output {
        "auto"
    } else {
        video_container.as_str()
    };
    if !audio_output && !explicit_video {
        let sort = match video_codec.as_str() {
            "h264" | "avc" => Some("vcodec:h264"),
            "av1" | "av01" => Some("vcodec:av01"),
            _ if container == "webm" => Some("vcodec:vp9"),
            _ => None,
        };
        if let Some(sort) = sort {
            args.push("-S".to_string());
            args.push(sort.to_string());
        }
    }
    if !audio_output && container != "auto" {
        args.push("--merge-output-format".to_string());
        args.push(container.to_string());
        args.push("--remux-video".to_string());
        args.push(container.to_string());
    }
    if item.embed_metadata {
        args.push("--embed-metadata".to_string());
    }
    let cover_allowed = if audio_output {
        matches!(audio_target.as_deref(), Some("mp3") | Some("m4a"))
    } else {
        container != "webm"
    };
    if item.embed_thumbnail && cover_allowed && ffprobe_available(app_data_dir) {
        args.push("--embed-thumbnail".to_string());
        args.push("--convert-thumbnails".to_string());
        args.push("jpg".to_string());
    }

    if item.allow_playlist {
        args.push("--yes-playlist".to_string());
    } else {
        args.push("--no-playlist".to_string());
    }

    if item.download_subtitles {
        args.push("--write-subs".to_string());
        args.push("--embed-subs".to_string());
        if !item.subtitle_langs.trim().is_empty() {
            let langs: String = item
                .subtitle_langs
                .split(',')
                .map(str::trim)
                .filter(|value| {
                    !value.is_empty()
                        && value.len() <= 16
                        && value
                            .chars()
                            .all(|ch| ch.is_ascii_alphanumeric() || ch == '-' || ch == '_')
                })
                .collect::<Vec<_>>()
                .join(",");
            if !langs.is_empty() {
                args.push("--sub-langs".to_string());
                args.push(langs);
            }
        }
    }

    if item.sponsorblock_enabled {
        let flag = if item.sponsorblock_mode == "remove" {
            "--sponsorblock-remove"
        } else {
            "--sponsorblock-mark"
        };
        args.push(flag.to_string());
        args.push(item.sponsorblock_categories.clone());
    }

    if let Some(section) = build_download_section(&item.trim_start, &item.trim_end)? {
        args.push("--download-sections".to_string());
        args.push(section);
    }

    if !item.proxy.is_empty() {
        args.push("--proxy".to_string());
        args.push(item.proxy.clone());
    }

    if !item.rate_limit.is_empty() {
        args.push("--limit-rate".to_string());
        args.push(item.rate_limit.clone());
    }

    if let Some(ctx) = context {
        // The Cookie header is never passed on the command line; the caller
        // converts it into a short-lived --cookies jar with write_temp_cookies.
        let _ = &ctx.cookie;
        if has_header_control_chars(&ctx.referrer) {
            return Err("captured referrer contains control characters".to_string());
        }
        if has_header_control_chars(&ctx.user_agent) {
            return Err("captured user agent contains control characters".to_string());
        }
        let referrer = ctx.referrer.trim();
        let user_agent = ctx.user_agent.trim();
        if !referrer.is_empty() {
            args.push("--referer".to_string());
            args.push(referrer.to_string());
        }
        if !user_agent.is_empty() {
            args.push("--user-agent".to_string());
            args.push(user_agent.to_string());
        }
    } else {
        let browser = crate::validate::validate_cookies_from_browser(cookies_from_browser)?;
        if !browser.is_empty() {
            args.push("--cookies-from-browser".to_string());
            args.push(browser);
        }
    }
    if let Some(path) = cookies_file {
        args.push("--cookies".to_string());
        args.push(path.to_string_lossy().into_owned());
    }

    args.push("-o".to_string());
    args.push(output_path.to_string_lossy().into_owned());
    args.push("--".to_string());
    args.push(item.url.clone());
    Ok(args)
}
