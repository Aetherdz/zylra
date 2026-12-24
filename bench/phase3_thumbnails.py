#!/usr/bin/env python3
"""Phase 3 thumbnail conversion runtime checks (dev build).

Proves against the real debug app on Xvfb that:

1. A legacy remote HTTPS preview is downloaded and resized by Rust into the
   app data thumbnails folder (`q<id>.jpg`) on the first list appearance, that
   the queue and history rows both point at the local file, and that the JPEG
   is at most 320 px wide with the source aspect ratio preserved.
2. Remote values are never loaded by the UI: rows with an `http://` preview
   or an HTTPS local/private host stay unconverted, no thumbnail file is
   written, and the rendered list holds zero `<img>` elements (the fallback
   label is shown instead).

Requires the same Xvfb/openbox, Vite dev server and debug binary as
`bench/phase3_lists.py`. Override the binary with ZYLRA_BIN.
"""
from __future__ import annotations

import argparse
import json
import os
import re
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
WORK = Path(os.environ.get("ZYLRA_PHASE3_THUMB_WORK", "/tmp/zylra-phase3-thumbs"))
RESULT = Path(
    os.environ.get("ZYLRA_PHASE3_THUMB_JSON", str(REPO / "docs/perf/phase3-thumbnails.json"))
)
SOURCE_URL = "https://i.ytimg.com/vi/dQw4w9WgXcQ/hqdefault.jpg"


def configure() -> None:
    if "ZYLRA_BIN" not in os.environ and Path("/tmp/opencode/target-ci/debug/zylra").exists():
        p1.BIN = Path("/tmp/opencode/target-ci/debug/zylra")
    p1.WORK = WORK
    WORK.mkdir(parents=True, exist_ok=True)


def read_probe(home: Path) -> dict:
    for _ in range(5):
        try:
            return p1.read_probe(home)
        except sqlite3.OperationalError:
            time.sleep(0.1)
    return {}


def image_size(path: Path) -> tuple[int, int]:
    ffmpeg = shutil.which("ffmpeg") or "/home/zaikabdou1/bin/ffmpeg"
    result = subprocess.run(
        [ffmpeg, "-hide_banner", "-i", str(path)],
        capture_output=True,
        text=True,
        timeout=20,
    )
    match = re.search(r"Video:.*?(\d{2,5})x(\d{2,5})", result.stderr)
    if match is None:
        raise RuntimeError(f"cannot read image size from ffmpeg output: {result.stderr[-300:]}")
    return int(match.group(1)), int(match.group(2))


def download_source_size() -> tuple[int, int, int]:
    target = WORK / "source-thumbnail.jpg"
    request = urllib.request.Request(
        SOURCE_URL,
        headers={"User-Agent": "Zylra acceptance harness"},
    )
    with urllib.request.urlopen(request, timeout=20) as response:
        data = response.read()
    target.write_bytes(data)
    width, height = image_size(target)
    return width, height, len(data)


def insert_item(conn: sqlite3.Connection, home: Path, index: int, thumb: str) -> tuple[int, int]:
    now = 1_700_000_000 + index
    downloads = home / "Downloads"
    url = f"https://example.com/thumb-check-{index}"
    cur = conn.execute(
        """INSERT INTO queue
           (url, title, extractor, video_id, status, progress, preset, template,
            download_dir, concurrent_fragments, sponsorblock_enabled,
            sponsorblock_mode, sponsorblock_categories, created_at, updated_at,
            file_path, thumbnail_url, category)
           VALUES (?, ?, 'youtube', ?, 'completed', 100, 'best',
                   '%(title)s.%(ext)s', ?, 4, 0, 'mark', 'sponsor', ?, ?, ?,
                   ?, 'Videos')""",
        (
            url,
            f"Thumb check {index}",
            f"thumb-check-{index}",
            str(downloads),
            now,
            now,
            str(downloads / f"thumb-check-{index}.mp4"),
            thumb,
        ),
    )
    queue_id = cur.lastrowid
    conn.execute(
        """INSERT INTO history
           (queue_id, url, title, extractor, video_id, file_path,
            thumbnail_url, completed_at)
           VALUES (?, ?, ?, 'youtube', ?, ?, ?, ?)""",
        (
            queue_id,
            url,
            f"Thumb check {index}",
            f"thumb-check-{index}",
            str(downloads / f"thumb-check-{index}.mp4"),
            thumb,
            now,
        ),
    )
    history_id = conn.execute(
        "SELECT id FROM history WHERE queue_id = ?", (queue_id,)
    ).fetchone()[0]
    return queue_id, history_id


def rows_for(conn: sqlite3.Connection, queue_id: int) -> tuple[str, str]:
    queue_thumb = conn.execute(
        "SELECT thumbnail_url FROM queue WHERE id = ?", (queue_id,)
    ).fetchone()[0]
    history_thumb = conn.execute(
        "SELECT thumbnail_url FROM history WHERE queue_id = ?", (queue_id,)
    ).fetchone()[0]
    return queue_thumb, history_thumb


def wait_for_thumbnail(home: Path, queue_id: int, timeout: float = 35.0) -> tuple[str, str]:
    deadline = time.time() + timeout
    conn = sqlite3.connect(p1.db_path(home))
    try:
        while time.time() < deadline:
            queue_thumb, history_thumb = rows_for(conn, queue_id)
            local_ready = bool(queue_thumb) and not queue_thumb.startswith(
                ("http://", "https://")
            )
            if local_ready and history_thumb == queue_thumb:
                return queue_thumb, history_thumb
            time.sleep(0.4)
        return rows_for(conn, queue_id)
    finally:
        conn.close()


def run_conversion(source_size: tuple[int, int, int]) -> dict:
    home = WORK / "conversion"
    p1.seed_home(home)
    conn = sqlite3.connect(p1.db_path(home))
    with conn:
        queue_id, _history_id = insert_item(conn, home, 0, SOURCE_URL)
    conn.close()
    processes: list = []
    try:
        p1.launch(home, processes)
        queue_thumb, history_thumb = wait_for_thumbnail(home, queue_id)
        local = Path(queue_thumb)
        exists = local.is_file()
        size = local.stat().st_size if exists else 0
        width, height = image_size(local) if exists else (0, 0)
        source_w, source_h, source_bytes = source_size
        expected_height = int(source_h * 320 / source_w / 2 + 0.5) * 2
        return {
            "source_url": SOURCE_URL,
            "source_width": source_w,
            "source_height": source_h,
            "source_bytes": source_bytes,
            "queue_id": queue_id,
            "queue_thumbnail_url": queue_thumb,
            "history_thumbnail_url": history_thumb,
            "same_local_path_for_queue_and_history": queue_thumb == history_thumb and queue_thumb != "",
            "local_file": str(local),
            "local_file_exists": exists,
            "resized_width": width,
            "resized_height": height,
            "resized_bytes": size,
            "expected_height": expected_height,
            "resized_within_320": 0 < width <= 320,
            "aspect_ratio_preserved": height == expected_height,
            "history_updated": history_thumb == queue_thumb and history_thumb != "",
            "passed": (
                exists
                and 0 < width <= 320
                and width == 320
                and height == expected_height
                and 0 < size <= 512 * 1024
                and queue_thumb == history_thumb
            ),
        }
    finally:
        for proc in processes:
            p1.kill_tree(proc)
        time.sleep(0.6)


def run_rejections() -> dict:
    home = WORK / "rejected"
    p1.seed_home(home)
    thumbs = [
        ("http", "http://i.ytimg.com/vi/local/hqdefault.jpg"),
        ("loopback", "https://127.0.0.1/thumb.jpg"),
        ("private", "https://192.168.1.10/thumb.jpg"),
    ]
    conn = sqlite3.connect(p1.db_path(home))
    ids = {}
    with conn:
        for index, (label, url) in enumerate(thumbs):
            queue_id, _ = insert_item(conn, home, index, url)
            ids[label] = queue_id
    conn.close()
    processes: list = []
    try:
        p1.launch(home, processes)
        deadline = time.time() + 20
        while time.time() < deadline:
            probe = read_probe(home)
            if int(probe.get("zylra.dev.cards.queue", 0)) >= len(thumbs):
                break
            time.sleep(0.3)
        time.sleep(5.0)
        probe = read_probe(home)
        conn = sqlite3.connect(p1.db_path(home))
        rows = {}
        unchanged = True
        for label, expected in thumbs:
            queue_thumb, history_thumb = rows_for(conn, ids[label])
            thumb_dir = p1.db_path(home).parent / "thumbnails"
            queue_file = thumb_dir / f"q{ids[label]}.jpg"
            rows[label] = {
                "expected": expected,
                "queue_thumbnail_url": queue_thumb,
                "history_thumbnail_url": history_thumb,
                "thumbnail_file_created": queue_file.exists(),
            }
            unchanged = (
                unchanged
                and queue_thumb == expected
                and history_thumb == expected
                and not queue_file.exists()
            )
        conn.close()
        images = int(probe.get("zylra.dev.images.queue", 0))
        return {
            "rows": rows,
            "queue_cards": int(probe.get("zylra.dev.cards.queue", 0)),
            "rendered_images": images,
            "remote_never_rendered": images == 0,
            "unconverted_and_no_files": unchanged,
            "passed": unchanged and images == 0,
        }
    finally:
        for proc in processes:
            p1.kill_tree(proc)
        time.sleep(0.6)


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--json", default=str(RESULT))
    args = parser.parse_args()
    configure()
    if not p1.BIN.exists():
        print(f"missing binary: {p1.BIN}", file=sys.stderr)
        return 2
    p1.ensure_display()
    processes: list = []
    try:
        p1.ensure_vite(processes)
        source_size = download_source_size()
        conversion = run_conversion(source_size)
        rejections = run_rejections()
    finally:
        for proc in processes:
            p1.kill_tree(proc)
    passed = conversion["passed"] and rejections["passed"]
    result = {
        "date": time.strftime("%Y-%m-%d"),
        "binary": str(p1.BIN),
        "conversion": conversion,
        "rejections": rejections,
        "passed": passed,
    }
    Path(args.json).parent.mkdir(parents=True, exist_ok=True)
    Path(args.json).write_text(json.dumps(result, indent=2) + "\n")
    print(json.dumps(result, indent=2))
    return 0 if passed else 1


if __name__ == "__main__":
    raise SystemExit(main())
