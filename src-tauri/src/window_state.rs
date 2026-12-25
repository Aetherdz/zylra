//! Persistent main-window geometry.
//!
//! The window is rebuilt from scratch whenever it is reopened from the tray,
//! so its last normal bounds are stored in `<app-data>/window-state.json`.
//! Bounds are validated and clamped against the monitors that are actually
//! attached at launch: a saved position on a disconnected display must never
//! leave the window off-screen, and a tiny or huge saved size must never
//! produce an unusable window. While the window is maximized only the
//! `maximized` flag is updated; the previous normal bounds are kept so that
//! unmaximizing restores a sensible rectangle.

use std::fs;
use std::io;
use std::path::Path;

use serde::{Deserialize, Serialize};

pub const WINDOW_STATE_FILE: &str = "window-state.json";
pub const MIN_WIDTH: u32 = 820;
pub const MIN_HEIGHT: u32 = 600;

/// Saved window rectangle in physical pixels, plus whether it was maximized.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WindowBounds {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
    #[serde(default)]
    pub maximized: bool,
}

/// One monitor's physical rectangle.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MonitorRect {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

impl WindowBounds {
    pub fn new(x: i32, y: i32, width: u32, height: u32, maximized: bool) -> Self {
        Self {
            x,
            y,
            width,
            height,
            maximized,
        }
    }
}

/// Parses a state file body. Missing/garbage files simply mean "no state".
pub fn parse(text: &str) -> Option<WindowBounds> {
    let state: WindowBounds = serde_json::from_str(text).ok()?;
    if state.width == 0 || state.height == 0 {
        return None;
    }
    Some(state)
}

pub fn load(path: &Path) -> Option<WindowBounds> {
    let text = fs::read_to_string(path).ok()?;
    parse(&text)
}

/// Writes the state atomically via a sibling temporary file.
pub fn save(path: &Path, state: &WindowBounds) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let body = serde_json::to_vec_pretty(state).map_err(io::Error::other)?;
    let tmp = path.with_extension("json.tmp");
    fs::write(&tmp, body)?;
    if let Err(error) = fs::rename(&tmp, path) {
        // Windows refuses to rename over an existing file.
        let _ = fs::remove_file(path);
        if let Err(second) = fs::rename(&tmp, path) {
            let _ = fs::remove_file(&tmp);
            return Err(if second.kind() == io::ErrorKind::NotFound {
                error
            } else {
                second
            });
        }
    }
    Ok(())
}

fn overlap_area(left: &MonitorRect, right: &MonitorRect) -> i64 {
    let ax1 = left.x as i64;
    let ay1 = left.y as i64;
    let ax2 = ax1 + left.width as i64;
    let ay2 = ay1 + left.height as i64;
    let bx1 = right.x as i64;
    let by1 = right.y as i64;
    let bx2 = bx1 + right.width as i64;
    let by2 = by1 + right.height as i64;
    let overlap_x = (ax2.min(bx2) - ax1.max(bx1)).max(0);
    let overlap_y = (ay2.min(by2) - ay1.max(by1)).max(0);
    overlap_x.saturating_mul(overlap_y)
}

fn intersection_area(state: &WindowBounds, monitor: &MonitorRect) -> i64 {
    let window = MonitorRect {
        x: state.x,
        y: state.y,
        width: state.width,
        height: state.height,
    };
    overlap_area(&window, monitor)
}

fn monitor_contains_point(monitor: &MonitorRect, x: i64, y: i64) -> bool {
    let mx1 = monitor.x as i64;
    let my1 = monitor.y as i64;
    let mx2 = mx1 + monitor.width as i64;
    let my2 = my1 + monitor.height as i64;
    x >= mx1 && x < mx2 && y >= my1 && y < my2
}

fn choose_monitor<'a>(state: &WindowBounds, monitors: &'a [MonitorRect]) -> &'a MonitorRect {
    let mut best = &monitors[0];
    let mut best_area = intersection_area(state, best);
    for monitor in &monitors[1..] {
        let area = intersection_area(state, monitor);
        if area > best_area {
            best = monitor;
            best_area = area;
        }
    }
    if best_area > 0 {
        return best;
    }
    // Completely off-screen: prefer the monitor containing the saved center,
    // otherwise fall back to the first monitor (the primary in practice).
    let center_x = state.x as i64 + state.width as i64 / 2;
    let center_y = state.y as i64 + state.height as i64 / 2;
    monitors
        .iter()
        .find(|monitor| monitor_contains_point(monitor, center_x, center_y))
        .unwrap_or(&monitors[0])
}

/// Clamps saved bounds onto an attached monitor so the whole window stays
/// reachable. Returns `None` when there is no monitor information at all.
pub fn clamp_to_monitors(
    state: WindowBounds,
    monitors: &[MonitorRect],
    min_width: u32,
    min_height: u32,
) -> Option<WindowBounds> {
    if monitors.is_empty() {
        return None;
    }
    let monitor = choose_monitor(&state, monitors);
    let max_width = monitor.width.max(1);
    let max_height = monitor.height.max(1);
    let min_width = min_width.min(max_width).max(1);
    let min_height = min_height.min(max_height).max(1);
    let width = state.width.max(1).clamp(min_width, max_width);
    let height = state.height.max(1).clamp(min_height, max_height);
    let max_x = monitor.x.saturating_add((max_width - width) as i32);
    let max_y = monitor.y.saturating_add((max_height - height) as i32);
    Some(WindowBounds {
        x: state.x.clamp(monitor.x, max_x),
        y: state.y.clamp(monitor.y, max_y),
        width,
        height,
        maximized: state.maximized,
    })
}

/// Keeps the last normal bounds while the window is maximized, so unmaximizing
/// (or relaunching unmaximized) restores a real rectangle instead of the
/// monitor-sized maximized bounds.
pub fn merge_geometry(existing: Option<WindowBounds>, current: WindowBounds) -> WindowBounds {
    if current.maximized {
        existing
            .map(|previous| WindowBounds {
                maximized: true,
                ..previous
            })
            .unwrap_or(current)
    } else {
        WindowBounds {
            maximized: false,
            ..current
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PRIMARY: MonitorRect = MonitorRect {
        x: 0,
        y: 0,
        width: 1920,
        height: 1080,
    };
    const SECOND: MonitorRect = MonitorRect {
        x: 1920,
        y: 0,
        width: 2560,
        height: 1440,
    };

    #[test]
    fn parse_round_trips_and_rejects_bad_state() {
        let state = WindowBounds::new(120, -40, 1400, 900, true);
        let text = serde_json::to_string(&state).unwrap();
        assert_eq!(parse(&text), Some(state));
        assert_eq!(parse("not json"), None);
        assert_eq!(parse(r#"{"x":0,"y":0,"width":0,"height":800}"#), None);
        assert_eq!(
            parse(r#"{"x":10,"y":20,"width":1180,"height":800}"#),
            Some(WindowBounds::new(10, 20, 1180, 800, false))
        );
    }

    #[test]
    fn save_and_load_use_the_app_data_file() {
        let dir = std::env::temp_dir().join(format!(
            "zylra-window-state-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let path = dir.join(WINDOW_STATE_FILE);
        let state = WindowBounds::new(64, 48, 1180, 800, false);
        save(&path, &state).unwrap();
        assert_eq!(load(&path), Some(state));
        // Overwriting an existing state file also works.
        let second = WindowBounds::new(200, 120, 1280, 860, true);
        save(&path, &second).unwrap();
        assert_eq!(load(&path), Some(second));
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn in_bounds_state_is_untouched() {
        let state = WindowBounds::new(100, 80, 1180, 800, false);
        assert_eq!(
            clamp_to_monitors(state, &[PRIMARY], MIN_WIDTH, MIN_HEIGHT),
            Some(state)
        );
    }

    #[test]
    fn off_screen_state_is_clamped_to_nearest_edges() {
        let monitors = [PRIMARY];
        let too_far = WindowBounds::new(5000, 5000, 1180, 800, false);
        assert_eq!(
            clamp_to_monitors(too_far, &monitors, MIN_WIDTH, MIN_HEIGHT),
            Some(WindowBounds::new(1920 - 1180, 1080 - 800, 1180, 800, false))
        );
        let negative = WindowBounds::new(-900, -700, 1180, 800, false);
        assert_eq!(
            clamp_to_monitors(negative, &monitors, MIN_WIDTH, MIN_HEIGHT),
            Some(WindowBounds::new(0, 0, 1180, 800, false))
        );
    }

    #[test]
    fn size_is_clamped_between_minimum_and_monitor() {
        let tiny = WindowBounds::new(10, 10, 320, 200, false);
        assert_eq!(
            clamp_to_monitors(tiny, &[PRIMARY], MIN_WIDTH, MIN_HEIGHT),
            Some(WindowBounds::new(10, 10, MIN_WIDTH, MIN_HEIGHT, false))
        );
        let huge = WindowBounds::new(-50, -50, 4000, 3000, false);
        assert_eq!(
            clamp_to_monitors(huge, &[PRIMARY], MIN_WIDTH, MIN_HEIGHT),
            Some(WindowBounds::new(0, 0, 1920, 1080, false))
        );
    }

    #[test]
    fn monitor_smaller_than_minimum_uses_the_monitor_size() {
        let small = MonitorRect {
            x: 0,
            y: 0,
            width: 640,
            height: 480,
        };
        let state = WindowBounds::new(0, 0, 820, 600, false);
        assert_eq!(
            clamp_to_monitors(state, &[small], MIN_WIDTH, MIN_HEIGHT),
            Some(WindowBounds::new(0, 0, 640, 480, false))
        );
    }

    #[test]
    fn secondary_monitor_is_kept_when_it_is_attached() {
        let state = WindowBounds::new(2100, 120, 1400, 900, false);
        assert_eq!(
            clamp_to_monitors(state, &[PRIMARY, SECOND], MIN_WIDTH, MIN_HEIGHT),
            Some(state)
        );
    }

    #[test]
    fn disconnected_monitor_falls_back_to_primary() {
        let state = WindowBounds::new(2100, 120, 1400, 900, false);
        let clamped = clamp_to_monitors(state, &[PRIMARY], MIN_WIDTH, MIN_HEIGHT).unwrap();
        assert_eq!(clamped, WindowBounds::new(520, 120, 1400, 900, false));
        let clamped = clamp_to_monitors(
            WindowBounds::new(4000, 120, 1400, 900, false),
            &[PRIMARY],
            MIN_WIDTH,
            MIN_HEIGHT,
        );
        assert!(clamped.is_some());
    }

    #[test]
    fn monitor_left_of_primary_keeps_negative_coordinates() {
        let left = MonitorRect {
            x: -1920,
            y: 0,
            width: 1920,
            height: 1080,
        };
        let state = WindowBounds::new(-1800, 100, 1180, 800, false);
        assert_eq!(
            clamp_to_monitors(state, &[PRIMARY, left], MIN_WIDTH, MIN_HEIGHT),
            Some(state)
        );
    }

    #[test]
    fn no_monitors_means_no_restored_state() {
        assert_eq!(
            clamp_to_monitors(
                WindowBounds::new(0, 0, 1180, 800, false),
                &[],
                MIN_WIDTH,
                MIN_HEIGHT
            ),
            None
        );
    }

    #[test]
    fn maximized_keeps_previous_normal_bounds() {
        let previous = Some(WindowBounds::new(100, 80, 1180, 800, false));
        let current = WindowBounds::new(0, 0, 1920, 1080, true);
        assert_eq!(
            merge_geometry(previous, current),
            WindowBounds::new(100, 80, 1180, 800, true)
        );
        assert_eq!(
            merge_geometry(None, current),
            WindowBounds::new(0, 0, 1920, 1080, true)
        );
        let restored = WindowBounds::new(300, 200, 1400, 900, false);
        assert_eq!(
            merge_geometry(previous, restored),
            WindowBounds::new(300, 200, 1400, 900, false)
        );
    }
}
