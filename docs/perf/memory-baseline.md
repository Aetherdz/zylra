# Zylra memory baseline (Phase 0, 0.6.3)

Commit: `99795f9` (`release: Zylra 0.6.3`, `main`).
Date: 2026-12-23.
Host: Ubuntu 24.04 (Google Cloud Shell VM), 2 vCPU, 7.8 GiB RAM, no physical
display, no GPU.

- **Metric**: Linux PSS from `/proc/<pid>/smaps_rollup` (fallback `smaps`), never
  RSS. Every number in this file is PSS in MiB unless noted otherwise.
- **What is counted**: the app process tree (children, including
  `WebKitWebProcess` and `WebKitNetworkProcess`), plus the browser-launched
  `zylra-host` process (`bridge-host`), `yt-dlp`/`ffmpeg` tool children
  (`tool:*`), and any other helper. `scripts/measure-memory --list` shows the
  selection.
- **Display**: Xvfb `:99` (1920x1080x24) + openbox. WebKit rendered in software
  (llvmpipe / `WEBKIT_DISABLE_DMABUF_RENDERER=1`, no DRI3). CPU numbers below
  are therefore inflated by software rasterisation and are **not** desktop-GPU
  numbers.
- **Runs**: 3 runs per scenario, 15–20 samples at 0.5 s after warm-up; the
  reported value is the median of the 3 run medians. Min/max are the run
  medians' min/max unless stated. Scenario 4 (6 downloads, 1 h) was not
  measured; see "What was not measured". Raw per-sample JSON:
  `docs/perf/memory-baseline/`.
- **Build**: release binary built with
  `cargo build --release --features tauri/custom-protocol --manifest-path src-tauri/Cargo.toml`.
  A plain `cargo build --release` does **not** enable Tauri's
  `custom-protocol` feature: the app then loads `devUrl`
  (`http://localhost:1420`) instead of the embedded `dist`, and every
  measurement would be of the "connection refused" error page. The Tauri CLI
  enables that feature during `tauri build`; plain cargo does not.
  Frontend was built with `npm run build`; `node scripts/build-sidecar.mjs`
  staged `zylra-host 1.0.4` next to the binary.
- **Environment isolation**: every run used a fresh scratch `HOME` with its own
  `XDG_CONFIG_HOME` / `XDG_DATA_HOME` / `XDG_CACHE_HOME`, a seeded settings row
  (`auto_install_tools=0`, `auto_update_tools=0`, `auto_check_app_updates=0`,
  `notify_on_complete=0`, `language=en`), and a local `bench/server.py` with
  `--per-conn-rate` for downloads.

## Reproduce

```bash
# 1. Build (see custom-protocol note above)
npm run build && node scripts/build-sidecar.mjs
export PATH=/tmp/opencode/rustup/toolchains/stable-x86_64-unknown-linux-gnu/bin:$PATH
export RUSTUP_HOME=/tmp/opencode/rustup CARGO_HOME=/tmp/opencode/cargo
export CARGO_TARGET_DIR=/tmp/opencode/target-zylra
cargo build --release --features tauri/custom-protocol --manifest-path src-tauri/Cargo.toml

# 2. Sanity-check the measurement script
python3 scripts/measure-memory --self-test

# 3. Start the virtual display
Xvfb :99 -screen 0 1920x1080x24 -nolisten tcp &
DISPLAY=:99 openbox &

# 4. Measure (examples)
python3 scripts/measure-memory --app zylra --samples 20 --interval 0.5 --warmup 5 \
  --json runs/zylra-case1-0.json
python3 scripts/measure-memory --app prism --samples 20 --interval 0.5 --warmup 8 --cpu \
  --json runs/prism-case1-0.json
```

Scenario setup (all temporary, outside the repo):

| Scenario | Setup |
| --- | --- |
| 1. Window open, idle | Launch release binary in scratch HOME, wait 8 s, sample 10 s. |
| 2. Hidden in tray | Launch with `--hidden`; no window is created (`src-tauri/src/lib.rs` builds the main window on demand only). |
| 3. Three active direct downloads | `bench/server.py --per-conn-rate 100000`, three `http://127.0.0.1:<port>/big.bin?i=N` URLs posted to the loopback bridge (`POST /add`, bearer token from `<app-data>/bridge_token`, default `engine=auto` → IDM for `.bin`, 12 connections/job), wait for 3 rows `status='downloading'`, sample 10 s. |
| 5. History, 10,000 items | Seed `history` with 10,000 rows, launch, click the History nav entry (xdotool), wait 20 s for rendering, sample 10 s. |
| 6. Three concurrent yt-dlp jobs | Seed three `queue` rows with `engine='ytdlp'`, per-row template `video-N.%(ext)s`, managed `<app-data>/bin/yt-dlp` (2026.12.12) + `ffmpeg`; `per-conn-rate 300000` (yt-dlp is built with `--throttled-rate 100K`, 100 KB/s would make it abort its own format); wait for 3 workers and 3 `downloading` rows. |
| 7. 7z compression | Seed one completed `queue` row pointing at a 256 MiB random `large.bin` + pending `archive_jobs` row (`format='sevenz'`); wait for `archive_jobs.state='running'`, sample 10 s (CPU on), job completes in ~110 s. |

## Zylra 0.6.3 results

| # | Scenario | Median PSS (MiB) | Run range (MiB) | Breakdown (median) | CPU |
| ---: | --- | ---: | ---: | --- | --- |
| 1 | Window open, idle | 224.4 | 223.5–226.1 | app 84.8, webview 139.2, host 0.5 | 0.0–1.9 % |
| 2 | Hidden in tray | 49.5 | 49.2–49.6 | app 48.9, host 0.5 | 0.0 % |
| 3 | 3 active direct downloads | 254.5 | 251.8–254.9 | app 95.7, webview 157.7, host 0.5 | **108.8 %** UI |
| 4 | 6 active downloads, 1 h leak hunt | not measured | — | — | — |
| 5 | History with 10,000 items | 955.7 | 954.8–956.0 | app 88.7, webview 866.4, host 0.5 | 0.0 % settled |
| 6 | 3 concurrent yt-dlp jobs | 369.5 | 366.9–370.3 | app 87.4, webview 150.4, yt-dlp 130.9, host 0.5 | 77.5 % UI |
| 7 | 7z of 256 MiB file | 327.6 | 326.6–330.3 | app 178.2, webview 148.9, host 0.5 | ~105 % app |

Notes:

- **Scenario 2**: hidden start does not keep a WebView alive; the baseline is
  the Rust app + bridge host only (~50 MiB). This is consistent with
  `destroy()` on hide in `src-tauri/src/lib.rs`.
- **Scenario 3**: the CPU figure is the WebKit/UI tree while three direct
  downloads run against the local server (`--per-conn-rate 100000`, 12
  connections per job; the queue's `speed_bps` reported 0.8–2.8 MB/s per job
  during the sample window). Under llvmpipe `WebKitWebProcess` alone sits at
  ~99 % of one core while the app process, which runs the IDM engine, uses
  ~9 %. The transfer is only a few MB/s over loopback, so the cost is UI
  rendering and polling, not the engine. It is the largest CPU cost seen in
  Phase 0.
- **Scenario 5**: rendering 10,000 History rows (`HistoryView.tsx` maps every
  item into the DOM, no virtualisation) pegs `WebKitWebProcess` at ~100 % CPU
  for over 10 s and settles around 956 MiB, almost all in that process. A probe
  saw 513 MiB after 3 s and 782 MiB after 10 s of a 10,000-row home; all 20
  samples taken 20 s after the click were 954.8–956.0 MiB. The Downloads tab
  with the same 10,000 history rows already in the database is only ~230 MiB
  (a probe on that home measured 229.5–233.2 MiB over 25 s); the size comes
  from the DOM. This is the biggest memory item in the baseline and should be
  Phase 1's first target (virtualisation). Phase 1 re-measured this scenario
  at 229.4 MiB; see "Phase 1: History view windowing" below.
- **Scenario 6**: the three `yt-dlp` Python processes add ~131 MiB together
  (~44 MiB each); UI CPU is high for the same llvmpipe reason as scenario 3.
- **Scenario 7**: `app` grows from ~85 MiB idle to ~178 MiB while the pure-Rust
  `sevenz-rust` LZMA2 encoder holds its buffers; webview stays at its idle
  level. 7z took ~110 s per 256 MiB random file on this 2-vCPU VM. The sample
  window starts just after `archive_jobs.state='running'`, so the first
  sample(s) show a lower value (run min ~260 MiB) before buffers are allocated.
- **Host noise**: this VM is shared and has no swap; during the Prism runs the
  kernel evicted file-backed pages of idle processes, so two Prism runs
  measured ~half of the same process's resident pages (see Prism notes).
  Zylra's three-run spreads were tight (≤3.5 MiB for scenarios 1–3 and 5–6;
  3.7 MiB for scenario 7, whose sample window includes the buffer ramp), so the
  Zylra medians were not affected.

## Prism Download Manager 1.4.3 (Linux `.deb`, release)

Binary: `/tmp/opencode/prism/root/usr/bin/prism` (v1.4.3, Tauri + WebKitGTK),
driven through its loopback control API (`POST /v1/control`, `automation.enabled=true`,
seeded settings). Same display, same `scripts/measure-memory --app prism`,
same server rates. Measurement counts `prism`, its WebKit processes, and any
helper. Prism's own `--background` path hides the main window and destroys it
after 60 s (`windows::release_main_later`), so scenario 2 waited 70 s before
sampling.

| # | Scenario | Median PSS (MiB) | Run range (MiB) | Breakdown (median) | CPU |
| ---: | --- | ---: | ---: | --- | --- |
| 1 | Window open, idle | 273.2 | 146.0–274.3 | app 106.1, webview 166.4 | 1.9–3.8 % |
| 2 | Hidden in tray (`--background`) | 154.6 | 59.6–154.9 | app 127.7, webview 26.8 | 0.0 % |
| 3 | 3 active direct downloads | 305.8 | 272.0–313.7 | app 123.4, webview 182.8 | 51.6 % UI |
| 4 | 6 active downloads, 1 h leak hunt | not measured | — | — | — |

Prism notes:

- Case 1's third run (146 MiB) is the page-eviction artefact: `prism` dropped from
  ~106 MiB to 46.2 MiB PSS and its `WebKitWebProcess` from ~166 MiB to 98.3 MiB
  with no behaviour change (the host reported 6.2 GiB used / 1.7 GiB available
  at the time). The median of the three runs is still the 273 MiB pair; treat
  ±~60 MiB as host noise for Prism on this VM.
- Case 2 has the same split (59.6 vs 154.6 MiB after the hidden window destroy).
  In all three runs `WebKitWebProcess` is gone (the main window was destroyed
  after 60 s); the only remaining WebKit process is `WebKitNetworkProcess`
  (12.9–27.0 MiB) next to `prism` itself. The difference between the runs is
  the resident page set of `prism` (46.7 vs 127.7 MiB), not a different process
  tree. Prism calls `release_free_memory()` (glibc `malloc_trim`) only when a
  download wave finishes, not when the window is destroyed.
- Prism's `WebKitWebProcess` measured ~166–167 MiB at idle and ~183–190 MiB
  while three downloads were active (the 130 MiB in case 3's first run is the
  eviction artefact); Zylra's was ~138–139 MiB idle and ~156–158 MiB while
  downloading. Under llvmpipe the Zylra UI tree used ~109 % of one core during
  downloads and the Prism UI tree ~52 %. CPU is process CPU time / wall time,
  so 100 % is one core; it is not a desktop-GPU figure.
- Prism has no history feature comparable to Zylra's 10,000-row History view,
  so scenario 5 is Zylra-only. Scenario 6 (yt-dlp) and 7 (7z) are also
  Zylra-only features and were not measured for Prism.

## Comparison summary (median PSS, MiB)

| Scenario | Zylra 0.6.3 | Prism 1.4.3 |
| --- | ---: | ---: |
| 1. Window open idle | 224.4 | 273.2 |
| 2. Hidden in tray | 49.5 | 154.6 |
| 3. 3 active downloads | 254.5 (CPU 108.8 %) | 305.8 (CPU 51.6 %) |
| 4. 6 active, 1 h | not measured | not measured |

Caveats: Zylra's scenario-2 number is the result of destroying the WebView
window on hide; Prism keeps a hidden main window for 60 s and then destroys it
too, but its remaining process retains a larger resident set on this VM.
CPU under llvmpipe is not a fair desktop comparison; both apps use the same
WebKitGTK 2.52.6 and Xvfb/llvmpipe stack.

## Engine speed (`bench/data_plane.py`)

The benchmark builds `src-tauri/src/idm_engine.rs` with a small shim crate. On
this commit that crate did not compile: `idm_engine.rs` references
`crate::errors::raise` (added after the bench was written), and
`bench/engine-bench/src/main.rs` had shims for only `models`, `util`,
`validate`. A four-line `errors` shim was added to the benchmark only; the
engine itself was not changed.

Command:

```bash
cargo build --release --manifest-path bench/engine-bench/Cargo.toml
python3 bench/data_plane.py --only single_curl,single_engine,scaling,no_ranges,flaky \
  --json docs/perf/memory-baseline/data-plane.json
```

| Scenario | Wall (s) | Mean MB/s | Worst 5 s MB/s | Conns | Requests | Resets | Hash | Peak RSS (MB) |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | :---: | ---: |
| `single_curl` (1 GiB) | 5.968 | 179.92 | 175.68 | 3 | 1 | 0 | ok | — |
| `single_engine` (1 GiB, 1 conn) | 3.444 | 311.78 | 0.00 | 4 | 2 | 0 | ok | 8.0 |
| `scaling_8` (1 GiB, 8×2 MB/s, 80 ms) | 64.988 | 16.52 | 14.72 | 17 | 17 | 0 | ok | 8.3 |
| `no_ranges` (512 MiB, server ignores Range) | 0.722 | 743.51 | 0.00 | 5 | 2 | 0 | ok | 8.2 |
| `flaky` (512 MiB, 2 % resets, 80 ms) | 33.331 | 16.12 | 14.20 | 26 | 30 | 2 | ok | 8.8 |

`small_files_2000` was not run in this pass (the full workload takes ~9 min;
the previous baseline recorded 514.6 s for it). `single_engine` and
`no_ranges` both pass now, unlike the older 0.5.x baseline where the
single-stream path was broken.

## Resume test (`bench/resume_test.py`)

Both scenarios resume and verify the SHA-256:

| Scenario | Bytes before resume | Resume bytes sent / file size | Resumed | Hash |
| --- | ---: | ---: | :---: | :---: |
| server killed mid-transfer | 6,815,744 | 18,350,081 / 25,165,824 | yes | ok |
| engine SIGKILLed mid-transfer | 5,439,488 (persisted) | 19,988,481 / 25,165,824 | yes | ok |

Resume wall time for the server-killed case: 4,364 ms (4 connections,
1 MB/s each). Raw output: `docs/perf/memory-baseline/resume.json`.

## Phase 1: History view windowing (`perf/memory-history-windowing`)

Date: 2026-12-24. Same host, display, scratch-HOME seeding and
`scripts/measure-memory` protocol as Phase 0; the release binary embeds the
new `dist` and is built with the same `--features tauri/custom-protocol`
command. Changes on top of `527a69f`:

- `HistoryView.tsx` renders only the rows in view (fixed per-breakpoint card
  heights, top/bottom spacers, scroll anchoring across width-band changes and
  focus retention while the focused row is near the visible window) and
  builds one lowercase search haystack per row while a query is active.
- `App.tsx` loads History when the History tab is opened (on first open and
  on later returns, so events ignored while another tab is active are caught
  up), refreshes it on `history-changed` only while the History tab is
  active, skips telemetry state updates when the payload is unchanged, and
  removes the poll effect's re-arm churn.
- `ytdlp.rs` caps drained child-pipe output at 1 MiB while still draining the
  pipes; `commands.rs` throttles the yt-dlp `queue-changed` progress event to
  once per second (was 350 ms).

Scenario 5 (10,000 History rows, History tab open) after the change:

| Run | Median PSS (MiB) | Min–Max (MiB) | app | webview | host | UI CPU |
| ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 0 | 229.4 | 228.6–230.6 | 84.6 | 144.2 | 0.5 | 0.0 % |
| 1 | 230.9 | 230.4–232.3 | 85.1 | 145.3 | 0.6 | 0.0 % |
| 2 | 229.0 | 228.7–230.3 | 83.6 | 144.8 | 0.6 | 0.0 % |

Median of the three run medians: **229.4 MiB** (Phase 0: 955.7 MiB, webview
866.4 MiB), about 4.2× lower. A same-session idle control on this binary
(Downloads tab on the same 10,000-row home; History not opened) measured
221.4 MiB, so the 10,000-row History tab adds ~8 MiB over idle.
`WebKitWebProcess` settles near 145 MiB instead of 866 MiB and UI CPU stays
at 0.0 % once loaded.

Variants on the same binary (20 samples each unless noted):

| Variant | Median PSS (MiB) | app | webview | Note |
| --- | ---: | ---: | ---: | --- |
| Window open, idle (Downloads tab) | 221.4 | 82.7 | 138.3 | Same-session control; History not opened |
| History scrolled to item 9999 | 242.4 | 85.5 | 156.4 | Top of list: ~229 |
| Window width 1260 px (96 px cards, one-row actions) | 230.8 | 86.3 | 144.0 | `>1180` breakpoint |
| `language=ar` (RTL) | 231.2 | 83.1 | 147.6 | |
| 1,000 history rows | 223.3 | 80.9 | 141.9 | +6.1 MiB for 10× rows |
| Search `Archive item 9999` (1 match) | 252.8 | 86.2 | 166.0 | 5-sample probe |
| Search cleared afterwards | 237.5 | 84.7 | 152.2 | 5-sample probe; heap high-water not returned |
| Search field focused, empty | 230.2 | 84.8 | 144.9 | 5-sample probe |

Notes:

- **Scaling control**: 1,000 rows measured 223.3 MiB vs 229.4 MiB for 10,000
  rows. The ~6 MiB difference matches the parsed `HistoryItem` objects and
  IPC payload; DOM/render memory no longer scales with the row count (the
  old build grew by ~730 MiB from 224 to 956 MiB).
- **Search and scrolling**: the JS heap high-water mark grows while searching
  (building the row index once ~8 MiB; a 17-character query ~15 MiB more) and
  while scrolling to the bottom (~13 MiB), and WebKit does not return those
  pages to the OS after clearing or scrolling back. Only ~24 rows exist in the
  DOM at any scroll position, and the growth is bounded (not per-row).
- **Resize and focus probes**: resizing 1260→1100→1260 px deep in the list
  kept the same row anchored across the height-band change (round-trip within
  1 px), and focusing a row-0 action then jumping to the end measured
  237.3 MiB at item 9999 (no full-list mount).
- **Not re-measured in this pass**: scenarios 1–4 and 6–7 (the download
  engine, yt-dlp and 7z paths were not changed beyond the 1 MiB pipe cap and
  the yt-dlp progress throttle; Phase 0 numbers remain the reference for
  them). Scenario 4 remains unmeasured (see below).
- **Visual checks** were WebKitGTK screenshots under Xvfb at 1180×800
  (138 px cards), 1260×800 (96 px cards), 600×800 (≤640 px band: 132 px cards,
  single-row action strip), scrolled to the last row, and `language=ar`
  (RTL). The 760 px band only applies outside the desktop window's 820 px
  minimum width.
- Raw JSON: `docs/perf/memory-baseline/zylra-case5-after-0..2.json`,
  `zylra-case5-after-{bottom,w1260,ar,r1000}-0.json`,
  `zylra-case5-after-search-{1-top,2-focused,3-nomatch,4-cleared,5-match}.json`
  and `zylra-idle-after-0.json`. The harness scripts are tracked in
  `bench/memory/` (see its README) and write results to this directory by
  default; only disposable scratch HOMEs and logs use a temp directory.

## What was not measured / OS coverage

- **Windows** (`PROCESS_MEMORY_COUNTERS_EX2.PrivateWorkingSetSize`, fallback
  private commit) and **macOS** (`footprint -p <pid> -f bytes`, `phys_footprint`,
  `com.apple.WebKit.*` XPC matching by responsible pid) are implemented in
  `scripts/measure-memory` and covered only by its Linux self-test. No Windows
  or macOS host was available in this environment, so no Windows/macOS number
  is claimed here. WebView2/WKWebView were not exercised.
- **Scenario 4 (6 active downloads, 1 h leak hunt)** was not measured, so the
  table has no entries for it. The harness was smoke-tested (6 concurrent
  downloads became active in both Zylra and Prism for a 30 s dry run with the
  same launch/add flow), but the 1-hour run that followed was still in progress
  when the sandbox reset `/tmp` between sessions: all scratch homes, the
  measurement JSONs, the toolchain and the Prism binary were lost, and the
  reset happened again before a re-run could start. No Zylra or Prism number
  is claimed for this scenario, and the 3×1 h median protocol was not
  executed. It should be run on a host that keeps its temp directory for the
  whole hour.
- `bench/data_plane.py` `small_files_2000` (see above).
- Real GPU / hardware-composited rendering: all CPU numbers are llvmpipe.
- Tray icon / system tray menus on a real desktop session (no D-Bus session
  bus in this environment; appindicator printed warnings; the logic still ran).
- Extension/browser integration: `zylra-host` was started by the harness
  alongside the app (the way a browser launches it), but no browser was
  attached.
