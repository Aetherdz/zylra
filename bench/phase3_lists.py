#!/usr/bin/env python3
"""Phase 3 S3 list-window and memory acceptance harness (dev build + dev probe).

Drives the real app on Xvfb and measures:

1. Both lists stay windowed: at most 40 cards in the DOM at any time for a
   10-item home and a 1000-item home, even after scrolling both lists to the
   last row.
2. History pagination: the history tab loads at most one 100-row page when it
   opens and grows the loaded set only as scrolling reaches the end, until all
   1000 rows are loaded.
3. Thumbnail display bounds: rendered list images never display wider than
   320 px (seeded 320 px local JPEGs; natural width 320, CSS box 74/96 px).
4. S3 memory: WebView PSS (scripts/measure-memory) after 60 s idle on the
   scrolled queue tab and on the scrolled history tab, comparing the 10-item
   and 1000-item homes; the difference must be at most 15 MB.

Requires: Xvfb, openbox, xdotool, scrot, ffmpeg (to generate the seeded
320x180 JPEG), a probe-enabled production frontend build served on
localhost:1420 (`VITE_ZYLRA_PROBE=1 npm run build`, then `npm run preview`),
and a debug build of the app. The production frontend is used for the memory
criterion because Vite dev adds React StrictMode double renders and module
overhead that a release build does not have. Override the binary with
ZYLRA_BIN.
"""
from __future__ import annotations

import argparse
import json
import os
import shutil
import sqlite3
import subprocess
import sys
import time
import urllib.request
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import phase1_progress as p1  # noqa: E402

REPO = p1.REPO
WORK = Path(os.environ.get("ZYLRA_PHASE3_WORK", "/tmp/zylra-phase3"))
RESULT = Path(
    os.environ.get("ZYLRA_PHASE3_JSON", str(REPO / "docs/perf/phase3-lists.json"))
)
MEASURE = REPO / "scripts" / "measure-memory"
MIB = 1024 * 1024
MAX_CARDS = 40
PAGE_SIZE = 100
MEMORY_LIMIT_BYTES = 15 * MIB


def configure() -> None:
    if "ZYLRA_BIN" not in os.environ and Path("/tmp/opencode/target-ci/debug/zylra").exists():
        p1.BIN = Path("/tmp/opencode/target-ci/debug/zylra")
    p1.WORK = WORK
    WORK.mkdir(parents=True, exist_ok=True)


def ensure_preview(processes: list) -> None:
    """Serve the probe-enabled production build on the dev URL."""
    try:
        with urllib.request.urlopen(p1.VITE, timeout=1) as response:
            body = response.read().decode("utf-8", errors="replace")
    except Exception:
        body = ""
    if body:
        if "/src/main.tsx" in body or "@vite/client" in body:
            raise RuntimeError(
                "a Vite dev server is serving localhost:1420; stop it and run "
                "`VITE_ZYLRA_PROBE=1 npm run build` before this harness"
            )
        return
    log = open(WORK / "preview.log", "wb")
    proc = subprocess.Popen(
        ["npm", "run", "preview", "--", "--host", "127.0.0.1", "--port", "1420"],
        cwd=REPO,
        stdout=log,
        stderr=log,
        start_new_session=True,
    )
    processes.append(proc)
    p1.wait_http(p1.VITE, timeout=30.0)


def read_probe(home: Path) -> dict:
    for _ in range(5):
        try:
            return p1.read_probe(home)
        except sqlite3.OperationalError:
            time.sleep(0.1)
    return {}


def probe_int(probe: dict, key: str) -> int:
    try:
        return int(probe.get(key, 0))
    except (TypeError, ValueError):
        return 0


def probe_range(probe: dict, kind: str) -> tuple[int, int]:
    raw = str(probe.get(f"zylra.dev.range.{kind}", "-1:-1"))
    first, _, last = raw.partition(":")
    return int(first or -1), int(last or -1)


def probe_snapshot(probe: dict, kind: str) -> dict:
    first, last = probe_range(probe, kind)
    return {
        "cards": probe_int(probe, f"zylra.dev.cards.{kind}"),
        "total": probe_int(probe, f"zylra.dev.total.{kind}"),
        "scroll_top": probe_int(probe, f"zylra.dev.scroll.{kind}"),
        "first_index": first,
        "last_index": last,
        "images": probe_int(probe, f"zylra.dev.images.{kind}"),
        "images_loaded": probe_int(probe, f"zylra.dev.imagesLoaded.{kind}"),
        "img_displayed_width": probe_int(probe, f"zylra.dev.imgDisplayed.{kind}"),
        "img_natural_width": probe_int(probe, f"zylra.dev.imgNatural.{kind}"),
    }


def make_jpeg(path: Path) -> bytes:
    ffmpeg = shutil.which("ffmpeg") or "/home/zaikabdou1/bin/ffmpeg"
    subprocess.run(
        [
            ffmpeg,
            "-y",
            "-loglevel",
            "error",
            "-f",
            "lavfi",
            "-i",
            "testsrc2=size=320x180:rate=1",
            "-frames:v",
            "1",
            "-q:v",
            "6",
            str(path),
        ],
        check=True,
        timeout=30,
    )
    return path.read_bytes()


def seed_items(home: Path, count: int) -> dict:
    downloads = home / "Downloads"
    data_dir = home / ".local" / "share" / "app.zylra.desktop"
    thumbnails = data_dir / "thumbnails"
    thumbnails.mkdir(parents=True, exist_ok=True)
    jpeg = make_jpeg(WORK / "seed-320x180.jpg")
    conn = sqlite3.connect(p1.db_path(home))
    base_time = 1_700_000_000
    with conn:
        for index in range(count):
            cur = conn.execute(
                """INSERT INTO queue
                   (url, title, extractor, video_id, status, progress, preset,
                    template, download_dir, concurrent_fragments,
                    sponsorblock_enabled, sponsorblock_mode,
                    sponsorblock_categories, created_at, updated_at,
                    file_path, category)
                   VALUES (?, ?, 'youtube', ?, 'completed', 100, 'best',
                           '%(title)s.%(ext)s', ?, 4, 0, 'mark', 'sponsor',
                           ?, ?, ?, 'Videos')""",
                (
                    f"https://example.com/watch?v=seed-{index}",
                    f"Seeded item {index:04d}",
                    f"seed-{index}",
                    str(downloads),
                    base_time + index,
                    base_time + index,
                    str(downloads / f"seed-{index:04d}.mp4"),
                ),
            )
            queue_id = cur.lastrowid
            thumb_path = thumbnails / f"q{queue_id}.jpg"
            thumb_path.write_bytes(jpeg)
            thumb_text = str(thumb_path)
            conn.execute(
                "UPDATE queue SET thumbnail_url = ? WHERE id = ?",
                (thumb_text, queue_id),
            )
            conn.execute(
                """INSERT INTO history
                   (queue_id, url, title, extractor, video_id, file_path,
                    thumbnail_url, completed_at)
                   VALUES (?, ?, ?, 'youtube', ?, ?, ?, ?)""",
                (
                    queue_id,
                    f"https://example.com/watch?v=seed-{index}",
                    f"Seeded item {index:04d}",
                    f"seed-{index}",
                    str(downloads / f"seed-{index:04d}.mp4"),
                    thumb_text,
                    base_time + index,
                ),
            )
    queue_rows = conn.execute("SELECT COUNT(*) FROM queue").fetchone()[0]
    history_rows = conn.execute("SELECT COUNT(*) FROM history").fetchone()[0]
    conn.close()
    return {"queue_rows": queue_rows, "history_rows": history_rows}


def wait_probe(home: Path, predicate, timeout: float, description: str) -> dict:
    deadline = time.time() + timeout
    last: dict = {}
    while time.time() < deadline:
        last = read_probe(home)
        try:
            if predicate(last):
                return last
        except Exception:
            pass
        time.sleep(0.25)
    raise RuntimeError(
        f"timed out waiting for {description}; last probe={last}"
    )


def window_rect() -> tuple[int, int, int, int]:
    wid = p1.window_id()
    geom = subprocess.run(
        ["xdotool", "getwindowgeometry", "--shell", wid],
        env=dict(os.environ, DISPLAY=p1.DISPLAY),
        capture_output=True,
        text=True,
        timeout=10,
        check=True,
    ).stdout
    values = {}
    for line in geom.splitlines():
        if "=" in line:
            key, _, value = line.partition("=")
            values[key] = int(value)
    return values["X"], values["Y"], values["WIDTH"], values["HEIGHT"]


def list_point() -> tuple[int, int]:
    x, y, width, height = window_rect()
    return x + int(width * 0.58), y + int(height * 0.56)


def xdo(env: dict, *args: str) -> None:
    subprocess.run(
        ["xdotool", *args], env=env, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, timeout=60
    )


def wheel(env: dict, x: int, y: int, button: int, clicks: int) -> None:
    xdo(env, "mousemove", str(x), str(y))
    xdo(env, "click", "--repeat", str(clicks), "--delay", "1", str(button))
    time.sleep(0.45)


def nudge(env: dict, x: int, y: int) -> None:
    xdo(env, "mousemove", str(x), str(y))
    xdo(env, "click", "5")
    time.sleep(0.2)
    xdo(env, "click", "4")
    time.sleep(0.4)


def wait_images(home: Path, env: dict, kind: str, x: int, y: int, timeout: float = 15.0) -> dict:
    # The probe snapshots on render/scroll; nudge the wheel so it refreshes
    # after lazy images finish decoding.
    deadline = time.time() + timeout
    last: dict = {}
    while time.time() < deadline:
        nudge(env, x, y)
        last = probe_snapshot(read_probe(home), kind)
        if (
            last["images_loaded"] > 0
            and last["img_natural_width"] > 0
            and last["img_displayed_width"] > 0
        ):
            return last
        time.sleep(0.8)
    return last


def scroll_to_end(
    home: Path,
    env: dict,
    kind: str,
    target_total: int,
    x: int,
    y: int,
    max_rounds: int = 80,
) -> dict:
    stable = 0
    previous_scroll = -1
    previous_total = -1
    for _ in range(max_rounds):
        probe = read_probe(home)
        snapshot = probe_snapshot(probe, kind)
        if (
            snapshot["total"] >= target_total
            and snapshot["last_index"] >= max(snapshot["total"] - 4, 0)
        ):
            return snapshot
        wheel(env, x, y, 5, 100)
        probe = read_probe(home)
        snapshot = probe_snapshot(probe, kind)
        if (
            snapshot["scroll_top"] == previous_scroll
            and snapshot["total"] == previous_total
        ):
            stable += 1
            time.sleep(1.0)
        else:
            stable = 0
        previous_scroll = snapshot["scroll_top"]
        previous_total = snapshot["total"]
        if stable >= 4 and snapshot["total"] >= target_total:
            return snapshot
    return probe_snapshot(read_probe(home), kind)


def open_tab(env: dict, combo: str) -> None:
    wid = p1.window_id()
    xdo(env, "windowactivate", "--sync", wid)
    time.sleep(0.35)
    xdo(env, "key", "--clearmodifiers", combo)
    time.sleep(0.6)


def measure_pss(label: str) -> dict:
    report_path = WORK / f"{label}-pss.json"
    log_path = WORK / f"{label}-pss.log"
    with open(log_path, "wb") as log:
        subprocess.run(
            [
                sys.executable,
                str(MEASURE),
                "--app",
                "zylra",
                "--samples",
                "1",
                "--interval",
                "0.1",
                "--json",
                str(report_path),
            ],
            stdout=log,
            stderr=log,
            timeout=60,
        )
    report = json.loads(report_path.read_text())
    sample = report["samples"][-1]
    roles: dict[str, int] = {}
    for process in sample["processes"]:
        role = process["role"]
        roles[role] = roles.get(role, 0) + process["bytes"]
    webview = sum(
        process["bytes"] for process in sample["processes"] if process["role"] == "webview"
    )
    return {
        "webview_pss_bytes": webview,
        "webview_pss_mb": round(webview / MIB, 2),
        "tree_pss_bytes": sample["total_bytes"],
        "tree_pss_mb": round(sample["total_bytes"] / MIB, 2),
        "process_count": len(sample["processes"]),
        "roles_mb": {role: round(value / MIB, 2) for role, value in sorted(roles.items())},
        "raw_report": str(report_path),
    }


def run_scenario(count: int, idle_seconds: float) -> dict:
    home = WORK / f"items-{count}"
    p1.seed_home(home)
    seeded = seed_items(home, count)
    processes: list = []
    try:
        p1.launch(home, processes)
        env = p1.env_for(home)
        p1.window_id()
        x, y = list_point()
        wait_probe(
            home,
            lambda probe: probe_int(probe, "zylra.dev.cards.queue") > 0
            and probe_int(probe, "zylra.dev.total.queue") >= count,
            timeout=30.0,
            description=f"queue list with {count} rows",
        )
        time.sleep(2.5)
        nudge(env, x, y)
        queue_top = probe_snapshot(read_probe(home), "queue")
        queue_top_images = wait_images(home, env, "queue", x, y)
        queue_bottom = scroll_to_end(home, env, "queue", count, x, y)
        queue_bottom_images = wait_images(home, env, "queue", x, y)
        time.sleep(idle_seconds)
        queue_memory = measure_pss(f"n{count}-queue")
        queue_end_probe = probe_snapshot(read_probe(home), "queue")

        open_tab(env, "ctrl+2")
        wait_probe(
            home,
            lambda probe: probe_int(probe, "zylra.dev.cards.history") > 0,
            timeout=30.0,
            description=f"history list with {count} rows",
        )
        time.sleep(2.0)
        nudge(env, x, y)
        history_initial = probe_snapshot(read_probe(home), "history")
        history_initial_images = wait_images(home, env, "history", x, y)
        history_bottom = scroll_to_end(home, env, "history", count, x, y)
        history_bottom_images = wait_images(home, env, "history", x, y)
        # Let an in-flight next-page request settle if the last wheel landed at
        # the very bottom of the loaded set.
        probe = read_probe(home)
        history_total = probe_int(probe, "zylra.dev.total.history")
        if history_total < count:
            history_bottom = scroll_to_end(home, env, "history", count, x, y)
            history_total = probe_int(read_probe(home), "zylra.dev.total.history")
        time.sleep(idle_seconds)
        history_memory = measure_pss(f"n{count}-history")
        history_end_probe = probe_snapshot(read_probe(home), "history")

        # Leaving the tab clears the loaded pages; returning must fetch only
        # the first page again. Scroll the shared container to the top while
        # on the queue so the re-entered history list does not immediately
        # ask for another page.
        open_tab(env, "ctrl+1")
        wait_probe(
            home,
            lambda probe: probe_int(probe, "zylra.dev.cards.queue") > 0,
            timeout=30.0,
            description="queue list after leaving history",
        )
        for _ in range(20):
            if probe_int(read_probe(home), "zylra.dev.scroll.queue") <= 0:
                break
            wheel(env, x, y, 4, 100)
        open_tab(env, "ctrl+2")
        expected_reentry = min(count, PAGE_SIZE)
        reentry_probe = wait_probe(
            home,
            lambda probe: probe_int(probe, "zylra.dev.cards.history") > 0
            and probe_int(probe, "zylra.dev.total.history") == expected_reentry,
            timeout=20.0,
            description=f"history first page after re-entry ({expected_reentry})",
        )
        history_reentry_total = probe_int(reentry_probe, "zylra.dev.total.history")

        return {
            "items_per_list": count,
            "seeded": seeded,
            "queue_initial_total": queue_top["total"],
            "history_first_page_total": history_initial["total"],
            "history_loaded_after_scroll": history_total,
            "history_reentry_total": history_reentry_total,
            "queue_top": queue_top,
            "queue_top_images": queue_top_images,
            "queue_bottom": queue_bottom,
            "queue_bottom_images": queue_bottom_images,
            "queue_end_probe": queue_end_probe,
            "queue_pss_after_idle": queue_memory,
            "history_initial": history_initial,
            "history_initial_images": history_initial_images,
            "history_bottom": history_bottom,
            "history_bottom_images": history_bottom_images,
            "history_end_probe": history_end_probe,
            "history_pss_after_idle": history_memory,
        }
    finally:
        for proc in processes:
            p1.kill_tree(proc)
        time.sleep(0.8)


def max_cards(scenario: dict) -> int:
    values = [
        scenario["queue_top"]["cards"],
        scenario["queue_bottom"]["cards"],
        scenario["queue_end_probe"]["cards"],
        scenario["history_initial"]["cards"],
        scenario["history_bottom"]["cards"],
        scenario["history_end_probe"]["cards"],
    ]
    return max(values)


def worst_image(scenario: dict) -> dict:
    snapshots = [
        scenario["queue_top_images"],
        scenario["queue_bottom_images"],
        scenario["history_initial_images"],
        scenario["history_bottom_images"],
    ]
    return {
        "max_displayed_width": max(s["img_displayed_width"] for s in snapshots),
        "max_natural_width": max(s["img_natural_width"] for s in snapshots),
        "min_images_loaded": min(s["images_loaded"] for s in snapshots),
        "all_have_loaded_images": all(s["images_loaded"] > 0 for s in snapshots),
    }


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--items", nargs="+", type=int, default=[10, 1000])
    parser.add_argument("--idle", type=float, default=60.0)
    parser.add_argument("--json", default=str(RESULT))
    args = parser.parse_args()
    configure()
    if not p1.BIN.exists():
        print(f"missing binary: {p1.BIN}", file=sys.stderr)
        return 2
    p1.ensure_display()
    processes: list = []
    try:
        ensure_preview(processes)
        scenarios = {}
        for count in args.items:
            scenarios[str(count)] = run_scenario(count, args.idle)
    finally:
        for proc in processes:
            p1.kill_tree(proc)

    counts = list(args.items)
    cards_max = max(max_cards(scenarios[str(count)]) for count in counts)
    windows = {str(count): worst_image(scenarios[str(count)]) for count in counts}
    images_ok = all(
        info["all_have_loaded_images"]
        and info["max_displayed_width"] <= 320
        and info["max_natural_width"] <= 320
        for info in windows.values()
    )
    pagination_ok = all(
        scenarios[str(count)]["history_first_page_total"] <= PAGE_SIZE
        for count in counts
        if count > PAGE_SIZE
    ) and all(
        scenarios[str(count)]["history_loaded_after_scroll"] == count
        for count in counts
    )
    reentry_ok = all(
        scenarios[str(count)]["history_reentry_total"] == min(count, PAGE_SIZE)
        for count in counts
    )
    queue_complete_ok = all(
        scenarios[str(count)]["queue_initial_total"] == count for count in counts
    )
    memory_diff = {}
    memory_ok = True
    if "10" in scenarios and "1000" in scenarios:
        for tab in ("queue", "history"):
            small = scenarios["10"][f"{tab}_pss_after_idle"]
            large = scenarios["1000"][f"{tab}_pss_after_idle"]
            diff = large["webview_pss_bytes"] - small["webview_pss_bytes"]
            tree_diff = large["tree_pss_bytes"] - small["tree_pss_bytes"]
            memory_diff[tab] = {
                "webview_diff_bytes": diff,
                "webview_diff_mb": round(diff / MIB, 2),
                "webview_abs_diff_mb": round(abs(diff) / MIB, 2),
                "tree_diff_bytes": tree_diff,
                "tree_diff_mb": round(tree_diff / MIB, 2),
                "limit_bytes": MEMORY_LIMIT_BYTES,
                "limit_mb": 15,
                # The criterion bounds growth: the 1000-item list may not use
                # more than 15 MB extra. A negative delta is memory saved.
                "within_limit": diff <= MEMORY_LIMIT_BYTES,
            }
            memory_ok = memory_ok and diff <= MEMORY_LIMIT_BYTES
    passed = (
        cards_max <= MAX_CARDS
        and images_ok
        and pagination_ok
        and reentry_ok
        and queue_complete_ok
        and memory_ok
    )
    result = {
        "date": time.strftime("%Y-%m-%d"),
        "binary": str(p1.BIN),
        "idle_seconds": args.idle,
        "max_cards_limit": MAX_CARDS,
        "page_size_limit": PAGE_SIZE,
        "scenarios": scenarios,
        "acceptance": {
            "max_cards_observed": cards_max,
            "cards_within_limit": cards_max <= MAX_CARDS,
            "image_widths_ok": images_ok,
            "image_widths_by_scenario": windows,
            "history_pagination_ok": pagination_ok,
            "history_reentry_ok": reentry_ok,
            "queue_complete_ok": queue_complete_ok,
            "memory_diff": memory_diff,
            "memory_within_15mb": memory_ok,
            "passed": passed,
        },
    }
    Path(args.json).parent.mkdir(parents=True, exist_ok=True)
    Path(args.json).write_text(json.dumps(result, indent=2) + "\n")
    print(json.dumps(result["acceptance"], indent=2))
    return 0 if passed else 1


if __name__ == "__main__":
    raise SystemExit(main())
