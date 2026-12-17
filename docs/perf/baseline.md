# Zylra performance baseline (Phase 0)

Baseline commit: `8af07a3` (`main`), branch `fix/perf-repair-v2`.
Date: 2026-12-17. Linux x86_64 (Ubuntu 24.04), overlay filesystem, `/tmp/opencode`
for temp data. Host baseline version: `1.0.1`; extension: `1.0.2`.

Wine rows were produced by running the cross-compiled `zylra-host.exe` under
`/usr/lib/wine/wine64` 9.0. **Wine timings are not Windows timings.**

## Reproduce

```bash
# Control plane (Linux)
python3 bench/control_plane.py --host-bin /tmp/opencode/target/debug/zylra-host \
  --runs 50 --closed-runs 5 --hung-runs 3 --cold-runs 5 \
  --json docs/perf/baseline-control-plane.json

# Control plane (Wine .exe, cross-compiled)
WINEPREFIX=/tmp/opencode/wineprefix python3 bench/control_plane.py \
  --host-bin /tmp/opencode/target/x86_64-pc-windows-gnu/debug/zylra-host.exe \
  --runner wine --runs 20 --closed-runs 2 --hung-runs 1 --cold-runs 2 \
  --json docs/perf/baseline-control-plane-wine.json

# Data plane (Python server + real idm_engine compiled through bench/engine-bench)
cargo build --release --manifest-path bench/engine-bench/Cargo.toml
python3 bench/data_plane.py --json docs/perf/baseline-data-plane.json
```

## Control plane (Linux, pre-fix)

| Metric | p50 ms | p95 ms | Note |
| --- | ---: | ---: | --- |
| hello, app up | 2.4 | 2.7 | 20 runs |
| add-job round trip, app up | 2.2 | 2.4 | 20 runs |
| hello, app closed | 12013.3 | 12014.5 | 2 runs; constant 12 s `CONNECT_TIMEOUT` poll, then `APP_UNAVAILABLE` |
| cold start, pipe after 800 ms | 1004.5 | 1006.0 | 3 runs; 250 ms poll grid adds ~200 ms |
| hung app, hello deadline | no frame within 25 s | — | 1 run; no host deadline exists |
| pipe after 0 / 300 / 900 ms | 253.6 / 505.3 / 1004.3 | — | 3 runs each; reports error until connect succeeds |

## Control plane (Wine .exe, pre-fix)

| Metric | p50 ms | p95 ms | Note |
| --- | ---: | ---: | --- |
| hello, app up | 58.4 | 73.5 | 20 runs (Wine overhead included; not a Windows number) |
| hello, app closed | 12092.1 | 12734.8 | 2 runs; same 12 s timeout |

## Data plane (Linux, pre-fix, real idm_engine via bench/engine-bench)

| Scenario | Wall | Mean MB/s | Worst 5 s MB/s | Conn. opened | Events/s | Hash | Note |
| --- | ---: | ---: | ---: | ---: | ---: | :---: | --- |
| `single_curl` (1 GiB, curl -o) | 2.953 s | 363.56 | — | 3 | — | ok | reference |
| `single_engine` (1 GiB, connections=1) | 0.004 s | — | — | 2 | 0 | **fail** | `single_stream` fails to open the `.part` file: `OpenOptions` has `create/truncate` without `write` |
| `scaling_8` (1 GiB, 2 MB/s per conn, 80 ms latency, 8 conn) | 66.637 s | 16.11 (target 16.0) | 9.83 | 19 | 3.84 | ok | mean at 100 % of N×2 MB/s; worst 5 s window 9.83 MB/s |
| `no_ranges` (512 MiB, server ignores Range) | 1.263 s | 1.40 | — | 22 | 4.77 | **fail** | falls back to broken `single_stream` |
| `flaky` (512 MiB, 2 % resets, 2 MB/s/conn, 8 conn) | 33.235 s | 16.16 | 13.78 | 24 | 3.91 | ok | retries recover from resets |
| `small_files_2000` (2000 × 256 KiB) | 514.632 s | 1.02 | 0.99 | 8001 | 7.77 | ok | one new connection per request; ~257 ms per file |

Small-file note: the 2000-file run completed all 2000 files; its hash column
was reported false by a harness path bug fixed after the run (the check looked
in the parent directory instead of the batch output directory). Re-measured
with the fixed harness: `hash_ok: true`, 514.6 s, same numbers
(`baseline-data-plane-small-files.json`).

## Findings that Phase 2 must act on

- **Single-stream is broken**: `idm_engine.rs::single_stream` opens the partial
  file with `create(true).truncate(!resumed)` but without `write(true)`, so any
  download that falls back to a single stream (no Range support, one connection,
  small server ignoring `Range`) fails instantly.
- **Reporter shutdown tail**: `spawn_reporter` sleeps 250 ms before noticing
  `done`, and `download` awaits it, adding up to 250 ms to every completed file
  (dominant cost of the 2000 × 256 KiB workload: 514 s = 2000 × ~257 ms).
- **One connection per request**: each job builds two fresh `Client`s (preview
  probe and download) and the probe body is not consumed, so no keep-alive
  reuse happens across files; 4000 requests opened 8001 connections.
- **Worst 5 s window in `scaling_8`** (9.83 MB/s vs 16 MB/s mean): sampler view
  shows periodic dips; investigate with server-side per-connection stats.
- **Extension-page poll on Windows** spawns `tasklist` on every 10 s poll
  (`ext_policy::running_commands`, Windows branch); static count 1 process per
  poll. On Linux the same function reads `/proc` (0 processes). Phase 4 D12.
- **Windows disk behaviour (NTFS/Defender) is not covered** by these Linux
  numbers.

## Speed targets vs baseline

| Metric | Target | Baseline |
| --- | --- | --- |
| hello, app up (Linux / Wine) | ≤ 100 ms p95 | 2.7 / 73.5 ms |
| hello, app closed | ≤ 100 ms p95, never "closed" while starting | 12013 / 12092 ms; no starting state |
| add-job round trip, app up | ≤ 150 ms host-side | 2.4 ms |
| cold start, pipe after 800 ms | boot + ≤ 100 ms polling | +204 ms polling (1004.5 ms) |
| hung app | stable error before deadline | no frame in 25 s |
| extension-page poll processes | 0 | 1 on Windows (static), 0 on Linux |
| N-connection scaling | ≥ 85 % of N × 2 MB/s | 100.7 % mean; worst 5 s 61.4 % |
| single-stream overhead | ≥ 80 % of `curl -o` | fails (engine bug) |
| UI/IPC overhead | ≤ 10 progress events/s/job | 3.84–4.77/s |
