# Stage 5 — Feature 4: MD5 / SHA-1 / SHA-256 verification

Measured 2026-12-25 on Linux x86_64 (Ubuntu 24.04, 2 vCPU, 7.8 GiB RAM,
no swap), release binary built with
`cargo build --release --features tauri/custom-protocol --manifest-path src-tauri/Cargo.toml`,
frontend `npm run build`, sidecar `zylra-host 1.0.4`, Xvfb `:99`
(1920x1080x24) + openbox.

- **Before**: commit `fc10275` (timed download with no checksum options; add
  through HTTP `POST /add`).
- **After**: commits `2855948` (backend), `96e90d9` (frontend) and `740ecd1`
  (amber-only app styling), measured from a build of that tree on 2026-12-25
  (Stage 5 feature 4: `expectedChecksum` / `checksumAlgorithm` options,
  verification in `spawn_blocking`, SHA-256 and SHA-1 digests stored in
  `expected_sha256` / `verified_sha256`).
- **Metric**: process-tree PSS from `/proc/<pid>/smaps_rollup` (`scripts/measure-memory`),
  sampled every 0.5 s while the queue row is not completed (24 / 30 / 28
  samples in the after runs, 24 in the before run). `elapsed` is wall time from
  the add call until the queue row reaches `completed`; for checksum runs it
  includes the post-download hashing pass. CPU is UI/process-tree CPU on
  software-rendered Xvfb.
- **Raw data**: `4-checksum-before.json` and `4-checksum-after.json` (both
  `passed: true`, `problems: []`).

## Configuration

- File: 256 MiB zeros (`268435456` bytes), served by `bench/server.py` at
  `--per-conn-rate 2000000`; 12 connections via the IDM engine.
- Source digests: SHA-256
  `a6d72ac7690f53be6ae46ba88506bd97302a093f7108472bd9efc3cefda06484`,
  SHA-1 `7b91dbdc56c5781edf6c8847b4aa6965566c5c75`.
- After runs pass options over `/rpc add`:
  `expectedChecksum` + `checksumAlgorithm` (`sha256` or `sha1`); the `none`
  run sends `{}`. The before run is HTTP `POST /add` with no options.

## Results

| Run | Algorithm | Add transport | Elapsed (s) | Median PSS (MiB) | Peak PSS (MiB) | UI CPU % | Stored expected / verified |
| --- | --- | --- | ---: | ---: | ---: | ---: | --- |
| Before | none | HTTP `/add` | 12.094 | 223.23 | 229.30 | 9.78 | empty / empty |
| After | none | RPC `/rpc add` | 11.741 | 222.40 | 226.55 | 9.72 | empty / empty |
| After | sha256 | RPC `/rpc add` | 15.136 | 220.86 | 228.42 | 13.58 | `a6d72ac7…06484` / match |
| After | sha1 | RPC `/rpc add` | 13.730 | 222.31 | 226.55 | 15.62 | `7b91dbdc…6c5c75` / match |

Median role breakdown (app / webview / bridge-host, MiB):

| Run | Median | Peak |
| --- | --- | --- |
| Before, none | 84.98 / 137.66 / 0.49 | 87.86 / 144.08 / 0.49 |
| After, none | 85.25 / 135.99 / 0.54 | 88.96 / 143.65 / 0.54 |
| After, sha256 | 85.86 / 134.94 / 0.54 | 86.99 / 141.31 / 0.54 |
| After, sha1 | 85.92 / 135.55 / 0.51 | 88.33 / 141.96 / 0.51 |

Comparison against the after `none` run:

| Comparison | Elapsed change | Median PSS change | Peak PSS change |
| --- | ---: | ---: | ---: |
| Before none -> after none | -0.353 s (-2.9%) | -0.83 MiB | -2.75 MiB |
| none -> sha256 | +3.395 s (+28.9%) | -1.54 MiB | +1.87 MiB |
| none -> sha1 | +1.989 s (+16.9%) | -0.09 MiB | 0.00 MiB |

Time from add until the row is `downloading`: 0.008 s (after none), 0.009 s
(sha256), 0.007 s (sha1), 0.268 s (before none). Add request time was 4.43 ms
on before HTTP `/add` and 6.42 / 7.32 ms on the after RPC runs.

Server stats during each run: 44 range requests and 269,664,262 bytes sent
(before none), 45 and 269,623,301 (after none), 43 and 269,511,343 (sha256),
41 and 269,567,323 (sha1); 0 failures, resets or stalls. Every completed file
exists at 268,435,456 bytes with SHA-256 matching the source file
(`sha256_matches_source: true`); the sha256 and sha1 rows have
`expected_sha256 == verified_sha256` equal to the corresponding source digest
and `error` empty, while none leaves both empty.

## What this shows and what it does not

- SHA-256 adds about 3.4 s and SHA-1 about 2.0 s to a 256 MiB, ~11.7 s
  download on this 2 vCPU host, with no measurable PSS increase (median within
  run-to-run spread; peak +1.87 MiB for SHA-256). The verification runs once
  over the finished `.part` file with a 64 KiB streaming buffer.
- Each run is a single measurement, not a repeated median. MD5 verification is
  covered by the RFC treaming buffer.
- Each run is a single measurement, not a repeated median. MD5 verification is
  covered by the RFC 1321 test vectors in `src-tauri/src/checksum.rs`; the
  runtime benchmark records SHA-256 and SHA-1 only, as planned.

## Reproduce

```bash
cd /home/zaikabdou1/work/zylra
npm run build && node scripts/build-sidecar.mjs
export RUSTUP_HOME=/var/tmp/zylra-env/rustup CARGO_HOME=/var/tmp/zylra-env/cargo
export PATH=/var/tmp/zylra-env/cargo/bin:$PATH

# After (current tree)
cargo build --release --features tauri/custom-protocol \
  --manifest-path src-tauri/Cargo.toml --bin zylra
python3 bench/stage5_memory.py --scenario checksum \
  --app-bin src-tauri/target/release/zylra \
  --host-bin src-tauri/binaries/zylra-host-x86_64-unknown-linux-gnu \
  --checksum-algos none,sha256,sha1 --rate 2000000 \
  --json docs/perf/stage5/4-checksum-after.json --label after

# Before (baseline fc10275 worktree with built dist/)
python3 bench/stage5_memory.py --scenario checksum \
  --app-bin /path/to/fc10275/target/release/zylra \
  --host-bin src-tauri/binaries/zylra-host-x86_64-unknown-linux-gnu \
  --checksum-transport http --checksum-algos none --rate 2000000 \
  --json docs/perf/stage5/4-checksum-before.json --label before
```
