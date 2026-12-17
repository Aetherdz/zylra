# Phase 2 — download speed (data plane)

Engine only (`src-tauri/src/idm_engine.rs`), measured with the real engine
compiled headlessly through `bench/engine-bench` and `bench/data_plane.py`
(Linux x86_64, `/tmp/opencode/bench`). Baseline is `docs/perf/baseline-data-plane.json`
(Phase 0); phase-2 run is `docs/perf/phase2-data-plane.json`. On-disk job and
resume formats are unchanged (existing `SegmentRecord` JSON + `.part.seg`).

Reproduce:

```bash
cargo build --release --manifest-path bench/engine-bench/Cargo.toml
python3 bench/data_plane.py --json docs/perf/phase2-data-plane.json
python3 bench/data_plane.py --only flaky --json docs/perf/phase2-flaky-retest.json
python3 bench/resume_test.py > docs/perf/phase2-resume.json
```

## Kept changes (before → after)

| Change | Scenario / metric | Before | After | Keep rule |
| --- | --- | ---: | ---: | --- |
| `single_stream` opens the `.part` with `write(true)`; 1 MiB `BufWriter`; explicit flush on error | `single_engine` mean MB/s | fail (`hash_ok: false`, 0.009 s) | 685.11 MB/s, `hash_ok: true` | targeted metric fixed; hash now matches source |
| same | `no_ranges` mean MB/s | fail (`1.40`, `hash_ok:false`) | 606.65 MB/s, `hash_ok: true` | fixed |
| pooled `reqwest::Client` (cache ≤8 keys, keyed by proxy) + drain probe reply | `small_files_2000` mean MB/s / connections opened | 1.02 / 8001 | 44.42 / 4 | +4255 % (≥5 %), connections -99.95 % |
| reporter wakes on `Notify` instead of sleeping the full 250 ms tail | `small_files_2000` wall | 514.836 s | 11.803 s | +4255 % (≥5 %) |
| `accepts_ranges = ranged` (a 200 to `Range: 0-0` means no range support) | `no_ranges` requests / wall | 10 / 1.263 s | 2 / 0.885 s | avoids failed segment attempts |

No other metric regressed > 3 %:

| Scenario | Baseline mean MB/s | Phase 2 mean MB/s | Delta |
| --- | ---: | ---: | ---: |
| `single_curl` (reference) | 363.56 | 674.71 | +85.6 % (machine variance, untouched) |
| `single_engine` | fail | 685.11 | fixed |
| `scaling_8` | 16.11 | 16.15 | +0.2 % |
| `small_files_2000` | 1.02 | 44.42 | +4255 % |
| `no_ranges` | fail | 606.65 | fixed |
| `flaky` (first run) | 16.16 | 15.30 | -5.3 % (variance) |
| `flaky` (retest, `phase2-flaky-retest.json`) | 16.16 | 16.45 | +1.8 % |

The first `flaky` run landed 5.3 % below baseline in a reset-heavy scenario
(`resets: 2` both runs, worst 5 s window noisy); the retest on the same binary
measured 16.45 MB/s wall 32.672 s vs baseline 16.16 MB/s / 33.235 s, so it is
not a regression. `single_curl` also moved from 363 to 674 MB/s with no curl
side change, confirming host I/O variance on this overlay filesystem.

## Gate 2

- Every kept change has a before/after row above.
- Output hash equals source hash in every scenario: all rows in
  `phase2-data-plane.json` and `phase2-flaky-retest.json` have `hash_ok: true`.
- Resume test (`bench/resume_test.py`, `phase2-resume.json`) passes both
  scenarios: server killed mid-transfer resumes (18,350,081 of 25,165,824 bytes
  fetched, hash ok) and engine SIGKILLed mid-transfer resumes (19,922,945 bytes
  fetched, hash ok); on-disk state is the existing JSON + `.part.seg`.
- Peak RSS does not grow with file size: 7.6 MB (1 GiB single), 9.2 MB (1 GiB,
  8 connections), 7.0 MB (2000 × 256 KiB), 8.2 MB (512 MiB no-range), 8.9 MB
  (512 MiB flaky).
- On-disk job/resume formats unchanged.

## Skipped / already present (from `docs/perf/engine-audit.md`)

- Parallel ranged segments with adaptive tail already exist; `scaling_8`
  already reaches 100 % of N×2 MB/s mean, so no segment-count change was made.
- HTTP/2 is not negotiated (feature off), so one connection per segment is the
  existing behaviour.
- Preallocation (`set_len`), positional writes, single writer, final
  `sync_all`, atomic rename in the destination folder already exist.
- Progress events already stay at ~3.7–4.5/s per job (≤10/s target); small-file
  batch progress rate (169.5 events/s aggregate over 2000 files) is the test
  driver's aggregate across files, not per-job.
- yt-dlp/ffmpeg remux path is unchanged; no external-tool fix was in scope here.
- Cold-start command-line job passing (item 10) was not needed: D2 removed the
  pipe wait (Gate 1 shows ≤100 ms hello answers).
- Antivirus/firewall exclusions were not added (documented in Imp 9 instead).
