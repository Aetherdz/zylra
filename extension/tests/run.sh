#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
npx tsc -p tests/tsconfig.json
printf '{"type":"commonjs"}\n' > tests/.out/package.json
node --test tests/*.test.cjs
