#!/usr/bin/env python3
"""Measure concurrent_fragments speed impact through the Zylra release app.

The roadmap asks which `concurrent_fragments` value (4, 8, 16 or 32) is the
smallest that does not clearly reduce download speed. The plain yt-dlp
scenario in stage3_memory.py uses `/big.bin`, a single non-fragmented file,
so `--concurrent-fragments` has no effect there. This harness instead serves a
real local HLS VOD stream (`ffmpeg`-generated MPEG-TS segments) through a HTTP
server that paces each connection independently, seeds one fresh Zylra home per
run with a ytdlp queue row using the requested `concurrent_fragments` value,
and watches the real app download it end to end.

Only real measurements are recorded: a failed app run, a queue error, missing
segment requests or a download that did not complete produce an error entry
and a non-zero exit status. No speed numbers are fabricated.

Usage:
  python3 bench/fragments_sweep.py \
    --app-bin src-tauri/target/release/zylra \
    --fragment-values 4,8,16,32 --repeats 3 \
    --json docs/perf/stage3-fragments-speed.json

`--mode ytdlp` runs the same HLS fixture directly with yt-dlp and the app's
download flags as a quick sanity check; the default `--mode app` measures the
release application. `--mode direct` runs the same fixture with the app flags.
"""
from __future__ import annotations

import argparse
import json
import os
import shutil
import sqlite3
import subprocess
import sys
import tempfile
import threading
import time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from typing import Any, Optional

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
import phase1_progress as p1  # noqa: E402
import stage3_memory as s3  # noqa: E402

DEFAULT_BIN = s3.DEFAULT_BIN
DEFAULT_WORK = Path(
    os.environ.get(
        "ZYLRA_FRAGMENTS_WORK",
        str(Path(tempfile.gettempdir()) / "zylra-fragments-sweep"),
    )
)
DEFAULT_JSON = s3.REPO / "docs" / "perf" / "stage3-fragments-speed.json"
DEFAULT_FRAGMENT_VALUES = (4, 8, 16, 32)
DEFAULT_REPEATS = 3
DEFAULT_DURATION = 40
DEFAULT_PER_CONN_RATE = 300_000
DEFAULT_LATENCY_MS = 0.0


class HlsState:
    def __init__(self, files: dict[str, bytes], per_conn_rate: int, latency_ms: float):
        self.files = files
        self.per_conn_rate = per_conn_rate
        self.latency_ms = latency_ms
        self.lock = threading.Lock()
        self.connections = 0
        self.requests = 0
        self.playlist_requests = 0
        self.segment_requests = 0
        self.bytes_sent = 0
        self.active = 0
        self.max_active = 0
        self.first_request_at: Optional[float] = None
        self.last_request_done_at: Optional[float] = None

    def reset(self) -> None:
        with self.lock:
            self.connections = 0
            self.requests = 0
            self.playlist_requests = 0
            self.segment_requests = 0
            self.bytes_sent = 0
            self.active = 0
            self.max_active = 0
            self.first_request_at = None
            self.last_request_done_at = None

    def snapshot(self) -> dict[str, Any]:
        with self.lock:
            first = self.first_request_at
            last = self.last_request_done_at
            duration = (last - first) if first is not None and last is not None else None
            bytes_sent = self.bytes_sent
            return {
                "connections": self.connections,
                "requests": self.requests,
                "playlist_requests": self.playlist_requests,
                "segment_requests": self.segment_requests,
                "bytes_sent": bytes_sent,
                "active_connections": self.active,
                "max_active_connections": self.max_active,
                "first_request_at": first,
                "last_request_done_at": last,
                "duration_sec": duration,
                "throughput_bytes_per_sec": (
                    bytes_sent / duration if duration and duration > 0 else None
                ),
            }


def make_handler(state: HlsState):
    class Handler(BaseHTTPRequestHandler):
        protocol_version = "HTTP/1.1"

        def setup(self):
            self.conn_bytes = 0
            self.conn_started = time.monotonic()
            self.conn_active = False
            with state.lock:
                state.connections += 1
            super().setup()

        def finish(self):
            try:
                super().finish()
            except (OSError, ValueError):
                pass
            finally:
                if self.conn_active:
                    with state.lock:
                        state.active -= 1
                    self.conn_active = False

        def log_message(self, *args_):
            return

        def _pace(self, sent: int) -> None:
            if state.per_conn_rate > 0:
                self.conn_bytes += sent
                due = self.conn_started + self.conn_bytes / state.per_conn_rate
                now = time.monotonic()
                if due > now:
                    time.sleep(due - now)

        def _json(self, payload: dict[str, Any]) -> None:
            body = json.dumps(payload).encode("utf-8")
            self.send_response(200)
            self.send_header("Content-Type", "application/json")
            self.send_header("Content-Length", str(len(body)))
            self.end_headers()
            self.wfile.write(body)

        def do_GET(self):
            path = self.path.split("?", 1)[0]
            if path == "/__stats":
                self._json(state.snapshot())
                return
            if path == "/__reset":
                state.reset()
                self._json({"reset": True})
                return
            if not path.startswith("/hls/"):
                self.send_error(404)
                return
            name = path[len("/hls/") :]
            if not name or "/" in name or "\\" in name or name in (".", ".."):
                self.send_error(404)
                return
            data = state.files.get(name)
            if data is None:
                self.send_error(404)
                return

            now = time.monotonic()
            with state.lock:
                if state.first_request_at is None:
                    state.first_request_at = now
                state.requests += 1
                if name.endswith(".m3u8"):
                    state.playlist_requests += 1
                else:
                    state.segment_requests += 1
                if not self.conn_active:
                    self.conn_active = True
                    state.active += 1
                    if state.active > state.max_active:
                        state.max_active = state.active

            if state.latency_ms > 0:
                time.sleep(state.latency_ms / 1000.0)

            content_type = (
                "application/vnd.apple.mpegurl"
                if name.endswith(".m3u8")
                else "video/mp2t"
            )
            self.send_response(200)
            self.send_header("Content-Type", content_type)
            self.send_header("Content-Length", str(len(data)))
            self.send_header("Cache-Control", "no-store")
            self.end_headers()
            try:
                position = 0
                while position < len(data):
                    chunk = data[position : position + 32 * 1024]
                    self.wfile.write(chunk)
                    position += len(chunk)
                    with state.lock:
                        state.bytes_sent += len(chunk)
                    self._pace(len(chunk))
                self.wfile.flush()
                done = time.monotonic()
                with state.lock:
                    state.last_request_done_at = done
            except (BrokenPipeError, ConnectionResetError, OSError):
                self.close_connection = True

    return Handler


class QuietServer(ThreadingHTTPServer):
    daemon_threads = True
    allow_reuse_address = True

    def handle_error(self, request, client_address):
        # Clients (yt-dlp) close keep-alive sockets abruptly at exit; the
        # resulting reset is normal shutdown noise, not a server failure.
        return


class HlsServer:
    def __init__(self, files: dict[str, bytes], per_conn_rate: int, latency_ms: float):
        self.state = HlsState(files, per_conn_rate, latency_ms)
        self.httpd = QuietServer(("127.0.0.1", 0), make_handler(self.state))
        self.httpd.daemon_threads = True
        self.port = self.httpd.server_address[1]
        self.thread = threading.Thread(target=self.httpd.serve_forever, daemon=True)

    @property
    def playlist_url(self) -> str:
        return f"http://127.0.0.1:{self.port}/hls/index.m3u8"

    def start(self) -> "HlsServer":
        self.thread.start()
        return self

    def close(self) -> None:
        try:
            self.httpd.shutdown()
        finally:
            self.httpd.server_close()

    def reset(self) -> None:
        self.state.reset()

    def stats(self) -> dict[str, Any]:
        return self.state.snapshot()


def _run(cmd: list[str], *, timeout: float = 180.0) -> subprocess.CompletedProcess:
    return subprocess.run(cmd, capture_output=True, text=True, timeout=timeout)


def build_hls_fixture(
    ffmpeg: Path, out_dir: Path, *, duration: int, segment_seconds: int = 1
) -> dict[str, Any]:
    if out_dir.exists():
        shutil.rmtree(out_dir)
    out_dir.mkdir(parents=True, exist_ok=True)
    cmd = [
        str(ffmpeg),
        "-y",
        "-hide_banner",
        "-loglevel",
        "error",
        "-f",
        "lavfi",
        "-i",
        "testsrc2=size=320x240:rate=15",
        "-f",
        "lavfi",
        "-i",
        "sine=frequency=440",
        "-t",
        str(duration),
        "-c:v",
        "mpeg2video",
        "-b:v",
        "1500k",
        "-c:a",
        "mp2",
        "-b:a",
        "128k",
        "-f",
        "hls",
        "-hls_time",
        str(segment_seconds),
        "-hls_list_size",
        "0",
        "-hls_segment_filename",
        str(out_dir / "seg%03d.ts"),
        str(out_dir / "index.m3u8"),
    ]
    result = _run(cmd)
    if result.returncode != 0:
        raise RuntimeError(
            "ffmpeg failed to generate the HLS fixture: "
            + ((result.stderr or "") + " " + (result.stdout or "")).strip()[-400:]
        )
    files: dict[str, bytes] = {}
    for entry in sorted(out_dir.iterdir()):
        if entry.is_file() and entry.suffix in (".m3u8", ".ts"):
            files[entry.name] = entry.read_bytes()
    if "index.m3u8" not in files:
        raise RuntimeError("ffmpeg did not write index.m3u8")
    segments = [name for name in files if name.endswith(".ts")]
    if len(segments) < 8:
        raise RuntimeError(f"HLS fixture is too small: {len(segments)} segments")
    return {
        "dir": str(out_dir),
        "files": files,
        "segment_count": len(segments),
        "total_bytes": sum(len(data) for data in files.values()),
    }


def seed_hls_queue_row(home: Path, url: str, fragments: int) -> int:
    conn = sqlite3.connect(s3.db_path(home))
    try:
        s3._require_db_columns(
            conn,
            "queue",
            (
                "url",
                "title",
                "extractor",
                "video_id",
                "status",
                "preset",
                "template",
                "download_dir",
                "concurrent_fragments",
                "sponsorblock_enabled",
                "sponsorblock_mode",
                "sponsorblock_categories",
                "created_at",
                "updated_at",
                "engine",
                "allow_playlist",
                "category",
            ),
        )
        s3._require_db_columns(conn, "settings", ("max_concurrent_downloads",))
        now = int(time.time())
        cursor = conn.execute(
            "INSERT INTO queue (url, title, extractor, video_id, status, preset, template, "
            "download_dir, concurrent_fragments, sponsorblock_enabled, sponsorblock_mode, "
            "sponsorblock_categories, created_at, updated_at, engine, allow_playlist, category) "
            "VALUES (?, 'hls-video', 'generic', 'hls-fragments', 'queued', 'best', ?, ?, ?, "
            "0, 'disabled', '', ?, ?, 'ytdlp', 0, '')",
            (
                url,
                "video-1.%(ext)s",
                str(home / "Downloads"),
                fragments,
                now,
                now,
            ),
        )
        queue_id = int(cursor.lastrowid)
        conn.commit()
        return queue_id
    finally:
        conn.close()


def wait_app_queue_done(
    cfg: s3.Config, home: Path, queue_id: int, timeout: float
) -> dict[str, Any]:
    deadline = time.time() + timeout
    last: Optional[dict[str, Any]] = None
    last_db_error = ""
    while time.time() < deadline:
        try:
            rows = s3._read_queue_rows(home)
        except sqlite3.Error as exc:
            last_db_error = str(exc)
            time.sleep(0.05)
            continue
        row = next((item for item in rows if item.get("id") == queue_id), None)
        if row is None:
            time.sleep(0.05)
            continue
        last = row
        status = str(row.get("status") or "")
        if status == "completed":
            return row
        if status in ("error", "failed"):
            raise RuntimeError(
                f"queue row failed: status={status} error={row.get('error')}"
            )
        time.sleep(0.05)
    detail = f" last status={last.get('status') if last else 'missing'}"
    if last_db_error:
        detail += f" db_error={last_db_error}"
    raise RuntimeError(f"queue row {queue_id} did not complete within {timeout:.1f}s{detail}")


def measure_app_run(
    cfg: s3.Config,
    server: HlsServer,
    fixture: dict[str, Any],
    *,
    fragments: int,
    repeat: int,
    run_dir: Path,
    homes: list[Path],
) -> dict[str, Any]:
    tracker = s3.ProcessTracker(run_dir / "logs")
    home = s3.make_home(cfg, s3.RunContext(run_dir.name, run_dir, run_dir / "homes", run_dir / "logs"), homes, f"frags-{fragments}-r{repeat}")
    try:
        s3.seed_scratch_home(cfg, home, log_name=f"seed-{fragments}-{repeat}")
        prereqs = s3.collect_prereqs(cfg)
        issues = s3.scenario_prereq_issues(cfg, "fragments", prereqs)
        if issues:
            raise RuntimeError("prerequisites missing: " + "; ".join(issues))
        s3.prepare_managed_tools(cfg, home, prereqs.get("tools") or {})
        queue_id = seed_hls_queue_row(home, server.playlist_url, fragments)
        server.reset()
        session = s3.launch_session(
            cfg, tracker, home, hidden=True, log_prefix=f"frags-{fragments}-r{repeat}"
        )
        row = wait_app_queue_done(cfg, home, queue_id, cfg.timeout)
        stats = server.stats()
        file_path = str(row.get("file_path") or "")
        output_size = None
        if file_path and Path(file_path).is_file():
            output_size = Path(file_path).stat().st_size
        duration = stats.get("duration_sec")
        throughput = stats.get("throughput_bytes_per_sec")
        problems: list[str] = []
        if not isinstance(duration, (int, float)) or duration <= 0:
            problems.append("server recorded no HLS download window")
        if stats.get("segment_requests", 0) < fixture["segment_count"]:
            problems.append(
                f"fewer segment requests than playlist segments: "
                f"{stats.get('segment_requests')}/{fixture['segment_count']}"
            )
        if output_size is None or output_size <= 0:
            problems.append(f"output file missing or empty: {file_path!r}")
        if int(row.get("total_bytes") or 0) <= 0 and not file_path:
            problems.append("queue row completed without output metadata")
        return {
            "concurrent_fragments": fragments,
            "repeat": repeat,
            "passed": not problems,
            "problems": problems,
            "queue_id": queue_id,
            "file_path": file_path,
            "output_bytes": output_size,
            "server": stats,
            "duration_sec": duration,
            "throughput_bytes_per_sec": throughput,
            "log_path": str(session["log_path"]),
        }
    except Exception as exc:  # noqa: BLE001 - recorded as a real failed run
        return {
            "concurrent_fragments": fragments,
            "repeat": repeat,
            "passed": False,
            "problems": [f"{type(exc).__name__}: {exc}"],
            "server": server.stats(),
            "log_dir": str(run_dir / "logs"),
        }
    finally:
        tracker.kill_all()
        s3._wait_bridge_down_quiet(3.0)


def measure_direct_ytdlp_run(
    *,
    yt_dlp: Path,
    ffmpeg: Path,
    url: str,
    fragments: int,
    repeat: int,
    out_dir: Path,
    server: HlsServer,
    fixture: dict[str, Any],
    timeout: float,
) -> dict[str, Any]:
    run_dir = out_dir / f"direct-{fragments}-r{repeat}"
    if run_dir.exists():
        shutil.rmtree(run_dir)
    run_dir.mkdir(parents=True, exist_ok=True)
    output = run_dir / "video-1.%(ext)s"
    args = [
        str(yt_dlp),
        "--ignore-config",
        "--no-color",
        "--newline",
        "--continue",
        "--windows-filenames",
        "--trim-filenames",
        "180",
        "--retries",
        "10",
        "--fragment-retries",
        "10",
        "--buffer-size",
        "1M",
        "--socket-timeout",
        "15",
        "--throttled-rate",
        "100K",
        "--concurrent-fragments",
        str(fragments),
        "--ffmpeg-location",
        str(ffmpeg.parent),
        "--no-simulate",
        "--no-check-formats",
        "-f",
        "bv*+ba/b",
        "--no-playlist",
        "-o",
        str(output),
        "--",
        url,
    ]
    server.reset()
    started = time.time()
    try:
        result = subprocess.run(args, capture_output=True, text=True, timeout=timeout)
        elapsed = time.time() - started
    except subprocess.TimeoutExpired:
        return {
            "concurrent_fragments": fragments,
            "repeat": repeat,
            "passed": False,
            "problems": [f"yt-dlp timed out after {timeout:.1f}s"],
            "server": server.stats(),
        }
    stats = server.stats()
    problems: list[str] = []
    if result.returncode != 0:
        problems.append(
            f"yt-dlp exited {result.returncode}: "
            + ((result.stderr or "") + " " + (result.stdout or "")).strip()[-300:]
        )
    files = [p for p in run_dir.iterdir() if p.is_file()]
    if not files:
        problems.append("yt-dlp produced no output file")
    if stats.get("segment_requests", 0) < fixture["segment_count"]:
        problems.append(
            f"fewer segment requests than playlist segments: "
            f"{stats.get('segment_requests')}/{fixture['segment_count']}"
        )
    return {
        "concurrent_fragments": fragments,
        "repeat": repeat,
        "passed": not problems,
        "problems": problems,
        "elapsed_sec": elapsed,
        "output_files": [str(path) for path in files],
        "server": stats,
        "duration_sec": stats.get("duration_sec"),
        "throughput_bytes_per_sec": stats.get("throughput_bytes_per_sec"),
    }


def median(values: list[float]) -> Optional[float]:
    if not values:
        return None
    ordered = sorted(values)
    mid = len(ordered) // 2
    if len(ordered) % 2:
        return ordered[mid]
    return (ordered[mid - 1] + ordered[mid]) / 2


def summarize(entries: list[dict[str, Any]]) -> dict[str, Any]:
    by_value: dict[int, list[dict[str, Any]]] = {}
    for entry in entries:
        by_value.setdefault(int(entry["concurrent_fragments"]), []).append(entry)
    summary: dict[str, Any] = {}
    for value in sorted(by_value):
        items = by_value[value]
        good = [item for item in items if item.get("passed")]
        durations = [
            float(item["duration_sec"])
            for item in good
            if isinstance(item.get("duration_sec"), (int, float))
        ]
        throughputs = [
            float(item["throughput_bytes_per_sec"])
            for item in good
            if isinstance(item.get("throughput_bytes_per_sec"), (int, float))
        ]
        summary[str(value)] = {
            "runs": len(items),
            "passed_runs": len(good),
            "median_duration_sec": median(durations),
            "median_throughput_bytes_per_sec": median(throughputs),
            "median_throughput_mib_per_sec": (
                median(throughputs) / s3.MIB if median(throughputs) is not None else None
            ),
            "max_active_connections": max(
                (
                    int(item.get("server", {}).get("max_active_connections") or 0)
                    for item in good
                ),
                default=0,
            ),
        }
    return summary


def main(argv: Optional[list[str]] = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--mode",
        choices=["app", "ytdlp"],
        default="app",
        help="app = release Zylra end-to-end (default); ytdlp = direct yt-dlp sanity check.",
    )
    parser.add_argument(
        "--app-bin",
        default=os.environ.get("ZYLRA_BIN", str(DEFAULT_BIN)),
        help="Release Zylra binary (env: ZYLRA_BIN).",
    )
    parser.add_argument(
        "--host-bin",
        default=os.environ.get("ZYLRA_HOST"),
        help="zylra-host sidecar path (env: ZYLRA_HOST).",
    )
    parser.add_argument(
        "--yt-dlp-bin",
        default=os.environ.get("ZYLRA_YTDLP"),
        help="yt-dlp binary (env: ZYLRA_YTDLP).",
    )
    parser.add_argument(
        "--ffmpeg-bin",
        default=os.environ.get("ZYLRA_FFMPEG"),
        help="ffmpeg binary (env: ZYLRA_FFMPEG).",
    )
    parser.add_argument(
        "--fragment-values",
        default=",".join(str(v) for v in DEFAULT_FRAGMENT_VALUES),
        help="Comma-separated concurrent_fragments values (default: 4,8,16,32).",
    )
    parser.add_argument("--repeats", type=int, default=DEFAULT_REPEATS)
    parser.add_argument("--duration", type=int, default=DEFAULT_DURATION)
    parser.add_argument("--per-conn-rate", type=int, default=DEFAULT_PER_CONN_RATE)
    parser.add_argument("--latency-ms", type=float, default=DEFAULT_LATENCY_MS)
    parser.add_argument("--timeout", type=float, default=60.0)
    parser.add_argument("--work-dir", default=str(DEFAULT_WORK))
    parser.add_argument("--json", default=str(DEFAULT_JSON))
    parser.add_argument("--keep", action="store_true")
    args = parser.parse_args(argv)

    try:
        fragment_values = [int(part) for part in args.fragment_values.split(",") if part.strip()]
    except ValueError:
        print("error: --fragment-values must be comma-separated integers", file=sys.stderr)
        return 2
    if not fragment_values or any(value <= 0 for value in fragment_values):
        print("error: fragment values must be positive", file=sys.stderr)
        return 2
    if args.repeats <= 0:
        print("error: --repeats must be > 0", file=sys.stderr)
        return 2

    work_dir = Path(args.work_dir).expanduser()
    run_id = time.strftime("%Y%m%dT%H%M%SZ", time.gmtime()) + f"-{os.getpid()}"
    run_dir = work_dir / "runs" / run_id
    run_dir.mkdir(parents=True, exist_ok=True)
    if args.mode == "app":
        p1.ensure_display()

    app_bin = Path(args.app_bin).expanduser()
    host_bin = (
        Path(args.host_bin).expanduser()
        if args.host_bin
        else s3._default_host_bin(app_bin)
    )
    cfg = s3.Config(
        app_bin=app_bin,
        host_bin=host_bin,
        yt_dlp_bin=Path(args.yt_dlp_bin).expanduser() if args.yt_dlp_bin else None,
        ffmpeg_bin=Path(args.ffmpeg_bin).expanduser() if args.ffmpeg_bin else None,
        work_dir=work_dir,
        json_out=Path(args.json).expanduser(),
        timeout=args.timeout,
        keep=bool(args.keep),
    )
    prereqs = s3.collect_prereqs(cfg)
    tools = prereqs.get("tools") or {}
    yt_dlp = tools.get("yt_dlp") or {}
    ffmpeg = tools.get("ffmpeg") or {}
    if not yt_dlp.get("ok") or not ffmpeg.get("ok"):
        print(
            "error: missing tools: "
            + "; ".join(
                f"{name}: {tools.get(key, {}).get('error')}"
                for name, key in (("yt-dlp", "yt_dlp"), ("ffmpeg", "ffmpeg"))
            ),
            file=sys.stderr,
        )
        return 1

    fixture_dir = work_dir / "fixture"
    fixture = build_hls_fixture(
        Path(ffmpeg["path"]), fixture_dir, duration=args.duration
    )
    server = HlsServer(fixture["files"], args.per_conn_rate, args.latency_ms).start()
    entries: list[dict[str, Any]] = []
    homes: list[Path] = []
    error: Optional[str] = None
    try:
        for repeat in range(1, args.repeats + 1):
            for value in fragment_values:
                if args.mode == "app":
                    entry = measure_app_run(
                        cfg,
                        server,
                        fixture,
                        fragments=value,
                        repeat=repeat,
                        run_dir=run_dir,
                        homes=homes,
                    )
                else:
                    entry = measure_direct_ytdlp_run(
                        yt_dlp=Path(yt_dlp["path"]),
                        ffmpeg=Path(ffmpeg["path"]),
                        url=server.playlist_url,
                        fragments=value,
                        repeat=repeat,
                        out_dir=run_dir,
                        server=server,
                        fixture=fixture,
                        timeout=args.timeout,
                    )
                entries.append(entry)
                print(
                    f"mode={args.mode} fragments={value} repeat={repeat} "
                    f"passed={entry.get('passed')} "
                    f"duration={entry.get('duration_sec')} "
                    f"throughput={entry.get('throughput_bytes_per_sec')}"
                    + (
                        f" problems={entry['problems']}"
                        if entry.get("problems")
                        else ""
                    ),
                    flush=True,
                )
    except Exception as exc:  # noqa: BLE001
        error = f"{type(exc).__name__}: {exc}"
    finally:
        server.close()
        if not args.keep:
            s3.cleanup_homes(cfg, homes)

    summary = summarize(entries)
    report = {
        "schema": 1,
        "kind": "stage3-fragments-speed",
        "mode": args.mode,
        "started_at": run_id,
        "finished_at": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime()),
        "app_bin": str(app_bin) if args.mode == "app" else None,
        "yt_dlp": {
            "path": yt_dlp.get("path"),
            "version": yt_dlp.get("version"),
        },
        "ffmpeg": {"path": ffmpeg.get("path"), "version": ffmpeg.get("version")},
        "fixture": {
            "duration_sec": args.duration,
            "segment_count": fixture["segment_count"],
            "total_bytes": fixture["total_bytes"],
            "dir": fixture["dir"],
        },
        "server": {
            "per_conn_rate_bytes_per_sec": args.per_conn_rate,
            "latency_ms": args.latency_ms,
        },
        "fragment_values": fragment_values,
        "repeats": args.repeats,
        "runs": entries,
        "summary": summary,
        "passed": error is None and bool(entries) and all(e.get("passed") for e in entries),
        "error": error,
    }
    json_path = Path(args.json).expanduser()
    json_path.parent.mkdir(parents=True, exist_ok=True)
    json_path.write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")
    print(f"json: {json_path}")
    print(json.dumps(summary, indent=2))
    return 0 if report["passed"] else 1


if __name__ == "__main__":
    raise SystemExit(main())
