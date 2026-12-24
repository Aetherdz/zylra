# Phase 1 — single progress channel

Date: 2026-12-24. Scope: progress reporting, SQLite progress batching, queue
refresh events and the blocking list commands. No schema change; existing
0.6.3 databases open unchanged. Release binary was not rebuilt for this
acceptance run; the runtime numbers below are from a debug build (dev URL,
Vite dev server) because the acceptance probe exists only in dev mode.

## What changed

- `src-tauri/src/progress.rs` adds `ProgressHub` (stored in `AppState`). The
  IDM engine and the yt-dlp pipeline only call `record_idm` / `record_ytdlp`;
  they never emit progress events or write progress rows directly.
- One app-wide timer sends a single `progress-batch` event every 500 ms with
  only the items that changed. When no download is active the hub is empty and
  the timer parks on a `Notify` with no timer armed.
- Batch item shape: `id`, `downloadedBytes`, `totalBytes`, `percent`,
  `speedBps`, `eta`, `connectionsActive`, `fragmentIndex`, `fragmentCount`.
  `segments` was removed from the event, `src/types.ts`, the demo snapshot and
  the `bench/engine-bench` shim.
- The timer sends nothing while the window is missing, minimised or hidden:
  Rust checks `is_minimized` / `is_visible` for the main window and the page
  reports `visibilitychange` through `set_window_hidden`. On the first
  eligible tick after suppression it emits one full snapshot of all active
  items.
- SQLite progress is written every 2 seconds in one transaction for all dirty
  items (`Db::write_progress_batch`), with a final write on pause, completion
  and error. Segments are upserted (`ON CONFLICT(queue_id, segment_index) DO
  UPDATE`) instead of delete-and-reinsert. `PRAGMA synchronous = NORMAL` is set
  in `from_connection`.
- `queue-changed` is emitted only for structural changes: add/delete, status
  changes, title/thumbnail and file-path updates. The yt-dlp per-line
  progress-driven `queue-changed` emit was removed.
- `list_queue`, `list_history`, `search_history` and `get_telemetry` are
  `#[tauri::command(async)]`.
- `src/App.tsx` no longer polls on a timer; it listens to `progress-batch` and
  resyncs queue/telemetry (and History when active) on `visibilitychange` /
  `focus`. `src/api.ts` has the dev-only IPC counter and progress probe.

## Acceptance

Raw result: `docs/perf/phase1-progress.json`. Harness: `bench/phase1_progress.py`.

Reproduce (Linux, Xvfb `:99` + openbox, Vite dev server):

```bash
npm run dev -- --host 127.0.0.1 --port 1420 &
cargo build --manifest-path src-tauri/Cargo.toml
ZYLRA_BIN=src-tauri/target/debug/zylra python3 bench/phase1_progress.py
cargo test --manifest-path src-tauri/Cargo.toml --lib progress::
```

| Criterion | Measured | Result |
| --- | --- | --- |
| 3 active downloads, app-wide event rate | 22 emitted batches in 20.0 s = **1.1/s**; max **2** batches in any sliding 1 s window; minimum gap **501 ms**; client received 22 batches (63 item updates across the window) | pass (≤2/s) |
| Idle 60 s, no downloads | `call()` IPC counter 9 before → 9 after (**delta 0**); progress batches 0 | pass |
| Window minimised while 3 downloads active | 10 s minimised: **0** emitted batches, 0 client batches/items; restore produced a full snapshot (first batch after restore carries all 3 items; 2 batches / 6 item updates in the 2 s observation) | pass |
| Final DB values after pause / complete / error | `progress::tests::final_writes_leave_correct_db_values_on_pause_complete_and_error` passes (paused keeps pending bytes and status `paused`; completed settles 100 %; error keeps last durable bytes with speed cleared) | pass |

Notes:

- The minimised window sends one `set_window_hidden` IPC call when
  `visibilitychange` fires; that is the hidden-state signal, not a progress
  event. It is excluded from the 60 s idle criterion because that criterion
  runs with no downloads and no visibility change.
- The emitted-batch timestamps come from the debug-only
  `ZYLRA_PROGRESS_TRACE=1` trace in `progress.rs`; the client counters are the
  dev-only localStorage mirror in `src/api.ts` (`zylra.dev.ipcCalls`,
  `zylra.dev.progressBatches`, `zylra.dev.progressTimes`, ...). Both are
  compiled out of release builds.
- The emitted rate is the authoritative app-wide number because it is taken at
  the single timer in Rust. Client receipt is subject to WebKit/Xvfb event
  delivery jitter: the committed run recorded `client_received_min_gap_ms` 461
  and 3 batches inside one client-side 1 s window, while Rust still emitted
  every batch at least 501 ms apart (max 2 per second). The client batch count
  matched the emitted count.
- `bench/phase1_progress.py` seeds a scratch HOME, starts a local
  `bench/server.py` with `--per-conn-rate 100000`, adds three `big.bin` URLs
  through the loopback bridge, and drives minimise/restore with `xdotool`.

## Known limitation: Wayland minimise

`is_minimized()` is reliable under X11 and is what the acceptance harness
exercises. On Wayland some compositors do not report minimise state to GTK, so
the Rust `is_minimized` check may stay `false` when the window is minimised.
The page `visibilitychange` signal (`set_window_hidden`) remains the fallback
on those sessions; if the compositor also keeps the page "visible", the timer
can keep sending batches while minimised on Wayland. This was not tested on a
Wayland session in this environment (Xvfb/X11 only).

## Untested here

- Windows and macOS (including WebView2/WKWebView visibility and minimise
  behaviour) were not run.
- A real desktop GPU/session was not available; the Xvfb software renderer
  adds event-delivery jitter, which is why the rate check uses the Rust emit
  timestamps as the primary number and records client receipt separately.
- Final DB values are covered by the in-memory SQLite unit test; the real-app
  harness exercises pause/complete/error only through the unit test, not
  through UI clicks.
