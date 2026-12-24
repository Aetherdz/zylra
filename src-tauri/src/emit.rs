//! Window-aware event emission. The main window is destroyed on close-to-tray
//! to release its WebView memory; emitting while it is gone would only
//! serialize payloads that nothing can receive. Background work keeps running
//! without a window and the rebuilt UI loads its state on mount.

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};

/// Emits `event` to the main window only while it exists.
pub fn emit_main<S: Serialize + Clone>(app: &AppHandle, event: &str, payload: S) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.emit(event, payload);
    }
}

/// Emits a payload-free event to the main window only while it exists.
pub fn emit_main_empty(app: &AppHandle, event: &str) {
    emit_main(app, event, ());
}
