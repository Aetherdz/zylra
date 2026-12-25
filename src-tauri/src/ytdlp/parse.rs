use super::*;

pub fn parse_metadata_line(line: &str) -> Option<ProbeMetadata> {
    let rest = line.trim().strip_prefix("ZYLRAMETA:")?;
    // The download marker appends `%(thumbnail)s` as a fourth field. Old
    // three-field lines (and titles containing tabs) still parse: the last
    // field is only the thumbnail when it looks like a URL, and yt-dlp's "NA"
    // placeholder for a missing thumbnail is dropped.
    let (head, thumbnail) = if rest.matches('\t').count() >= 3 {
        match rest.rsplit_once('\t') {
            Some((head, tail))
                if tail.trim().starts_with("https://") || tail.trim().starts_with("http://") =>
            {
                (head, tail.trim().to_string())
            }
            Some((head, _)) if !head.is_empty() => (head, String::new()),
            _ => (rest, String::new()),
        }
    } else {
        (rest, String::new())
    };
    let mut parts = head.splitn(3, '\t');
    let extractor = parts.next().unwrap_or("").trim().to_string();
    let id = parts.next().unwrap_or("").trim().to_string();
    let title = parts.next().unwrap_or("").trim().to_string();
    if extractor.is_empty() && id.is_empty() && title.is_empty() {
        return None;
    }
    Some(ProbeMetadata {
        extractor,
        id,
        title,
        thumbnail,
        duration: String::new(),
    })
}

pub fn parse_destination_line(line: &str) -> Option<String> {
    let rest = line.trim().strip_prefix("[download]")?.trim_start();
    if let Some(path) = rest.strip_prefix("Destination:") {
        let path = path.trim();
        if !path.is_empty() {
            return Some(path.to_string());
        }
    }
    if let Some(path) = rest.strip_suffix("has already been downloaded") {
        let path = path.trim();
        if !path.is_empty() {
            return Some(path.to_string());
        }
    }
    None
}

pub fn parse_file_line(line: &str) -> Option<String> {
    let rest = line.trim().strip_prefix("ZYLRAFILE:")?.trim();
    if rest.is_empty() {
        None
    } else {
        Some(rest.to_string())
    }
}

/// Final media path reported by a yt-dlp post-processor. When a later
/// post-processing step fails (for example cover embedding without ffprobe)
/// yt-dlp never prints `after_move:ZYLRAFILE`, but the merged or extracted file
/// is already on disk and must be kept instead of re-downloaded.
pub fn parse_postprocess_file_line(line: &str) -> Option<String> {
    let trimmed = line.trim();
    if let Some(rest) = trimmed.strip_prefix("[Merger] Merging formats into \"") {
        if let Some(path) = rest.strip_suffix('"').map(str::trim) {
            if !path.is_empty() {
                return Some(path.to_string());
            }
        }
    }
    for marker in [
        "[ExtractAudio] Destination: ",
        "[VideoRemuxer] Destination: ",
        "[VideoConvertor] Destination: ",
    ] {
        if let Some(path) = trimmed.strip_prefix(marker).map(str::trim) {
            if !path.is_empty() {
                return Some(path.to_string());
            }
        }
    }
    None
}

pub const PROGRESS_TEMPLATE: &str = "download:ZYLRAPROG:%(progress._percent_str)s|%(progress._speed_str)s|%(progress._eta_str)s|%(progress.fragment_index)s|%(progress.fragment_count)s|%(progress.downloaded_bytes)s|%(progress.total_bytes)s|%(progress.total_bytes_estimate)s|%(progress.status)s|%(info.format_id)s";

/// Printed once per item right before the first byte. Up to four requested
/// streams cover video+audio merges (presets and explicit format picks); the
/// final three fields describe a single-format download.
pub const PLAN_TEMPLATE: &str = "before_dl:ZYLRAPLAN:%(requested_formats.0.format_id)s|%(requested_formats.0.filesize)s|%(requested_formats.0.filesize_approx)s|%(requested_formats.1.format_id)s|%(requested_formats.1.filesize)s|%(requested_formats.1.filesize_approx)s|%(requested_formats.2.format_id)s|%(requested_formats.2.filesize)s|%(requested_formats.2.filesize_approx)s|%(requested_formats.3.format_id)s|%(requested_formats.3.filesize)s|%(requested_formats.3.filesize_approx)s|%(format_id)s|%(filesize)s|%(filesize_approx)s";

pub fn parse_plan_line(line: &str) -> Option<DownloadPlan> {
    let trimmed = line.trim();
    let trimmed = trimmed
        .strip_prefix("[download]")
        .map(str::trim_start)
        .unwrap_or(trimmed);
    let rest = trimmed.strip_prefix("ZYLRAPLAN:")?;
    let parts: Vec<&str> = rest.split('|').collect();
    if parts.len() < 3 {
        return None;
    }
    let mut streams = Vec::new();
    let requested_fields = parts.len() - 3;
    let requested_count = requested_fields / 3;
    for index in 0..requested_count {
        let base = index * 3;
        let Some(format_id) = clean_progress_field(parts[base]) else {
            continue;
        };
        let exact = parse_optional_bytes(parts[base + 1]);
        let approximate = parse_optional_bytes(parts[base + 2]);
        let (total_bytes, total_exact) = match exact {
            Some(bytes) => (Some(bytes), true),
            None => (approximate, false),
        };
        streams.push(PlanStream {
            format_id,
            total_bytes,
            total_exact,
        });
    }
    let top = &parts[parts.len() - 3..];
    let top_format = clean_progress_field(top[0]);
    let top_exact = parse_optional_bytes(top[1]);
    let top_approx = parse_optional_bytes(top[2]);
    let (top_size, top_size_exact) = match top_exact {
        Some(bytes) => (Some(bytes), true),
        None => (top_approx, false),
    };
    if streams.is_empty() {
        if let Some(format_id) = top_format {
            streams.push(PlanStream {
                format_id,
                total_bytes: top_size,
                total_exact: top_size_exact,
            });
        }
    }
    if streams.is_empty() {
        return None;
    }
    let total_bytes = if streams.iter().all(|stream| stream.total_bytes.is_some()) {
        Some(
            streams
                .iter()
                .filter_map(|stream| stream.total_bytes)
                .sum::<u64>(),
        )
    } else {
        top_size
    };
    Some(DownloadPlan {
        streams,
        total_bytes,
    })
}

pub(super) fn clean_progress_field(raw: &str) -> Option<String> {
    let value = raw.trim();
    if value.is_empty()
        || value.eq_ignore_ascii_case("na")
        || value.eq_ignore_ascii_case("n/a")
        || value.eq_ignore_ascii_case("none")
        || value.to_ascii_lowercase().starts_with("unknown")
    {
        None
    } else {
        Some(value.to_string())
    }
}

pub fn parse_speed_bps(raw: &str) -> u64 {
    let compact: String = raw.chars().filter(|ch| !ch.is_whitespace()).collect();
    if compact.is_empty() {
        return 0;
    }
    let split_at = compact
        .find(|ch: char| ch.is_ascii_alphabetic())
        .unwrap_or(compact.len());
    let (number, unit) = compact.split_at(split_at);
    let Ok(value) = number.trim_end_matches('/').parse::<f64>() else {
        return 0;
    };
    let multiplier: f64 = match unit.trim_end_matches("/s").to_ascii_uppercase().as_str() {
        "B" | "" => 1.0,
        "K" | "KB" => 1_000.0,
        "KIB" => 1024.0,
        "M" | "MB" => 1_000_000.0,
        "MIB" => 1024.0 * 1024.0,
        "G" | "GB" => 1_000_000_000.0,
        "GIB" => 1024.0 * 1024.0 * 1024.0,
        "T" | "TB" => 1_000_000_000_000.0,
        "TIB" => 1024.0 * 1024.0 * 1024.0 * 1024.0,
        _ => 1.0,
    };
    if !value.is_finite() || value <= 0.0 {
        return 0;
    }
    (value * multiplier) as u64
}

pub fn parse_progress_marker(line: &str) -> Option<ProgressUpdate> {
    let trimmed = line.trim();
    let trimmed = trimmed
        .strip_prefix("[download]")
        .map(str::trim_start)
        .unwrap_or(trimmed);
    let rest = trimmed.strip_prefix("ZYLRAPROG:")?;
    let mut parts = rest.split('|');
    let percent = parts
        .next()?
        .trim()
        .trim_end_matches('%')
        .trim()
        .parse::<f64>()
        .ok()?;
    if !percent.is_finite() {
        return None;
    }
    let speed = clean_progress_field(parts.next().unwrap_or(""));
    let eta = clean_progress_field(parts.next().unwrap_or(""));
    let fragment_index = parts
        .next()
        .and_then(|value| value.trim().parse::<u32>().ok());
    let fragment_count = parts
        .next()
        .and_then(|value| value.trim().parse::<u32>().ok());
    let speed_bps = speed.as_deref().map(parse_speed_bps).unwrap_or(0);
    let downloaded_bytes = parse_optional_bytes(parts.next().unwrap_or(""));
    let total_bytes = parse_optional_bytes(parts.next().unwrap_or(""));
    let total_bytes_estimate = parse_optional_bytes(parts.next().unwrap_or(""));
    let status =
        clean_progress_field(parts.next().unwrap_or("")).map(|value| value.to_ascii_lowercase());
    let format_id = clean_progress_field(parts.next().unwrap_or(""));
    Some(ProgressUpdate {
        percent: percent.clamp(0.0, 100.0),
        speed,
        eta,
        fragment_index,
        fragment_count,
        speed_bps,
        downloaded_bytes,
        total_bytes,
        total_bytes_estimate,
        format_id,
        status,
    })
}

pub(super) fn parse_optional_bytes(raw: &str) -> Option<u64> {
    let value = raw.trim();
    if value.is_empty() {
        return None;
    }
    let parsed = value.parse::<f64>().ok()?;
    if !parsed.is_finite() || parsed <= 0.0 {
        return None;
    }
    Some(parsed as u64)
}

pub fn parse_progress_line(line: &str) -> Option<ProgressUpdate> {
    let rest = line.trim_start().strip_prefix("[download]")?.trim_start();
    let tokens: Vec<&str> = rest.split_whitespace().collect();
    let percent_token = tokens.iter().find(|token| token.ends_with('%'))?;
    let percent: f64 = percent_token.trim_end_matches('%').parse().ok()?;
    if !percent.is_finite() {
        return None;
    }

    let mut speed = None;
    if let Some(position) = tokens.iter().position(|token| *token == "at") {
        if let Some(next) = tokens.get(position + 1) {
            if !next.eq_ignore_ascii_case("unknown")
                && !next.eq_ignore_ascii_case("eta")
                && !next.starts_with('(')
            {
                speed = Some((*next).to_string());
            }
        }
    }

    let mut eta = None;
    if let Some(position) = tokens.iter().position(|token| *token == "ETA") {
        if let Some(next) = tokens.get(position + 1) {
            if !next.eq_ignore_ascii_case("unknown") && !next.starts_with('(') {
                eta = Some((*next).to_string());
            }
        }
    }

    let mut fragment_index = None;
    let mut fragment_count = None;
    if let Some(position) = tokens.iter().position(|token| *token == "(frag") {
        if let Some(pair) = tokens.get(position + 1) {
            let pair = pair.trim_end_matches(')');
            let mut parts = pair.split('/');
            if let (Some(index), Some(count)) = (parts.next(), parts.next()) {
                if let (Ok(index), Ok(count)) = (index.parse::<u32>(), count.parse::<u32>()) {
                    fragment_index = Some(index);
                    fragment_count = Some(count);
                }
            }
        }
    }

    let speed_bps = speed.as_deref().map(parse_speed_bps).unwrap_or(0);
    Some(ProgressUpdate {
        percent: percent.clamp(0.0, 100.0),
        speed,
        eta,
        fragment_index,
        fragment_count,
        speed_bps,
        downloaded_bytes: None,
        total_bytes: None,
        total_bytes_estimate: None,
        format_id: None,
        status: None,
    })
}
