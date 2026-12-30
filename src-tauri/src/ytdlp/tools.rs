use super::*;

/// Python variables a bundled or embedded Python runtime may leak into child
/// processes. yt-dlp and its helpers resolve Python from these, and stale
/// values point into a mount or virtualenv the child cannot use.
const PYTHON_ENV_KEYS: &[&str] = &[
    "PYTHONHOME",
    "PYTHONPATH",
    "PYTHONSTARTUP",
    "PYTHONUSERBASE",
    "PYTHONEXECUTABLE",
    "PYTHONNOUSERSITE",
    "__PYVENV_LAUNCHER__",
];

/// Variables the AppImage runtime sets so processes inside the mount load its
/// bundled libraries. External tools (ffmpeg, ffprobe, deno, system yt-dlp)
/// must use the system libraries instead, or they pick up the read-only mount.
const APPIMAGE_ENV_KEYS: &[&str] = &[
    "LD_LIBRARY_PATH",
    "LD_PRELOAD",
    "GST_PLUGIN_SYSTEM_PATH",
    "GST_PLUGIN_SYSTEM_PATH_1_0",
    "GST_PLUGIN_PATH",
    "GST_PLUGIN_PATH_1_0",
    "PERLLIB",
    "PERL5LIB",
    "QT_PLUGIN_PATH",
    "GSETTINGS_SCHEMA_DIR",
    "GIO_EXTRA_MODULES",
    "GTK_PATH",
    "GDK_PIXBUF_MODULE_FILE",
    "GDK_PIXBUF_MODULEDIR",
];

/// Path-list variables AppRun prefixes with the mount directory. Children must
/// not resolve binaries, data or schemas from the read-only mount.
const APPIMAGE_PATH_LIST_KEYS: &[&str] = &["PATH", "XDG_DATA_DIRS"];

/// Single-value variables AppRun writes unconditionally (for example
/// `PYTHONHOME=<mount>/usr/`). The original host value is lost, so the only
/// safe cleanup is removing them when they point into the mount.
const APPIMAGE_SCALAR_KEYS: &[&str] = &[
    "PYTHONHOME",
    "__PYVENV_LAUNCHER__",
    "GDK_PIXBUF_MODULE_FILE",
];

/// AppImage mount directories are created as `<tmp>/.mount_<name><random>`
/// (type 2 runtime) and disappear when the process exits.
fn is_appimage_mount_path(path: &Path) -> bool {
    path.components().any(|component| {
        component
            .as_os_str()
            .to_str()
            .is_some_and(|name| name.starts_with(".mount_"))
    })
}

/// AppImage's launcher (AppRun) computes its mount directory from
/// `/proc/self/exe` and does not always export `APPDIR`. Prefer the runtime
/// variables, then the executable path (`<mount>/usr/bin/zylra`), and finally
/// a `.mount_*` component anywhere in the path even when `APPIMAGE`/`APPDIR`
/// were unset or scrubbed by a wrapper.
fn appimage_root() -> Option<std::path::PathBuf> {
    if let Some(dir) = env::var_os("APPDIR").filter(|value| !value.is_empty()) {
        return Some(std::path::PathBuf::from(dir));
    }
    let exe = env::current_exe().ok()?;
    for ancestor in exe.ancestors() {
        if ancestor
            .file_name()
            .and_then(|name| name.to_str())
            .is_some_and(|name| name.starts_with(".mount_"))
        {
            return Some(ancestor.to_path_buf());
        }
    }
    if env::var_os("APPIMAGE").map_or(true, |value| value.is_empty()) {
        return None;
    }
    exe.parent()?
        .parent()?
        .parent()
        .map(std::path::Path::to_path_buf)
}

fn running_in_appimage() -> bool {
    ["APPIMAGE", "APPDIR"]
        .iter()
        .any(|key| env::var_os(key).is_some_and(|value| !value.is_empty()))
        || appimage_root().is_some()
}

/// Drops every entry that points inside the AppImage mount (or any
/// `.mount_*` directory when the mount root is unknown). Returns `None` when
/// nothing would remain, so the caller can unset the variable.
fn filter_appdir_path_list(
    value: &std::ffi::OsStr,
    appdir: Option<&Path>,
) -> Option<std::ffi::OsString> {
    let kept: Vec<std::ffi::OsString> = env::split_paths(value)
        .filter(|entry| {
            let inside_root = appdir.is_some_and(|root| entry.starts_with(root));
            !inside_root && !is_appimage_mount_path(entry)
        })
        .map(|entry| entry.into_os_string())
        .collect();
    if kept.is_empty() {
        None
    } else {
        env::join_paths(kept).ok()
    }
}

/// Removes the environment AppRun leaks into the whole process:
///
/// - `PYTHONHOME`/`__PYVENV_LAUNCHER__` pointing into the mount (breaks system
///   Python tools such as a pip-installed `yt-dlp` with
///   `Python path configuration: PYTHONHOME = '/tmp/.mount_.../usr/'`);
/// - the mount prefix from path lists (`PATH`, `PYTHONPATH`, `XDG_DATA_DIRS`,
///   `PERLLIB`, `GSETTINGS_SCHEMA_DIR`, `QT_PLUGIN_PATH`, GStreamer paths, ...).
///
/// Runs once at startup before anything spawns a child, so every tool the app
/// starts (yt-dlp, ffmpeg, ffprobe, deno, the extension host) inherits a clean
/// environment. `LD_LIBRARY_PATH` is deliberately kept for the running process
/// because WebKitGTK's helper processes need the bundled libraries; external
/// tool spawns strip it per child in [`strip_child_env`].
pub fn sanitize_appimage_env() {
    let appdir = appimage_root();
    for key in APPIMAGE_SCALAR_KEYS {
        if let Some(value) = env::var_os(key) {
            let path = Path::new(&value);
            let in_mount = appdir.as_deref().is_some_and(|root| path.starts_with(root))
                || is_appimage_mount_path(path);
            if in_mount {
                env::remove_var(key);
            }
        }
    }
    for key in APPIMAGE_PATH_LIST_KEYS.iter().chain(
        [
            "PYTHONPATH",
            "PERLLIB",
            "PERL5LIB",
            "QT_PLUGIN_PATH",
            "GSETTINGS_SCHEMA_DIR",
            "GST_PLUGIN_SYSTEM_PATH",
            "GST_PLUGIN_SYSTEM_PATH_1_0",
            "GST_PLUGIN_PATH",
            "GST_PLUGIN_PATH_1_0",
            "GIO_EXTRA_MODULES",
            "GTK_PATH",
        ]
        .iter(),
    ) {
        let Some(value) = env::var_os(key) else {
            continue;
        };
        match filter_appdir_path_list(&value, appdir.as_deref()) {
            Some(cleaned) => {
                if cleaned != value {
                    env::set_var(key, cleaned);
                }
            }
            None => env::remove_var(key),
        }
    }
}

/// Removes inherited environment variables that break spawned tools.
/// `in_appimage` is passed separately so the behaviour is testable without
/// mutating the process environment.
fn strip_child_env(command: &mut Command, in_appimage: bool) {
    for key in PYTHON_ENV_KEYS {
        command.env_remove(key);
    }
    if in_appimage {
        for key in APPIMAGE_ENV_KEYS {
            command.env_remove(key);
        }
        let appdir = appimage_root();
        for key in APPIMAGE_PATH_LIST_KEYS {
            if let Some(value) = env::var_os(key) {
                match filter_appdir_path_list(&value, appdir.as_deref()) {
                    Some(cleaned) => {
                        command.env(key, cleaned);
                    }
                    None => {
                        command.env_remove(key);
                    }
                }
            }
        }
    }
}

pub fn hidden_command(path: &Path) -> Command {
    #[allow(unused_mut)]
    let mut command = Command::new(path);
    command
        .env("PYTHONIOENCODING", "utf-8")
        .env("PYTHONUTF8", "1")
        .env("PYTHONUNBUFFERED", "1");
    strip_child_env(&mut command, running_in_appimage());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    command
}

pub(super) fn candidate_names(name: &str) -> Vec<String> {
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
pub(super) fn is_executable(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    path.metadata()
        .map(|meta| meta.is_file() && meta.permissions().mode() & 0o111 != 0)
        .unwrap_or(false)
}

#[cfg(not(unix))]
pub(super) fn is_executable(path: &Path) -> bool {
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

pub fn managed_tool_path(app_data_dir: &Path, binary_name: &str) -> PathBuf {
    let filename = if cfg!(windows) {
        format!("{binary_name}.exe")
    } else {
        binary_name.to_string()
    };
    app_data_dir.join("bin").join(filename)
}

pub fn managed_ytdlp_path(app_data_dir: &Path) -> PathBuf {
    managed_tool_path(app_data_dir, "yt-dlp")
}

pub fn managed_ffmpeg_path(app_data_dir: &Path) -> PathBuf {
    managed_tool_path(app_data_dir, "ffmpeg")
}

pub fn managed_deno_path(app_data_dir: &Path) -> PathBuf {
    managed_tool_path(app_data_dir, "deno")
}

pub fn resolve_tool(app_data_dir: &Path, binary_name: &str) -> Option<PathBuf> {
    let managed = managed_tool_path(app_data_dir, binary_name);
    if is_executable(&managed) {
        return Some(managed);
    }
    find_in_path(binary_name)
}

pub fn resolve_ytdlp(app_data_dir: &Path) -> Option<PathBuf> {
    resolve_tool(app_data_dir, "yt-dlp")
}

pub fn resolve_ffmpeg(app_data_dir: &Path) -> Option<PathBuf> {
    resolve_tool(app_data_dir, "ffmpeg")
}

/// Cover embedding is a yt-dlp post-processor that needs both ffmpeg and
/// ffprobe. When only ffmpeg is installed, asking for a cover makes yt-dlp
/// exit with an error *after* the merged media is already complete. Probe the
/// tools first and skip the optional cover instead.
pub fn ffprobe_available(app_data_dir: Option<&Path>) -> bool {
    let Some(dir) = app_data_dir else {
        return true;
    };
    if let Some(ffmpeg) = resolve_ffmpeg(dir) {
        if ffmpeg == managed_ffmpeg_path(dir) {
            let sibling = if cfg!(windows) {
                "ffprobe.exe"
            } else {
                "ffprobe"
            };
            return ffmpeg
                .parent()
                .map(|parent| is_executable(&parent.join(sibling)))
                .unwrap_or(false);
        }
        if ffmpeg
            .parent()
            .map(|parent| {
                is_executable(&parent.join(if cfg!(windows) {
                    "ffprobe.exe"
                } else {
                    "ffprobe"
                }))
            })
            .unwrap_or(false)
        {
            return true;
        }
    }
    find_in_path("ffprobe").is_some()
}

/// Containers ffmpeg can grab a still frame from for a post-download preview.
pub fn is_video_path(path: &Path) -> bool {
    matches!(
        path.extension()
            .and_then(|ext| ext.to_str())
            .map(|ext| ext.to_ascii_lowercase())
            .as_deref(),
        Some("mp4" | "m4v" | "webm" | "mov" | "mkv" | "avi" | "flv" | "ts" | "ogv" | "3gp")
    )
}

/// Shared resize filter for preview thumbnails: 320 px wide, height follows
/// the source aspect ratio, and never upscales past the original size.
pub(crate) const THUMBNAIL_SCALE_FILTER: &str = "scale=320:-2:force_original_aspect_ratio=decrease";

/// Best-effort preview for a finished download: one scaled JPEG frame
/// extracted with ffmpeg and kept at `<app data>/thumbnails/q<queue_id>.jpg`
/// so the database only stores its path instead of base64 bytes. Returns the
/// saved file path, or `None` when ffmpeg is missing or the file does not
/// decode; a rejected frame is removed instead of left on disk.
pub fn extract_video_thumbnail(
    app_data_dir: &Path,
    file_path: &Path,
    queue_id: i64,
) -> Option<PathBuf> {
    if !is_video_path(file_path) || !file_path.is_file() {
        return None;
    }
    let ffmpeg = resolve_ffmpeg(app_data_dir)?;
    let scratch = app_data_dir.join("thumbnails");
    std::fs::create_dir_all(&scratch).ok()?;
    let output_path = scratch.join(format!("q{queue_id}.jpg"));
    let mut saved = false;
    // A frame one second in avoids the black fade-in most videos start with;
    // very short clips fall back to the first frame.
    for seek in ["1", "0"] {
        let _ = std::fs::remove_file(&output_path);
        let args: Vec<String> = vec![
            "-hide_banner".to_string(),
            "-loglevel".to_string(),
            "error".to_string(),
            "-y".to_string(),
            "-ss".to_string(),
            seek.to_string(),
            "-i".to_string(),
            file_path.to_string_lossy().into_owned(),
            "-frames:v".to_string(),
            "1".to_string(),
            "-vf".to_string(),
            THUMBNAIL_SCALE_FILTER.to_string(),
            "-q:v".to_string(),
            "6".to_string(),
            output_path.to_string_lossy().into_owned(),
        ];
        let ok = run_with_timeout(&ffmpeg, &args, Duration::from_secs(12))
            .is_some_and(|output| output.status.success());
        if ok {
            if let Ok(metadata) = std::fs::metadata(&output_path) {
                // Cap the stored preview (a 320px JPEG is normally ~15 KB).
                if metadata.is_file() && metadata.len() > 0 && metadata.len() <= 512 * 1024 {
                    saved = true;
                    break;
                }
            }
        }
    }
    if saved {
        Some(output_path)
    } else {
        let _ = std::fs::remove_file(&output_path);
        None
    }
}

/// Removes every audio stream from a finished media file with ffmpeg stream
/// copy, replacing the file in place. Registers the ffmpeg child under
/// `queue_id` in the app's child table for the duration of the run so
/// pause/remove can kill its process tree instead of leaving it running.
pub fn strip_audio_tracked(
    app_data_dir: &Path,
    file_path: &Path,
    children: Option<&Arc<Mutex<std::collections::HashMap<i64, crate::ChildHandle>>>>,
    queue_id: i64,
) -> Result<(), String> {
    if !file_path.is_file() {
        return Err(crate::errors::raise(
            "download.postprocess_failed",
            "the finished file is missing before removing audio",
        ));
    }
    let ffmpeg = resolve_ffmpeg(app_data_dir).ok_or_else(|| {
        crate::errors::raise(
            "tool.ffmpeg_missing",
            "ffmpeg is required to remove audio from this download",
        )
    })?;
    let extension = file_path
        .extension()
        .and_then(|value| value.to_str())
        .filter(|value| !value.is_empty())
        .ok_or_else(|| {
            crate::errors::raise(
                "download.postprocess_failed",
                "cannot remove audio from a file without an extension",
            )
        })?;
    let stem = file_path
        .file_stem()
        .and_then(|value| value.to_str())
        .unwrap_or("download");
    let temp_path = file_path.with_file_name(format!("{stem}.zylra-mute.{extension}"));
    let _ = std::fs::remove_file(&temp_path);
    let args: Vec<String> = vec![
        "-hide_banner".to_string(),
        "-loglevel".to_string(),
        "error".to_string(),
        "-y".to_string(),
        "-i".to_string(),
        file_path.to_string_lossy().into_owned(),
        "-map".to_string(),
        "0:v?".to_string(),
        "-map".to_string(),
        "0:s?".to_string(),
        "-map".to_string(),
        "0:t?".to_string(),
        "-map_metadata".to_string(),
        "0".to_string(),
        "-c".to_string(),
        "copy".to_string(),
        "-an".to_string(),
        temp_path.to_string_lossy().into_owned(),
    ];
    let mut command = hidden_command(&ffmpeg);
    command
        .args(&args)
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        command.process_group(0);
    }
    let mut child = command.spawn().map_err(|error| {
        crate::errors::raise("tool.spawn_failed", format!("cannot start ffmpeg: {error}"))
    })?;
    // Drain stderr through the capped reader so a noisy ffmpeg cannot block on
    // a full pipe or grow the buffer past MAX_DRAIN_BYTES.
    let stderr_reader = drain_pipe(child.stderr.take());
    let handle = Arc::new(Mutex::new(child));
    if let Some(children) = children {
        if let Ok(mut children) = children.lock() {
            children.insert(queue_id, handle.clone());
        }
    }
    let status = loop {
        let polled = match handle.lock() {
            Ok(mut child) => child.try_wait(),
            Err(_) => break None,
        };
        match polled {
            Ok(Some(status)) => break Some(status),
            Ok(None) => thread::sleep(Duration::from_millis(50)),
            Err(_) => break None,
        }
    };
    if let Some(children) = children {
        if let Ok(mut children) = children.lock() {
            children.remove(&queue_id);
        }
    }
    let stderr_bytes = stderr_reader.join().unwrap_or_default();
    let Some(status) = status else {
        let _ = std::fs::remove_file(&temp_path);
        return Err(crate::errors::raise(
            "download.postprocess_failed",
            "could not wait for ffmpeg to remove audio",
        ));
    };
    if !status.success() {
        let _ = std::fs::remove_file(&temp_path);
        let stderr = String::from_utf8_lossy(&stderr_bytes);
        let tail: String = stderr
            .chars()
            .rev()
            .take(500)
            .collect::<String>()
            .chars()
            .rev()
            .collect();
        let detail = if tail.trim().is_empty() {
            "ffmpeg could not remove the audio track".to_string()
        } else {
            format!("ffmpeg could not remove the audio track: {}", tail.trim())
        };
        return Err(crate::errors::raise("download.postprocess_failed", detail));
    }
    if !temp_path.is_file()
        || std::fs::metadata(&temp_path)
            .map(|meta| meta.len())
            .unwrap_or(0)
            == 0
    {
        let _ = std::fs::remove_file(&temp_path);
        return Err(crate::errors::raise(
            "download.postprocess_failed",
            "ffmpeg produced no file while removing audio",
        ));
    }
    std::fs::rename(&temp_path, file_path).map_err(|error| {
        let _ = std::fs::remove_file(&temp_path);
        crate::errors::raise(
            "download.postprocess_failed",
            format!("cannot replace the muted file: {error}"),
        )
    })
}

pub fn resolve_deno(app_data_dir: &Path) -> Option<PathBuf> {
    resolve_tool(app_data_dir, "deno")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::OsStr;

    fn env_value<'a>(command: &'a Command, key: &str) -> Option<Option<&'a OsStr>> {
        command
            .get_envs()
            .find(|(name, _)| *name == OsStr::new(key))
            .map(|(_, value)| value)
    }

    #[test]
    fn strips_python_environment_variables() {
        let mut command = Command::new("sh");
        command
            .env("PYTHONHOME", "/tmp/.mount_zylra/usr")
            .env("PYTHONPATH", "/tmp/.mount_zylra/usr/lib/python")
            .env("PYTHONSTARTUP", "/tmp/.mount_zylra/startup.py")
            .env("PYTHONUSERBASE", "/tmp/.mount_zylra/userbase")
            .env("PYTHONEXECUTABLE", "/tmp/.mount_zylra/python")
            .env("PYTHONNOUSERSITE", "1")
            .env("__PYVENV_LAUNCHER__", "/tmp/.mount_zylra/python")
            .env("PYTHONIOENCODING", "utf-8")
            .env("KEEP_ME", "1");
        strip_child_env(&mut command, false);
        for key in PYTHON_ENV_KEYS {
            assert_eq!(
                env_value(&command, key),
                Some(None),
                "{key} should be removed from the child"
            );
        }
        assert_eq!(
            env_value(&command, "PYTHONIOENCODING"),
            Some(Some(OsStr::new("utf-8")))
        );
        assert_eq!(env_value(&command, "KEEP_ME"), Some(Some(OsStr::new("1"))));
    }

    #[test]
    fn appimage_strips_loader_and_gstreamer_variables() {
        let mut command = Command::new("sh");
        command
            .env("LD_LIBRARY_PATH", "/tmp/.mount_zylra/usr/lib")
            .env("LD_PRELOAD", "/tmp/.mount_zylra/usr/lib/libfuse.so")
            .env(
                "GST_PLUGIN_SYSTEM_PATH",
                "/tmp/.mount_zylra/usr/lib/gstreamer-1.0",
            )
            .env("GST_PLUGIN_PATH", "/tmp/.mount_zylra/usr/lib/gstreamer-1.0")
            .env("KEEP_ME", "1");
        strip_child_env(&mut command, true);
        for key in APPIMAGE_ENV_KEYS {
            assert_eq!(
                env_value(&command, key),
                Some(None),
                "{key} should be removed inside an AppImage"
            );
        }
        assert_eq!(env_value(&command, "KEEP_ME"), Some(Some(OsStr::new("1"))));
    }

    #[test]
    fn filter_appdir_path_list_drops_mount_entries_only() {
        let appdir = Path::new("/tmp/.mount_zylraABC");
        let value = env::join_paths([
            "/tmp/.mount_zylraABC/usr/share/pyshared",
            "/usr/share/python3",
            "/tmp/.mount_zylraABC/usr/bin",
            "/home/user/lib",
        ])
        .unwrap();
        let cleaned = filter_appdir_path_list(&value, Some(appdir)).unwrap();
        let kept: Vec<PathBuf> = env::split_paths(&cleaned).collect();
        assert_eq!(
            kept,
            vec![
                PathBuf::from("/usr/share/python3"),
                PathBuf::from("/home/user/lib")
            ]
        );
        assert_eq!(
            filter_appdir_path_list(
                std::ffi::OsStr::new("/tmp/.mount_zylraABC/usr/share"),
                Some(appdir)
            ),
            None
        );
        // Any other `.mount_*` tree is another AppImage mount and is dropped too.
        assert_eq!(
            filter_appdir_path_list(
                std::ffi::OsStr::new("/tmp/.mount_zylraABCD/usr/share"),
                Some(appdir)
            ),
            None
        );
        // Unknown mount root: `.mount_*` entries are still recognized.
        let mixed = env::join_paths([
            "/tmp/.mount_zylralJeGAa/usr/lib/python3",
            "/usr/lib/python3",
        ])
        .unwrap();
        let kept: Vec<PathBuf> =
            env::split_paths(&filter_appdir_path_list(&mixed, None).unwrap()).collect();
        assert_eq!(kept, vec![PathBuf::from("/usr/lib/python3")]);
        assert_eq!(
            filter_appdir_path_list(std::ffi::OsStr::new("/tmp/.mount_zylralJeGAa/usr/"), None),
            None
        );
    }

    #[test]
    fn appimage_scalar_cleanup_targets_mount_values() {
        let appdir = Path::new("/tmp/.mount_zylraABC");
        for value in [
            "/tmp/.mount_zylraABC/usr/",
            "/tmp/.mount_zylraABC/usr/bin/python3",
        ] {
            assert!(Path::new(value).starts_with(appdir), "{value}");
        }
        assert!(!Path::new("/usr/bin/python3").starts_with(appdir));
        assert!(!Path::new("/home/user/.venv/bin/python").starts_with(appdir));
    }

    #[test]
    fn non_appimage_keeps_user_loader_variables() {
        let mut command = Command::new("sh");
        command
            .env("LD_LIBRARY_PATH", "/home/user/lib")
            .env("LD_PRELOAD", "/home/user/lib/preload.so")
            .env("GST_PLUGIN_PATH", "/home/user/gstreamer");
        strip_child_env(&mut command, false);
        assert_eq!(
            env_value(&command, "LD_LIBRARY_PATH"),
            Some(Some(OsStr::new("/home/user/lib")))
        );
        assert_eq!(
            env_value(&command, "LD_PRELOAD"),
            Some(Some(OsStr::new("/home/user/lib/preload.so")))
        );
        assert_eq!(
            env_value(&command, "GST_PLUGIN_PATH"),
            Some(Some(OsStr::new("/home/user/gstreamer")))
        );
    }

    #[test]
    fn hidden_command_sets_utf8_and_removes_python_home() {
        let command = hidden_command(Path::new("sh"));
        assert_eq!(
            env_value(&command, "PYTHONIOENCODING"),
            Some(Some(OsStr::new("utf-8")))
        );
        assert_eq!(
            env_value(&command, "PYTHONUTF8"),
            Some(Some(OsStr::new("1")))
        );
        assert_eq!(
            env_value(&command, "PYTHONUNBUFFERED"),
            Some(Some(OsStr::new("1")))
        );
        assert_eq!(env_value(&command, "PYTHONHOME"), Some(None));
    }
}
