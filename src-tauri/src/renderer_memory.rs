//! Platform WebView memory settings.
//!
//! Linux (WebKitGTK): the main window is a single-page app that never
//! navigates, so the `DocumentViewer` cache model disables the page cache and
//! back/forward cache that WebKit keeps for browser-style navigation.
//!
//! Windows (WebView2): the renderer starts at the default memory target and
//! switches to the `Low` target while the window is minimized or hidden, then
//! back to `Normal` when it is shown again.

use tauri::WebviewWindow;

/// Applies the low-memory renderer profile when the main window is created.
pub fn configure(window: &WebviewWindow) {
    #[cfg(target_os = "linux")]
    {
        use webkit2gtk::{CacheModel, WebContextExt, WebViewExt};
        let _ = window.with_webview(|webview| {
            let view = webview.inner();
            if let Some(context) = view.context() {
                context.set_cache_model(CacheModel::DocumentViewer);
            }
        });
    }
    #[cfg(windows)]
    {
        set_low_memory(window, false);
    }
    #[cfg(not(any(target_os = "linux", windows)))]
    let _ = window;
}

/// Keeps the renderer memory target in sync with the window state. Only the
/// Windows WebView2 target level changes here; other platforms are no-ops.
pub fn sync_window_state(window: &tauri::Window) {
    #[cfg(windows)]
    {
        use tauri::Manager;
        let Some(webview) = window.app_handle().get_webview_window(window.label()) else {
            return;
        };
        let low = window.is_minimized().unwrap_or(false) || !window.is_visible().unwrap_or(true);
        set_low_memory(&webview, low);
    }
    #[cfg(not(windows))]
    let _ = window;
}

#[cfg(windows)]
static LAST_LOW: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Sets WebView2's `MemoryUsageTargetLevel` to `Low` or `Normal`. Older
/// WebView2 runtimes without `ICoreWebView2_19` are left at their default.
#[cfg(windows)]
fn set_low_memory(window: &WebviewWindow, low: bool) {
    use std::sync::atomic::Ordering;
    use webview2_com::Microsoft::Web::WebView2::Win32::{
        ICoreWebView2_19, COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW,
        COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL,
    };
    use windows_core::Interface;

    if LAST_LOW.swap(low, Ordering::Relaxed) == low {
        return;
    }
    let level = if low {
        COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW
    } else {
        COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL
    };
    let _ = window.with_webview(move |webview| {
        let controller = webview.controller();
        let Ok(core) = (unsafe { controller.CoreWebView2() }) else {
            return;
        };
        let Ok(core19) = core.cast::<ICoreWebView2_19>() else {
            return;
        };
        let _ = unsafe { core19.SetMemoryUsageTargetLevel(level) };
    });
}
