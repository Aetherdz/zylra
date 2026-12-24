#!/usr/bin/env python3
"""Re-measure Zylra scenario 5 (10,000 history rows, History tab open).

Scratch HOMEs live in a temporary work directory (override with
ZYLRA_MEASURE_WORK) so large seeded databases stay out of /home. Raised JSON
and screenshots are written to docs/perf/memory-baseline by default (override
with ZYLRA_MEASURE_RUNS) so deliverables never sit only in /tmp.
"""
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

REPO = Path(__file__).resolve().parents[2]
BIN = Path(os.environ.get("ZYLRA_BIN", str(REPO / "src-tauri/target/release/zylra")))
HOST = Path(os.environ.get("ZYLRA_HOST", str(BIN.parent / "zylra-host")))
WORK = Path(os.environ.get("ZYLRA_MEASURE_WORK", str(Path(tempfile.gettempdir()) / "zylra-measure")))
RUNS = Path(os.environ.get("ZYLRA_MEASURE_RUNS", str(REPO / "docs/perf/memory-baseline")))
MEASURE = REPO / "scripts/measure-memory"


def env_for(home: Path) -> dict:
    env = dict(os.environ)
    env.update(
        {
            "HOME": str(home),
            "XDG_CONFIG_HOME": str(home / ".config"),
            "XDG_DATA_HOME": str(home / ".local" / "share"),
            "XDG_CACHE_HOME": str(home / ".cache"),
            "DISPLAY": ":99",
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
    have_x = subprocess.run(["pgrep", "-f", "Xvfb :99"], capture_output=True).returncode == 0
    if not have_x:
        subprocess.Popen(
            ["Xvfb", ":99", "-screen", "0", "1920x1080x24", "-nolisten", "tcp"],
            stdout=subprocess.DEVNULL,
            stderr=subprocess.DEVNULL,
            start_new_session=True,
        )
        time.sleep(1.5)
    have_wm = subprocess.run(["pgrep", "-x", "openbox"], capture_output=True).returncode == 0
    if not have_wm:
        env = dict(os.environ, DISPLAY=":99")
        subprocess.Popen(
            ["openbox"],
            env=env,
            stdout=subprocess.DEVNULL,
            stderr=subprocess.DEVNULL,
            start_new_session=True,
        )
        time.sleep(1.0)


def wait_bridge(timeout=20.0) -> None:
    deadline = time.time() + timeout
    while time.time() < deadline:
        try:
            with urllib.request.urlopen("http://127.0.0.1:47654/health", timeout=1) as r:
                if r.status == 200:
                    return
        except Exception:
            pass
        time.sleep(0.2)
    raise RuntimeError("zylra bridge did not start")


def db_path(home: Path) -> Path:
    return home / ".local" / "share" / "app.zylra.desktop" / "zylra.db"


def seed_home(home: Path, rows_count: int, language: str = "en") -> None:
    if home.exists():
        shutil.rmtree(home)
    WORK.mkdir(parents=True, exist_ok=True)
    (home / "Downloads").mkdir(parents=True)
    env = env_for(home)
    # First hidden launch creates the database and default settings row.
    log = open(WORK / "seed.log", "wb")
    proc = subprocess.Popen(
        [str(BIN), "--hidden"], env=env, stdout=log, stderr=log, start_new_session=True
    )
    try:
        deadline = time.time() + 20
        while time.time() < deadline and not db_path(home).exists():
            time.sleep(0.2)
        wait_bridge()
    finally:
        kill_tree(proc)
        log.close()
    # Give the single-instance/bridge socket time to vanish.
    time.sleep(0.5)
    sock = home / ".local" / "share" / "app.zylra.desktop" / "zylra-ipc.sock"
    try:
        sock.unlink()
    except FileNotFoundError:
        pass
    conn = sqlite3.connect(db_path(home))
    cols = {row[1] for row in conn.execute("PRAGMA table_info(settings)")}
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
        "language": language,
    }
    for key, value in updates.items():
        if key not in cols:
            raise KeyError(f"unknown settings column {key}")
        conn.execute(f"UPDATE settings SET {key} = ? WHERE id = 1", (value,))
    now = int(time.time())
    rows = [
        (
            None,
            f"https://example.com/file/{i}.zip",
            f"Archive item {i}",
            "generic",
            f"vid{i}",
            f"/tmp/x/file-{i}.zip",
            "",
            now - i * 60,
        )
        for i in range(rows_count)
    ]
    if rows:
        conn.executemany(
            "INSERT INTO history (queue_id, url, title, extractor, video_id, file_path, thumbnail_url, completed_at) "
            "VALUES (?,?,?,?,?,?,?,?)",
            rows,
        )
    conn.commit()
    conn.close()


def launch(home: Path, log_name: str):
    env = env_for(home)
    WORK.mkdir(parents=True, exist_ok=True)
    log = open(WORK / log_name, "wb")
    proc = subprocess.Popen(
        [str(BIN)], env=env, stdout=log, stderr=log, start_new_session=True
    )
    wait_bridge()
    host = None
    if HOST.exists():
        hlog = open(WORK / (log_name + ".host"), "wb")
        host = subprocess.Popen(
            [str(HOST)],
            env=env,
            stdin=subprocess.PIPE,
            stdout=hlog,
            stderr=hlog,
            start_new_session=True,
        )
    return proc, host


def find_window(home: Path, timeout: float = 20.0) -> str:
    env = env_for(home)
    deadline = time.time() + timeout
    while time.time() < deadline:
        wids = subprocess.run(
            ["xdotool", "search", "--onlyvisible", "--name", "^Zylra$"],
            env=env,
            capture_output=True,
            text=True,
        ).stdout.split()
        if wids:
            return wids[-1]
        time.sleep(0.3)
    raise RuntimeError("Zylra main window not found")


def open_history(home: Path) -> str:
    env = env_for(home)
    wid = find_window(home)
    subprocess.run(["xdotool", "windowactivate", "--sync", wid], env=env, timeout=10)
    time.sleep(0.4)
    subprocess.run(
        ["xdotool", "key", "--clearmodifiers", "ctrl+2"], env=env, timeout=10
    )
    return wid


def scroll_to_bottom(home: Path, wid: str) -> None:
    env = env_for(home)
    geom = subprocess.run(
        ["xdotool", "getwindowgeometry", "--shell", wid],
        env=env,
        capture_output=True,
        text=True,
    ).stdout
    x = int(geom.split("X=")[1].split()[0])
    y = int(geom.split("Y=")[1].split()[0])
    w = int(geom.split("WIDTH=")[1].split()[0])
    h = int(geom.split("HEIGHT=")[1].split()[0])
    sx = x + w - 6
    subprocess.run(["xdotool", "mousemove", str(sx), str(y + 10)], env=env)
    subprocess.run(["xdotool", "mousedown", "1"], env=env)
    for step in range(1, 21):
        subprocess.run(
            ["xdotool", "mousemove", str(sx), str(y + 10 + (h - 20) * step // 20)],
            env=env,
        )
        time.sleep(0.04)
    subprocess.run(["xdotool", "mouseup", "1"], env=env)


def screenshot(home: Path, name: str) -> Path:
    RUNS.mkdir(parents=True, exist_ok=True)
    path = RUNS / name
    subprocess.run(
        ["scrot", "-o", str(path)],
        env=env_for(home),
        timeout=15,
        check=False,
    )
    return path


def run_one(index: int, rows_count: int, bottom: bool, tag: str, width: int = 0, language: str = "en") -> dict:
    home = WORK / f"hist-{index}"
    seed_home(home, rows_count, language)
    proc, host = launch(home, f"app-{index}.log")
    try:
        time.sleep(4)
        wid = open_history(home)
        if width:
            subprocess.run(
                ["xdotool", "windowsize", wid, str(width), "800"],
                env=env_for(home),
                timeout=10,
            )
            time.sleep(1.0)
        time.sleep(20)
        if bottom:
            scroll_to_bottom(home, wid)
            time.sleep(3)
        screenshot(home, f"{tag}-{index}{'-bottom' if bottom else ''}.png")
        out = RUNS / f"{tag}-{index}.json"
        subprocess.run(
            [
                sys.executable,
                str(MEASURE),
                "--app",
                "zylra",
                "--samples",
                "20",
                "--interval",
                "0.5",
                "--cpu",
                "--json",
                str(out),
            ],
            env=env_for(home),
            check=False,
            capture_output=True,
        )
        data = json.loads(out.read_text())
        s = data["summary"]
        return {
            "index": index,
            "median_mib": round(s["median_total_bytes"] / 1048576, 1),
            "min_mib": round(s["min_total_bytes"] / 1048576, 1),
            "max_mib": round(s["max_total_bytes"] / 1048576, 1),
            "roles_mib": {k: round(v / 1048576, 1) for k, v in s["median_by_role"].items()},
            "ui_cpu": s.get("median_ui_cpu_percent"),
            "total_cpu": s.get("median_total_cpu_percent"),
            "json": str(out),
        }
    finally:
        if host is not None:
            kill_tree(host)
        kill_tree(proc)


def main() -> int:
    if not BIN.exists():
        print(f"missing binary {BIN}", file=sys.stderr)
        return 2
    WORK.mkdir(parents=True, exist_ok=True)
    RUNS.mkdir(parents=True, exist_ok=True)
    ensure_display()
    args = [a for a in sys.argv[1:] if not a.startswith("--")]
    flags = {a for a in sys.argv[1:] if a.startswith("--")}
    count = int(args[0]) if args else 3
    rows_count = 10000
    for flag in flags:
        if flag.startswith("--rows="):
            rows_count = int(flag.split("=", 1)[1])
    bottom = "--bottom" in flags
    width = 0
    language = "en"
    for flag in flags:
        if flag.startswith("--width="):
            width = int(flag.split("=", 1)[1])
        if flag.startswith("--lang="):
            language = flag.split("=", 1)[1]
    tag = "zylra-case5-after"
    if bottom:
        tag += "-bottom"
    if width:
        tag += f"-w{width}"
    if language != "en":
        tag += f"-{language}"
    if rows_count != 10000:
        tag += f"-r{rows_count}"
    results = []
    for i in range(count):
        print(f"[run {i}] rows={rows_count} bottom={bottom} seeding + measuring...", flush=True)
        results.append(run_one(i, rows_count, bottom, tag, width, language))
        print(json.dumps(results[-1], sort_keys=True), flush=True)
    print("RESULTS " + json.dumps(results), flush=True)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
