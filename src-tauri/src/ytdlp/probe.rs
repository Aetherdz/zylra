use super::*;

pub fn build_probe_args(url: &str) -> Vec<String> {
    vec![
        "--ignore-config".to_string(),
        "--no-color".to_string(),
        "--no-warnings".to_string(),
        "--no-playlist".to_string(),
        "--skip-download".to_string(),
        "--print".to_string(),
        "%(extractor)s\t%(id)s\t%(title)s\t%(thumbnail)s\t%(duration_string)s".to_string(),
        "--".to_string(),
        url.to_string(),
    ]
}

pub fn parse_probe_output(stdout: &str) -> Option<ProbeMetadata> {
    for line in stdout.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let mut parts = line.splitn(5, '\t');
        let extractor = parts.next().unwrap_or("").trim().to_string();
        let id = parts.next().unwrap_or("").trim().to_string();
        let title = parts.next().unwrap_or("").trim().to_string();
        let thumbnail = parts.next().unwrap_or("").trim().to_string();
        let duration = parts.next().unwrap_or("").trim().to_string();
        if extractor.is_empty() && id.is_empty() && title.is_empty() {
            continue;
        }
        return Some(ProbeMetadata {
            extractor,
            id,
            title,
            thumbnail,
            duration,
        });
    }
    None
}

pub fn probe_url(binary: &Path, url: &str) -> Option<ProbeMetadata> {
    let args = build_probe_args(url);
    let output = run_with_timeout(binary, &args, Duration::from_secs(15))?;
    parse_probe_output(&String::from_utf8_lossy(&output.stdout))
}

/// One entry of a playlist, resolved with `--flat-playlist` so enumeration is
/// fast and does not download anything.
#[derive(Debug, Clone, PartialEq)]
pub struct PlaylistEntry {
    pub url: String,
    pub title: String,
    pub extractor: String,
    pub video_id: String,
}

pub fn build_flat_playlist_args(url: &str) -> Vec<String> {
    vec![
        "--ignore-config".to_string(),
        "--no-color".to_string(),
        "--no-warnings".to_string(),
        "--flat-playlist".to_string(),
        "--skip-download".to_string(),
        "-J".to_string(),
        "--".to_string(),
        url.to_string(),
    ]
}

/// Enumerates the videos in a playlist URL and returns the playlist title with
/// its entries. Returns empty values when the URL is not a playlist, yt-dlp is
/// missing, or enumeration fails.
///
/// The JSON document is parsed straight from the child's stdout pipe and
/// unknown fields are skipped as they stream past, so a large playlist does not
/// have to fit in the bounded probe buffer (or as a full JSON tree in memory).
pub fn probe_playlist_with_title(binary: &Path, url: &str) -> (String, Vec<PlaylistEntry>) {
    let args = build_flat_playlist_args(url);
    let timeout = Duration::from_secs(45);
    let mut child = match hidden_command(binary)
        .args(&args)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
    {
        Ok(child) => child,
        Err(_) => return (String::new(), Vec::new()),
    };
    let stdout = child.stdout.take();
    let parsed = thread::spawn(move || {
        let Some(stdout) = stdout else {
            return (String::new(), Vec::new());
        };
        let mut reader = std::io::BufReader::new(stdout);
        match parse_flat_playlist_reader(&mut reader) {
            Some(result) => result,
            None => {
                // A malformed document should still let the child finish
                // instead of blocking on a full pipe.
                let mut sink = [0u8; 8192];
                while matches!(reader.read(&mut sink), Ok(read) if read > 0) {}
                (String::new(), Vec::new())
            }
        }
    });
    let stderr = drain_pipe(child.stderr.take());
    let start = Instant::now();
    let status_ok = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status.success(),
            Ok(None) => {
                if start.elapsed() >= timeout {
                    let _ = child.kill();
                    let _ = child.wait();
                    // Do not join the readers: a grandchild that inherited the
                    // pipes could keep them open past the kill.
                    return (String::new(), Vec::new());
                }
                thread::sleep(Duration::from_millis(50));
            }
            Err(_) => {
                let _ = child.kill();
                let _ = child.wait();
                return (String::new(), Vec::new());
            }
        }
    };
    let _ = stderr.join();
    let parsed = parsed.join().unwrap_or_default();
    if status_ok {
        parsed
    } else {
        (String::new(), Vec::new())
    }
}

#[derive(Debug, Default, Deserialize)]
pub(super) struct RawPlaylistEntry {
    #[serde(rename = "_type", default)]
    kind: Option<String>,
    #[serde(default)]
    webpage_url: Option<String>,
    #[serde(default)]
    url: Option<String>,
    #[serde(default)]
    id: Option<String>,
    #[serde(default)]
    title: Option<String>,
    #[serde(default)]
    extractor_key: Option<String>,
    #[serde(default)]
    extractor: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
pub(super) struct RawPlaylistDocument {
    #[serde(default)]
    title: Option<String>,
    #[serde(default)]
    entries: Option<Vec<RawPlaylistEntry>>,
}

pub(super) fn map_flat_playlist(document: RawPlaylistDocument) -> (String, Vec<PlaylistEntry>) {
    let title = document.title.unwrap_or_default().trim().to_string();
    let mut out = Vec::new();
    for entry in document.entries.unwrap_or_default() {
        if entry.kind.as_deref() == Some("playlist") {
            continue;
        }
        let url = entry
            .webpage_url
            .or(entry.url)
            .unwrap_or_default()
            .trim()
            .to_string();
        if !(url.starts_with("http://") || url.starts_with("https://")) {
            continue;
        }
        out.push(PlaylistEntry {
            url,
            title: entry.title.unwrap_or_default(),
            extractor: entry.extractor_key.or(entry.extractor).unwrap_or_default(),
            video_id: entry.id.unwrap_or_default(),
        });
    }
    (title, out)
}

pub(super) fn parse_flat_playlist_reader<R: Read>(
    reader: R,
) -> Option<(String, Vec<PlaylistEntry>)> {
    let document = serde_json::from_reader::<R, RawPlaylistDocument>(reader).ok()?;
    Some(map_flat_playlist(document))
}

#[cfg(test)]
pub fn parse_flat_playlist_document(raw: &str) -> (String, Vec<PlaylistEntry>) {
    match serde_json::from_str::<RawPlaylistDocument>(raw) {
        Ok(document) => map_flat_playlist(document),
        Err(_) => (String::new(), Vec::new()),
    }
}

pub(super) fn format_duration_secs(seconds: u64) -> String {
    let hours = seconds / 3600;
    let mins = (seconds % 3600) / 60;
    let secs = seconds % 60;
    if hours > 0 {
        format!("{hours}:{mins:02}:{secs:02}")
    } else {
        format!("{mins:02}:{secs:02}")
    }
}

pub fn parse_probe_json_formats(
    raw_json: &str,
) -> Option<(ProbeMetadata, Vec<crate::models::MediaFormatOption>)> {
    let root: serde_json::Value = serde_json::from_str(raw_json).ok()?;
    let extractor = root
        .get("extractor")
        .or_else(|| root.get("extractor_key"))
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    let id = root
        .get("id")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    let title = root
        .get("title")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    let thumbnail = root
        .get("thumbnail")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    let duration = root
        .get("duration_string")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned)
        .or_else(|| {
            root.get("duration")
                .and_then(|v| v.as_f64())
                .map(|secs| format_duration_secs(secs.max(0.0) as u64))
        })
        .unwrap_or_default();

    let mut videos: Vec<crate::models::MediaFormatOption> = Vec::new();
    let mut audios: Vec<crate::models::MediaFormatOption> = Vec::new();

    if let Some(items) = root.get("formats").and_then(|v| v.as_array()) {
        for item in items {
            let Some(format_id) = item.get("format_id").and_then(|v| v.as_str()) else {
                continue;
            };
            if crate::validate::validate_format_id(format_id)
                .map(|v| v.is_empty())
                .unwrap_or(true)
            {
                continue;
            }
            let vcodec = item
                .get("vcodec")
                .and_then(|v| v.as_str())
                .unwrap_or("none")
                .to_string();
            let acodec = item
                .get("acodec")
                .and_then(|v| v.as_str())
                .unwrap_or("none")
                .to_string();
            let ext = item
                .get("ext")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            if ext == "mhtml" || ext == "jpg" || ext == "webp" {
                continue;
            }
            let height = item
                .get("height")
                .and_then(|v| v.as_u64())
                .map(|v| v as u32);
            let tbr_kbps = item
                .get("tbr")
                .or_else(|| item.get("abr"))
                .and_then(|v| v.as_f64())
                .map(|v| v.round() as u32);
            let filesize_bytes = item
                .get("filesize")
                .or_else(|| item.get("filesize_approx"))
                .and_then(|v| v.as_u64());
            let language = item
                .get("language")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .trim()
                .to_string();

            let has_video = vcodec != "none" && !vcodec.is_empty();
            let has_audio = acodec != "none" && !acodec.is_empty();

            if has_video {
                let h = height.unwrap_or(0);
                if h == 0 {
                    continue;
                }
                let kind = if has_audio { "combined" } else { "video" }.to_string();
                let short_codec = vcodec.split('.').next().unwrap_or(&vcodec);
                let label = if let Some(fps) = item.get("fps").and_then(|v| v.as_f64()) {
                    if fps >= 48.0 {
                        format!("{h}p{} · {ext} ({short_codec})", fps.round() as u32)
                    } else {
                        format!("{h}p · {ext} ({short_codec})")
                    }
                } else {
                    format!("{h}p · {ext} ({short_codec})")
                };
                videos.push(crate::models::MediaFormatOption {
                    format_id: format_id.to_string(),
                    label,
                    kind,
                    height: Some(h),
                    ext,
                    vcodec,
                    acodec,
                    tbr_kbps,
                    filesize_bytes,
                    language,
                });
            } else if has_audio {
                let short_codec = acodec.split('.').next().unwrap_or(&acodec);
                let rate = tbr_kbps.map(|k| format!(" {k}kbps")).unwrap_or_default();
                let lang = if language.is_empty() {
                    String::new()
                } else {
                    format!(" [{language}]")
                };
                let label = format!("{ext} ({short_codec}){rate}{lang}");
                audios.push(crate::models::MediaFormatOption {
                    format_id: format_id.to_string(),
                    label,
                    kind: "audio".to_string(),
                    height: None,
                    ext,
                    vcodec,
                    acodec,
                    tbr_kbps,
                    filesize_bytes,
                    language,
                });
            }
        }
    }

    videos.sort_by(|a, b| {
        b.height
            .unwrap_or(0)
            .cmp(&a.height.unwrap_or(0))
            .then_with(|| (b.ext == "mp4").cmp(&(a.ext == "mp4")))
            .then_with(|| b.tbr_kbps.unwrap_or(0).cmp(&a.tbr_kbps.unwrap_or(0)))
    });
    // Keep top 2 codecs/variants per resolution height up to 12 total video choices
    let mut picked_videos = Vec::new();
    let mut height_counts = std::collections::HashMap::<u32, usize>::new();
    for v in videos {
        let h = v.height.unwrap_or(0);
        let count = height_counts.entry(h).or_insert(0);
        if *count < 2 {
            *count += 1;
            picked_videos.push(v);
        }
        if picked_videos.len() >= 12 {
            break;
        }
    }

    audios.sort_by(|a, b| {
        b.tbr_kbps
            .unwrap_or(0)
            .cmp(&a.tbr_kbps.unwrap_or(0))
            .then_with(|| (b.ext == "m4a").cmp(&(a.ext == "m4a")))
    });
    audios.truncate(8);

    picked_videos.extend(audios);

    if extractor.is_empty() && id.is_empty() && title.is_empty() && picked_videos.is_empty() {
        return None;
    }

    Some((
        ProbeMetadata {
            extractor,
            id,
            title,
            thumbnail,
            duration,
        },
        picked_videos,
    ))
}

/// Where the raw info JSON for a URL is kept. The download path reuses it with
/// `--load-info-json`, which skips the extractor round-trip (seconds on sites
/// that run a JavaScript challenge).
pub fn probe_cache_path(app_data_dir: &Path, url: &str) -> PathBuf {
    app_data_dir.join("probe-cache").join(format!(
        "{}.json",
        crate::util::sha256_hex(crate::util::probe_key(url).as_bytes())
    ))
}

pub fn fresh_probe_cache(app_data_dir: &Path, url: &str) -> Option<PathBuf> {
    let path = probe_cache_path(app_data_dir, url);
    let modified = std::fs::metadata(&path).ok()?.modified().ok()?;
    if modified.elapsed().ok()? > PROBE_CACHE_TTL {
        let _ = std::fs::remove_file(&path);
        return None;
    }
    Some(path)
}

pub(super) fn store_probe_cache(app_data_dir: &Path, url: &str, body: &[u8]) {
    if body.len() < 64 || body.len() > 8 * 1024 * 1024 || !body.starts_with(b"{") {
        return;
    }
    let path = probe_cache_path(app_data_dir, url);
    let Some(dir) = path.parent() else {
        return;
    };
    if std::fs::create_dir_all(dir).is_err() {
        return;
    }
    let temporary = path.with_extension("json.tmp");
    if std::fs::write(&temporary, body).is_err() {
        return;
    }
    let _ = std::fs::rename(&temporary, &path);
    prune_probe_cache(dir);
}

pub(super) fn prune_probe_cache(dir: &Path) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let now = std::time::SystemTime::now();
    let mut kept: Vec<(std::time::SystemTime, PathBuf)> = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(metadata) = entry.metadata() else {
            continue;
        };
        if !metadata.is_file() {
            continue;
        }
        let modified = metadata.modified().unwrap_or(now);
        if now.duration_since(modified).unwrap_or_default() > PROBE_CACHE_TTL {
            let _ = std::fs::remove_file(&path);
            continue;
        }
        kept.push((modified, path));
    }
    if kept.len() > PROBE_CACHE_MAX_FILES {
        kept.sort_by_key(|(modified, _)| *modified);
        for (_, path) in kept.iter().take(kept.len() - PROBE_CACHE_MAX_FILES) {
            let _ = std::fs::remove_file(path);
        }
    }
}

pub fn probe_url_with_formats(
    binary: &Path,
    app_data_dir: &Path,
    url: &str,
) -> Option<(ProbeMetadata, Vec<crate::models::MediaFormatOption>)> {
    // Reopening the popup on the same page must not pay for another extractor
    // round-trip. The cached JSON is the same data the download will use.
    if let Some(cache) = fresh_probe_cache(app_data_dir, url) {
        if let Ok(bytes) = std::fs::read(&cache) {
            if let Some(parsed) = parse_probe_json_formats(&String::from_utf8_lossy(&bytes)) {
                return Some(parsed);
            }
            let _ = std::fs::remove_file(&cache);
        }
    }
    let mut args = vec![
        "--ignore-config".to_string(),
        "--no-color".to_string(),
        "--no-warnings".to_string(),
        "--no-playlist".to_string(),
        "--dump-single-json".to_string(),
    ];
    if let Some(deno) = resolve_deno(app_data_dir) {
        args.push("--js-runtimes".to_string());
        args.push(format!("deno:{}", deno.to_string_lossy()));
    }
    args.push("--".to_string());
    args.push(url.to_string());

    if let Some(output) = run_with_timeout(binary, &args, Duration::from_secs(20)) {
        if output.status.success() {
            if let Some(parsed) = parse_probe_json_formats(&String::from_utf8_lossy(&output.stdout))
            {
                store_probe_cache(app_data_dir, url, &output.stdout);
                return Some(parsed);
            }
        }
    }
    probe_url(binary, url).map(|meta| (meta, Vec::new()))
}
