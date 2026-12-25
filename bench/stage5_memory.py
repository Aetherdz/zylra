#!/usr/bin/env python3
"""Stage 5 real measurements (features 3, 4 and 6).

Measures the current release Zylra binary (and the standalone ``zylra-cli``)
with the same rules as ``bench/stage3_memory.py``: Linux PSS from
``/proc/<pid>/smaps_rollup`` via ``scripts/measure-memory`` (never synthetic
numbers), a scratch HOME, Xvfb + openbox, embedded frontend
(``custom-protocol`` release build) and a local ``bench/server.py``.

Scenarios:
  batch     200-row batch add (raw ``POST /add`` or pattern ``POST /rpc``),
            memory while 3 downloads are active, memory after the 200 rows are
            paused (idle), and an empty-queue idle check with
            ``clipboard_watch=0``.
  checksum  One 256 MiB direct download per selected algorithm (``none``,
            ``sha256``, ``sha1``): elapsed time, peak PSS while active,
            verified digest and output file hash.
  cli       App idle PSS (no CLI process running), CLI binary size, and
            short-lived CLI process memory (maximum RSS via ``/usr/bin/time``)
            kept separately from app PSS.

Measured values are written to JSON unchanged; failed scenarios are written
with ``passed: false`` and the reason.
"""
from __future__ import annotations

import argparse
import hashlib
import json
import math
import os
import platform
import shutil
import sqlite3
import subprocess
import sys
import time
import urllib.error
import urllib.request
from datetime import datetime, timezone
from pathlib import Path
from typing import Any, Optional

REPO = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(Path(__file__).resolve().parent))
import phase1_progress as p1  # noqa: E402

MIB = 1024 * 1024
DISPLAY = p1.DISPLAY
DEFAULT_PORT = 47654
DEFAULT_APP = REPO / "src-tauri" / "target" / "release" / "zylra"
DEFAULT_CLI = REPO / "src-tauri" / "target" / "release" / "zylra-cli"
DEFAULT_WORK = Path("/tmp/opencode/stage5-work")
MEASURE = REPO / "scripts" / "measure-memory"
SERVER = REPO / "bench" / "server.py"
BATCH_BIG_BYTES = 300 * MIB
BATCH_SMALL_BYTES = 10 * MIB
CHECKSUM_BYTES = 256 * MIB


def utc_now() -> str:
    return datetime.now(timezone.utc).isoformat()


def round_mib(value: Optional[float]) -> Optional[float]:
    return None if value is None else round(value / MIB, 2)


class Stage5Error(RuntimeError):
    pass


def default_host_bin() -> Optional[Path]:
    binaries = REPO / "src-tauri" / "binaries"
    if not binaries.is_dir():
        return None
    candidates = sorted(binaries.glob("zylra-host-*"))
    return candidates[0] if candidates else None


def app_data_dir(home: Path) -> Path:
    return home / ".local" / "share" / "app.zylra.desktop"


def db_path(home: Path) -> Path:
    return app_data_dir(home) / "zylra.db"


def log_tail(path: Optional[Path], limit: int = 1200) -> str:
    if path is None:
        return ""
    try:
        return path.read_text(encoding="utf-8", errors="replace")[-limit:]
    except OSError:
        return ""


def kill_tree(proc: Optional[subprocess.Popen], timeout: float = 5.0) -> None:
    if proc is None:
        return
    if proc.poll() is None:
        p1.kill_tree(proc)
    else:
        try:
            proc.wait(timeout=timeout)
        except Exception:
            pass


def wait_bridge_down(port: int = DEFAULT_PORT, timeout: float = 5.0) -> None:
    import socket

    deadline = time.time() + timeout
    while time.time() < deadline:
        try:
            with socket.create_connection(("127.0.0.1", port), timeout=0.2):
                pass
        except OSError:
            return
        time.sleep(0.1)


def read_bridge_port(app_data: Path) -> int:
    try:
        return int((app_data / "bridge_port").read_text(encoding="utf-8").strip())
    except (OSError, ValueError):
        return DEFAULT_PORT


def read_token(home: Path) -> str:
    path = app_data_dir(home) / "bridge_token"
    try:
        token = path.read_text(encoding="utf-8").strip()
    except OSError as exc:
        raise Stage5Error(f"cannot read bridge token: {exc}") from exc
    if not token:
        raise Stage5Error("bridge token file is empty")
    return token


def http_get_ok(url: str, timeout: float = 1.0) -> bool:
    try:
        with urllib.request.urlopen(url, timeout=timeout) as response:
            return response.status == 200
    except Exception:
        return False


def post_json(
    url: str,
    payload: dict[str, Any],
    token: Optional[str] = None,
    timeout: float = 60.0,
) -> dict[str, Any]:
    headers = {"Content-Type": "application/json"}
    if token:
        headers["Authorization"] = f"Bearer {token}"
    request = urllib.request.Request(
        url,
        data=json.dumps(payload).encode("utf-8"),
        headers=headers,
        method="POST",
    )
    started = time.perf_counter()
    try:
        with urllib.request.urlopen(request, timeout=timeout) as response:
            status = response.status
            body = response.read().decode("utf-8", "replace")
    except urllib.error.HTTPError as exc:
        status = exc.code
        try:
            body = exc.read().decode("utf-8", "replace")
        except Exception:
            body = ""
    except Exception as exc:
        raise Stage5Error(f"POST {url} failed: {exc}") from exc
    elapsed_ms = round((time.perf_counter() - started) * 1000.0, 2)
    try:
        parsed = json.loads(body) if body else None
    except ValueError:
        parsed = None
    return {
        "status": status,
        "body": body,
        "json": parsed,
        "elapsed_ms": elapsed_ms,
    }


def rpc_call(
    port: int,
    token: str,
    method: str,
    params: Optional[dict[str, Any]] = None,
    timeout: float = 60.0,
) -> dict[str, Any]:
    payload: dict[str, Any] = {"method": method}
    if params is not None:
        payload["params"] = params
    result = post_json(f"http://127.0.0.1:{port}/rpc", payload, token, timeout=timeout)
    if result["status"] != 200:
        raise Stage5Error(f"RPC {method} failed: HTTP {result['status']} {result['body'][:300]}")
    parsed = result["json"]
    if not isinstance(parsed, dict) or not parsed.get("ok"):
        raise Stage5Error(f"RPC {method} returned error envelope: {result['body'][:300]}")
    return result


def ensure_display() -> None:
    p1.ensure_display()


def wait_health(proc: subprocess.Popen, app_data: Path, log_path: Path, timeout: float = 30.0) -> int:
    deadline = time.time() + timeout
    last = "not queried"
    while time.time() < deadline:
        if proc.poll() is not None:
            raise Stage5Error(
                f"Zylra exited before bridge health (exit {proc.returncode}): {log_tail(log_path)}"
            )
        port = read_bridge_port(app_data)
        url = f"http://127.0.0.1:{port}/health"
        if http_get_ok(url):
            return port
        last = url
        time.sleep(0.2)
    raise Stage5Error(f"Zylra bridge health did not answer at {last} within {timeout:.1f}s")


def find_windows(env: dict[str, str]) -> list[str]:
    try:
        result = subprocess.run(
            ["xdotool", "search", "--onlyvisible", "--name", "^Zylra$"],
            env=env,
            capture_output=True,
            text=True,
            timeout=5.0,
        )
    except (OSError, subprocess.TimeoutExpired):
        return []
    if result.returncode != 0:
        return []
    return [line.strip() for line in result.stdout.splitlines() if line.strip()]


def wait_window(env: dict[str, str], proc: subprocess.Popen, log_path: Path, timeout: float = 25.0) -> str:
    deadline = time.time() + timeout
    while time.time() < deadline:
        if proc.poll() is not None:
            raise Stage5Error(
                f"Zylra exited before its window appeared (exit {proc.returncode}): "
                f"{log_tail(log_path)}"
            )
        ids = find_windows(env)
        if ids:
            return ids[-1]
        time.sleep(0.25)
    raise Stage5Error(f"Zylra window did not appear within {timeout:.1f}s")


def seed_home(app_bin: Path, home: Path, work: Path) -> dict[str, Any]:
    if home.exists():
        shutil.rmtree(home)
    (home / "Downloads").mkdir(parents=True)
    wait_bridge_down()
    log_path = work / f"seed-{home.name}.log"
    log = open(log_path, "wb")
    proc = subprocess.Popen(
        [str(app_bin), "--hidden"],
        env=p1.env_for(home),
        stdout=log,
        stderr=log,
        start_new_session=True,
    )
    try:
        deadline = time.time() + 30.0
        while time.time() < deadline and not db_path(home).exists():
            if proc.poll() is not None:
                raise Stage5Error(
                    f"seed launch exited early (exit {proc.returncode}): {log_tail(log_path)}"
                )
            time.sleep(0.2)
        if not db_path(home).exists():
            raise Stage5Error("seed database was not created within 30s")
        wait_health(proc, app_data_dir(home), log_path, timeout=30.0)
    finally:
        kill_tree(proc)
        log.close()
        time.sleep(0.4)
        wait_bridge_down()
        try:
            (app_data_dir(home) / "zylra-ipc.sock").unlink()
        except FileNotFoundError:
            pass
    conn = sqlite3.connect(db_path(home))
    try:
        columns = {row[1] for row in conn.execute("PRAGMA table_info(settings)")}
        updates: dict[str, Any] = {
            "download_dir": str(home / "Downloads"),
            "auto_install_tools": 0,
            "auto_update_tools": 0,
            "auto_check_app_updates": 0,
            "notify_on_complete": 0,
            "max_concurrent_downloads": 3,
            "idm_connections": 12,
            "minimize_to_tray": 0,
            "run_in_background": 0,
            "language": "en",
            "smart_categories": 0,
        }
        if "clipboard_watch" in columns:
            updates["clipboard_watch"] = 0
        missing = [key for key in updates if key not in columns]
        if missing:
            raise Stage5Error("settings table lacks expected column(s): " + ", ".join(sorted(missing)))
        for key, value in updates.items():
            conn.execute(f"UPDATE settings SET {key} = ? WHERE id = 1", (value,))
        conn.commit()
        version = conn.execute("PRAGMA user_version").fetchone()[0]
        clipboard = None
        if "clipboard_watch" in columns:
            clipboard = conn.execute("SELECT clipboard_watch FROM settings WHERE id = 1").fetchone()[0]
        max_concurrent = conn.execute(
            "SELECT max_concurrent_downloads FROM settings WHERE id = 1"
        ).fetchone()[0]
        connections = conn.execute("SELECT idm_connections FROM settings WHERE id = 1").fetchone()[0]
    finally:
        conn.close()
    return {
        "home": str(home),
        "db_user_version": version,
        "clipboard_watch_column": "clipboard_watch" in columns,
        "clipboard_watch": clipboard,
        "max_concurrent_downloads": max_concurrent,
        "idm_connections": connections,
    }


def launch_session(
    app_bin: Path,
    host_bin: Optional[Path],
    home: Path,
    work: Path,
    label: str,
    visible: bool = True,
) -> dict[str, Any]:
    wait_bridge_down()
    env = p1.env_for(home)
    log_path = work / f"{label}.log"
    log = open(log_path, "wb")
    proc = subprocess.Popen(
        [str(app_bin)] + ([] if visible else ["--hidden"]),
        env=env,
        stdout=log,
        stderr=log,
        start_new_session=True,
    )
    port = wait_health(proc, app_data_dir(home), log_path)
    wid = wait_window(env, proc, log_path) if visible else None
    host = None
    host_log = None
    if host_bin is not None and host_bin.is_file() and os.access(host_bin, os.X_OK):
        host_log = log
        host = subprocess.Popen(
            [str(host_bin)],
            env=env,
            stdin=subprocess.PIPE,
            stdout=subprocess.DEVNULL,
            stderr=host_log,
            start_new_session=True,
        )
        time.sleep(0.25)
        if host.poll() is not None:
            raise Stage5Error(
                f"zylra-host exited immediately (exit {host.returncode}): {log_tail(log_path)}"
            )
    return {
        "app": proc,
        "host": host,
        "env": env,
        "port": port,
        "wid": wid,
        "log": log,
        "log_path": log_path,
    }


def stop_session(session: dict[str, Any]) -> None:
    kill_tree(session.get("host"))
    kill_tree(session.get("app"))
    try:
        session["log"].close()
    except Exception:
        pass
    time.sleep(0.3)
    wait_bridge_down()


def ensure_file(path: Path, size: int) -> None:
    if path.exists() and path.stat().st_size == size:
        return
    path.parent.mkdir(parents=True, exist_ok=True)
    with open(path, "wb") as handle:
        handle.truncate(size)


def start_server(work: Path, label: str, big: Path, small: Path, rate: int) -> dict[str, Any]:
    info_path = work / f"{label}.server-info.json"
    try:
        info_path.unlink()
    except FileNotFoundError:
        pass
    log_path = work / f"{label}.server.log"
    log = open(log_path, "wb")
    proc = subprocess.Popen(
        [
            sys.executable,
            str(SERVER),
            "--port",
            "0",
            "--big",
            str(big),
            "--small",
            str(small),
            "--per-conn-rate",
            str(rate),
            "--info-file",
            str(info_path),
        ],
        stdout=log,
        stderr=log,
        start_new_session=True,
    )
    deadline = time.time() + 20.0
    port: Optional[int] = None
    while time.time() < deadline:
        if proc.poll() is not None:
            log.close()
            raise Stage5Error(f"bench server exited early: {log_tail(log_path)}")
        if info_path.is_file():
            try:
                port = int(json.loads(info_path.read_text(encoding="utf-8"))["port"])
                break
            except (OSError, ValueError, KeyError, TypeError):
                pass
        time.sleep(0.1)
    if port is None:
        kill_tree(proc)
        log.close()
        raise Stage5Error("bench server did not report its port")
    stats_url = f"http://127.0.0.1:{port}/__stats"
    deadline = time.time() + 15.0
    while time.time() < deadline and not http_get_ok(stats_url):
        time.sleep(0.1)
    return {
        "proc": proc,
        "log": log,
        "log_path": log_path,
        "port": port,
        "url": f"http://127.0.0.1:{port}",
        "stats_url": stats_url,
        "rate": rate,
    }


def stop_server(server: Optional[dict[str, Any]]) -> None:
    if not server:
        return
    kill_tree(server.get("proc"))
    try:
        server["log"].close()
    except Exception:
        pass


def fetch_stats(server: dict[str, Any]) -> dict[str, int]:
    try:
        with urllib.request.urlopen(server["stats_url"], timeout=5.0) as response:
            data = json.loads(response.read().decode("utf-8", "replace"))
    except Exception as exc:
        raise Stage5Error(f"cannot read bench server stats: {exc}") from exc
    return {
        str(key): int(value)
        for key, value in data.items()
        if isinstance(value, (int, float)) and not isinstance(value, bool)
    }


def stats_delta(before: dict[str, int], after: dict[str, int]) -> dict[str, int]:
    keys = set(before) | set(after)
    return {key: int(after.get(key, 0)) - int(before.get(key, 0)) for key in sorted(keys)}


def read_queue(home: Path) -> list[dict[str, Any]]:
    conn = sqlite3.connect(db_path(home))
    try:
        conn.row_factory = sqlite3.Row
        rows = conn.execute("SELECT * FROM queue ORDER BY id").fetchall()
        return [{key: row[key] for key in row.keys()} for row in rows]
    finally:
        conn.close()


def queue_counts(rows: list[dict[str, Any]]) -> dict[str, int]:
    counts: dict[str, int] = {}
    for row in rows:
        status = str(row.get("status", ""))
        counts[status] = counts.get(status, 0) + 1
    return counts


def measure_memory(
    out_path: Path,
    samples: int,
    interval: float,
    cpu: bool = True,
) -> dict[str, Any]:
    argv = [
        sys.executable,
        str(MEASURE),
        "--app",
        "zylra",
        "--samples",
        str(samples),
        "--interval",
        str(interval),
        "--json",
        str(out_path),
    ]
    if cpu:
        argv.append("--cpu")
    result = subprocess.run(
        argv,
        cwd=REPO,
        capture_output=True,
        text=True,
        timeout=max(60.0, samples * interval + 60.0),
    )
    if result.returncode != 0:
        raise Stage5Error(
            f"measure-memory failed (exit {result.returncode}): {result.stderr[-500:] or result.stdout[-500:]}"
        )
    try:
        report = json.loads(out_path.read_text(encoding="utf-8"))
    except (OSError, ValueError) as exc:
        raise Stage5Error(f"cannot read measure-memory report {out_path}: {exc}") from exc
    return summarize_memory(report, out_path)


def summarize_memory(report: dict[str, Any], raw_path: Path, deadline_wall: Optional[str] = None) -> dict[str, Any]:
    samples = report.get("samples") or []
    if deadline_wall is not None:
        samples = [s for s in samples if str(s.get("timestamp", "")) <= deadline_wall]
    if not samples:
        raise Stage5Error("measure-memory produced no samples in the active window")
    totals = [int(s["total_bytes"]) for s in samples if isinstance(s.get("total_bytes"), (int, float))]
    if not totals:
        raise Stage5Error("measure-memory samples lack total_bytes")
    roles: dict[str, list[int]] = {}
    for sample in samples:
        seen: dict[str, int] = {}
        for proc in sample.get("processes", []):
            role = str(proc.get("role", "other"))
            seen[role] = seen.get(role, 0) + int(proc.get("bytes", 0))
        for role, value in seen.items():
            roles.setdefault(role, []).append(value)
    peak = max(totals)
    ordered = sorted(totals)
    median = ordered[len(ordered) // 2] if len(ordered) % 2 else (ordered[len(ordered) // 2 - 1] + ordered[len(ordered) // 2]) / 2
    summary = report.get("summary") or {}
    ui_cpu = [
        float(s["ui_cpu_percent"])
        for s in samples
        if isinstance(s.get("ui_cpu_percent"), (int, float))
    ]
    total_cpu = [
        float(s["total_cpu_percent"])
        for s in samples
        if isinstance(s.get("total_cpu_percent"), (int, float))
    ]
    return {
        "metric": report.get("metric"),
        "raw_report": str(raw_path),
        "samples": len(samples),
        "sample_interval_sec": report.get("sample_interval_sec"),
        "active_filter": deadline_wall is not None,
        "median_pss_bytes": int(median),
        "median_pss_mib": round_mib(median),
        "peak_pss_bytes": peak,
        "peak_pss_mib": round_mib(peak),
        "min_pss_mib": round_mib(min(totals)),
        "max_pss_mib": round_mib(max(totals)),
        "peak_role_mib": {
            role: round_mib(max(values)) for role, values in sorted(roles.items())
        },
        "median_role_mib": {
            role: round_mib(float(sorted(values)[len(values) // 2]))
            for role, values in sorted(roles.items())
        },
        "median_ui_cpu_percent": (
            round(sorted(ui_cpu)[len(ui_cpu) // 2], 2) if ui_cpu else summary.get("median_ui_cpu_percent")
        ),
        "median_total_cpu_percent": (
            round(sorted(total_cpu)[len(total_cpu) // 2], 2) if total_cpu else summary.get("median_total_cpu_percent")
        ),
    }


def sha256_file(path: Path) -> str:
    digest = hashlib.sha256()
    with open(path, "rb") as handle:
        while True:
            chunk = handle.read(1024 * 1024)
            if not chunk:
                break
            digest.update(chunk)
    return digest.hexdigest()


def sha256_zeros(size: int) -> str:
    digest = hashlib.sha256()
    chunk = b"\0" * (1024 * 1024)
    remaining = size
    while remaining > 0:
        piece = chunk if remaining >= len(chunk) else chunk[:remaining]
        digest.update(piece)
        remaining -= len(piece)
    return digest.hexdigest()


def sha1_zeros(size: int) -> str:
    digest = hashlib.sha1()
    chunk = b"\0" * (1024 * 1024)
    remaining = size
    while remaining > 0:
        piece = chunk if remaining >= len(chunk) else chunk[:remaining]
        digest.update(piece)
        remaining -= len(piece)
    return digest.hexdigest()


def binary_info(path: Path) -> dict[str, Any]:
    if not path.is_file():
        raise Stage5Error(f"binary not found: {path}")
    return {"path": str(path), "size_bytes": path.stat().st_size}


def base_meta(app: Path, host: Optional[Path], label: str, kind: str) -> dict[str, Any]:
    return {
        "schema": 1,
        "kind": kind,
        "label": label,
        "date": utc_now(),
        "platform": sys.platform,
        "machine": platform.machine(),
        "cpu_count": os.cpu_count(),
        "display": f"Xvfb {DISPLAY} 1920x1080x24 + openbox",
        "app_binary": binary_info(app),
        "host_binary": (
            {"path": str(host), "size_bytes": host.stat().st_size}
            if host is not None and host.is_file()
            else None
        ),
        "cli_binary": None,
    }


def scenario_batch(
    args: argparse.Namespace,
    app: Path,
    host: Optional[Path],
) -> dict[str, Any]:
    state = base_meta(app, host, "batch-" + args.add_mode, "stage5-batch")
    state["config"] = {
        "add_mode": args.add_mode,
        "url_count": args.url_count,
        "per_conn_rate": args.rate,
        "samples": args.samples,
        "interval": args.interval,
        "settle_sec": args.settle,
    }
    work = args.work_dir / "batch"
    if work.exists():
        shutil.rmtree(work)
    work.mkdir(parents=True)
    home = work / "home"
    server: Optional[dict[str, Any]] = None
    session: Optional[dict[str, Any]] = None
    problems: list[str] = []
    try:
        ensure_display()
        state["seed"] = seed_home(app, home, work)
        if state["seed"]["clipboard_watch_column"] and state["seed"]["clipboard_watch"] != 0:
            problems.append("clipboard_watch default was not 0 after migration")
        big = args.work_dir / "big.bin"
        small = args.work_dir / "small.bin"
        ensure_file(big, BATCH_BIG_BYTES)
        ensure_file(small, BATCH_SMALL_BYTES)
        server = start_server(work, "batch", big, small, args.rate)
        session = launch_session(app, host, home, work, "batch-app", visible=True)
        time.sleep(args.settle)
        token = read_token(home)
        base_url = f"{server['url']}/big.bin"
        count = args.url_count
        add_started = time.perf_counter()
        if args.add_mode == "pattern":
            pattern = base_url + f"?i=[1-{count}]"
            response = rpc_call(
                session["port"],
                token,
                "add",
                {"urls": [pattern]},
            )
            parsed = response["json"]
            summary = parsed.get("result") if isinstance(parsed, dict) else None
            added = summary.get("added") if isinstance(summary, dict) else None
            duplicates = summary.get("duplicates") if isinstance(summary, dict) else None
            invalid = summary.get("invalid") if isinstance(summary, dict) else None
            request_urls = 1
            request_url = pattern
            request_count = 1
            add_elapsed_ms = response["elapsed_ms"]
            http_status = response["status"]
            raw_chunks: Optional[list[dict[str, Any]]] = None
        else:
            urls = [f"{base_url}?i={index}" for index in range(1, count + 1)]
            # The legacy HTTP /add endpoint caps one request at 50 URLs, so the
            # pre-pattern 200-row batch is sent as consecutive 50-URL requests.
            chunks = [urls[index : index + 50] for index in range(0, len(urls), 50)]
            added = 0
            raw_chunks = []
            for chunk_index, chunk in enumerate(chunks, start=1):
                response = post_json(
                    f"http://127.0.0.1:{session['port']}/add",
                    {"urls": chunk},
                    token,
                    timeout=60.0,
                )
                if response["status"] != 200:
                    raise Stage5Error(
                        f"POST /add (chunk {chunk_index}) failed: HTTP {response['status']} {response['body'][:300]}"
                    )
                parsed = response["json"]
                chunk_added = parsed.get("added") if isinstance(parsed, dict) else None
                if not isinstance(chunk_added, int):
                    raise Stage5Error(
                        f"POST /add (chunk {chunk_index}) returned no numeric added count: {response['body'][:300]}"
                    )
                added += chunk_added
                raw_chunks.append(
                    {
                        "chunk": chunk_index,
                        "urls": len(chunk),
                        "http_status": response["status"],
                        "added": chunk_added,
                        "elapsed_ms": response["elapsed_ms"],
                    }
                )
            duplicates = 0
            invalid = 0
            request_urls = len(urls)
            request_url = f"{base_url}?i=1..{count} (50 URLs per request)"
            request_count = len(chunks)
            add_elapsed_ms = round(sum(chunk["elapsed_ms"] for chunk in raw_chunks), 2)
            http_status = 200
        active_deadline = time.time() + 45.0
        rows: list[dict[str, Any]] = []
        active = 0
        while time.time() < active_deadline:
            rows = read_queue(home)
            counts = queue_counts(rows)
            active = counts.get("downloading", 0)
            if len(rows) == count and active == 3:
                break
            if counts.get("error", 0) or counts.get("failed", 0):
                break
            time.sleep(0.1)
        observed_active_at = round(time.perf_counter() - add_started, 3)
        counts_before = queue_counts(rows)
        if len(rows) != count:
            problems.append(f"queue has {len(rows)} rows after add, expected {count}")
        if active != 3:
            problems.append(f"{active} active downloads right after add, expected 3 ({counts_before})")
        state["batch_add"] = {
            "request_urls": request_urls,
            "request_url": request_url,
            "request_count": request_count,
            "raw_chunks": raw_chunks,
            "http_status": http_status,
            "add_elapsed_ms": add_elapsed_ms,
            "add_wall_ms": round((time.perf_counter() - add_started) * 1000.0, 2),
            "reported_added": added,
            "reported_duplicates": duplicates,
            "reported_invalid": invalid,
            "queue_total": len(rows),
            "time_to_3_active_sec": observed_active_at,
            "queue_statuses": counts_before,
        }
        if added != count:
            problems.append(f"add reported {added} added, expected {count}")
        stats_before = fetch_stats(server)
        time.sleep(1.0)
        active_memory = measure_memory(
            work / "download-memory.json", args.samples, args.interval, cpu=True
        )
        rows_after = read_queue(home)
        counts_after = queue_counts(rows_after)
        stats_after = fetch_stats(server)
        delta = stats_delta(stats_before, stats_after)
        state["download"] = {
            "queue_statuses_after_sample": counts_after,
            "server_stats_before": stats_before,
            "server_stats_after": stats_after,
            "server_stats_delta": delta,
            "memory": active_memory,
        }
        if counts_after.get("downloading", 0) != 3:
            problems.append(
                f"active downloads changed during sample: {counts_after}"
            )
        if delta.get("bytes_sent", 0) <= 0:
            problems.append("bench server sent no bytes during the batch download sample")
        stop_session(session)
        session = None
        # Idle with the 200 rows present: mark every row paused in the scratch
        # database, then relaunch the same home.
        conn = sqlite3.connect(db_path(home))
        try:
            conn.execute(
                "UPDATE queue SET status = 'paused', speed = '', eta = '', speed_bps = 0"
            )
            conn.commit()
        finally:
            conn.close()
        idle_session = launch_session(app, host, home, work, "idle-200-app", visible=True)
        session = idle_session
        time.sleep(args.settle)
        idle_rows = read_queue(home)
        idle_memory = measure_memory(work / "idle-200-memory.json", args.samples, args.interval, cpu=True)
        conn = sqlite3.connect(db_path(home))
        try:
            columns = {row[1] for row in conn.execute("PRAGMA table_info(settings)")}
            clipboard = (
                conn.execute("SELECT clipboard_watch FROM settings WHERE id = 1").fetchone()[0]
                if "clipboard_watch" in columns
                else None
            )
        finally:
            conn.close()
        state["idle_200_paused"] = {
            "settle_sec": args.settle,
            "queue_statuses": queue_counts(idle_rows),
            "queue_total": len(idle_rows),
            "clipboard_watch": clipboard,
            "memory": idle_memory,
        }
        if len(idle_rows) != count or queue_counts(idle_rows).get("paused") != count:
            problems.append(f"idle home did not keep {count} paused rows: {queue_counts(idle_rows)}")
        stop_session(session)
        session = None
        stop_server(server)
        server = None
        # Empty-queue idle check with clipboard watching disabled.
        clipboard_home = work / "clipboard-home"
        clipboard_seed = seed_home(app, clipboard_home, work)
        clipboard_server = None
        clipboard_session = launch_session(
            app, host, clipboard_home, work, "clipboard-idle-app", visible=True
        )
        session = clipboard_session
        time.sleep(args.settle)
        clipboard_memory = measure_memory(
            work / "clipboard-idle-memory.json", args.samples, args.interval, cpu=True
        )
        state["clipboard_disabled_idle"] = {
            "clipboard_watch": clipboard_seed["clipboard_watch"],
            "clipboard_watch_column": clipboard_seed["clipboard_watch_column"],
            "settle_sec": args.settle,
            "queue_total": len(read_queue(clipboard_home)),
            "memory": clipboard_memory,
        }
        if clipboard_seed["clipboard_watch"] not in (0, None):
            problems.append(f"clipboard_watch is {clipboard_seed['clipboard_watch']}, expected 0")
        stop_session(session)
        session = None
        stop_server(clipboard_server)
    finally:
        stop_server(server)
        stop_session(session) if session is not None else None
    state["passed"] = not problems
    state["problems"] = problems
    return state


def scenario_checksum(
    args: argparse.Namespace,
    app: Path,
    host: Optional[Path],
) -> dict[str, Any]:
    algorithms = [part.strip().lower() for part in args.checksum_algos.split(",") if part.strip()]
    for algo in algorithms:
        if algo not in ("none", "sha256", "sha1"):
            raise Stage5Error(f"unsupported checksum algorithm {algo!r}")
    state = base_meta(app, host, "checksum-" + "-".join(algorithms), "stage5-checksum")
    state["config"] = {
        "algorithms": algorithms,
        "bytes": CHECKSUM_BYTES,
        "per_conn_rate": args.rate,
        "samples_interval": args.interval,
        "add_transport": args.checksum_transport,
    }
    state["binary_size_bytes"] = app.stat().st_size
    work = args.work_dir / "checksum"
    if work.exists():
        shutil.rmtree(work)
    work.mkdir(parents=True)
    big = work / "checksum-256.bin"
    small = work / "small.bin"
    ensure_file(big, CHECKSUM_BYTES)
    ensure_file(small, BATCH_SMALL_BYTES)
    digests = {
        "sha256": sha256_zeros(CHECKSUM_BYTES),
        "sha1": sha1_zeros(CHECKSUM_BYTES),
    }
    state["source_sha256"] = digests["sha256"]
    state["source_sha1"] = digests["sha1"]
    state["source_file_bytes"] = big.stat().st_size
    problems: list[str] = []
    runs: dict[str, Any] = {}
    try:
        ensure_display()
        for algo in algorithms:
            label = f"checksum-{algo}"
            run_dir = work / label
            run_dir.mkdir(parents=True, exist_ok=True)
            home = run_dir / "home"
            server: Optional[dict[str, Any]] = None
            session: Optional[dict[str, Any]] = None
            try:
                seed = seed_home(app, home, run_dir)
                server = start_server(run_dir, label, big, small, args.rate)
                session = launch_session(app, host, home, run_dir, f"{label}-app", visible=True)
                time.sleep(2.0)
                token = read_token(home)
                expected = digests.get(algo) if algo in ("sha256", "sha1") else None
                options: dict[str, Any] = {}
                if expected is not None:
                    options = {"expectedChecksum": expected, "checksumAlgorithm": algo}
                url = f"{server['url']}/big.bin?i={algo}"
                interval = args.interval
                expected_secs = CHECKSUM_BYTES / max(1.0, float(args.rate) * 12.0)
                samples = int(math.ceil((expected_secs * 1.6 + 6.0) / interval))
                memory_out = run_dir / "memory.json"
                sampler_argv = [
                    sys.executable,
                    str(MEASURE),
                    "--app",
                    "zylra",
                    "--samples",
                    str(samples),
                    "--interval",
                    str(interval),
                    "--cpu",
                    "--json",
                    str(memory_out),
                ]
                sampler = subprocess.Popen(
                    sampler_argv,
                    cwd=REPO,
                    stdout=subprocess.PIPE,
                    stderr=subprocess.PIPE,
                    text=True,
                )
                time.sleep(0.35)
                stats_before = fetch_stats(server)
                add_started = time.perf_counter()
                if args.checksum_transport == "http":
                    if options:
                        raise Stage5Error(
                            "checksum options require the /rpc transport; --checksum-transport http is only for the pre-checksum baseline"
                        )
                    response = post_json(
                        f"http://127.0.0.1:{session['port']}/add",
                        {"urls": [url]},
                        token,
                        timeout=60.0,
                    )
                    if response["status"] != 200:
                        raise Stage5Error(
                            f"POST /add failed: HTTP {response['status']} {response['body'][:300]}"
                        )
                    add_result = {
                        "added": response["json"].get("added")
                        if isinstance(response["json"], dict)
                        else None
                    }
                    response_json: Any = {"added": add_result["added"]}
                else:
                    response = rpc_call(
                        session["port"],
                        token,
                        "add",
                        {"urls": [url], "options": options} if options else {"urls": [url]},
                    )
                    add_result = (
                        response["json"].get("result")
                        if isinstance(response["json"], dict)
                        else None
                    )
                    response_json = response["json"]
                completion_deadline = time.time() + max(90.0, expected_secs * 6.0 + 30.0)
                row: Optional[dict[str, Any]] = None
                done_wall = ""
                time_to_downloading: Optional[float] = None
                while time.time() < completion_deadline:
                    rows = read_queue(home)
                    if rows:
                        row = rows[0]
                        if time_to_downloading is None and row.get("status") == "downloading":
                            time_to_downloading = round(time.perf_counter() - add_started, 3)
                        if row.get("status") in ("completed", "error", "failed", "canceled"):
                            done_wall = utc_now()
                            break
                    time.sleep(0.05)
                elapsed_sec = round(time.perf_counter() - add_started, 3)
                if row is None:
                    raise Stage5Error("download row was never created")
                if row.get("status") != "completed" and row.get("status") != "error":
                    pass
                stats_after = fetch_stats(server)
                delta = stats_delta(stats_before, stats_after)
                try:
                    sampler_out, sampler_err = sampler.communicate(timeout=max(15.0, samples * interval + 20.0))
                except subprocess.TimeoutExpired:
                    sampler.kill()
                    sampler_out, sampler_err = sampler.communicate()
                if sampler.returncode != 0:
                    raise Stage5Error(
                        f"measure-memory failed (exit {sampler.returncode}): {sampler_err[-400:]}"
                    )
                memory_report = json.loads(memory_out.read_text(encoding="utf-8"))
                memory_summary = summarize_memory(memory_report, memory_out, deadline_wall=done_wall or None)
                file_path = str(row.get("file_path") or "")
                output_sha256 = None
                output_bytes = None
                if file_path and Path(file_path).is_file():
                    output_bytes = Path(file_path).stat().st_size
                    output_sha256 = sha256_file(Path(file_path))
                run_state: dict[str, Any] = {
                    "algorithm": algo,
                    "option_payload": {"expectedChecksum": expected, "checksumAlgorithm": algo}
                    if expected is not None
                    else {},
                    "seed": seed,
                    "http_add": {
                        "transport": args.checksum_transport,
                        "status": response["status"],
                        "elapsed_ms": response["elapsed_ms"],
                        "result": add_result,
                        "response": response_json,
                    },
                    "queue_row": {
                        key: row.get(key)
                        for key in (
                            "id",
                            "status",
                            "error",
                            "expected_sha256",
                            "verified_sha256",
                            "file_path",
                            "downloaded_bytes",
                            "total_bytes",
                            "connections",
                            "updated_at",
                        )
                    },
                    "elapsed_sec": elapsed_sec,
                    "time_to_downloading_sec": time_to_downloading,
                    "server_stats_delta": delta,
                    "file": {
                        "exists": bool(file_path and Path(file_path).is_file()),
                        "bytes": output_bytes,
                        "sha256": output_sha256,
                        "sha256_matches_source": output_sha256 == digests["sha256"],
                    },
                    "memory": memory_summary,
                }
                runs[algo] = run_state
                if row.get("status") != "completed":
                    problems.append(f"{algo}: download status {row.get('status')} ({row.get('error')})")
                if delta.get("bytes_sent", 0) < CHECKSUM_BYTES:
                    problems.append(
                        f"{algo}: server sent {delta.get('bytes_sent', 0)} bytes, expected >= {CHECKSUM_BYTES}"
                    )
                if output_bytes != CHECKSUM_BYTES:
                    problems.append(f"{algo}: output size {output_bytes}, expected {CHECKSUM_BYTES}")
                if output_sha256 != digests["sha256"]:
                    problems.append(f"{algo}: output content hash mismatch")
                if expected is not None and row.get("verified_sha256") != expected:
                    problems.append(
                        f"{algo}: verified_sha256={row.get('verified_sha256')!r}, expected {expected}"
                    )
                if expected is not None and row.get("expected_sha256") != expected:
                    problems.append(
                        f"{algo}: expected_sha256={row.get('expected_sha256')!r}, expected {expected}"
                    )
                if expected is None and str(row.get("verified_sha256") or "") != "":
                    problems.append(f"none: unexpected verified_sha256={row.get('verified_sha256')!r}")
            finally:
                stop_session(session) if session is not None else None
                stop_server(server)
    finally:
        pass
    state["runs"] = runs
    state["passed"] = not problems
    state["problems"] = problems
    return state


def parse_time_v(path: Path) -> dict[str, Any]:
    text = path.read_text(encoding="utf-8", errors="replace")
    rss_kb = None
    elapsed = None
    for line in text.splitlines():
        stripped = line.strip()
        if stripped.startswith("Maximum resident set size (kbytes):"):
            try:
                rss_kb = int(stripped.split(":", 1)[1].strip())
            except ValueError:
                pass
        elif stripped.startswith("Elapsed (wall clock) time"):
            elapsed = stripped.split("):", 1)[-1].strip()
    return {"maximum_resident_set_kb": rss_kb, "elapsed_wall_clock": elapsed, "raw": str(path)}


def run_cli_command(
    cli: Path,
    home: Path,
    work: Path,
    label: str,
    argv: list[str],
) -> dict[str, Any]:
    time_path = work / f"{label}.time.txt"
    out_path = work / f"{label}.stdout.txt"
    err_path = work / f"{label}.stderr.txt"
    started = time.perf_counter()
    result = subprocess.run(
        ["/usr/bin/time", "-v", "-o", str(time_path), str(cli), *argv],
        env=p1.env_for(home),
        capture_output=True,
        text=True,
        timeout=30.0,
    )
    elapsed = round(time.perf_counter() - started, 4)
    out_path.write_text(result.stdout, encoding="utf-8")
    err_path.write_text(result.stderr, encoding="utf-8")
    parsed = None
    try:
        parsed = json.loads(result.stdout) if result.stdout.strip() else None
    except ValueError:
        parsed = None
    return {
        "argv": [str(cli), *argv],
        "exit_code": result.returncode,
        "runner_elapsed_sec": elapsed,
        "stdout": result.stdout.strip()[:2000],
        "stderr": result.stderr.strip()[:1000],
        "parsed_json": parsed,
        "time": parse_time_v(time_path),
    }


def scenario_cli(
    args: argparse.Namespace,
    app: Path,
    host: Optional[Path],
) -> dict[str, Any]:
    cli: Optional[Path] = args.cli_bin
    state = base_meta(app, host, "cli", "stage5-cli")
    state["config"] = {
        "samples": args.samples,
        "interval": args.interval,
        "settle_sec": args.settle,
        "cli_requested": str(cli) if cli is not None else None,
    }
    work = args.work_dir / "cli"
    if work.exists():
        shutil.rmtree(work)
    work.mkdir(parents=True)
    home = work / "home"
    session: Optional[dict[str, Any]] = None
    problems: list[str] = []
    try:
        ensure_display()
        state["seed"] = seed_home(app, home, work)
        session = launch_session(app, host, home, work, "cli-app", visible=True)
        time.sleep(args.settle)
        app_memory = measure_memory(work / "app-idle-memory.json", args.samples, args.interval, cpu=True)
        state["app_idle"] = {
            "note": "sampled with no CLI process running; app process tree PSS",
            "settle_sec": args.settle,
            "memory": app_memory,
        }
        if cli is not None and cli.is_file() and os.access(cli, os.X_OK):
            state["cli_binary"] = binary_info(cli)
            version = run_cli_command(cli, home, work, "version", ["--version"])
            app_data = app_data_dir(home)
            list_result = run_cli_command(
                cli,
                home,
                work,
                "list",
                ["--json", "list", "--app-data", str(app_data)],
            )
            state["cli_process"] = {
                "metric": "maximum RSS (kbytes) from /usr/bin/time -v for a short-lived CLI process; not PSS and never combined with app PSS",
                "version": version,
                "list": list_result,
            }
            if version["exit_code"] != 0:
                problems.append(f"zylra-cli --version exited {version['exit_code']}")
            if list_result["exit_code"] != 0:
                problems.append(f"zylra-cli list exited {list_result['exit_code']}: {list_result['stderr'][:200]}")
            parsed = list_result.get("parsed_json")
            if not isinstance(parsed, dict):
                problems.append("zylra-cli list --json did not return a JSON object")
            elif parsed.get("ok") is False:
                problems.append(f"zylra-cli list returned ok=false: {parsed.get('error')}")
            if version["time"]["maximum_resident_set_kb"] is None:
                problems.append("could not read CLI maximum RSS from /usr/bin/time -v")
        else:
            state["cli_binary"] = None
            state["cli_process"] = {
                "present": False,
                "note": "no CLI binary provided or file missing (pre-CLI state)",
            }
            if cli is not None:
                problems.append(f"cli binary not found or not executable: {cli}")
        stop_session(session)
        session = None
    finally:
        if session is not None:
            stop_session(session)
    state["passed"] = not problems
    state["problems"] = problems
    return state


def main(argv: Optional[list[str]] = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--scenario", required=True, choices=["batch", "checksum", "cli"])
    parser.add_argument("--app-bin", type=Path, default=DEFAULT_APP)
    parser.add_argument("--host-bin", type=Path, default=None)
    parser.add_argument("--cli-bin", type=Path, default=None)
    parser.add_argument("--no-cli", action="store_true", help="measure a pre-CLI tree: no CLI binary expected")
    parser.add_argument("--work-dir", type=Path, default=DEFAULT_WORK)
    parser.add_argument("--json", dest="json_out", type=Path, required=True)
    parser.add_argument("--label", default="")
    parser.add_argument("--rate", type=int, default=100000)
    parser.add_argument("--samples", type=int, default=20)
    parser.add_argument("--interval", type=float, default=0.5)
    parser.add_argument("--settle", type=float, default=8.0)
    parser.add_argument("--add-mode", choices=["raw", "pattern"], default="pattern")
    parser.add_argument("--checksum-transport", choices=["rpc", "http"], default="rpc")
    parser.add_argument("--url-count", type=int, default=200)
    parser.add_argument("--checksum-algos", default="none")
    args = parser.parse_args(argv)

    if args.label:
        pass

    host = args.host_bin
    if host is None:
        host = default_host_bin()
    if not args.app_bin.is_file():
        parser.error(f"app binary not found: {args.app_bin}")
    args.work_dir.mkdir(parents=True, exist_ok=True)
    args.json_out.parent.mkdir(parents=True, exist_ok=True)
    if args.scenario == "cli":
        if args.no_cli:
            args.cli_bin = None
        elif args.cli_bin is None:
            args.cli_bin = DEFAULT_CLI
    try:
        if args.scenario == "batch":
            state = scenario_batch(args, args.app_bin, host)
        elif args.scenario == "checksum":
            state = scenario_checksum(args, args.app_bin, host)
        else:
            state = scenario_cli(args, args.app_bin, host)
    except Exception as exc:  # keep real failure in the JSON, never fake numbers
        state = {
            "schema": 1,
            "kind": f"stage5-{args.scenario}",
            "label": args.label,
            "date": utc_now(),
            "scenario": args.scenario,
            "app_binary": str(args.app_bin),
            "passed": False,
            "error": f"{type(exc).__name__}: {exc}",
        }
        args.json_out.write_text(json.dumps(state, indent=1) + "\n", encoding="utf-8")
        print(f"FAILED: {state['error']}", file=sys.stderr)
        return 1
    args.json_out.write_text(json.dumps(state, indent=1) + "\n", encoding="utf-8")
    print(f"{state['kind']} passed={state['passed']} -> {args.json_out}")
    if state.get("problems"):
        for problem in state["problems"]:
            print(f"  problem: {problem}", file=sys.stderr)
    return 0 if state["passed"] else 1


if __name__ == "__main__":
    raise SystemExit(main())
