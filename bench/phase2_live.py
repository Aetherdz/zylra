#!/usr/bin/env python3
"""Phase 2 UI live-store acceptance harness (dev build + dev probe).

Proves the two measurable acceptance criteria against the real app on Xvfb:

1. Render isolation: with three downloads active and a fourth queued, one
   `progress-batch` window must increase only the per-id live counters of the
   active downloads. Every full-card counter (`renders.row.*`), the queued
   card's live counter, `renders.downloads` and `renders.app` must stay flat.
2. S4 WebView memory: six downloads running for 15 minutes, PSS of the
   WebKit webview role sampled every 15 s. Growth from minute 2 to minute 15
   must be at most 10 MB.

It also checks the background pause: minimising the window must set the
`app-hidden` root class (dev probe), stop React renders and leave the CSS
animation counters consistent.

Requires: Xvfb, openbox, xdotool, a Vite dev server on localhost:1420 and a
debug build of the app. Override the binary with `ZYLRA_BIN`.
"""
from __future__ import annotations

import argparse
import json
import os
import sqlite3
import subprocess
import sys
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import phase1_progress as p1  # noqa: E402

REPO = p1.REPO
WORK = Path(os.environ.get("ZYLRA_PHASE2_WORK", "/tmp/zylra-phase2"))
RESULT = Path(
    os.environ.get("ZYLRA_PHASE2_JSON", str(REPO / "docs/perf/phase2-live.json"))
)
MEASURE = REPO / "scripts" / "measure-memory"
MIB = 1024 * 1024


def configure() -> None:
    if "ZYLRA_BIN" not in os.environ and (Path("/tmp/opencode/target-ci/debug/zylra")).exists():
        p1.BIN = Path("/tmp/opencode/target-ci/debug/zylra")
    p1.WORK = WORK
    WORK.mkdir(parents=True, exist_ok=True)


def set_settings(home: Path, updates: dict) -> None:
    conn = sqlite3.connect(p1.db_path(home))
    for key, value in updates.items():
        conn.execute(f"UPDATE settings SET {key} = ? WHERE id = 1", (value,))
    conn.commit()
    conn.close()


def start_server(port: int, per_conn_rate: int) -> subprocess.Popen:
    big = WORK / "big.bin"
    small = WORK / "small.bin"
    if not big.exists() or big.stat().st_size < 300 * MIB:
        with open(big, "wb") as handle:
            handle.truncate(300 * MIB)
    if not small.exists() or small.stat().st_size < 10 * MIB:
        with open(small, "wb") as handle:
            handle.truncate(10 * MIB)
    log = open(WORK / f"server-{port}.log", "wb")
    proc = subprocess.Popen(
        [
            sys.executable,
            str(REPO / "bench" / "server.py"),
            "--port",
            str(port),
            "--big",
            str(big),
            "--small",
            str(small),
            "--per-conn-rate",
            str(per_conn_rate),
        ],
        stdout=log,
        stderr=log,
        start_new_session=True,
    )
    p1.wait_http(f"http://127.0.0.1:{port}/big.bin", timeout=15.0)
    return proc


def counters(probe: dict) -> dict:
    return {key: value for key, value in probe.items() if key.startswith("zylra.dev.renders.")}


def deltas(before: dict, after: dict) -> dict:
    keys = set(counters(before)) | set(counters(after))
    return {
        key.removeprefix("zylra.dev.renders."): after.get(key, 0) - before.get(key, 0)
        for key in sorted(keys)
    }


def wait_status(home: Path, status: str, count: int, timeout: float = 30.0) -> list:
    deadline = time.time() + timeout
    while time.time() < deadline:
        conn = sqlite3.connect(p1.db_path(home))
        rows = conn.execute("SELECT id, status FROM queue ORDER BY id").fetchall()
        conn.close()
        if sum(1 for row in rows if row[1] == status) >= count:
            return rows
        time.sleep(0.25)
    raise RuntimeError(f"expected {count} rows in {status}")


def measure_render() -> dict:
    home = WORK / "render"
    p1.seed_home(home)
    processes: list = []
    try:
        p1.BENCH_PORT = 19090
        processes.append(start_server(19090, 100000))
        p1.launch(home, processes)
        p1.add_urls(home, 4)  # three start (max_concurrent=3), one stays queued
        statuses = wait_status(home, "downloading", 3)
        time.sleep(1.0)
        conn = sqlite3.connect(p1.db_path(home))
        statuses = conn.execute("SELECT id, status FROM queue ORDER BY id").fetchall()
        conn.close()
        active_ids = [row[0] for row in statuses if row[1] == "downloading"]
        queued_ids = [row[0] for row in statuses if row[1] == "queued"]
        time.sleep(2.5)  # let structural refreshes settle
        before = p1.read_probe(home)
        t0 = time.time()
        time.sleep(4.0)
        time.sleep(1.0)  # let WebKit flush localStorage
        after = p1.read_probe(home)
        elapsed = time.time() - t0
        delta = deltas(before, after)
        batches = after.get("zylra.dev.progressBatches", 0) - before.get("zylra.dev.progressBatches", 0)
        items = after.get("zylra.dev.progressItems", 0) - before.get("zylra.dev.progressItems", 0)

        live = {f"live.{ident}": delta.get(f"live.{ident}", 0) for ident in active_ids}
        queued_live = {f"live.{ident}": delta.get(f"live.{ident}", 0) for ident in queued_ids}
        rows = {key: value for key, value in delta.items() if key.startswith("row.")}
        passed = (
            batches >= 4
            and all(value > 0 for value in live.values())
            and all(value == 0 for value in queued_live.values())
            and all(value == 0 for value in rows.values())
            and delta.get("downloads", 0) == 0
            and delta.get("app", 0) == 0
        )

        # Background pause: minimise while the downloads are still active.
        wid = p1.window_id()
        m0 = p1.read_probe(home)
        subprocess.run(
            ["xdotool", "windowminimize", wid],
            env=dict(os.environ, DISPLAY=p1.DISPLAY),
            check=True,
        )
        time.sleep(1.0)
        m1 = p1.read_probe(home)
        time.sleep(5.0)
        time.sleep(0.8)
        m2 = p1.read_probe(home)
        hidden_delta = deltas(m1, m2)
        hidden_batches = m2.get("zylra.dev.progressBatches", 0) - m1.get("zylra.dev.progressBatches", 0)
        hidden_pass = (
            m1.get("zylra.dev.appHidden") == 1
            and all(value == 0 for value in hidden_delta.values())
            and hidden_batches == 0
            and m1.get("zylra.dev.animRunning", 0) == 0
        )

        subprocess.run(
            ["xdotool", "windowmap", wid],
            env=dict(os.environ, DISPLAY=p1.DISPLAY),
            check=True,
        )
        subprocess.run(
            ["xdotool", "windowactivate", wid],
            env=dict(os.environ, DISPLAY=p1.DISPLAY),
            check=True,
        )
        time.sleep(2.5)
        time.sleep(0.8)
        restored = p1.read_probe(home)
        restore_delta = deltas(m2, restored)
        restore_batches = restored.get("zylra.dev.progressBatches", 0) - m2.get("zylra.dev.progressBatches", 0)
        restore_pass = (
            restored.get("zylra.dev.appHidden") == 0
            and restore_batches >= 1
            and all(restore_delta.get(f"live.{ident}", 0) > 0 for ident in active_ids)
        )
        return {
            "active_ids": active_ids,
            "queued_ids": queued_ids,
            "window_seconds": round(elapsed, 2),
            "progress_batches": batches,
            "progress_items": items,
            "render_deltas": delta,
            "active_live_deltas": live,
            "queued_live_deltas": queued_live,
            "row_deltas": rows,
            "passed_isolation": passed,
            "hidden_pause": {
                "app_hidden_after_minimize": m1.get("zylra.dev.appHidden"),
                "animations_total": m1.get("zylra.dev.animTotal"),
                "animations_running": m1.get("zylra.dev.animRunning"),
                "animations_paused": m1.get("zylra.dev.animPaused"),
                "transitions_total": m1.get("zylra.dev.transTotal"),
                "transitions_running": m1.get("zylra.dev.transRunning"),
                "progress_batches": hidden_batches,
                "render_deltas": hidden_delta,
                "app_hidden_after_restore": restored.get("zylra.dev.appHidden"),
                "restore_batches": restore_batches,
                "restore_render_deltas": restore_delta,
                "passed": hidden_pass and restore_pass,
            },
        }
    finally:
        for proc in processes:
            p1.kill_tree(proc)
        time.sleep(0.5)


def webview_bytes(sample: dict) -> int:
    return sum(
        process["bytes"]
        for process in sample["processes"]
        if process["role"] == "webview"
    )


def measure_memory(minutes: float) -> dict:
    home = WORK / "memory"
    p1.seed_home(home)
    set_settings(home, {"max_concurrent_downloads": 6, "idm_connections": 12})
    processes: list = []
    try:
        p1.BENCH_PORT = 19091
        processes.append(start_server(19091, 10000))
        p1.launch(home, processes)
        p1.add_urls(home, 6)
        p1.wait_downloading(home, 6, timeout=40.0)
        duration = minutes * 60.0
        report_path = WORK / "memory-measure.json"
        before = p1.read_probe(home)
        t0 = time.time()
        log = open(WORK / "memory-sampler.log", "wb")
        sampler = subprocess.Popen(
            [
                sys.executable,
                str(MEASURE),
                "--app",
                "zylra",
                "--duration",
                str(duration),
                "--interval",
                "15",
                "--json",
                str(report_path),
            ],
            stdout=log,
            stderr=log,
        )
        processes.append(sampler)
        sampler.wait(timeout=duration + 120)
        log.close()
        after = p1.read_probe(home)
        elapsed = time.time() - t0
        conn = sqlite3.connect(p1.db_path(home))
        statuses = conn.execute("SELECT status, COUNT(*) FROM queue GROUP BY status").fetchall()
        conn.close()
        report = json.loads(report_path.read_text())
        samples = report["samples"]
        at_two = min(samples, key=lambda sample: abs(sample["elapsed_sec"] - 120.0))
        at_end = min(samples, key=lambda sample: abs(sample["elapsed_sec"] - duration))
        two = webview_bytes(at_two)
        end = webview_bytes(at_end)
        growth = end - two
        total_two = at_two["total_bytes"]
        total_end = at_end["total_bytes"]
        return {
            "minutes": minutes,
            "elapsed_seconds": round(elapsed, 1),
            "downloads_status_at_end": {status: count for status, count in statuses},
            "minute2_elapsed_sec": at_two["elapsed_sec"],
            "minute15_elapsed_sec": at_end["elapsed_sec"],
            "webview_pss_minute2_bytes": two,
            "webview_pss_minute15_bytes": end,
            "webview_growth_bytes": growth,
            "webview_growth_mb": round(growth / MIB, 2),
            "tree_pss_minute2_bytes": total_two,
            "tree_pss_minute15_bytes": total_end,
            "tree_growth_mb": round((total_end - total_two) / MIB, 2),
            "render_deltas_over_run": deltas(before, after),
            "sample_count": len(samples),
            "passed": growth <= 10 * MIB and len(samples) >= 2,
            "sampler_report": str(report_path),
        }
    finally:
        for proc in processes:
            p1.kill_tree(proc)
        time.sleep(0.5)


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--mode", choices=["render", "memory", "all"], default="all")
    parser.add_argument("--minutes", type=float, default=15.0)
    parser.add_argument("--json", default=str(RESULT))
    args = parser.parse_args()
    configure()
    if not p1.BIN.exists():
        print(f"missing binary: {p1.BIN}", file=sys.stderr)
        return 2
    p1.ensure_display()
    result: dict = {"date": time.strftime("%Y-%m-%d"), "binary": str(p1.BIN)}
    processes: list = []
    try:
        p1.ensure_vite(processes)
        if args.mode in ("render", "all"):
            result["render_isolation"] = measure_render()
        if args.mode in ("memory", "all"):
            result["s4_webview_memory"] = measure_memory(args.minutes)
    finally:
        for proc in processes:
            p1.kill_tree(proc)
    passed = True
    if "render_isolation" in result:
        passed = passed and result["render_isolation"]["passed_isolation"]
        passed = passed and result["render_isolation"]["hidden_pause"]["passed"]
    if "s4_webview_memory" in result:
        passed = passed and result["s4_webview_memory"]["passed"]
    result["passed"] = passed
    Path(args.json).parent.mkdir(parents=True, exist_ok=True)
    Path(args.json).write_text(json.dumps(result, indent=2) + "\n")
    print(json.dumps(result, indent=2))
    return 0 if passed else 1


if __name__ == "__main__":
    raise SystemExit(main())
