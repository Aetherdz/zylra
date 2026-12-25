# Stage 4.9 — `panic = "unwind"` with worker isolation and the final 0.7.0 measurements

Measured 2026-12-25 on Linux x86_64 (Ubuntu 24.04, 2 vCPU, 7.8 GiB RAM, no
swap) on Xvfb `:99` (1920x1080x24) plus openbox, WebKitGTK 2.52.6,
`WEBKIT_DISABLE_DMABUF_RENDERER=1` (software rendering; CPU figures are
llvmpipe CPU, not desktop-GPU numbers).

- **Evidence**:
  - `docs/perf/release-0.7.0-memory.json` — final 0.7.0 release binary, six
    core scenarios, 20 PSS samples at 0.5 s, raw per-scenario reports kept
    under the scratch work dir (`--keep`).
  - `docs/perf/dmabuf-setting-probe.json` — real-binary Linux Memory saving
    mode probe (6/6 cases passed) from `bench/dmabuf_setting_probe.py`.
  - `docs/perf/stage3-memory.json` and `docs/perf/stage3-memory.md` — Stage 3
    measurements of the earlier intermediate `panic = "abort"` build.
- **Binary**: `cargo build --release --features tauri/custom-protocol --manifest-path src-tauri/Cargo.toml --bin zylra`
  on the 0.7.0 tree (`panic = "unwind"`, `lto = true`, `opt-level = "s"`,
  `codegen-units = 1`, `strip = true`), 14,270,648 bytes, SHA-256
  `7ff7b753ed94a2a1735293165b50a4761c1df6bad0b0a2435334896e3f86af86`.
- **Run commands**:
  - `python3 bench/stage3_memory.py --app-bin src-tauri/target/release/zylra --host-bin native-host/target/release/zylra-host --yt-dlp-bin /tmp/opencode/bin/yt-dlp --ffmpeg-bin /home/zaikabdou1/bin/ffmpeg --work-dir /home/zaikabdou1/work/zylra-stage7/memory-work --json docs/perf/release-0.7.0-memory.json --keep`
  - `python3 bench/dmabuf_setting_probe.py --app-bin src-tauri/target/release/zylra --json docs/perf/dmabuf-setting-probe.json`
- **Metric**: process-tree PSS from `/proc/<pid>/smaps_rollup` via
  `scripts/measure-memory`; the app, WebKit processes, `zylra-host` and tool
  children are counted as in the Phase 0 baseline.

## 1. What Stage 4.9 changed

Commit `af7b6bb` switched the release profile from `panic = "abort"` to
`panic = "unwind"` and added panic isolation around worker tasks:

- `src-tauri/src/util.rs`: `panic_message`, `panic_error`,
  `join_error_message` and `isolate_async` (wraps a worker future with
  `AssertUnwindSafe(...).catch_unwind()` and converts a panic into an error
  string).
- Download workers (`commands/download.rs`) and archive workers
  (`archive.rs`) convert panics (including `spawn_blocking` `JoinError`
  panics) into ordinary row errors so cleanup still frees the running slot.
- Playlist expansion (`commands/add.rs`) catches panics per probe and marks a
  stuck `expanding` placeholder as failed instead of aborting the app.
- Tests in `util.rs`: `panic_helpers_preserve_payload_text`,
  `isolate_async_passes_results_and_catches_panics`,
  `join_error_message_reports_blocking_panics` (see `cargo test` run below).

Release-build evidence that unwind is linked: the stripped binary imports
`_Unwind_Resume`, `_Unwind_RaiseException`, `_Unwind_Backtrace` and related
symbols from `libgcc_s.so.1`, and contains `.eh_frame` (1,012,428 bytes),
`.eh_frame_hdr` (150,372 bytes) and `.gcc_except_table` (585,504 bytes).
No production worker panic was injected into the packaged binary; the
isolation paths are covered by unit tests and the release build keeps unwind
tables and runtime symbols.

## 2. Size effect

| Build | Source state | Size (bytes) | Delta |
| --- | --- | ---: | ---: |
| Stage 3 intermediate, `panic = "abort"` | on top of `556721f` (pre-DMA-BUF switch) | 11,994,808 | — |
| 0.7.0 final, `panic = "unwind"` | 0.7.0 tree with Stage 4.9 + Memory saving mode | 14,270,648 | +2,275,840 (+18.97%) |

The 0.7.0 delta also includes the Linux Memory saving mode setting and the
version bump, so it is not a pure unwind-only delta (the old binary was
overwritten by the final build). Unwind metadata alone accounts for
1,748,304 bytes of the difference (`.eh_frame` 1,012,428 + `.eh_frame_hdr`
150,372 + `.gcc_except_table` 585,504); the remaining ~0.53 MB is spread
across `.text` landing pads/panic runtime and the small 0.7.0 code changes.
The size cost is real: **+2.28 MB (+19.0%)** on the Linux binary.

## 3. Memory effect and final 0.7.0 results

Same harness, same config (20 samples at 0.5 s, identical settles, same
display and software rendering) compared with the Stage 3 intermediate
`abort` build:

| Scenario | Stage 3 `abort` (MiB) | 0.7.0 `unwind` (MiB) | Delta |
| --- | ---: | ---: | ---: |
| 1. Window open, idle | 225.36 | 213.85 | −11.51 |
| 2. Hidden in tray (`--hidden`) | 49.53 | 47.68 | −1.85 |
| 3. 3 active direct downloads | 240.17 | 231.88 | −8.29 |
| 4. History: empty tab | 225.50 | 218.44 | −7.06 |
| 4. History: 10,000 rows | 227.06 | 216.69 | −10.37 |
| 4. History delta over empty tab | +1.56 | −1.75 | −3.31 |
| 5. 3 queued yt-dlp jobs (2 active cap) | 342.41 | 333.61 | −8.80 |
| 6. 7z of a 256 MiB file | 249.94 | 240.08 | −9.86 |
| Close-to-tray after window destroyed | 138.81 | 116.14 | −22.67 |
| Downloads UI CPU | 9.72% | 21.40% | +11.68 pp |
| yt-dlp UI / total CPU | 14.25% / 27.06% | 12.81% / 19.48% | −1.44 / −7.58 pp |
| 7z UI CPU | 106.30% | 108.35% | +2.05 pp |

**Honest interpretation**: all memory medians are lower than the Stage 3 run,
but this is not claimed as a memory saving from `panic = "unwind"`. The Stage
3 run happened at 13:51–13:54 UTC; the VM was restored after a server restart
at 14:43 UTC (same WebKitGTK 2.52.6, same harness and config), and the final
run started at 15:04:49 UTC. Even the `--hidden` app (no WebView renderer) is
1.84 MiB lower, and download UI CPU moved from 9.72% to 21.40% while still
staying far below the roadmap CPU target. These are single runs; the
difference is treated as run/environment variance rather than an effect of the
panic strategy. What the final run does show: **no memory regression** from
`panic = "unwind"`, and all harness gates pass (6/6).

### Final 0.7.0 core scenarios vs Phase 0

| # | Scenario | Phase 0 median | 0.7.0 median (20 samples) | Delta | Breakdown (median) | Roadmap target | Verdict |
| ---: | --- | ---: | ---: | ---: | --- | --- | --- |
| 1 | Window open, idle | 224.4 MiB | 213.85 MiB | −10.55 MiB (−4.70%) | app 82.75, WebKitWebProcess 110.73, WebKitNetworkProcess 19.62, host 0.45 | −20% (≤ 179.5 MiB) | **not met** |
| 2 | Hidden in tray (`--hidden`) | 49.5 MiB | 47.68 MiB | −1.82 MiB (−3.68%) | app 47.22, host 0.46; no WebView/renderer | no renderer process | **met** |
| 3 | 3 active direct downloads | 254.5 MiB; UI CPU 108.8% | 231.88 MiB; UI CPU 21.40% | −22.62 MiB (−8.89%); CPU −80.3% | app 92.63, WebKit 138.87 (118.80 + 20.08), host 0.47 | −30% (≤ 178.15 MiB) and ≤ half UI CPU (≤ 54.4%) | memory **not met**; CPU **met** |
| 4 | 6 downloads, 1 h leak hunt | not measured | **not measured** | — | — | no growth >10% after first 10 min | **unmeasured** |
| 5 | History, 10,000 items | 955.7 MiB (Phase 0 DOM) | 216.69 MiB vs 218.44 MiB empty | −1.75 MiB over empty tab (within run noise) | empty: app 84.79, WebKit 133.15, host 0.50; 10k: app 84.39, WebKit 131.78, host 0.52 | ≤ +30 MiB over empty tab | **met** |
| 6 | 3 concurrent yt-dlp jobs (2 active) | 369.5 MiB; UI CPU 77.5% | 333.61 MiB; UI CPU 12.81% (total 19.48%) | −35.89 MiB (−9.71%) | app 84.83, WebKitWebProcess 117.94, NetworkProcess 19.91, yt-dlp/helpers ≈ 110.2, host 0.45 | not a 3.5 target | measured |
| 7 | 7z of 256 MiB file | 327.6 MiB | 240.08 MiB; UI CPU 108.35% | −87.52 MiB (−26.72%) | app 95.21, WebKitWebProcess 124.17, NetworkProcess 20.21, host 0.50 | not a 3.5 target | measured |

Additional checks from the same run:

- **Downloads**: 3/3 rows stayed active during sampling; the local server sent
  37,945,344 bytes. UI CPU was 21.40%, still under the ≤54.4% target.
- **yt-dlp**: 2 of 3 jobs were active (the app caps yt-dlp at 2 concurrent);
  the server sent 4,063,232 bytes during sampling.
- **7z**: the archive job was running when sampling started and after
  sampling ended; the LZMA2 peak stayed 87.52 MiB below Phase 0.
- **Hidden / close-to-tray**: hidden launch had no renderer. The visible
  close-to-tray variant (`minimize_to_tray=1`, closed with openbox
  Alt+F4/WM_DELETE_WINDOW) destroyed the window and exited
  `WebKitWebProcess`; the remaining `WebKitNetworkProcess` (24.87 MiB) is
  counted: total 116.14 MiB (app 90.82 + helper 24.87 + host 0.45).
- **History**: 10,000 rows did not grow memory over the empty tab
  (216.69 vs 218.44 MiB median; means 216.83 vs 219.17 MiB).

### Where memory goes and why two targets are still missed

- **Idle**: 130.35 of 213.85 MiB (61%) is WebKitGTK (110.73
  `WebKitWebProcess` + 19.62 `WebKitNetworkProcess`) under llvmpipe software
  rendering; the Rust/GTK app is 82.75 MiB. The −20% target (≤179.5 MiB) is
  34.35 MiB below the measured median and would require cutting inside WebKit
  itself; the available knobs tested here do not provide that.
- **Active downloads**: the workload adds 18.03 MiB over idle (231.88 vs
  213.85 MiB). The −30% target (178.15 MiB) is below the idle floor, so it
  cannot be met by download-path changes while WebKit stays at its footprint.
  The CPU goal is met decisively: 21.40% vs 108.8% in Phase 0 (and vs 54.4%
  limit), because progress is batched and the list no longer re-renders every
  1.2 s.

### Prism comparison (Phase 0 reference, same environment)

Prism 1.4.3 was not re-run in this session; these Prism numbers are from
`docs/perf/memory-baseline.md` (same VM, display and PSS script):

| Scenario | Prism 1.4.3 (Phase 0) | Zylra 0.7.0 (this run) | Zylra lighter by |
| --- | ---: | ---: | ---: |
| 1. Idle | 273.2 MiB | 213.85 MiB | 59.35 MiB (21.7%) |
| 2. Hidden / background | 154.6 MiB | 47.68 MiB | 106.92 MiB (69.2%) |
| 3. 3 active downloads | 305.8 MiB | 231.88 MiB | 73.92 MiB (24.2%) |

## 4. Linux Memory saving mode (DMA-BUF) probe

`bench/dmabuf_setting_probe.py` launches the real release binary on Xvfb,
sets `settings.memory_saving_mode` in a scratch profile database, launches a
visible window and reads the environment of the actual `WebKitWebProcess`.
Result: **6/6 passed** (`docs/perf/dmabuf-setting-probe.json`):

| Case | Setting | Extra env | Observed `WEBKIT_DISABLE_DMABUF_RENDERER` |
| --- | ---: | --- | --- |
| `default_on` | 1 | none | `1` |
| `setting_off` | 0 | none | unset |
| `zylra_opt_in` | 1 | `ZYLRA_ENABLE_DMABUF_RENDERER=1` | unset |
| `setting_off_opt_in` | 0 | `ZYLRA_ENABLE_DMABUF_RENDERER=1` | unset |
| `explicit_webkit_zero` | 1 | `WEBKIT_DISABLE_DMABUF_RENDERER=0` | `0` |
| `explicit_webkit_other` | 1 | `WEBKIT_FORCE_DMABUF_RENDERER=1` | unset; `WEBKIT_FORCE_DMABUF_RENDERER=1` kept |

This covers the startup logic and persisted setting on the real binary. Real
GNOME/KDE/Hyprland/XWayland DMA-BUF rendering is not available in this VM
(no DRI3/GPU), so visual desktop behavior was not tested here.

## 5. Limits

- Stage 3's intermediate build and the final 0.7.0 build were each measured
  in a single run (20 samples per scenario), not repeated runs; the medians
  above are not cross-run confidence intervals.
- The 6-download 1-hour leak hunt and the 1-hour soak (no growth >10% after
  the first 10 minutes) remain unmeasured; the harness has no soak scenario.
- No production worker panic was injected into the packaged binary; panic
  isolation is covered by unit tests (`util::tests::*` for panic payloads,
  async `catch_unwind` and `spawn_blocking` join errors) and the release
  binary's unwind symbols/tables.
- Windows/macOS were not measured. CPU numbers are software-rendering CPU.
- Prism was not re-run; its numbers are the unchanged Phase 0 reference.
- The `docs/perf/dmabuf-setting-probe.json` app path resolves through the
  workspace target symlink; its `app_sha256` matches the measured binary.
