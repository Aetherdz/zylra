# Stage 3 — memory measurements (3.5) and `concurrent_fragments` sweep (3.4)

> **Historical Stage 3 evidence.** This file records the Stage 3 run of the
> intermediate `panic = "abort"` build (11,994,808 bytes) at 13:51–13:54 UTC.
> The canonical 0.7.0 release numbers were re-measured on the final
> `panic = "unwind"` binary and are in `docs/perf/stage4-unwind.md` and
> `docs/perf/release-0.7.0-memory.json`; the DMA-BUF probe is in
> `docs/perf/dmabuf-setting-probe.json`. Section 2 also carries the 1.0.1
> `--mode ytdlp` re-run of the fragment sweep at 4, 8, 16 and 32 fragments.

Measured 2026-12-25 on Linux x86_64 (Ubuntu 24.04, 2 vCPU, 7.8 GiB RAM, no
swap). Release app built from the working tree on top of `556721f` with
`cargo build --release --features tauri/custom-protocol --manifest-path src-tauri/Cargo.toml --bin zylra`
(11,994,808 bytes), frontend built with `npm run build`. Display:
Xvfb `:99` (1920x1080x24) + openbox with software rendering
(`WEBKIT_DISABLE_DMABUF_RENDERER=1`); CPU figures are therefore llvmpipe CPU,
not desktop-GPU numbers.

- **Evidence**: `docs/perf/stage3-memory.json` (six core scenarios) and
  `docs/perf/stage3-fragments-speed.json` (speed sweep).
- **Reference**: `docs/perf/memory-baseline.md` (Zylra 0.6.3, same VM and
  measurement method).
- **Metric**: process-tree PSS from `/proc/<pid>/smaps_rollup` via
  `scripts/measure-memory`, 20 samples at 0.5 s after each scenario settle.
  App, WebKit processes, `zylra-host` (`bridge-host`) and tool children are
  counted as documented in the baseline. The values are real single-run
  medians; the harness compares against the Phase 0 reference range.
- **Run commands**:
  - `python3 bench/stage3_memory.py --app-bin src-tauri/target/release/zylra --host-bin native-host/target/release/zylra-host --yt-dlp-bin /tmp/opencode/bin/yt-dlp --ffmpeg-bin /home/zaikabdou1/bin/ffmpeg --work-dir /tmp/opencode/zylra-stage3-memory --json docs/perf/stage3-memory.json`
  - `python3 bench/fragments_sweep.py --mode app --app-bin src-tauri/target/release/zylra --host-bin native-host/target/release/zylra-host --yt-dlp-bin /tmp/opencode/bin/yt-dlp --ffmpeg-bin /home/zaikabdou1/bin/ffmpeg --fragment-values 4,8,16 --repeats 3 --json docs/perf/stage3-fragments-speed-0.7.0.json` (0.7.0 app-mode sweep; the 1.0.1 `--mode ytdlp` sweep at 4/8/16/32 is in `docs/perf/stage3-fragments-speed.json`)
  - `/tmp/opencode/bin/yt-dlp` is a self-contained zipapp built from the local
    `yt_dlp 2026.12.12` package so the scratch managed-tool copy runs without
    the user site-packages.

## 1. Core scenarios vs Phase 0

Harness result: **6/6 passed** (the harness gates are "no regression outside
the Phase 0 range" and the History +30 MiB delta rule).

| # | Scenario | Phase 0 median | After median (20 samples) | Delta | Breakdown (median) | Roadmap 3.5 target | Verdict |
| ---: | --- | ---: | ---: | ---: | --- | --- | --- |
| 1 | Window open, idle | 224.4 MiB | 225.36 MiB | +0.96 MiB (+0.43%) | app 86.54, WebKitWebProcess 117.52, WebKitNetworkProcess 20.83, host 0.46 | −20% (≤ 179.5 MiB) | **not met** |
| 2 | Hidden in tray (`--hidden`) | 49.5 MiB | 49.53 MiB | +0.03 MiB (+0.06%) | app 49.06, host 0.46; no WebView/renderer | no renderer process | **met** |
| 3 | 3 active direct downloads | 254.5 MiB; UI CPU 108.8% | 240.17 MiB; UI CPU 9.72% | −14.33 MiB (−5.63%); CPU −91.1% | app 95.26, WebKit 123.93, NetworkProcess 20.55, host 0.46 | −30% (≤ 178.15 MiB) and ≤ half UI CPU (≤ 54.4%) | memory **not met**; CPU **met** |
| 4 | 6 downloads, 1 h leak hunt | not measured | **not measured** | — | — | no growth >10% after first 10 min | **unmeasured** |
| 5 | History, 10,000 items | 955.7 MiB (Phase 0 DOM) | 227.06 MiB with empty tab 225.50 MiB | +1.56 MiB over empty tab | app 87.82, WebKit 118.00, NetworkProcess 20.77, host 0.46 | ≤ +30 MiB over empty tab | **met** |
| 6 | 3 concurrent yt-dlp jobs (2 active) | 369.5 MiB; UI CPU 77.5% | 342.41 MiB; UI CPU 14.25% (total 27.06%) | −27.09 MiB (−7.33%) | app 86.81, WebKit 123.00, NetworkProcess 20.50, yt-dlp/helpers ≈ 111.5, host 0.46 | not a 3.5 target | measured |
| 7 | 7z of 256 MiB file | 327.6 MiB | 249.94 MiB | −77.66 MiB (−23.71%) | app 98.97, WebKit 129.94, NetworkProcess 20.59, host 0.46 | not a 3.5 target | measured |

Additional checks from the same run:

- **Downloads**: 3/3 rows stayed `downloading` throughout the 10 s sample
  window; the local server sent 38,141,952 bytes during sampling.
- **yt-dlp**: only 2 of 3 jobs were active because the app caps yt-dlp at 2
  concurrent jobs (`YTDLP_MAX_CONCURRENT = 2`); the third row remained
  `queued`. The server sent 4,194,304 bytes during sampling. This is expected
  and is the accepted gate (≥ 2 active).
- **7z**: the archive job was still `running` when sampling started and ended
  (`state_after_error: null`); memory did not spike with the LZMA2 buffers as
  in Phase 0.
- **Hidden / close-to-tray**: hidden start had no renderer at all. The
  visible close-to-tray variant (visible launch with `minimize_to_tray=1`,
  closed with openbox Alt+F4/WM_DELETE_WINDOW) destroyed the window, exited
  `WebKitWebProcess`, and kept the app alive. The remaining
  `WebKitNetworkProcess` helper (26.13 MiB) is reported and measured; total
  after close was 138.81 MiB (app 112.22 + helper 26.13 + host 0.46). The
  app process retains more PSS after a window was shown and destroyed than a
  fresh `--hidden` launch (112.22 vs 49.06 MiB), and the pipeline does not
  pretend the helper is absent.

### Where the memory goes, and why two targets are missed

The measurements were not modified to look better; the roadmap treats 3.5 as
targets, not promises.

- **Idle**: 138.35 of 225.36 MiB (61%) is WebKitGTK (117.52 MiB
  `WebKitWebProcess` + 20.83 MiB `WebKitNetworkProcess`) under llvmpipe
  software rendering. The Rust/GTK app process is 86.54 MiB. Stage 3 removed
  polling, virtualized lists, bounded the async runtime and trimmed the heap,
  but the WebKit baseline stayed essentially flat (Phase 0 idle was 224.4
  MiB), so the requested −20% is not reached. Reaching 179.5 MiB would need
  roughly a 45 MiB cut inside WebKit itself; the available knobs tested here
  (`CacheModel::DocumentViewer`, hidden-window destruction, allocator limits)
  do not provide that on this renderer.
- **Active downloads**: the download workload adds only 14.81 MiB over idle
  (240.17 vs 225.36 MiB). The application process grows from 86.54 to
  95.26 MiB and WebKit from 138.35 to 144.47 MiB. A −30% target (178.15 MiB)
  is below the idle floor of 225.36 MiB, so it cannot be met by download-path
  changes alone while WebKit stays at its current footprint. The CPU target
  was met decisively: UI CPU fell from 108.8% to 9.72% because progress is now
  batched and no longer re-renders the list every 1.2 s.
- **History**: the Phase 0 955.7 MiB DOM blow-up is gone; 10,000 rows now add
  1.56 MiB over an empty History tab.
- **7z**: LZMA2 buffer sizing and trimming cut the archive peak by 77.66 MiB
  (−23.71%).

### Prism comparison (Phase 0 reference, same environment)

Prism 1.4.3 was not re-measured in this run. Using the Prism numbers in
`docs/perf/memory-baseline.md` (same VM, same display, same PSS script):

| Scenario | Prism 1.4.3 (Phase 0) | Zylra after (this run) | Zylra lighter by |
| --- | ---: | ---: | ---: |
| 1. Idle | 273.2 MiB | 225.36 MiB | 47.84 MiB (17.5%) |
| 2. Hidden / background | 154.6 MiB | 49.53 MiB | 105.07 MiB (68.0%) |
| 3. 3 active downloads | 305.8 MiB | 240.17 MiB | 65.63 MiB (21.5%) |

## 2. `concurrent_fragments` sweep (3.4)

`bench/fragments_sweep.py` serves a local HLS fixture (40 s, 320x240, 15 fps,
1500 kbps, 40 segments, 7,250,864 bytes) from its built-in threaded HTTP
server, which paces each connection at 300,000 B/s. The original Stage 3 run
drove the release app end to end through the bridge (3 repeats per value,
9/9 passed; archived as `docs/perf/stage3-fragments-speed-0.7.0.json`). The
1.0.1 sweep re-runs the same fixture and app flags directly through `yt-dlp`
(`--mode ytdlp`, 3 repeats per value, 12/12 passed, recorded in
`docs/perf/stage3-fragments-speed.json`) because this headless VM has no
display or release app binary for `--mode app`:

```bash
python3 bench/fragments_sweep.py --mode ytdlp --fragment-values 4,8,16,32 --repeats 3 \
  --work-dir /tmp/opencode/zylra-fragments-sweep \
  --yt-dlp-bin /home/zaikabdou1/.local/bin/yt-dlp \
  --ffmpeg-bin /home/zaikabdou1/bin/ffmpeg \
  --json docs/perf/stage3-fragments-speed.json
```

| `concurrent_fragments` | Runs passed | Median duration | Median throughput | Max active connections |
| ---: | ---: | ---: | ---: | ---: |
| 4 | 3/3 | 6.290 s | 1,153,343 B/s (1.10 MiB/s) | 4 |
| 8 | 3/3 | 3.502 s | 2,071,322 B/s (1.98 MiB/s) | 8 |
| 16 | 3/3 | 2.056 s | 3,527,879 B/s (3.36 MiB/s) | 16 |
| 32 | 3/3 | 1.543 s | 4,702,553 B/s (4.48 MiB/s) | 32 |

- 4 -> 16: 3.06× faster; 4 -> 32: 4.08× faster; 16 -> 32: 1.33× faster. The
  fragment cap is 32 (`src-tauri/src/validate.rs`), while the default
  `concurrent_fragments` stays 16.
- Connections observed by the server match the configured value exactly
  (4/8/16/32), and each run passed output validation. The 4/8/16 yt-dlp-mode
  medians agree with the 0.7.0 app-mode run within 0.2%. The sweep is only a
  speed comparison; the memory-oriented `--fragments` diagnostic in
  `bench/stage3_memory.py` is separate.

## 3. What was not measured / limits

- **Scenario 4 (6 active downloads, 1-hour leak hunt)** and the 1-hour soak
  (no growth >10% after the first 10 minutes) were not run; the core harness
  performs 10 s sample windows and has no soak scenario. This remains the one
  unmeasured 3.5 acceptance check.
- **Real desktop DMA-BUF rendering** (GNOME/KDE/Hyprland/XWayland) is not
  available in this VM: there is no DRI3/GPU; Xvfb uses llvmpipe and the
  benchmark sets `WEBKIT_DISABLE_DMABUF_RENDERER=1`. The Linux Memory saving
  mode switch and its persisted setting are covered by backend/unit tests and
  a real-binary environment probe (`bench/dmabuf_setting_probe.py`, 6/6 cases
  in `docs/perf/dmabuf-setting-probe.json`), not visual desktop testing.
- Windows/macOS were not measured. CPU numbers are software-rendering CPU.
- Prism was not re-run in this session; the comparison uses Phase 0 Prism
  numbers from the same machine.
- The JSON's `raw_reports` paths point to scratch files that the harness
  removed after the run (`--keep` was not set); the JSON retains the full
  scenario medians, sample counts, role breakdowns, server counters and
  pass/fail reasons.
