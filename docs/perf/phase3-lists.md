# Phase 3 — list virtualisation, paged history and list memory

Date: 2026-12-24. Scope: queue/history list windowing, paged history with a
keyset cursor, list thumbnail bounds and the WebView memory criterion for
1000-item versus 10-item homes. Commits `129c720` (history paging/search),
`14df37a` (thumbnail dimensions/async decode) and the probe/build support
committed alongside this report. **Overall harness result: `passed: false`** —
every list, pagination, reentry and image-width criterion passed, but the
15 MiB memory criterion failed for both tabs (queue **+107.34 MiB**, history
**+112.23 MiB**). The numbers below are taken from the recorded JSON without
adjustment and the threshold was not changed.

## What changed

- **List virtualisation.** `DownloadsView` (`estimateSize: 132`, overscan 6)
  and `HistoryView` (`estimateSize: 104`, gap 8, overscan 6) use
  `@tanstack/react-virtual` against the shared `.app-main` scroll container,
  with top/bottom windowing, scroll-margin tracking and focused-row retention.
  The dev probe mirrors the rendered card count, row range, list total, scroll
  offset, image count/loaded count, maximum displayed image width and maximum
  natural width to WebView localStorage (`src/devProbe.ts`).
- **History keyset pagination and server-side search** (`129c720`).
  `db::history_page(query, cursor, limit)` clamps `limit` to 1–500 (the UI
  requests 100), orders by `completed_at DESC, id DESC`, filters a cursor
  `(completed_at, id)` with
  `completed_at < ? OR (completed_at = ? AND id < ?)`, fetches `limit + 1`
  rows and returns the last row as `next_cursor` when more exist. The optional
  query matches `title`, `url`, `extractor`, `video_id` and `file_path`
  case-insensitively (`instr(lower(column), lower(?))`), the same columns as
  the old unpaginated search. Migration `user_version 12` drops
  `history_completed_idx` and creates
  `history_completed_id_idx(completed_at DESC, id DESC)`. The
  `list_history_page` command also schedules thumbnail conversion for returned
  rows that still carry a remote HTTPS preview.
- **Frontend pagination** (`src/App.tsx`, `HistoryView.tsx`). History is
  fetched only while the History tab is open: entering the tab loads the first
  page for the current query after a 150 ms debounce, typing refetches the
  first page, and the list asks for the next page when the last virtual row is
  within three rows of the loaded end (`lastVirtualIndex >= total - 3`). A
  request counter discards stale responses and appended pages are deduplicated
  by id. Leaving the tab clears loaded items, cursor and search query, so
  returning re-fetches only the first page.
- **Thumbnail bounds** (`14df37a`, `db69a35`). List previews are local
  320 px JPEGs rendered through `Thumb.tsx` with explicit intrinsic
  `width=320` / `height=180`, `loading="lazy"` and `decoding="async"`; CSS
  sizes the box (74 px queue, 94 px history at this window size). Remote
  `http(s)` values never reach `<img>` (fallback label shown instead).
- **Memory criterion.** The harness bounds WebView PSS growth after 60 s idle
  on the scrolled tab between the 10-item and 1000-item home
  (`MEMORY_LIMIT_BYTES = 15 MiB`, webview-role PSS difference). The production
  frontend is built with `VITE_ZYLRA_PROBE=1` and served by `npm run preview`
  so the probe exists without Vite dev's React StrictMode double renders and
  module overhead; the debug app binary loads that same `devUrl` on port 1420.

## Acceptance

Raw result: `docs/perf/phase3-lists.json`. Harness: `bench/phase3_lists.py`.
The harness seeds a scratch HOME with 10 and 1000 completed queue rows plus
matching history rows, each with its own 320×180 local JPEG preview, launches
the app, drives it with xdotool, and measures PSS via
`scripts/measure-memory --samples 1` after 60 s idle on the scrolled queue tab
and on the scrolled history tab.

Reproduce (Linux, Xvfb `:99` + openbox, xdotool, scrot, ffmpeg):

```bash
# 1. Probe-enabled production frontend served on the dev URL port.
VITE_ZYLRA_PROBE=1 npm run build
npm run preview -- --host 127.0.0.1 --port 1420 &

# 2. Debug app binary (loads devUrl http://localhost:1420).
#    The recorded run used /tmp/opencode/target-ci/debug/zylra; override ZYLRA_BIN.
cargo build --manifest-path src-tauri/Cargo.toml

# 3. Run the harness (defaults: --items 10 1000 --idle 60,
#    scratch work dir /tmp/zylra-phase3, result docs/perf/phase3-lists.json).
ZYLRA_BIN=src-tauri/target/debug/zylra python3 bench/phase3_lists.py \
  --items 10 1000 --idle 60 --json docs/perf/phase3-lists.json
```

The harness starts Xvfb/openbox if missing and starts `npm run preview` itself
when nothing answers on port 1420; it refuses to run if a Vite dev server is
serving port 1420 (`/src/main.tsx` or `@vite/client` in the page). Without
`VITE_ZYLRA_PROBE=1` the list probe writes nothing and the run cannot measure
the lists. Scratch HOMEs/logs go under `/tmp/zylra-phase3` (override
`ZYLRA_PHASE3_WORK`).

| Criterion | Measured | Result |
| --- | --- | --- |
| Rendered cards stay windowed (limit 40) | Maximum observed across all snapshots: **18** cards (1000-item queue at the bottom, rows 981–998/982–999; 1000-item history bottom 15; 10-item home max 10) | pass (≤40) |
| Displayed/natural image widths | Max displayed **94 px** (history), 74 px (queue); max natural **320 px**; every snapshot had loaded images (`min_images_loaded: 6`) | pass (≤320) |
| History pagination | 1000 rows: first page **100**; after scrolling to the end **1000** loaded (last snapshot rows 985–999); 10 rows: first page 10, loaded 10 | pass |
| History re-entry first page | Leave History for queue, scroll queue to top, return: 1000-row home total **100**, 10-row home total **10** | pass |
| Queue list complete | Initial loaded total 1000 rows (1000-item home) and 10 rows (10-item home) | pass |
| Memory after 60 s idle, queue tab (10 → 1000 rows) | WebView PSS 146.50 → 253.85 MiB = **+107.34 MiB** (+112,559,104 B); tree PSS 248.84 → 358.50 MiB = **+109.66 MiB**; limit 15 MiB | **fail** |
| Memory after 60 s idle, history tab (10 → 1000 rows) | WebView PSS 155.68 → 267.90 MiB = **+112.23 MiB** (+117,677,056 B); tree PSS 259.51 → 372.67 MiB = **+113.15 MiB**; limit 15 MiB | **fail** |

Role breakdown (MiB, from `roles_mb` in the JSON; `process_count` was 3 per
sample and the reported roles are `app` and `webview`):

| Tab | Scenario | app | webview | tree | WebView delta |
| --- | --- | ---: | ---: | ---: | ---: |
| queue | 10 items | 102.34 | 146.50 | 248.84 | — |
| queue | 1000 items | 104.65 | 253.85 | 358.50 | **+107.34** |
| history | 10 items | 103.84 | 155.68 | 259.51 | — |
| history | 1000 items | 104.77 | 267.90 | 372.67 | **+112.23** |

The harness labels the memory fields `*_mb` but computes them as bytes /
1024² (MiB); byte values are in `docs/perf/phase3-lists.json`.

### Memory criterion: failed, honest interpretation

- **The criterion failed:** queue **+107.34 MiB** and history **+112.23 MiB**
  against a **15 MiB** limit. The signed deltas are positive (growth, not
  memory saved), and both exceed the limit by roughly 7×. The `app` role is
  essentially flat (+2.31 MiB queue, +0.93 MiB history); almost all of the
  growth is in the WebView role.
- The failure is not a list-windowing regression: the DOM stayed capped at 18
  cards while the seeded row count grew 100×, and all other criteria passed.
  It also is not caused by the harness switching from 10 to 1000 history
  requests: the history tab loads 100 rows per page and only pages while
  scrolling.
- **Cause is not proven by this run.** The harness records only PSS totals per
  role; it does not separate DOM, JS heap, WebKit decoded-image caches or
  compositor surfaces. The 1000-item homes were seeded with 1000 distinct
  320×180 JPEG files, and scrolling to the end passes each preview through the
  WebView's lazy image loader (15 images were loaded in the bottom history
  snapshot versus 11 on the first page). Earlier ad-hoc probes in this
  environment suggested that WebKitGTK's per-image decode/cache dominates
  under Xvfb/llvmpipe, but that evidence is not part of the recorded JSON and
  is a **suspected** contributor, not a proven cause. No threshold was relaxed
  and no numbers were edited to claim a pass.
- Limits of the measurement: one run per scenario, a single 60 s idle sample
  (`--samples 1`), one window size, and only the 10 vs 1000 pair. Run-to-run
  variance and larger row counts were not characterized.

### History search coverage

History search/pagination is covered by the Rust unit tests in
`src-tauri/src/db.rs`: `history_page_walks_cursor_without_duplicates_and_filters`
walks every page with no duplicate ids, checks `(completed_at DESC, id DESC)`
ordering and the tie-breaker on equal timestamps, verifies title and URL
search matches, and checks filtered pagination returns a next cursor while
more matches remain; the migration/index assertions are in
`migration_reaches_v12_and_adds_columns`. `list_history_page` is the async
Tauri command that calls `history_page` and schedules thumbnail conversion.

The **history search UI runtime was not measured** in this pass, and no
`bench/phase3_history_search.py` or `docs/perf/phase3-history-search.json` was
added. The UI probe already exposes `zylra.dev.total.history`,
`zylra.dev.cards.history` and `zylra.dev.range.history`, so a future harness
could seed titles with known matches, type into the search input with xdotool,
and verify the probe total/card bound plus the zero-result and cleared states.
That run was skipped because this environment currently has no `Xvfb`,
`openbox`, `xdotool` or `scrot` installed and no built debug binary (the
scratch `/tmp` build target was wiped); rebuilding and installing the display
stack was outside this documentation pass. No result JSON was invented for it.

## Untested here

- **Windows (WebView2/Edge) and macOS (WKWebView)** were not run; only Linux
  WebKitGTK under Xvfb is measured. Real Edge/Firefox browser runtime and
  WebView2/WKWebView behavior are unverified.
- **Wayland / hardware GPU:** Xvfb + llvmpipe software rendering only; no
  real desktop compositor or GPU-accelerated path was tested.
- **History search UI runtime** (typing, debounce, empty state, clearing,
  pagination while filtered) was not measured in the app; only the backend
  query tests exist. See above.
- Memory was measured for one 10/1000 pair with unique local thumbnails; no
  repeat runs, no 10,000-row run, no shared/fallback-thumbnail variant, and no
  DOM-vs-image-decode isolation.
- Only the default window size/layout was exercised; resizing bands, RTL,
  keyboard navigation and focus retention were not re-measured by this
  harness.
