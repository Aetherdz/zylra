mod commands;
mod db;
pub mod downloader;
mod models;
mod update;
mod validate;
mod ytdlp;

use std::collections::HashMap;
use std::path::PathBuf;
use std::process::Child;
use std::sync::{Arc, Mutex};

use db::Db;
use tauri::Manager;

pub type ChildHandle = Arc<Mutex<Child>>;

#[derive(Clone)]
pub struct AppState {
    pub db: Arc<Db>,
    pub app_data_dir: PathBuf,
    pub running: Arc<Mutex<Option<i64>>>,
    pub children: Arc<Mutex<HashMap<i64, ChildHandle>>>,
}

impl AppState {
    pub fn new(app_data_dir: PathBuf) -> Result<Self, String> {
        std::fs::create_dir_all(&app_data_dir)
            .map_err(|error| format!("cannot create app data directory: {error}"))?;
        let default_downloads = app_data_dir.join("Downloads");
        std::fs::create_dir_all(&default_downloads)
            .map_err(|error| format!("cannot create default download directory: {error}"))?;
        let database_path = app_data_dir.join("zylra.db");
        let db = Db::open(&database_path)?;
        db.init(&default_downloads.to_string_lossy())?;
        let _ = db.recover_interrupted();
        Ok(Self {
            db: Arc::new(db),
            app_data_dir,
            running: Arc::new(Mutex::new(None)),
            children: Arc::new(Mutex::new(HashMap::new())),
        })
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .setup(|app| {
            let app_data_dir = app
                .path()
                .app_data_dir()
                .map_err(|error| std::io::Error::other(error.to_string()))?;
            let state = AppState::new(app_data_dir).map_err(std::io::Error::other)?;
            app.manage(state.clone());
            commands::start_scheduler(app.handle().clone(), state);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_settings,
            commands::save_settings,
            commands::runtime_info,
            commands::list_queue,
            commands::list_history,
            commands::search_history,
            commands::detect_binaries,
            commands::add_downloads,
            commands::handle_deep_link,
            commands::pause_download,
            commands::resume_download,
            commands::retry_download,
            commands::remove_download,
            commands::clear_finished,
            commands::clear_history,
            commands::check_ytdlp_update,
            commands::update_ytdlp,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Zylra");
}
