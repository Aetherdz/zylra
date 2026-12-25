#!/usr/bin/env python3
"""Real-binary probe for the Linux "Memory saving mode" (WebKit DMA-BUF) switch.

Launches a release Zylra binary on Xvfb, sets `settings.memory_saving_mode` in
the scratch profile's database, then reads the environment of the actual
`WebKitWebProcess` to check whether Zylra set `WEBKIT_DISABLE_DMABUF_RENDERER`
or left the decision to WebKitGTK.

Six cases:
  1. default (setting on, no env) -> WEBKIT_DISABLE_DMABUF_RENDERER=1
  2. setting off, no env -> variable absent
  3. setting on + ZYLRA_ENABLE_DMABUF_RENDERER=1 -> variable absent
  4. setting off + ZYLRA_ENABLE_DMABUF_RENDERER=1 -> variable absent
  5. setting on + WEBKIT_DISABLE_DMABUF_RENDERER=0 -> explicit value kept ("0")
  6. setting on + WEBKIT_FORCE_DMABUF_RENDERER=1 -> variable absent, force kept

The environment is inherited from `bench/phase1_progress.py` with all
`WEBKIT_*` and `ZYLRA_ENABLE_DMABUF_RENDERER` variables removed, so only the
case's explicit overrides and Zylra's own startup logic act on the renderer.
Requires the same Xvfb/openbox tools as `bench/stage3_memory.py`.
"""
from __future__ import annotations

import argparse
import hashlib
import json
import os
import shutil
import signal
import sqlite3
import subprocess
import sys
import tempfile
import time
import urllib.request
from datetime import datetime, timezone
from pathlib import Path
from typing import Any

REPO = Path(__file__).resolve().parents[1]
DISPLAY = ":99"
BRIDGE = "http://127.0.0.1:47654"
DEFAULT_BIN = REPO / "src-tauri" / "target" / "release" / "zylra"
DEFAULT_WORK = Path(
    os.environ.get(
        "ZYLRA_DMABUF_WORK",
        str(Path(tempfile.gettempdir()) / "zylra-dmabuf-probe"),
    )
)
DEFAULT_JSON = REPO / "docs" / "perf" / "dmabuf-setting-probe.json"

sys.path.insert(0, str(Path(__file__).resolve().parent))
import phase1_progress as p1  # noqa: E402

CASES = [
    {
        "id": "default_on",
        "setting": 1,
        "extra": {},
        "expect": {"WEBKIT_DISABLE_DMABUF_RENDERER": "1"},
    },
    {
        "id": "setting_off",
        "setting": 0,
        "extra": {},
        "expect": {"WEBKIT_DISABLE_DMABUF_RENDERER": None},
    },
    {
        "id": "zylra_opt_in",
        "setting": 1,
        "extra": {"ZYLRA_ENABLE_DMABUF_RENDERER": "1"},
        "expect": {"WEBKIT_DISABLE_DMABUF_RENDERER": None},
    },
    {
        "id": "setting_off_opt_in",
        "setting": 0,
        "extra": {"ZYLRA_ENABLE_DMABUF_RENDERER": "1"},
        "expect": {"WEBKIT_DISABLE_DMABUF_RENDERER": None},
    },
    {
        "id": "explicit_webkit_zero",
        "setting": 1,
        "extra": {"WEBKIT_DISABLE_DMABUF_RENDERER": "0"},
        "expect": {"WEBKIT_DISABLE_DMABUF_RENDERER": "0"},
    },
    {
        "id": "explicit_webkit_other",
        "setting": 1,
        "extra": {"WEBKIT_FORCE_DMABUF_RENDERER": "1"},
        "expect": {
            "WEBKIT_DISABLE_DMABUF_RENDERER": None,
            "WEBKIT_FORCE_DMABUF_RENDERER": "1",
        },
    },
]


def env_for(home: Path, extra: dict[str, str]) -> dict[str, str]:
    env = p1.env_for(home)
    for key in list(env):
        if key.startswith("WEBKIT_") or key == "ZYLRA_ENABLE_DMABUF_RENDERER":
            env.pop(key, None)
    env.update(extra)
    return env


def bridge_up() -> bool:
    try:
        with urllib.request.urlopen(f"{BRIDGE}/health", timeout=0.5) as response:
            return response.status == 200
    except Exception:
        return False


def wait_bridge_down(timeout: float = 6.0) -> None:
    deadline = time.time() + timeout
    while time.time() < deadline:
        if not bridge_up():
            return
        time.sleep(0.1)


def wait_bridge_up(proc: subprocess.Popen, timeout: float = 20.0) -> None:
    deadline = time.time() + timeout
    while time.time() < deadline:
        if proc.poll() is not None:
            raise RuntimeError(f"app exited early with {proc.returncode}")
        if bridge_up():
            return
        time.sleep(0.15)
    raise RuntimeError("app bridge did not become ready")


def read_proc_env(pid: int) -> dict[str, str]:
    raw = Path(f"/proc/{pid}/environ").read_bytes().split(b"\0")
    env: dict[str, str] = {}
    for item in raw:
        if b"=" in item:
            key, value = item.split(b"=", 1)
            env[key.decode("utf-8", "replace")] = value.decode("utf-8", "replace")
    return env


def processes_for_home(home: Path) -> list[tuple[int, str, dict[str, str]]]:
    found: list[tuple[int, str, dict[str, str]]] = []
    prefix = f"HOME={home}".encode()
    for entry in Path("/proc").iterdir():
        if not entry.name.isdigit():
            continue
        try:
            raw = (entry / "environ").read_bytes()
            if prefix not in raw.split(b"\0"):
                continue
            cmdline = (
                (entry / "cmdline")
                .read_bytes()
                .replace(b"\0", b" ")
                .decode("utf-8", "replace")
                .strip()
            )
            env = read_proc_env(int(entry.name))
            found.append((int(entry.name), cmdline, env))
        except (OSError, PermissionError, ValueError):
            continue
    return found


def kill_home(home: Path, proc: subprocess.Popen | None = None) -> None:
    if proc is not None:
        try:
            os.killpg(os.getpgid(proc.pid), signal.SIGKILL)
        except OSError:
            pass
        try:
            proc.wait(timeout=3)
        except Exception:
            pass
    for pid, _, _ in processes_for_home(home):
        try:
            os.kill(pid, signal.SIGKILL)
        except OSError:
            pass
    wait_bridge_down()


def wait_for_renderer(
    home: Path, proc: subprocess.Popen, timeout: float = 20.0
) -> tuple[int, str, dict[str, str]]:
    deadline = time.time() + timeout
    while time.time() < deadline:
        if proc.poll() is not None:
            raise RuntimeError(f"app exited early with {proc.returncode}")
        matches = [
            (pid, cmdline, env)
            for pid, cmdline, env in processes_for_home(home)
            if "WebKitWebProcess" in cmdline
        ]
        if matches:
            return matches[0]
        time.sleep(0.2)
    raise RuntimeError("no WebKitWebProcess appeared for the visible window")


def run_case(case: dict[str, Any], work_dir: Path) -> dict[str, Any]:
    case_id = case["id"]
    home = work_dir / "homes" / case_id
    if home.exists():
        shutil.rmtree(home)
    home.mkdir(parents=True)
    (home / "Downloads").mkdir(parents=True, exist_ok=True)
    logs = work_dir / "logs"
    logs.mkdir(parents=True, exist_ok=True)
    env = env_for(home, {})
    wait_bridge_down()

    # Seed the database with a hidden launch, then set memory_saving_mode.
    seed_log = open(logs / f"{case_id}.seed.log", "wb")
    seed = subprocess.Popen(
        [str(APP), "--hidden"],
        env=env,
        stdout=seed_log,
        stderr=seed_log,
        start_new_session=True,
    )
    try:
        wait_bridge_up(seed)
        db_path = home / ".local" / "share" / "app.zylra.desktop" / "zylra.db"
        deadline = time.time() + 10.0
        while time.time() < deadline and not db_path.is_file():
            time.sleep(0.1)
        if not db_path.is_file():
            raise RuntimeError(f"database was not created at {db_path}")
    finally:
        kill_home(home, seed)
        seed_log.close()

    conn = sqlite3.connect(db_path)
    try:
        conn.execute(
            "UPDATE settings SET memory_saving_mode = ? WHERE id = 1",
            (case["setting"],),
        )
        conn.commit()
        row = conn.execute(
            "SELECT memory_saving_mode FROM settings WHERE id = 1"
        ).fetchone()
    finally:
        conn.close()
    if row is None or int(row[0]) != int(case["setting"]):
        raise RuntimeError(f"could not set memory_saving_mode in {db_path}: {row}")

    # Visible launch so a real WebKitWebProcess exists.
    run_env = env_for(home, case["extra"])
    app_log = open(logs / f"{case_id}.app.log", "wb")
    app = subprocess.Popen(
        [str(APP)],
        env=run_env,
        stdout=app_log,
        stderr=app_log,
        start_new_session=True,
    )
    try:
        wait_bridge_up(app)
        pid, cmdline, child_env = wait_for_renderer(home, app)
    finally:
        kill_home(home, app)
        app_log.close()

    actual = {
        key: child_env.get(key)
        for key in sorted(
            set(case["expect"])
            | {"WEBKIT_DISABLE_DMABUF_RENDERER", "WEBKIT_FORCE_DMABUF_RENDERER"}
        )
    }
    mismatches = {
        key: {"expected": expected, "actual": actual.get(key)}
        for key, expected in case["expect"].items()
        if actual.get(key) != expected
    }
    return {
        "id": case_id,
        "setting": case["setting"],
        "extra_env": case["extra"],
        "expected": case["expect"],
        "actual": actual,
        "webkit_pid": pid,
        "webkit_cmdline": cmdline,
        "passed": not mismatches,
        "mismatches": mismatches,
    }


def sha256_file(path: Path) -> str:
    digest = hashlib.sha256()
    with path.open("rb") as handle:
        for chunk in iter(lambda: handle.read(1024 * 1024), b""):
            digest.update(chunk)
    return digest.hexdigest()


def parse_args() -> argparse.Namespace:
    parser = argparse.ArgumentParser(
        description=(
            "Probe the WebKitWebProcess environment produced by Zylra's "
            "Linux Memory saving mode setting."
        )
    )
    parser.add_argument("--app-bin", type=Path, default=DEFAULT_BIN)
    parser.add_argument("--work-dir", type=Path, default=DEFAULT_WORK)
    parser.add_argument("--json", type=Path, default=DEFAULT_JSON)
    parser.add_argument(
        "--keep",
        action="store_true",
        help="Keep the scratch profiles and app logs under --work-dir.",
    )
    return parser.parse_args()


def main() -> int:
    global APP
    args = parse_args()
    APP = args.app_bin.expanduser().resolve()
    work = args.work_dir.expanduser().resolve()
    out = args.json.expanduser().resolve()
    if not APP.is_file() or not os.access(APP, os.X_OK):
        print(f"release binary missing: {APP}", file=sys.stderr)
        return 2
    p1.ensure_display()
    work.mkdir(parents=True, exist_ok=True)
    started = datetime.now(timezone.utc)
    results = []
    for case in CASES:
        try:
            result = run_case(case, work)
        except Exception as exc:
            result = {
                "id": case["id"],
                "setting": case["setting"],
                "extra_env": case["extra"],
                "expected": case["expect"],
                "passed": False,
                "error": f"{type(exc).__name__}: {exc}",
            }
        results.append(result)
        print(
            f"{result['id']}: {'PASS' if result['passed'] else 'FAIL'} "
            f"{json.dumps(result.get('actual', {}), ensure_ascii=False)}"
        )
        if result.get("error"):
            print("  error:", result["error"])
    finished = datetime.now(timezone.utc)
    report = {
        "started_at": started.isoformat(),
        "finished_at": finished.isoformat(),
        "app_bin": str(APP),
        "app_size_bytes": APP.stat().st_size,
        "app_sha256": sha256_file(APP),
        "cases": results,
        "summary": {
            "total": len(results),
            "passed": sum(1 for item in results if item["passed"]),
            "failed": sum(1 for item in results if not item["passed"]),
            "all_passed": all(item["passed"] for item in results),
        },
    }
    out.parent.mkdir(parents=True, exist_ok=True)
    out.write_text(json.dumps(report, indent=2, ensure_ascii=False) + "\n")
    print(
        f"summary: {report['summary']['passed']}/{report['summary']['total']} passed "
        f"-> {out}"
    )
    if not args.keep:
        shutil.rmtree(work, ignore_errors=True)
    return 0 if report["summary"]["all_passed"] else 1


if __name__ == "__main__":
    sys.exit(main())
