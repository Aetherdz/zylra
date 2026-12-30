mod app_updater;
mod archive;
mod autostart;
mod batch;
mod bridge;
mod checksum;
mod commands;
mod db;
pub mod diagnostics;
pub mod downloader;
mod emit;
mod errors;
mod ext_bridge;
mod ext_install;
mod ext_policy;
#[cfg(test)]
mod fuzz_tests;
mod idm_engine;
pub mod logging;
pub mod memory;
mod models;
mod native_text;
mod player;
mod progress;
mod renderer_memory;
mod request_context_store;
mod router;
mod system_open;
mod thumbnails;
mod update;
mod util;
mod validate;
mod window_state;
mod ytdlp;

pub use ytdlp::sanitize_appimage_env;

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::process::Child;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use db::Db;
use tauri::{Manager, WindowEvent};
use tauri_plugin_dialog::DialogExt;

pub type ChildHandle = Arc<Mutex<Child>>;

#[derive(Clone)]
pub struct AppState {
    pub db: Arc<Db>,
    pub app_data_dir: PathBuf,
    pub default_download_dir: PathBuf,
    pub bridge_token: Arc<String>,
    pub bridge_port: Arc<std::sync::atomic::AtomicU16>,
    pub running: Arc<Mutex<HashSet<i64>>>,
    pub children: Arc<Mutex<HashMap<i64, ChildHandle>>>,
    pub idm_cancels: Arc<Mutex<HashMap<i64, Arc<AtomicBool>>>>,
    pub turtle: Arc<AtomicBool>,
    pub rate: idm_engine::RateHandle,
    pub scheduler: Arc<tokio::sync::Notify>,
    pub archive_notify: Arc<tokio::sync::Notify>,
    pub archive_busy: Arc<AtomicBool>,
    pub archive_cancels: Arc<Mutex<HashMap<i64, Arc<AtomicBool>>>>,
    pub playlist_expansions: Arc<Mutex<HashSet<i64>>>,
    pub media_prep_cancels: Arc<Mutex<HashMap<String, Arc<AtomicBool>>>>,
    pub player_children: Arc<Mutex<HashMap<String, ChildHandle>>>,
    pub progress: Arc<progress::ProgressHub>,
    /// Captured browser request context cache for active/paused jobs, keyed by
    /// queue id. Never logged; persisted only encrypted (see
    /// `request_context_store`) so restarts and retries keep working. The cache
    /// is evicted for terminal states while the encrypted row is removed with
    /// the queue row.
    pub request_contexts: Arc<Mutex<HashMap<i64, crate::models::RequestContext>>>,
    /// Contexts registered before a queue row exists, keyed by normalized URL.
    /// Closes the race where the scheduler wakes before the row -> id mapping.
    pub pending_contexts: Arc<Mutex<HashMap<String, crate::models::RequestContext>>>,
    /// Prevents stacking multiple native quit-confirm dialogs.
    pub quit_prompt_open: Arc<AtomicBool>,
}

impl AppState {
    pub fn new(app_data_dir: PathBuf, default_download_dir: PathBuf) -> Result<Self, String> {
        std::fs::create_dir_all(&app_data_dir)
            .map_err(|error| format!("cannot create app data directory: {error}"))?;
        std::fs::create_dir_all(&default_download_dir)
            .map_err(|error| format!("cannot create default download directory: {error}"))?;
        let database_path = app_data_dir.join("zylra.db");
        let db = Db::open(&database_path)?;
        db.init(&default_download_dir.to_string_lossy())?;
        // Builds before 0.5.2 defaulted to `<app-data>/Downloads`, which is a
        // hidden folder the user never sees. Move that old default to the
        // real Downloads folder; a folder the user picked is left alone.
        db.adopt_download_dir(
            &app_data_dir.join("Downloads"),
            &default_download_dir.to_string_lossy(),
        )?;
        let _ = db.recover_interrupted();
        let bridge_token = Arc::new(bridge::load_or_create_token(&app_data_dir)?);
        let db = Arc::new(db);
        let progress = Arc::new(progress::ProgressHub::new());
        progress.attach_writer(db.clone());
        Ok(Self {
            db,
            app_data_dir,
            default_download_dir,
            bridge_token,
            // Zero until the loopback bridge has actually bound, so a failed
            // bind can never hand the bridge token to another local process.
            bridge_port: Arc::new(std::sync::atomic::AtomicU16::new(0)),
            running: Arc::new(Mutex::new(HashSet::new())),
            children: Arc::new(Mutex::new(HashMap::new())),
            idm_cancels: Arc::new(Mutex::new(HashMap::new())),
            turtle: Arc::new(AtomicBool::new(false)),
            rate: idm_engine::rate_handle(None),
            scheduler: Arc::new(tokio::sync::Notify::new()),
            archive_notify: Arc::new(tokio::sync::Notify::new()),
            archive_busy: Arc::new(AtomicBool::new(false)),
            archive_cancels: Arc::new(Mutex::new(HashMap::new())),
            playlist_expansions: Arc::new(Mutex::new(HashSet::new())),
            media_prep_cancels: Arc::new(Mutex::new(HashMap::new())),
            player_children: Arc::new(Mutex::new(HashMap::new())),
            progress,
            request_contexts: Arc::new(Mutex::new(HashMap::new())),
            pending_contexts: Arc::new(Mutex::new(HashMap::new())),
            quit_prompt_open: Arc::new(AtomicBool::new(false)),
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CloseAction {
    MinimizeToTray,
    ConfirmExit,
    Exit,
}

pub(crate) fn close_action(minimize_to_tray: bool, active_downloads: u64) -> CloseAction {
    if minimize_to_tray {
        CloseAction::MinimizeToTray
    } else if active_downloads > 0 {
        CloseAction::ConfirmExit
    } else {
        CloseAction::Exit
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum MinimizeAction {
    MinimizeToTray,
    Minimize,
}

/// The title-bar minimize button follows the same setting as close-to-tray:
/// with a tray available it destroys the window (freeing the WebView) and the
/// tray reopens it. Without a tray it falls back to a normal minimize so the
/// window can never become unreachable.
pub(crate) fn minimize_action(minimize_to_tray: bool, tray_available: bool) -> MinimizeAction {
    if minimize_to_tray && tray_available {
        MinimizeAction::MinimizeToTray
    } else {
        MinimizeAction::Minimize
    }
}

/// `ExitRequested` is only prevented while the app must stay alive with no
/// windows (close-to-tray). A missing tray means we cannot keep the process
/// reachable, so exit is allowed to avoid an orphan process.
pub(crate) fn should_prevent_exit(
    code_none: bool,
    minimize_to_tray: bool,
    tray_available: bool,
) -> bool {
    code_none && minimize_to_tray && tray_available
}

fn current_language(app: &tauri::AppHandle) -> String {
    app.try_state::<AppState>()
        .and_then(|state| state.db.get_settings().ok())
        .map(|settings| settings.language)
        .unwrap_or_else(|| "en".to_string())
}

fn active_download_count(app: &tauri::AppHandle) -> u64 {
    app.try_state::<AppState>()
        .and_then(|state| state.db.active_download_count().ok())
        .unwrap_or(0)
}

fn quit_prompt_flag(app: &tauri::AppHandle) -> Option<Arc<AtomicBool>> {
    app.try_state::<AppState>()
        .map(|state| state.quit_prompt_open.clone())
}

fn request_exit_confirmation(app: &tauri::AppHandle) {
    let Some(flag) = quit_prompt_flag(app) else {
        app.exit(0);
        return;
    };
    if flag
        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
        .is_err()
    {
        return;
    }
    let language = current_language(app);
    let text = native_text::for_language(&language);
    let count = active_download_count(app);
    let message = native_text::active_downloads_message(&text, count);
    let app_handle = app.clone();
    let flag_for_cb = flag.clone();
    // tauri-plugin-dialog v2.9: non-blocking callback form.
    app.dialog()
        .message(message)
        .title(text.quit_confirm_title)
        .buttons(tauri_plugin_dialog::MessageDialogButtons::OkCancelCustom(
            text.quit_confirm_ok,
            text.quit_confirm_cancel,
        ))
        .show(move |confirmed| {
            flag_for_cb.store(false, Ordering::SeqCst);
            if confirmed {
                app_handle.exit(0);
            }
        });
}

fn request_quit_action(app: &tauri::AppHandle) {
    if active_download_count(app) > 0 {
        request_exit_confirmation(app);
    } else {
        app.exit(0);
    }
}

fn tray_menu(
    app: &tauri::AppHandle,
    language: &str,
) -> tauri::Result<tauri::menu::Menu<tauri::Wry>> {
    use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
    let text = native_text::for_language(language);
    let show = MenuItem::with_id(app, "show", &text.show, true, None::<&str>)?;
    let pause = MenuItem::with_id(app, "pause-all", &text.pause_all, true, None::<&str>)?;
    let resume = MenuItem::with_id(app, "resume-all", &text.resume_all, true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", &text.quit, true, None::<&str>)?;
    let separator = PredefinedMenuItem::separator(app)?;
    let separator_two = PredefinedMenuItem::separator(app)?;
    Menu::with_items(
        app,
        &[&show, &separator, &pause, &resume, &separator_two, &quit],
    )
}

pub(crate) fn refresh_tray_menu(app: &tauri::AppHandle, language: &str) -> Result<(), String> {
    let Some(tray) = app.tray_by_id("main") else {
        return Ok(());
    };
    let menu =
        tray_menu(app, language).map_err(|error| format!("cannot build tray menu: {error}"))?;
    tray.set_menu(Some(menu))
        .map_err(|error| format!("cannot refresh tray menu: {error}"))
}

/// Shows the main window, rebuilding it when it no longer exists. A close while
/// `minimize_to_tray` is on destroys the window to free its WebView memory, so
/// the tray menu, the tray icon and the single-instance callback reopen it
/// through this single path.
fn focus_main_window(app: &tauri::AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
        return;
    }
    match build_main_window(app) {
        Ok(window) => {
            let _ = window.show();
            let _ = window.set_focus();
        }
        Err(error) => {
            logging::error(&format!("could not open the main window: {error}"));
            eprintln!("could not open the main window: {error}");
        }
    }
}

/// Last saved geometry, clamped to the monitors that are attached right now.
fn saved_window_bounds(app: &tauri::AppHandle) -> Option<window_state::WindowBounds> {
    let state = app.try_state::<AppState>()?;
    let saved = window_state::load(&state.app_data_dir.join(window_state::WINDOW_STATE_FILE))?;
    let monitors: Vec<window_state::MonitorRect> = app
        .available_monitors()
        .unwrap_or_default()
        .into_iter()
        .map(|monitor| {
            let position = monitor.position();
            let size = monitor.size();
            window_state::MonitorRect {
                x: position.x,
                y: position.y,
                width: size.width,
                height: size.height,
            }
        })
        .collect();
    window_state::clamp_to_monitors(
        saved,
        &monitors,
        window_state::MIN_WIDTH,
        window_state::MIN_HEIGHT,
    )
}

/// Saves one native window's current rectangle through the shared path.
fn persist_window_bounds(
    state: &AppState,
    position: Result<tauri::PhysicalPosition<i32>, tauri::Error>,
    size: Result<tauri::PhysicalSize<u32>, tauri::Error>,
    minimized: Result<bool, tauri::Error>,
    maximized: Result<bool, tauri::Error>,
) {
    if minimized.unwrap_or(false) {
        return;
    }
    let (Ok(position), Ok(size), Ok(maximized)) = (position, size, maximized) else {
        return;
    };
    if size.width == 0 || size.height == 0 {
        return;
    }
    let current =
        window_state::WindowBounds::new(position.x, position.y, size.width, size.height, maximized);
    let path = state.app_data_dir.join(window_state::WINDOW_STATE_FILE);
    let existing = window_state::load(&path);
    let merged = window_state::merge_geometry(existing, current);
    if let Err(error) = window_state::save(&path, &merged) {
        logging::warn(&format!("cannot save window geometry: {error}"));
    }
}

/// Saves bounds from a window event handler (`WindowEvent` carries a `Window`).
fn save_window_bounds<R: tauri::Runtime>(window: &tauri::Window<R>) {
    if window.is_fullscreen().unwrap_or(false) {
        return;
    }
    let Some(state) = window.try_state::<AppState>() else {
        return;
    };
    persist_window_bounds(
        &state,
        window.outer_position(),
        window.inner_size(),
        window.is_minimized(),
        window.is_maximized(),
    );
}

/// Saves bounds from the `ExitRequested` handler (`get_webview_window` returns
/// a `WebviewWindow`; `get_window` is behind Tauri's unstable feature).
pub(crate) fn save_webview_window_bounds<R: tauri::Runtime>(window: &tauri::WebviewWindow<R>) {
    if window.is_fullscreen().unwrap_or(false) {
        return;
    }
    let Some(state) = window.try_state::<AppState>() else {
        return;
    };
    persist_window_bounds(
        &state,
        window.outer_position(),
        window.inner_size(),
        window.is_minimized(),
        window.is_maximized(),
    );
}

/// The window is built on demand instead of at launch, and rebuilt after a
/// close-to-tray destroyed it, so neither a background start nor a closed
/// window keeps a WebView process in memory. Saved physical bounds are
/// restored when they still fit an attached monitor; otherwise the window is
/// centered as before.
fn build_main_window(app: &tauri::AppHandle) -> tauri::Result<tauri::WebviewWindow> {
    let saved = saved_window_bounds(app);
    let mut builder =
        tauri::WebviewWindowBuilder::new(app, "main", tauri::WebviewUrl::App("/".into()))
            .title("Zylra")
            .decorations(false)
            .inner_size(1536.0, 1024.0)
            .min_inner_size(820.0, 600.0);
    if saved.is_none() {
        builder = builder.center();
    }
    let window = builder.build()?;
    if let Some(bounds) = saved {
        let _ = window.set_size(tauri::PhysicalSize::<u32>::new(bounds.width, bounds.height));
        let _ = window.set_position(tauri::PhysicalPosition::<i32>::new(bounds.x, bounds.y));
        if bounds.maximized {
            let _ = window.maximize();
        }
    }
    renderer_memory::configure(&window);
    Ok(window)
}

/// Installs anything missing (launch only) and refreshes every managed tool.
/// Both steps do network and disk work, so this runs off the UI thread.
fn refresh_toolchain(app: &tauri::AppHandle, state: &AppState, install_missing: bool) {
    let Ok(settings) = state.db.get_settings() else {
        return;
    };
    let dir = state.app_data_dir.clone();

    if install_missing && settings.auto_install_tools {
        let report = update::ensure_missing_tools(&dir);
        if report.any_updated {
            crate::emit::emit_main(app, "tools-updated", &report);
        }
    }

    if settings.auto_update_tools {
        let report = update::update_managed_only(&dir);
        if report.any_updated {
            crate::emit::emit_main(app, "tools-updated", &report);
        }
    }
}

/// Where new downloads land. The platform answer wins; the fallbacks cover a
/// Linux session without XDG user directories, where `download_dir()` is empty
/// and the old build silently used the hidden app-data folder.
fn default_download_dir(platform_dir: Option<PathBuf>, app_data_dir: &Path) -> PathBuf {
    if let Some(dir) = platform_dir.filter(|dir| !dir.as_os_str().is_empty()) {
        return dir;
    }
    if let Some(home) = std::env::var_os("HOME").map(PathBuf::from) {
        if let Ok(text) = std::fs::read_to_string(home.join(".config/user-dirs.dirs")) {
            for line in text.lines() {
                let Some(rest) = line.trim().strip_prefix("XDG_DOWNLOAD_DIR=\"") else {
                    continue;
                };
                let Some(value) = rest.strip_suffix('"') else {
                    continue;
                };
                let value = value.replace("$HOME", &home.to_string_lossy());
                if !value.trim().is_empty() {
                    return PathBuf::from(value);
                }
            }
        }
        let downloads = home.join("Downloads");
        if downloads.is_dir() {
            return downloads;
        }
    }
    app_data_dir.join("Downloads")
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    // Tauri's default multi-thread runtime keeps one worker per CPU and a
    // 512-thread blocking pool alive for minutes. Install a bounded runtime
    // before any plugin or setup hook can spawn onto it; keeping the runtime
    // value in scope keeps its worker threads alive until the event loop ends.
    let runtime = match memory::runtime_builder().build() {
        Ok(runtime) => runtime,
        Err(error) => {
            eprintln!("cannot start the async runtime: {error}");
            return;
        }
    };
    tauri::async_runtime::set(runtime.handle().clone());
    let app = tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, args, _cwd| {
            let hidden = args.iter().any(|argument| argument == "--hidden");
            if !hidden {
                focus_main_window(app);
            }
        }))
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_process::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .setup(|app| {
            let app_data_dir = app
                .path()
                .app_data_dir()
                .map_err(|error| std::io::Error::other(error.to_string()))?;
            logging::init(&app_data_dir);
            logging::info(&format!(
                "Zylra {} starting on {} {}",
                app.package_info().version,
                std::env::consts::OS,
                std::env::consts::ARCH
            ));
            let default_download_dir =
                default_download_dir(app.path().download_dir().ok(), &app_data_dir);
            let state = AppState::new(app_data_dir.clone(), default_download_dir)
                .map_err(std::io::Error::other)?;
            commands::prime_rate(&state);
            archive::recover(&state);
            app.manage(state.clone());

            let bridge_token = state.bridge_token.clone();
            bridge::start(app.handle().clone(), state.clone(), bridge_token);
            ext_bridge::remember_app_path(&app_data_dir);
            ext_bridge::start(app.handle().clone(), state.clone());
            commands::start_scheduler(app.handle().clone(), state.clone());
            archive::start_scheduler(app.handle().clone(), state.clone());
            progress::start_timer(app.handle().clone(), state.clone());

            let startup_app = app.handle().clone();
            let startup_state = state.clone();
            std::thread::spawn(move || {
                // An updated app ships an updated bridge; refresh the copy the
                // browsers launch so the fix takes effect without reinstalling
                // the extension. Best effort and off the UI thread.
                crate::ext_install::sync_host(&startup_state.app_data_dir);
                refresh_toolchain(&startup_app, &startup_state, true);

                // Keep the toolchain fresh while the app stays open. The launch
                // pass just ran, so wait one interval before the first refresh.
                const INTERVAL: std::time::Duration = std::time::Duration::from_secs(6 * 60 * 60);
                loop {
                    std::thread::sleep(INTERVAL);
                    refresh_toolchain(&startup_app, &startup_state, false);
                }
            });

            let initial_language = state
                .db
                .get_settings()
                .map(|settings| settings.language)
                .unwrap_or_else(|_| "en".to_string());
            if let (Some(icon), Ok(menu)) = (
                app.default_window_icon().cloned(),
                tray_menu(app.handle(), &initial_language),
            ) {
                let handle = app.handle().clone();
                let tray = tauri::tray::TrayIconBuilder::with_id("main")
                    .icon(icon)
                    .tooltip("Zylra")
                    .menu(&menu)
                    .show_menu_on_left_click(false)
                    .on_menu_event(move |app, event| {
                        let id = event.id().as_ref().to_string();
                        match id.as_str() {
                            "show" => focus_main_window(app),
                            "pause-all" => {
                                if let Some(state) = app.try_state::<AppState>() {
                                    let _ = commands::pause_all_internal(app, &state);
                                }
                            }
                            "resume-all" => {
                                if let Some(state) = app.try_state::<AppState>() {
                                    let _ = commands::resume_all_internal(app, &state);
                                }
                            }
                            "quit" => request_quit_action(app),
                            _ => {}
                        }
                    })
                    .on_tray_icon_event(move |_tray, event| {
                        if let tauri::tray::TrayIconEvent::Click {
                            button: tauri::tray::MouseButton::Left,
                            button_state: tauri::tray::MouseButtonState::Up,
                            ..
                        } = event
                        {
                            focus_main_window(&handle);
                        }
                    })
                    .build(app);
                if let Err(error) = tray {
                    logging::error(&format!("could not create tray icon: {error}"));
                    eprintln!("could not create tray icon: {error}");
                }
            }

            let start_hidden = state
                .db
                .get_settings()
                .map(|settings| settings.run_in_background)
                .unwrap_or(true);
            if let Err(error) = autostart::apply(start_hidden) {
                logging::warn(&format!(
                    "cannot update the background startup entry: {error}"
                ));
                eprintln!("cannot update the background startup entry: {error}");
            }
            if !autostart::launched_hidden() {
                if let Err(error) = build_main_window(app.handle()) {
                    logging::error(&format!("could not open the main window: {error}"));
                    eprintln!("could not open the main window: {error}");
                }
            }

            Ok(())
        })
        .on_window_event(|window, event| match event {
            WindowEvent::CloseRequested { api, .. } => {
                if window.label() != "main" {
                    return;
                }
                save_window_bounds(window);
                let Some(state) = window.try_state::<AppState>() else {
                    return;
                };
                let minimize = state
                    .db
                    .get_settings()
                    .map(|settings| settings.minimize_to_tray)
                    .unwrap_or(false);
                let tray_available = window.app_handle().tray_by_id("main").is_some();
                let active_downloads = state.db.active_download_count().unwrap_or(0);
                // No tray means "minimize to tray" would orphan the process.
                match close_action(minimize && tray_available, active_downloads) {
                    CloseAction::MinimizeToTray => {
                        // Destroy instead of hide: a hidden window keeps its WebView
                        // process and memory alive. Destroying releases them while the
                        // tray, downloads and extension bridge keep running; the window
                        // is rebuilt on demand by `focus_main_window`. `destroy` does
                        // not emit CloseRequested, so this cannot loop back here.
                        api.prevent_close();
                        if let Err(error) = window.destroy() {
                            logging::error(&format!(
                                "could not destroy the main window for the tray: {error}"
                            ));
                            eprintln!("could not destroy the main window for the tray: {error}");
                        }
                        memory::trim_allocator();
                    }
                    CloseAction::ConfirmExit => {
                        api.prevent_close();
                        request_exit_confirmation(window.app_handle());
                    }
                    CloseAction::Exit => {
                        // Allow default close; ExitRequested will permit exit when
                        // minimize-to-tray is off.
                    }
                }
            }
            WindowEvent::Resized(_) | WindowEvent::Focused(_) if window.label() == "main" => {
                renderer_memory::sync_window_state(window);
            }
            _ => {}
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_settings,
            commands::save_settings,
            commands::runtime_info,
            commands::disk_usage,
            commands::list_queue,
            commands::list_history_page,
            commands::get_telemetry,
            commands::get_segments,
            commands::set_window_hidden,
            commands::minimize_window,
            commands::detect_binaries,
            commands::add_downloads,
            commands::handle_deep_link,
            commands::pause_download,
            commands::resume_download,
            commands::retry_download,
            commands::restart_download,
            commands::remove_download,
            commands::clear_finished,
            commands::clear_history,
            commands::open_history_file,
            commands::reveal_history_item,
            commands::delete_history_entry,
            commands::pause_all,
            commands::resume_all,
            commands::toggle_turtle_mode,
            commands::pick_download_folder,
            commands::open_downloaded_file,
            commands::reveal_in_folder,
            commands::probe_url_preview,
            commands::set_download_mirrors,
            commands::replace_download_url,
            commands::extension_status,
            commands::install_extension_host,
            commands::install_browser_extension,
            commands::uninstall_browser_extension,
            commands::diagnostics_info,
            commands::launch_browser,
            commands::open_extension_page,
            commands::check_ytdlp_update,
            commands::update_ytdlp,
            commands::ensure_missing_tools,
            commands::update_all_tools,
            commands::prepare_media_playback,
            commands::cancel_media_preparation,
            commands::clear_playback_cache,
            commands::set_player_fullscreen,
            commands::check_app_update,
            commands::install_app_update,
            commands::list_archive_jobs,
            commands::cancel_archive_job,
            commands::pack_now,
            commands::open_path,
            commands::reveal_path,
        ])
        .build(tauri::generate_context!())
        .expect("error while building Zylra");
    app.run(|handle, event| match event {
        tauri::RunEvent::ExitRequested { api, code, .. } => {
            if let Some(window) = handle.get_webview_window("main") {
                save_webview_window_bounds(&window);
            }
            // A close-to-tray destroys the main window, so the app may have no
            // windows at all: keep the bridge alive for the extension and only
            // let an explicit quit (tray menu) end the process.
            let minimize_to_tray = handle
                .try_state::<AppState>()
                .and_then(|state| state.db.get_settings().ok())
                .map(|settings| settings.minimize_to_tray)
                .unwrap_or(false);
            let tray_available = handle.tray_by_id("main").is_some();
            if should_prevent_exit(code.is_none(), minimize_to_tray, tray_available) {
                api.prevent_exit();
            }
        }
        tauri::RunEvent::Exit => {
            logging::info("Zylra exiting");
            if let Some(state) = handle.try_state::<AppState>() {
                commands::kill_all_children(&state);
                archive::cancel_all(&state);
                crate::player::kill_all_children(&state.player_children);
            }
        }
        _ => {}
    });
}

#[allow(dead_code)]
fn _assert_state_send(state: &AppState) {
    let _ = state.running.lock().map(|value| value.len());
    let _ = state.turtle.load(Ordering::Relaxed);
}

#[cfg(test)]
mod download_dir_tests {
    use super::{
        close_action, default_download_dir, minimize_action, should_prevent_exit, CloseAction,
        MinimizeAction,
    };
    use std::path::{Path, PathBuf};

    #[test]
    fn platform_directory_wins() {
        let dir =
            default_download_dir(Some(PathBuf::from("/home/u/Downloads")), Path::new("/data"));
        assert_eq!(dir, PathBuf::from("/home/u/Downloads"));
    }

    #[test]
    fn missing_platform_answer_still_returns_a_usable_folder() {
        let base = std::env::temp_dir().join("zylra-default-download-test");
        let dir = default_download_dir(None, &base);
        assert!(dir.is_absolute());
        assert!(!dir.as_os_str().is_empty());
    }

    #[test]
    fn close_action_respects_minimize_to_tray_and_active_downloads() {
        assert_eq!(close_action(true, 0), CloseAction::MinimizeToTray);
        assert_eq!(close_action(true, 3), CloseAction::MinimizeToTray);
        assert_eq!(close_action(false, 0), CloseAction::Exit);
        assert_eq!(close_action(false, 2), CloseAction::ConfirmExit);
    }

    #[test]
    fn minimize_action_uses_the_tray_only_when_enabled_and_available() {
        assert_eq!(minimize_action(true, true), MinimizeAction::MinimizeToTray);
        assert_eq!(minimize_action(true, false), MinimizeAction::Minimize);
        assert_eq!(minimize_action(false, true), MinimizeAction::Minimize);
        assert_eq!(minimize_action(false, false), MinimizeAction::Minimize);
    }

    #[test]
    fn should_prevent_exit_only_for_tray_mode_without_explicit_code() {
        assert!(should_prevent_exit(true, true, true));
        assert!(!should_prevent_exit(false, true, true));
        assert!(!should_prevent_exit(true, false, true));
        assert!(!should_prevent_exit(true, true, false));
        assert!(!should_prevent_exit(false, false, false));
    }
}
