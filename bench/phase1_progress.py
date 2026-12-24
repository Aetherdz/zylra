#!/usr/bin/env python3
"""Phase 1 progress-channel acceptance harness (dev build + dev probe).

Measures the three runtime acceptance criteria against the real app on
Xvfb, using the dev-only counters that `src/api.ts` mirrors into localStorage:

1. Idle 60 s with no downloads: zero extra `call()` IPC invocations.
2. Three active IDM downloads for 20 s: at most two `progress-batch` events
   per second app-wide, with at least ~500 ms between batches.
3. Minimise the window while the downloads are active: zero `progress-batch`
   events while minimised, then one full snapshot (3 items) on restore.

The final-DB-values criterion (pause / complete / error) is covered by the
Rust unit test `progress::tests::final_writes_leave_correct_db_values_on_pause_complete_and_error`.

Requires: Xvfb, openbox, xdotool, a Vite dev server on localhost:1420 and a
debug build of the app (`cargo build --manifest-path src-tauri/Cargo.toml`,
which loads the dev URL). Override the binary with `ZYLRA_BIN`.
"""
import argparse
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
from pathlib import Path

REPO = Path(__file__).resolve().parents[1]
BIN = Path(os.environ.get("ZYLRA_BIN", str(REPO / "src-tauri/target/debug/zylra")))
WORK = Path(os.environ.get("ZYLRA_PHASE1_WORK", str(Path(tempfile.gettempdir()) / "zylra-phase1")))
RESULT = Path(os.environ.get("ZYLRA_PHASE1_JSON", str(REPO / "docs/perf/phase1-progress.json")))
DISPLAY = ":99"
BENCH_PORT = 19090
BRIDGE = "http://127.0.0.1:47654"
VITE = "http://127.0.0.1:1420/"


def env_for(home: Path) -> dict:
    env = dict(os.environ)
    env.update(
        {
            "HOME": str(home),
            "XDG_CONFIG_HOME": str(home / ".config"),
            "XDG_DATA_HOME": str(home / ".local" / "share"),
            "XDG_CACHE_HOME": str(home / ".cache"),
            "DISPLAY": DISPLAY,
            "WEBKIT_DISABLE_DMABUF_RENDERER": "1",
            "NO_AT_BRIDGE": "1",
        }
    )
    return env


def kill_tree(proc: subprocess.Popen) -> None:
    try:
        os.killpg(os.getpgid(proc.pid), signal.SIGKILL)
    except Exception:
        try:
            proc.kill()
        except Exception:
            pass
    try:
        proc.wait(timeout=5)
    except Exception:
        pass


def ensure_display() -> None:
    if subprocess.run(["pgrep", "-f", f"Xvfb {DISPLAY}"], capture_output=True).returncode != 0:
        subprocess.Popen(
            ["Xvfb", DISPLAY, "-screen", "0", "1920x1080x24", "-nolisten", "tcp"],
            stdout=subprocess.DEVNULL,
            stderr=subprocess.DEVNULL,
            start_new_session=True,
        )
        time.sleep(1.5)
    if subprocess.run(["pgrep", "-x", "openbox"], capture_output=True).returncode != 0:
        subprocess.Popen(
            ["openbox"],
            env=dict(os.environ, DISPLAY=DISPLAY),
            stdout=subprocess.DEVNULL,
            stderr=subprocess.DEVNULL,
            start_new_session=True,
        )
        time.sleep(1.0)


def wait_http(url: str, timeout: float = 20.0) -> None:
    deadline = time.time() + timeout
    while time.time() < deadline:
        try:
            with urllib.request.urlopen(url, timeout=1) as response:
                if response.status == 200:
                    return
        except Exception:
            pass
        time.sleep(0.2)
    raise RuntimeError(f"{url} did not answer")


def ensure_vite(processes: list) -> None:
    try:
        wait_http(VITE, timeout=1.0)
        return
    except RuntimeError:
        pass
    log = open(WORK / "vite.log", "wb")
    proc = subprocess.Popen(
        ["npm", "run", "dev", "--", "--host", "127.0.0.1", "--port", "1420"],
        cwd=REPO,
        stdout=log,
        stderr=log,
        start_new_session=True,
    )
    processes.append(proc)
    wait_http(VITE, timeout=30.0)


def start_bench_server(processes: list) -> None:
    big = WORK / "big.bin"
    small = WORK / "small.bin"
    if not big.exists() or big.stat().st_size < 300 * 1024 * 1024:
        with open(big, "wb") as handle:
            handle.truncate(300 * 1024 * 1024)
    if not small.exists() or small.stat().st_size < 10 * 1024 * 1024:
        with open(small, "wb") as handle:
            handle.truncate(10 * 1024 * 1024)
    log = open(WORK / "server.log", "wb")
    proc = subprocess.Popen(
        [
            sys.executable,
            str(REPO / "bench" / "server.py"),
            "--port",
            str(BENCH_PORT),
            "--big",
            str(big),
            "--small",
            str(small),
            "--per-conn-rate",
            "100000",
        ],
        stdout=log,
        stderr=log,
        start_new_session=True,
    )
    processes.append(proc)
    wait_http(f"http://127.0.0.1:{BENCH_PORT}/big.bin", timeout=15.0)


def db_path(home: Path) -> Path:
    return home / ".local" / "share" / "app.zylra.desktop" / "zylra.db"


def probe_path(home: Path) -> Path:
    return (
        home
        / ".local"
        / "share"
        / "app.zylra.desktop"
        / "localstorage"
        / "http_localhost_1420.localstorage"
    )


def seed_home(home: Path) -> None:
    if home.exists():
        shutil.rmtree(home)
    (home / "Downloads").mkdir(parents=True)
    env = env_for(home)
    log = open(WORK / (home.name + ".seed.log"), "wb")
    proc = subprocess.Popen(
        [str(BIN), "--hidden"], env=env, stdout=log, stderr=log, start_new_session=True
    )
    try:
        deadline = time.time() + 20
        while time.time() < deadline and not db_path(home).exists():
            time.sleep(0.2)
        wait_http(f"{BRIDGE}/health")
    finally:
        kill_tree(proc)
        log.close()
    time.sleep(0.5)
    try:
        (home / ".local" / "share" / "app.zylra.desktop" / "zylra-ipc.sock").unlink()
    except FileNotFoundError:
        pass
    conn = sqlite3.connect(db_path(home))
    updates = {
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
    }
    for key, value in updates.items():
        conn.execute(f"UPDATE settings SET {key} = ? WHERE id = 1", (value,))
    conn.commit()
    conn.close()


def read_probe(home: Path) -> dict:
    path = probe_path(home)
    if not path.exists():
        return {}
    conn = sqlite3.connect(f"file:{path}?mode=ro", uri=True)
    try:
        rows = conn.execute("SELECT key, value FROM ItemTable").fetchall()
    except sqlite3.OperationalError:
        # The WebView creates the localStorage schema shortly after startup;
        # before that the file can exist with no ItemTable yet.
        return {}
    finally:
        conn.close()
    values = {}
    for key, value in rows:
        try:
            text = value.decode("utf-16-le")
        except Exception:
            text = value.decode("utf-8", errors="replace")
        if not key.startswith("zylra.dev."):
            continue
        if key == "zylra.dev.progressTimes":
            try:
                values[key] = [int(item) for item in json.loads(text)]
            except Exception:
                values[key] = []
            continue
        try:
            values[key] = int(text)
        except ValueError:
            values[key] = text
    return values


def trace_batches(home: Path, start_ms: int, end_ms: int) -> list:
    path = WORK / (home.name + ".log")
    times = []
    for line in path.read_text(errors="replace").splitlines():
        if not line.startswith("zylra-progress-batch "):
            continue
        parts = line.split()
        if len(parts) < 3:
            continue
        at = int(parts[1])
        if start_ms <= at <= end_ms:
            times.append(at)
    return times


def max_in_any_second(times: list) -> int:
    times = sorted(times)
    best = 0
    start = 0
    for end, at in enumerate(times):
        while at - times[start] >= 1000:
            start += 1
        best = max(best, end - start + 1)
    return best


def launch(home: Path, processes: list) -> subprocess.Popen:
    env = env_for(home)
    env["ZYLRA_PROGRESS_TRACE"] = "1"
    log = open(WORK / (home.name + ".log"), "wb")
    proc = subprocess.Popen(
        [str(BIN)], env=env, stdout=log, stderr=log, start_new_session=True
    )
    processes.append(proc)
    wait_http(f"{BRIDGE}/health")
    deadline = time.time() + 30
    while time.time() < deadline:
        if read_probe(home).get("zylra.dev.ipcCalls", 0) > 0:
            return proc
        time.sleep(0.2)
    raise RuntimeError("dev probe never appeared; is the Vite dev server running?")


def add_urls(home: Path, count: int) -> None:
    token = (home / ".local" / "share" / "app.zylra.desktop" / "bridge_token").read_text().strip()
    urls = [f"http://127.0.0.1:{BENCH_PORT}/big.bin?i={index}" for index in range(count)]
    request = urllib.request.Request(
        f"{BRIDGE}/add",
        data=json.dumps({"urls": urls}).encode(),
        headers={"Authorization": f"Bearer {token}", "Content-Type": "application/json"},
        method="POST",
    )
    urllib.request.urlopen(request, timeout=10).read()


def wait_downloading(home: Path, count: int, timeout: float = 20.0) -> None:
    deadline = time.time() + timeout
    while time.time() < deadline:
        conn = sqlite3.connect(db_path(home))
        rows = conn.execute("SELECT status FROM queue").fetchall()
        conn.close()
        if len(rows) >= count and all(row[0] == "downloading" for row in rows):
            return
        time.sleep(0.25)
    raise RuntimeError("downloads did not reach downloading")


def window_id() -> str:
    out = subprocess.run(
        ["xdotool", "search", "--onlyvisible", "--name", "^Zylra$"],
        env=dict(os.environ, DISPLAY=DISPLAY),
        capture_output=True,
        text=True,
        check=True,
    )
    ids = [line.strip() for line in out.stdout.splitlines() if line.strip()]
    if not ids:
        raise RuntimeError("Zylra window not found")
    return ids[-1]


def measure_idle() -> dict:
    home = WORK / "idle"
    seed_home(home)
    processes = []
    try:
        launch(home, processes)
        time.sleep(5.0)  # let bootstrap settle
        before = read_probe(home)
        time.sleep(60.0)
        after = read_probe(home)
        delta = after.get("zylra.dev.ipcCalls", 0) - before.get("zylra.dev.ipcCalls", 0)
        return {
            "seconds": 60,
            "ipc_before": before.get("zylra.dev.ipcCalls", 0),
            "ipc_after": after.get("zylra.dev.ipcCalls", 0),
            "ipc_delta": delta,
            "progress_batches": after.get("zylra.dev.progressBatches", 0),
            "passed": delta == 0 and after.get("zylra.dev.progressBatches", 0) == 0,
        }
    finally:
        for proc in processes:
            kill_tree(proc)
        time.sleep(0.5)


def measure_active() -> dict:
    home = WORK / "active"
    seed_home(home)
    processes = []
    try:
        launch(home, processes)
        add_urls(home, 3)
        wait_downloading(home, 3)
        time.sleep(2.0)
        before = read_probe(home)
        t0 = time.time()
        start_ms = int(t0 * 1000)
        time.sleep(20.0)
        after = read_probe(home)
        end_ms = int(time.time() * 1000)
        elapsed = time.time() - t0
        items = after.get("zylra.dev.progressItems", 0) - before.get("zylra.dev.progressItems", 0)
        emitted = trace_batches(home, start_ms, end_ms)
        gaps = [b - a for a, b in zip(emitted, emitted[1:])]
        min_gap = min(gaps) if gaps else None
        max_per_second = max_in_any_second(emitted)
        client_times = [
            at for at in after.get("zylra.dev.progressTimes", []) if start_ms <= at <= end_ms
        ]
        client_gaps = [b - a for a, b in zip(client_times, client_times[1:])]

        # Minimise while the three downloads are still running.
        wid = window_id()
        m0 = read_probe(home)
        min_start_ms = int(time.time() * 1000)
        subprocess.run(
            ["xdotool", "windowminimize", wid],
            env=dict(os.environ, DISPLAY=DISPLAY),
            check=True,
        )
        time.sleep(1.0)
        m1 = read_probe(home)
        time.sleep(10.0)
        min_end_ms = int(time.time() * 1000)
        m2 = read_probe(home)
        minimized_batches = m2.get("zylra.dev.progressBatches", 0) - m1.get("zylra.dev.progressBatches", 0)
        minimized_items = m2.get("zylra.dev.progressItems", 0) - m1.get("zylra.dev.progressItems", 0)
        minimized_emitted = len(trace_batches(home, min_start_ms, min_end_ms))
        hidden_ipc = m1.get("zylra.dev.ipcCalls", 0) - m0.get("zylra.dev.ipcCalls", 0)

        subprocess.run(
            ["xdotool", "windowmap", wid],
            env=dict(os.environ, DISPLAY=DISPLAY),
            check=True,
        )
        subprocess.run(
            ["xdotool", "windowactivate", wid],
            env=dict(os.environ, DISPLAY=DISPLAY),
            check=True,
        )
        time.sleep(2.0)
        restored = read_probe(home)
        restore_batches = restored.get("zylra.dev.progressBatches", 0) - m2.get("zylra.dev.progressBatches", 0)
        restore_items = restored.get("zylra.dev.progressItems", 0) - m2.get("zylra.dev.progressItems", 0)

        return {
            "active_seconds": round(elapsed, 2),
            "emitted_batches": len(emitted),
            "emitted_per_second": round(len(emitted) / elapsed, 3),
            "emitted_min_gap_ms": min_gap,
            "emitted_max_in_any_1s": max_per_second,
            "client_received_batches": len(client_times),
            "client_received_min_gap_ms": min(client_gaps) if client_gaps else None,
            "client_received_max_in_any_1s": max_in_any_second(client_times),
            "items": items,
            "passed_rate": len(emitted) / elapsed <= 2.0 and max_per_second <= 2,
            "minimized_seconds": 10,
            "minimized_emitted_batches": minimized_emitted,
            "minimized_batches": minimized_batches,
            "minimized_items": minimized_items,
            "hidden_state_ipc": hidden_ipc,
            "passed_minimized": minimized_emitted == 0
            and minimized_batches == 0
            and minimized_items == 0,
            "restore_batches": restore_batches,
            "restore_items": restore_items,
            "passed_restore_snapshot": restore_items >= 3,
        }
    finally:
        for proc in processes:
            kill_tree(proc)
        time.sleep(0.5)


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--json", default=str(RESULT))
    args = parser.parse_args()
    if not BIN.exists():
        print(f"missing binary: {BIN}", file=sys.stderr)
        return 2
    WORK.mkdir(parents=True, exist_ok=True)
    ensure_display()
    processes: list = []
    try:
        ensure_vite(processes)
        start_bench_server(processes)
        idle = measure_idle()
        active = measure_active()
    finally:
        for proc in processes:
            kill_tree(proc)
    result = {
        "date": time.strftime("%Y-%m-%d"),
        "binary": str(BIN),
        "dev_build": "cargo build --manifest-path src-tauri/Cargo.toml (devUrl localhost:1420)",
        "display": "Xvfb :99 1920x1080x24 + openbox",
        "idle_60s": idle,
        "three_active_downloads": active,
        "final_db_values_test": "cargo test --manifest-path src-tauri/Cargo.toml --lib progress::tests::final_writes_leave_correct_db_values_on_pause_complete_and_error",
        "passed": idle["passed"]
        and active["passed_rate"]
        and active["passed_minimized"]
        and active["passed_restore_snapshot"],
    }
    Path(args.json).parent.mkdir(parents=True, exist_ok=True)
    Path(args.json).write_text(json.dumps(result, indent=2) + "\n")
    print(json.dumps(result, indent=2))
    return 0 if result["passed"] else 1


if __name__ == "__main__":
    raise SystemExit(main())
