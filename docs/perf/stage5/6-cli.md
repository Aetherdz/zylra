# Stage 5 — Feature 6: standalone `zylra-cli`

Measured 2026-12-25 on Linux x86_64 (Ubuntu 24.04, 2 vCPU, 7.8 GiB RAM,
no swap), release binaries built with
`cargo build --release --features tauri/custom-protocol --manifest-path src-tauri/Cargo.toml --bin zylra`
and `node scripts/build-cli.mjs` (`cargo build --release --bin zylra-cli`,
then staged to `src-tauri/binaries/zylra-cli-x86_64-unknown-linux-gnu`), Xvfb
`:99` (1920x1080x24) + openbox.

- **Before**: commit `fc10275` (no CLI binary in the tree).
- **After**: commits `2855948` (backend), `96e90d9` (frontend) and `740ecd1`
  (amber-only app styling), measured from a build of that tree on 2026-12-25
  (Stage 5 feature 6: `zylra-cli` binary, authenticated `/rpc` bridge,
  `bridge_port` discovery file).
- **Metrics**: app idle memory is process-tree PSS from
  `/proc/<pid>/smaps_rollup` (`scripts/measure-memory`), 20 samples at 0.5 s
  after an 8 s settle, sampled with **no CLI process running**. CLI process
  memory is the `Maximum resident set size (kbytes)` line reported by
  `/usr/bin/time -v` for a short-lived CLI invocation — it is RSS, not PSS,
  and is never added to app PSS.
- **Raw data**: `6-cli-before.json` and `6-cli-after.json` (both
  `passed: true`, `problems: []`).

## Artifacts

| Binary | Before | After | Delta |
| --- | ---: | ---: | ---: |
| App `zylra` | 11,935,288 bytes | 11,983,032 bytes | +47,744 bytes (+0.40%) |
| `zylra-host` | 458,408 bytes | 458,408 bytes | unchanged |
| `zylra-cli` | absent | 459,176 bytes (448.4 KiB) | separate download |

`zylra-cli` is installed separately by its own installer (`~/.zylra/bin`)
and is not bundled in the desktop app; the app size delta comes from the
backend changes (batch expansion, checksum verification, `/rpc` maintenance).

## App idle memory (no CLI process)

| Phase | Median PSS (MiB) | Peak PSS (MiB) | Median roles: app / webview / bridge-host (MiB) |
| --- | ---: | ---: | --- |
| Before (no CLI) | 213.85 | 216.45 | 80.35 / 133.09 / 0.43 |
| After (CLI built, not running) | 207.64 | 209.25 | 80.54 / 126.64 / 0.46 |

Median UI CPU was 0.0% in both idle runs. The 6.21 MiB median difference is
between two separate app launches on the same host, consistent with the
few-MiB run-to-run spread across the Stage 5 scenarios; it is not claimed as
a CLI memory saving.

## CLI commands (after)

| Command | Exit | Wall time | Max RSS | Output checked |
| --- | ---: | ---: | ---: | --- |
| `zylra-cli --version` | 0 | 0.0052 s (5.2 ms) | 2,008 kB (1.96 MiB) | `zylra-cli 0.6.3` |
| `zylra-cli --json list --app-data <app-data>` | 0 | 0.0036 s (3.6 ms) | 2,312 kB (2.26 MiB) | JSON object `{"items":[]}` |

Both invocations ran while the release app was up (seeded with an empty
queue); the bench checks exit code 0 and that `--json list` parses to a JSON
object without `ok: false`. Wall time is measured by the bench around the
process; `/usr/bin/time -v` reports `0:00.00` at its centisecond resolution.

## What this shows and what it does not

- The CLI is a small standalone binary (459,176 bytes) that starts in a few
  milliseconds and uses about 2 MiB RSS for `--version` and `--json list`.
- The desktop app bundle does not grow by the CLI size (it stays a separate
  asset published with the release and covered by `SHA256SUMS`).
- Memory numbers come from single runs; Linux only. Windows/macOS CLI assets
  and installers are covered by build workflow definitions and shell syntax
  checks, not executed here.

## Reproduce

```bash
cd /home/zaikabdou1/work/zylra
npm run build && node scripts/build-sidecar.mjs
export RUSTUP_HOME=/var/tmp/zylra-env/rustup CARGO_HOME=/var/tmp/zylra-env/cargo
export PATH=/var/tmp/zylra-env/cargo/bin:$PATH

# After (current tree)
cargo build --release --features tauri/custom-protocol \
  --manifest-path src-tauri/Cargo.toml --bin zylra
node scripts/build-cli.mjs
python3 bench/stage5_memory.py --scenario cli \
  --app-bin src-tauri/target/release/zylra \
  --host-bin src-tauri/binaries/zylra-host-x86_64-unknown-linux-gnu \
  --cli-bin src-tauri/target/release/zylra-cli \
  --samples 20 --interval 0.5 --settle 8 \
  --json docs/perf/stage5/6-cli-after.json --label after

# Before (baseline fc10275 worktree with built dist/)
python3 bench/stage5_memory.py --scenario cli \
  --app-bin /path/to/fc10275/target/release/zylra \
  --host-bin src-tauri/binaries/zylra-host-x86_64-unknown-linux-gnu \
  --no-cli --samples 20 --interval 0.5 --settle 8 \
  --json docs/perf/stage5/6-cli-before.json --label before
```
