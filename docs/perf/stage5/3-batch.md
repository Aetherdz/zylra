# Stage 5 — Feature 3: batch patterns and opt-in clipboard watch

Measured 2026-12-25 on Linux x86_64 (Ubuntu 24.04, 2 vCPU, 7.8 GiB RAM,
no swap), release binary built with
`cargo build --release --features tauri/custom-protocol --manifest-path src-tauri/Cargo.toml`,
frontend `npm run build`, sidecar `zylra-host 1.0.4`, Xvfb `:99`
(1920x1080x24) + openbox.

- **Before**: commit `fc10275` (legacy `POST /add`, 50-URL request cap, no
  pattern expansion, no clipboard watch UI).
- **After**: commits `2855948` (backend), `96e90d9` (frontend) and `740ecd1`
  (amber-only app styling), measured from a build of that tree on 2026-12-25
  (Stage 5 feature 3: pattern expansion up to 200 URLs, `/rpc add`, opt-in
  clipboard watch with migration v15).
- **Metric**: process-tree PSS from `/proc/<pid>/smaps_rollup` (`scripts/measure-memory`),
  20 samples at 0.5 s after an 8 s settle; CPU from the same sampler. Single
  run per phase; the server is `bench/server.py` at `--per-conn-rate 100000`.
- **Raw data**: `3-batch-before.json` and `3-batch-after.json` (both
  `passed: true`, `problems: []`).

## Configuration

| Setting | Before | After |
| --- | --- | --- |
| Add transport | 4 x `POST /add`, 50 URLs each | 1 x `POST /rpc add` with `?i=[1-200]` |
| URLs requested / added | 200 / 200 | 200 / 200 |
| Queue after add | 3 downloading, 197 queued | 3 downloading, 197 queued |
| DB `user_version` | 14 | 15 (resets legacy `clipboard_watch` to 0) |
| `clipboard_watch` at seed | 0 (bench seed) | 0 (migration + default) |
| Clipboard watch during idle | 0 | 0 |

## Batch add (200 rows)

| Metric | Before | After | Change |
| --- | ---: | ---: | ---: |
| Add request count | 4 | 1 | -3 requests |
| Sum of add request time (ms) | 75.67 | 38.74 | -48.8% |
| Wall time add -> 3 active (ms) | 749.50 | 204.61 | -72.7% |
| Time to 3 active from add start (s) | 0.749 | 0.204 | -72.8% |
| Reported added / duplicates / invalid | 200 / 0 / 0 | 200 / 0 / 0 | — |

## Memory

PSS in MiB (median / peak of the 20 samples):

| Scenario | Before | After | Change (median) |
| --- | ---: | ---: | ---: |
| 3 active downloads while 200 rows queued | 234.92 / 240.48 | 227.59 / 228.15 | -7.33 MiB (-3.1%) |
| 200 rows paused, idle 8 s | 218.92 / 220.11 | 217.28 / 218.37 | -1.64 MiB (-0.7%) |
| Clipboard watch disabled, empty queue, idle 8 s | 213.42 / 215.67 | 211.49 / 212.86 | -1.93 MiB (-0.9%) |

Median role breakdown (app / webview / bridge-host, MiB):

| Scenario | Before | After |
| --- | --- | --- |
| 3 active downloads | 89.54 / 144.83 / 0.43 | 86.91 / 140.49 / 0.53 |
| 200 rows paused | 80.94 / 137.65 / 0.49 | 79.95 / 136.96 / 0.53 |
| Clipboard disabled idle | 80.69 / 132.37 / 0.49 | 80.56 / 130.37 / 0.54 |

Median UI CPU during the active-download sample: 11.57% before, 3.91% after
(software-rendered Xvfb; see caveats).

Server stats delta during the active sample: 38,993,920 bytes sent / 59
connections / 29 range requests before, and 38,469,632 bytes sent / 47
connections / 23 range requests after; 0 failures, resets or stalls in both.

## What this shows and what it does not

- Adding 200 links with one `[1-200]` pattern reaches the first three active
  downloads about 3.7x sooner than four legacy 50-URL requests (0.204 s vs
  0.749 s in this run), and the add itself is one authenticated RPC call.
- Clipboard watching is off by default: the seeded settings row stays
  `clipboard_watch = 0`, the disabled-idle run records `clipboard_watch = 0`
  and `queue_total = 0`, and the process is idle at 0.0% median UI CPU.
- Each phase is a single run of one release build each, not a repeated
  three-run median. The few MiB spread between before and after (especially
  the idle rows) is within the run-to-run drift seen across Stage 5 scenarios;
  the JSON files are the evidence and are not averaged or edited.

## Reproduce

```bash
cd /home/zaikabdou1/work/zylra
npm run build && node scripts/build-sidecar.mjs
export RUSTUP_HOME=/var/tmp/zylra-env/rustup CARGO_HOME=/var/tmp/zylra-env/cargo
export PATH=/var/tmp/zylra-env/cargo/bin:$PATH

# After (current tree)
cargo build --release --features tauri/custom-protocol \
  --manifest-path src-tauri/Cargo.toml --bin zylra
python3 bench/stage5_memelease --features tauri/custom-protocol \
  --manifest-path src-tauri/Cargo.toml --bin zylra
python3 bench/stage5_memory.py --scenario batch \
  --app-bin src-tauri/target/release/zylra \
  --host-bin src-tauri/binaries/zylra-host-x86_64-unknown-linux-gnu \
  --add-mode pattern --rate 100000 --url-count 200 \
  --samples 20 --interval 0.5 --settle 8 \
  --json docs/perf/stage5/3-batch-after.json --label after

# Before (baseline fc10275 worktree with built dist/)
python3 bench/stage5_memory.py --scenario batch \
  --app-bin /path/to/fc10275/target/release/zylra \
  --host-bin src-tauri/binaries/zylra-host-x86_64-unknown-linux-gnu \
  --add-mode raw --rate 100000 --url-count 200 \
  --samples 20 --interval 0.5 --settle 8 \
  --json docs/perf/stage5/3-batch-before.json --label before
```
