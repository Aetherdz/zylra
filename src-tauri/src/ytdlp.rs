use std::env;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use crate::models::{QueueRow, ToolInfo};
use crate::validate::build_download_section;

#[derive(Debug, Clone)]
pub struct ProbeMetadata {
    pub extractor: String,
    pub id: String,
    pub title: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ProgressUpdate {
    pub percent: f64,
    pub speed: Option<String>,
    pub eta: Option<String>,
    pub fragment_index: Option<u32>,
    pub fragment_count: Option<u32>,
}

pub fn hidden_command(path: &Path) -> Command {
    #[allow(unused_mut)]
    let mut command = Command::new(path);
    command
        .env("PYTHONIOENCODING", "utf-8")
        .env("PYTHONUTF8", "1")
        .env("PYTHONUNBUFFERED", "1");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    command
}

fn candidate_names(name: &str) -> Vec<String> {
    #[cfg(windows)]
    {
        let mut names = vec![format!("{name}.exe"), name.to_string()];
        if let Ok(pathext) = env::var("PATHEXT") {
            for ext in pathext.split(';') {
                let ext = ext.trim();
                if !ext.is_empty() {
                    let candidate = format!("{name}{ext}");
                    if !names.contains(&candidate) {
                        names.push(candidate);
                    }
                }
            }
        }
        names
    }
    #[cfg(not(windows))]
    {
        vec![name.to_string()]
    }
}

#[cfg(unix)]
fn is_executable(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    path.metadata()
        .map(|meta| meta.is_file() && meta.permissions().mode() & 0o111 != 0)
        .unwrap_or(false)
}

#[cfg(not(unix))]
fn is_executable(path: &Path) -> bool {
    path.is_file()
}

pub fn find_in_path(name: &str) -> Option<PathBuf> {
    let path_var = env::var_os("PATH")?;
    let names = candidate_names(name);
    for dir in env::split_paths(&path_var) {
        for candidate_name in &names {
            let candidate = dir.join(candidate_name);
            if is_executable(&candidate) {
                return Some(candidate);
            }
        }
    }
    None
}

pub fn managed_ytdlp_path(app_data_dir: &Path) -> PathBuf {
    let name = if cfg!(windows) {
        "yt-dlp.exe"
    } else {
        "yt-dlp"
    };
    app_data_dir.join("bin").join(name)
}

pub fn resolve_ytdlp(app_data_dir: &Path) -> Option<PathBuf> {
    if let Some(path) = find_in_path("yt-dlp") {
        return Some(path);
    }
    let managed = managed_ytdlp_path(app_data_dir);
    if is_executable(&managed) {
        Some(managed)
    } else {
        None
    }
}

fn run_with_timeout(binary: &Path, args: &[String], timeout: Duration) -> Option<Output> {
    let mut child = hidden_command(binary)
        .args(args)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .ok()?;
    let start = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) => {
                if start.elapsed() >= timeout {
                    let _ = child.kill();
                    let _ = child.wait();
                    return None;
                }
                thread::sleep(Duration::from_millis(50));
            }
            Err(_) => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    }
    child.wait_with_output().ok()
}

pub fn version_of(binary: &Path, args: &[&str]) -> Option<String> {
    let owned: Vec<String> = args.iter().map(|arg| arg.to_string()).collect();
    let output = run_with_timeout(binary, &owned, Duration::from_secs(5))?;
    let text = String::from_utf8_lossy(&output.stdout);
    let line = text.lines().find(|line| !line.trim().is_empty())?.trim();
    if line.is_empty() {
        return None;
    }
    Some(line.chars().take(180).collect())
}

fn tool_info(binary_name: &str, display_name: &str, version_args: &[&str]) -> ToolInfo {
    match find_in_path(binary_name) {
        Some(path) => ToolInfo {
            name: display_name.to_string(),
            found: true,
            path: Some(path.to_string_lossy().into_owned()),
            version: version_of(&path, version_args),
        },
        None => ToolInfo {
            name: display_name.to_string(),
            found: false,
            path: None,
            version: None,
        },
    }
}

pub fn detect_tool(binary_name: &str, display_name: &str, version_args: &[&str]) -> ToolInfo {
    tool_info(binary_name, display_name, version_args)
}

pub fn build_probe_args(url: &str) -> Vec<String> {
    vec![
        "--ignore-config".to_string(),
        "--no-color".to_string(),
        "--no-warnings".to_string(),
        "--no-playlist".to_string(),
        "--skip-download".to_string(),
        "--print".to_string(),
        "%(extractor)s\t%(id)s\t%(title)s".to_string(),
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
        let mut parts = line.splitn(3, '\t');
        let extractor = parts.next().unwrap_or("").trim().to_string();
        let id = parts.next().unwrap_or("").trim().to_string();
        let title = parts.next().unwrap_or("").trim().to_string();
        if extractor.is_empty() && id.is_empty() && title.is_empty() {
            continue;
        }
        return Some(ProbeMetadata {
            extractor,
            id,
            title,
        });
    }
    None
}

pub fn probe_url(binary: &Path, url: &str) -> Option<ProbeMetadata> {
    let args = build_probe_args(url);
    let output = run_with_timeout(binary, &args, Duration::from_secs(15))?;
    parse_probe_output(&String::from_utf8_lossy(&output.stdout))
}

pub fn parse_metadata_line(line: &str) -> Option<ProbeMetadata> {
    let rest = line.trim().strip_prefix("ZYLRAMETA:")?;
    let mut parts = rest.splitn(3, '\t');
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

pub const PROGRESS_TEMPLATE: &str = "download:ZYLRAPROG:%(progress._percent_str)s|%(progress._speed_str)s|%(progress._eta_str)s|%(progress.fragment_index)s|%(progress.fragment_count)s";

fn clean_progress_field(raw: &str) -> Option<String> {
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
    Some(ProgressUpdate {
        percent: percent.clamp(0.0, 100.0),
        speed,
        eta,
        fragment_index,
        fragment_count,
    })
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

    Some(ProgressUpdate {
        percent: percent.clamp(0.0, 100.0),
        speed,
        eta,
        fragment_index,
        fragment_count,
    })
}

pub fn build_download_args(item: &QueueRow, output_path: &Path) -> Result<Vec<String>, String> {
    let mut args: Vec<String> = vec![
        "--ignore-config".to_string(),
        "--no-color".to_string(),
        "--newline".to_string(),
        "--progress-template".to_string(),
        PROGRESS_TEMPLATE.to_string(),
        "--no-quiet".to_string(),
        "--progress".to_string(),
        "--no-playlist".to_string(),
        "--continue".to_string(),
        "--windows-filenames".to_string(),
        "--trim-filenames".to_string(),
        "180".to_string(),
        "--retries".to_string(),
        "5".to_string(),
        "--fragment-retries".to_string(),
        "5".to_string(),
        "--concurrent-fragments".to_string(),
        item.concurrent_fragments.to_string(),
        "--print".to_string(),
        "before_dl:ZYLRAMETA:%(extractor)s\t%(id)s\t%(title)s".to_string(),
        "--print".to_string(),
        "after_move:ZYLRAFILE:%(filepath)s".to_string(),
        "--no-simulate".to_string(),
    ];

    match item.preset.as_str() {
        "best" => {
            args.push("-f".to_string());
            args.push("bv*+ba/b".to_string());
        }
        "audio" => {
            args.push("-f".to_string());
            args.push("ba/b".to_string());
            args.push("-x".to_string());
            args.push("--audio-format".to_string());
            args.push("mp3".to_string());
            args.push("--audio-quality".to_string());
            args.push("0".to_string());
        }
        "720p" => {
            args.push("-f".to_string());
            args.push("bv*[height<=720]+ba/b[height<=720]/b".to_string());
        }
        "1080p" => {
            args.push("-f".to_string());
            args.push("bv*[height<=1080]+ba/b[height<=1080]/b".to_string());
        }
        other => return Err(format!("unknown preset: {other}")),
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

    args.push("-o".to_string());
    args.push(output_path.to_string_lossy().into_owned());
    args.push("--".to_string());
    args.push(item.url.clone());
    Ok(args)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn progress_marker_is_structured() {
        let parsed = parse_progress_marker("ZYLRAPROG: 42.5%| 3.20MiB/s|00:07|4|30").unwrap();
        assert_eq!(parsed.percent, 42.5);
        assert_eq!(parsed.speed.as_deref(), Some("3.20MiB/s"));
        assert_eq!(parsed.eta.as_deref(), Some("00:07"));
        assert_eq!(parsed.fragment_index, Some(4));
        assert_eq!(parsed.fragment_count, Some(30));

        let unknown =
            parse_progress_marker("[download] ZYLRAPROG:  0.0%| Unknown B/s|Unknown|NA|NA")
                .unwrap();
        assert_eq!(unknown.percent, 0.0);
        assert_eq!(unknown.speed, None);
        assert_eq!(unknown.eta, None);
        assert_eq!(unknown.fragment_index, None);
        assert_eq!(unknown.fragment_count, None);
        assert!(parse_progress_marker("[download]  12.3% of 1MiB").is_none());
    }

    #[test]
    fn progress_standard_line() {
        let parsed =
            parse_progress_line("[download]  12.3% of  100.00MiB at  5.00MiB/s ETA 00:10").unwrap();
        assert_eq!(parsed.percent, 12.3);
        assert_eq!(parsed.speed.as_deref(), Some("5.00MiB/s"));
        assert_eq!(parsed.eta.as_deref(), Some("00:10"));
        assert_eq!(parsed.fragment_index, None);
    }

    #[test]
    fn progress_fragment_line() {
        let parsed = parse_progress_line(
            "[download]  45.3% of ~ 10.00MiB at 1.20MiB/s ETA 00:12 (frag 3/20)",
        )
        .unwrap();
        assert_eq!(parsed.percent, 45.3);
        assert_eq!(parsed.speed.as_deref(), Some("1.20MiB/s"));
        assert_eq!(parsed.eta.as_deref(), Some("00:12"));
        assert_eq!(parsed.fragment_index, Some(3));
        assert_eq!(parsed.fragment_count, Some(20));
    }

    #[test]
    fn progress_unknown_speed_and_completed() {
        let parsed =
            parse_progress_line("[download]   0.0% of 1.23GiB at Unknown speed ETA Unknown")
                .unwrap();
        assert_eq!(parsed.percent, 0.0);
        assert_eq!(parsed.speed, None);
        assert_eq!(parsed.eta, None);

        let completed = parse_progress_line("[download] 100% of 10.00MiB in 00:10").unwrap();
        assert_eq!(completed.percent, 100.0);
    }

    #[test]
    fn progress_rejects_non_progress_lines() {
        assert!(parse_progress_line("[download] Destination: file.mp4").is_none());
        assert!(parse_progress_line("[youtube] abc: Downloading webpage").is_none());
    }

    #[test]
    fn metadata_and_file_markers_parse() {
        let meta = parse_metadata_line("ZYLRAMETA:youtube\tabc123\tMy title").unwrap();
        assert_eq!(meta.extractor, "youtube");
        assert_eq!(meta.id, "abc123");
        assert_eq!(meta.title, "My title");
        assert_eq!(
            parse_file_line("ZYLRAFILE:/tmp/a.mp4").as_deref(),
            Some("/tmp/a.mp4")
        );
        assert!(parse_file_line("nope").is_none());
        assert_eq!(
            parse_destination_line("[download] Destination: /tmp/a.mp4").as_deref(),
            Some("/tmp/a.mp4")
        );
        assert_eq!(
            parse_destination_line("[download] /tmp/a.mp4 has already been downloaded").as_deref(),
            Some("/tmp/a.mp4")
        );
    }

    #[test]
    fn probe_output_parses_first_line() {
        let meta = parse_probe_output("youtube\tabc123\tHello\n").unwrap();
        assert_eq!(meta.extractor, "youtube");
        assert_eq!(meta.id, "abc123");
        assert_eq!(meta.title, "Hello");
    }

    #[test]
    fn download_args_put_url_after_double_dash() {
        let item = QueueRow {
            id: 1,
            url: "https://example.com/v".to_string(),
            title: String::new(),
            extractor: String::new(),
            video_id: String::new(),
            status: "queued".to_string(),
            progress: 0.0,
            speed: String::new(),
            eta: String::new(),
            fragment_index: None,
            fragment_count: None,
            file_path: String::new(),
            error: String::new(),
            preset: "720p".to_string(),
            template: "%(title)s.%(ext)s".to_string(),
            download_dir: "/tmp".to_string(),
            concurrent_fragments: 4,
            sponsorblock_enabled: true,
            sponsorblock_mode: "mark".to_string(),
            sponsorblock_categories: "sponsor".to_string(),
            trim_start: "00:00:10".to_string(),
            trim_end: "00:01:00".to_string(),
            proxy: "socks5://127.0.0.1:1080".to_string(),
            rate_limit: "2M".to_string(),
            retry_count: 0,
            created_at: 0,
            updated_at: 0,
        };
        let args = build_download_args(&item, Path::new("/tmp/%(title)s.%(ext)s")).unwrap();
        let position = args.iter().position(|arg| arg == "--").unwrap();
        assert_eq!(position, args.len() - 2);
        assert_eq!(args[position + 1], "https://example.com/v");
        assert!(args.contains(&"--concurrent-fragments".to_string()));
        assert!(args.contains(&"--progress-template".to_string()));
        assert!(args.contains(&PROGRESS_TEMPLATE.to_string()));
        assert!(args.contains(&"--no-quiet".to_string()));
        assert!(args.contains(&"--progress".to_string()));
        assert!(args.contains(&"--sponsorblock-mark".to_string()));
        assert!(args.contains(&"--download-sections".to_string()));
    }
}
