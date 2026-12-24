# Memory measurement harness (scenario 5 / History window)

These helper scripts complement `scripts/measure-memory` and reproduce the
Phase 1 History measurements recorded in `docs/perf/memory-baseline.md`.

- `measure_history.py` seeds a scratch HOME with 10,000 History rows (or
  `--rows=N`), launches the release binary on Xvfb `:99` + openbox, opens the
  History tab with `ctrl+2`, and runs `scripts/measure-memory` 20 samples at
  0.5 s. Flags: `--bottom`, `--width=1260`, `--lang=ar`, `--rows=1000`.
- `probe_idle.py` measures the same seeded home without opening History.
- `probe_search_stages.py` captures the five search stages (top, focused,
  no-match, cleared, match).
- `probe_review_fixes.py` covers the resize (1260→1100→1260) and focus+End
  scroll checks.
- `probe_narrow.py` checks the 700/600 px window-size bands on Xvfb `:98`.

Environment overrides (defaults in parentheses):

| Variable | Meaning |
| --- | --- |
| `ZYLRA_BIN` | Release binary (`src-tauri/target/release/zylra`) |
| `ZYLRA_HOST` | Bridge host (`zylra-host` next to the binary) |
| `ZYLRA_MEASURE_WORK` | Scratch HOMEs/logs (`$TMPDIR/zylra-measure`) |
| `ZYLRA_MEASURE_RUNS` | JSON/screenshot output (`docs/perf/memory-baseline`) |

Scratch HOMEs can live in a temporary directory because they are disposable;
every result worth keeping is written to the repository path above. Requires
`Xvfb`, `openbox`, `xdotool`, `xwininfo` and `scrot` on Linux.
