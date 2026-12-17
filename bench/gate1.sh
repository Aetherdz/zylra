#!/usr/bin/env bash
# Gate 1 — one command that reproduces the Phase 1 start-latency checks.
# Usage: bench/gate1.sh
# Results go to /tmp/opencode/gate1-*.json; recorded snapshots live in
# docs/perf/phase1-*.json and stay untouched.
set -euo pipefail
cd "$(dirname "$0")/.."

export RUSTUP_HOME="${RUSTUP_HOME:-/tmp/opencode/relocated/rustup}"
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-/tmp/opencode/target}"
export PATH="/usr/local/nvm/versions/node/v26.14.0/bin:$PATH"
export WINEPREFIX="${WINEPREFIX:-/tmp/opencode/wineprefix}"
export WINEDEBUG="${WINEDEBUG:--all}"
mkdir -p /tmp/opencode

echo "== native-host unit tests + cross-compile =="
(cd native-host && cargo test && cargo build && cargo build --target x86_64-pc-windows-gnu)

echo "== extension typecheck, tests, build =="
(cd extension && npx tsc --noEmit && npm test && npx wxt build)

echo "== app typecheck =="
npx tsc --noEmit

echo "== control plane (Linux) =="
python3 bench/control_plane.py \
  --host-bin /tmp/opencode/target/debug/zylra-host \
  --runs 20 --closed-runs 2 --hung-runs 1 --cold-runs 3 \
  --json /tmp/opencode/gate1-control-plane.json

echo "== control plane (Wine .exe; Wine timings are not Windows timings) =="
python3 bench/control_plane.py --runner wine \
  --host-bin /tmp/opencode/target/x86_64-pc-windows-gnu/debug/zylra-host.exe \
  --runs 20 --scenario hello_up --json /tmp/opencode/gate1-wine-up.json
python3 bench/control_plane.py --runner wine \
  --host-bin /tmp/opencode/target/x86_64-pc-windows-gnu/debug/zylra-host.exe \
  --closed-runs 5 --scenario hello_closed --json /tmp/opencode/gate1-wine-closed.json
python3 bench/control_plane.py --runner wine \
  --host-bin /tmp/opencode/target/x86_64-pc-windows-gnu/debug/zylra-host.exe \
  --hung-runs 2 --scenario hung --json /tmp/opencode/gate1-wine-hung.json
