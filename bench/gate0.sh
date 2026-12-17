#!/usr/bin/env bash
# Gate 0 — one command that reproduces the Phase 0 baseline.
# Usage: bench/gate0.sh [--full]
#   --full  also run the 2000 x 256 KiB small-file workload (~9 min)
# Results go to /tmp/opencode/gate0-*.json so the recorded snapshots in
# docs/perf/baseline-*.json stay untouched.
set -euo pipefail
cd "$(dirname "$0")/.."

export RUSTUP_HOME="${RUSTUP_HOME:-/tmp/opencode/relocated/rustup}"
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-/tmp/opencode/target-bench}"
mkdir -p /tmp/opencode

cargo build --release --manifest-path bench/engine-bench/Cargo.toml 2>&1 | tail -3
cargo build --manifest-path native-host/Cargo.toml 2>&1 | tail -3

python3 bench/control_plane.py \
  --host-bin /tmp/opencode/target-bench/debug/zylra-host \
  --runs 20 --closed-runs 2 --hung-runs 1 --cold-runs 3 \
  --json /tmp/opencode/gate0-control-plane.json 2>&1 | tail -15

ONLY="single_curl,single_engine,scaling,no_ranges,flaky"
if [[ "${1:-}" == "--full" ]]; then
  ONLY="single_curl,single_engine,scaling,no_ranges,flaky,small_files"
fi
python3 bench/data_plane.py --only "$ONLY" \
  --json /tmp/opencode/gate0-data-plane.json 2>&1 | tail -15
