#!/usr/bin/env python3
"""One-second memory sampler for the Zylra + Prism comparisons.

Thin entry point over ``scripts/measure-memory`` so the Stage 0 scenarios in
``docs/perf/memory-baseline.md`` have the short name the analysis refers to.

What it measures (delegated to scripts/measure-memory):
  * Linux:  PSS from ``/proc/<pid>/smaps_rollup`` summed over the whole process
            tree (never RSS, which double-counts shared pages).
  * Windows: private working set for ``zylra.exe`` and its
            ``msedgewebview2.exe`` children.
  * macOS:  ``phys_footprint`` for the app tree.

Sampling defaults to once per second. The JSON report contains, per process,
``median_bytes`` and ``max_bytes`` plus role totals (app, webview, host,
yt-dlp, ffmpeg, ...).

Examples:
  python3 bench/ram.py --app zylra --duration 60 --warmup 5 \
      --json docs/perf/memory-baseline/s2-run0.json
  python3 bench/ram.py --app prism --duration 60 --interval 1 --cpu --json out.json

For Linux runs start the app with a scratch ``XDG_DATA_HOME`` (and
``XDG_CONFIG_HOME`` / ``XDG_CACHE_HOME``) so real user data is never touched.
"""
from __future__ import annotations

import subprocess
import sys
from pathlib import Path

REPO = Path(__file__).resolve().parent.parent
MEASURE = REPO / "scripts" / "measure-memory"


def main() -> int:
    args = sys.argv[1:]
    if "--interval" not in args:
        args = ["--interval", "1", *args]
    command = [sys.executable, str(MEASURE), *args]
    return subprocess.call(command)


if __name__ == "__main__":
    raise SystemExit(main())
