# Phase 2 — UI that does not re-render itself

Date: 2026-12-24. Scope: frontend state and rendering only. No schema change
and no Rust change; existing 0.6.3 databases open unchanged. The runtime
numbers below are from the debug build served by Vite on the dev URL because
the render counters and hidden-state probe exist only in dev mode
(`import.meta.env.DEV`); they are compiled out of release builds.

## What changed

- `src/live.ts` is a small external store over `useSyncExternalStore` with
  module-level `progress`, `sparklines` and `totals`. It exposes `useLive(id)`,
  `useSparkline(id)` and `useTotals()`; components subscribe to the snapshot
  they need, and `applyProgressBatch` / `applyTelemetry` only notify when the
  values changed. `retainActive(ids)` drops entries for downloads that left
  `downloading`; `seedDemo` loads the browser demo snapshot.
- `src/App.tsx` no longer holds `progress`, `sparklines` or `telemetry` in
  root state. `SidebarTelemetry` subscribes to `useTotals()` on its own, and
  the `progress-batch` listener calls `applyProgressBatch` directly.
  `refreshQueue` calls `retainActive` for the ids still downloading and uses
  `mergeQueue`, which keeps the previous item object when every field is equal
  and the previous array when nothing changed.
- `src/components/DownloadsView.tsx` extracts the card into a memoised
  `DownloadRow`. The changing part (percent bar, bytes, speed, ETA, sparkline)
  is a separate memoised `DownloadLive` that subscribes only to its own `id`.
  Row actions receive stable callbacks that take the `id`; `QueueSpeedTotal`
  and `RailConnections` subscribe to `useTotals()`.
- Hidden/minimised window: `App` toggles `app-hidden` on `<html>` from
  `document.hidden`, and `styles.css` pauses every CSS animation under
  `html.app-hidden`. Progress batches are ignored while `document.hidden`, and
  Rust already stops the timer and sends one full snapshot on restore.
- `HistoryView`, `SettingsView`, `ExtensionView` and `MediaPlayerModal` are
  loaded with `React.lazy` and wrapped in `Suspense`.
- `src/devProbe.ts` mirrors render counters (`renders.app`, `renders.downloads`,
  `renders.row.<id>`, `renders.live.<id>`) and the hidden/animation probe to
  localStorage in dev builds only.
- `bench/phase2_live.py` drives the acceptance run: render isolation, hidden
  pause and S4 WebView memory.

## Acceptance

Raw result: `docs/perf/phase2-live.json`. Harness: `bench/phase2_live.py`.
Run (Linux, Xvfb `:99` + openbox, Vite dev server on 1420):

```bash
python3 bench/phase2_live.py --mode all --minutes 15 --json docs/perf/phase2-live.json
```

The render part starts a local `bench/server.py` on 19090 and adds 4 URLs
(max_concurrent=3: ids 1–3 downloading, id 4 queued), then samples the dev
counters over 5 seconds. The memory part starts a second server on 19091 with
`--per-conn-rate 10000`, six 300 MB downloads, and samples PSS every 15 s for
15 minutes (`scripts/measure-memory`).

| Criterion | Measured | Result |
| --- | --- | --- |
| One progress update renders no other card | 5.0 s window: 6 batches, 16 item updates; `live.1` +6, `live.2` +6, `live.3` +4, `live.4` +0; `row.1..4` +0; `downloads` +0; `app` +0 | pass |
| Minimised window pauses updates | `app-hidden` set, 0 batches received, 0 renders in 5 s, CSS keyframe animations running 0; restore delivered 3 batches and live deltas 4/4/4 | pass |
| S4 WebView memory growth minute 2 → minute 15 ≤ 10 MB | webview PSS 179,584,000 → 182,951,936 bytes = **+3.21 MB** (tree PSS +3.42 MB); 60 samples; six downloads still active at end | pass |

Notes:

- The hidden-state probe counts `CSSAnimation` and `CSSTransition` separately
  because `animation-play-state` does not apply to transitions. While hidden,
  the 5 s window recorded 0 keyframe animations and 3 transitions still running:
  they are the finite 160 ms progress-bar width transitions started by the last
  batch before minimising, not infinite animations.
- Over the 15-minute run the full-card counters (`row.1..6`, `downloads`, `app`)
  increased by exactly 1 each (initial structural render); the per-id live
  counters increased about 560 times each, one per progress batch for the six
  active downloads.
- `document.hidden` fired on minimise under Xvfb/openbox. Wayland desktops,
  Windows and macOS were not tested here, so the minimise signal on those
  sessions is unverified.
- `npm run build` produces separate lazy chunks: HistoryView 7.31 kB,
  ExtensionView 10.99 kB, MediaPlayerModal 17.97 kB, SettingsView 24.88 kB,
  entry index 538.65 kB.
