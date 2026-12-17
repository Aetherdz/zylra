#!/usr/bin/env python3
"""Control-plane benchmark harness for the Zylra native-messaging host (dev-only).

Spawns the host binary, drives it exactly like the browser does (native-endian
u32 length + JSON on stdin/stdout) and talks to a stub desktop app on the
per-user socket. Prints p50/p95 per scenario.

  python3 bench/control_plane.py --runs 50 --json out.json
"""
import argparse
import json
import os
import shutil
import signal
import socket
import statistics
import struct
import subprocess
import sys
import tempfile
import time

HERE = os.path.dirname(os.path.abspath(__file__))
STUB = os.path.join(HERE, "stub_app.py")
WINE = "/usr/lib/wine/wine64"
TOKEN = "a" * 64


def fnv1a(text: str) -> int:
    value = 0xCBF29CE484222325
    for byte in text.encode("utf-8"):
        value ^= byte
        value = (value * 0x100000001B3) & 0xFFFFFFFFFFFFFFFF
    return value


def pipe_name(app_data: str) -> str:
    return "\\\\.\\pipe\\zylra-ipc-%016x" % fnv1a(app_data.lower())


def write_frame(stream, envelope: dict) -> None:
    body = json.dumps(envelope, separators=(",", ":")).encode("utf-8")
    stream.write(struct.pack("<I", len(body)) + body)
    stream.flush()


def read_exact(stream, count: int) -> bytes:
    data = b""
    while len(data) < count:
        chunk = stream.read(count - len(data))
        if not chunk:
            raise EOFError
        data += chunk
    return data


def read_frame(stream) -> dict:
    (length,) = struct.unpack("<I", read_exact(stream, 4))
    return json.loads(read_exact(stream, length).decode("utf-8"))


class Harness:
    def __init__(self, args):
        self.args = args
        self.root = tempfile.mkdtemp(prefix="zylra-cp-", dir="/tmp/opencode")
        if args.runner == "wine":
            self.prefix = os.environ.get(
                "WINEPREFIX", "/tmp/opencode/wineprefix"
            )
            user = os.environ.get("USER", "root")
            self.app_data_unix = os.path.join(
                self.prefix, "drive_c", "users", user, "AppData", "Roaming",
                "app.zylra.desktop",
            )
            self.app_data_win = "C:\\users\\%s\\AppData\\Roaming\\app.zylra.desktop" % user
            self.sock_path = None
        else:
            self.xdg = os.path.join(self.root, "xdg")
            self.app_data_unix = os.path.join(self.xdg, "app.zylra.desktop")
            self.app_data_win = None
            self.sock_path = os.path.join(self.app_data_unix, "zylra-ipc.sock")

    def env(self):
        env = dict(os.environ)
        env["ZYLRA_STUB_APP_DATA"] = self.app_data_unix
        env["WINEDEBUG"] = "-all"
        if self.args.runner == "wine":
            env["WINEPREFIX"] = os.environ.get("WINEPREFIX", "/tmp/opencode/wineprefix")
        else:
            env["XDG_DATA_HOME"] = self.xdg
        env.pop("ZYLRA_APP_PATH", None)
        return env

    def prepare(self):
        shutil.rmtree(self.app_data_unix, ignore_errors=True)
        os.makedirs(self.app_data_unix, exist_ok=True)
        with open(os.path.join(self.app_data_unix, "extension_token"), "w") as handle:
            handle.write(TOKEN)

    def ensure_win_stub(self):
        stub_dir = os.path.join(self.prefix, "drive_c", "zylra-stub")
        os.makedirs(stub_dir, exist_ok=True)
        exe = os.path.join(stub_dir, "stub_app.exe")
        built = os.path.join(HERE, "win-stub", "stub_app.exe")
        if not os.path.exists(exe) or os.path.getmtime(built) > os.path.getmtime(exe):
            shutil.copy2(built, exe)
        return exe

    def stub_app_path(self):
        if self.args.runner == "wine":
            self.ensure_win_stub()
            return "C:\\zylra-stub\\stub_app.exe"
        return STUB

    def start_stub(self, mode="normal", delay_ms=0, log_path=None):
        env = self.env()
        env["ZYLRA_STUB_MODE"] = mode
        env["ZYLRA_STUB_DELAY_MS"] = str(delay_ms)
        if log_path:
            env["ZYLRA_STUB_LOG"] = (
                "Z:" + log_path if self.args.runner == "wine" else log_path
            )
        if self.args.runner == "wine":
            self.ensure_win_stub()
            proc = subprocess.Popen(
                [WINE, "C:\\zylra-stub\\stub_app.exe"],
                env=env,
                stdin=subprocess.DEVNULL,
                stdout=subprocess.DEVNULL,
                stderr=subprocess.DEVNULL,
                start_new_session=True,
            )
            if mode != "delayed":
                # Poll for the named pipe through a Wine-side existence probe
                # is not trivial; give CreateNamedPipe a moment instead.
                time.sleep(0.4)
            return proc
        proc = subprocess.Popen(
            [sys.executable, STUB],
            env=env,
            stdin=subprocess.DEVNULL,
            stdout=subprocess.DEVNULL,
            stderr=subprocess.DEVNULL,
            start_new_session=True,
        )
        if mode != "delayed":
            deadline = time.time() + 5
            while time.time() < deadline:
                if os.path.exists(self.sock_path):
                    break
                time.sleep(0.005)
        return proc

    def stop_stub(self, proc):
        if proc is None:
            return
        try:
            os.killpg(proc.pid, signal.SIGKILL)
        except OSError:
            pass
        proc.wait(timeout=5)

    def host_cmd(self):
        if self.args.runner == "wine":
            return [WINE, self.args.host_bin]
        return [self.args.host_bin]

    def spawn_host(self, extra_env=None):
        env = self.env()
        if extra_env:
            env.update(extra_env)
        return subprocess.Popen(
            self.host_cmd(),
            env=env,
            stdin=subprocess.PIPE,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            start_new_session=True,
        )

    def kill_host(self, proc):
        try:
            os.killpg(proc.pid, signal.SIGKILL)
        except OSError:
            pass
        try:
            proc.wait(timeout=5)
        except Exception:
            pass

    def round_trip(self, kind, payload, timeout=30.0, extra_env=None):
        """Spawns a fresh host, sends one request, times the first frame back."""
        proc = self.spawn_host(extra_env)
        started = time.perf_counter()
        try:
            write_frame(
                proc.stdin,
                {"v": 1, "id": "req-1", "type": kind, "payload": payload},
            )
            # read_frame blocks; enforce the deadline with a thread-free select.
            import select

            ready, _, _ = select.select([proc.stdout], [], [], timeout)
            if not ready:
                return None, timeout * 1000.0
            frame = read_frame(proc.stdout)
            elapsed = (time.perf_counter() - started) * 1000.0
            return frame, elapsed
        finally:
            self.kill_host(proc)


def summarize(values):
    ordered = sorted(values)
    def pct(p):
        if not ordered:
            return None
        index = min(len(ordered) - 1, max(0, int(round(p * (len(ordered) - 1)))))
        return ordered[index]
    return {
        "runs": len(values),
        "p50_ms": round(pct(0.5), 1) if values else None,
        "p95_ms": round(pct(0.95), 1) if values else None,
        "min_ms": round(min(values), 1) if values else None,
        "max_ms": round(max(values), 1) if values else None,
    }


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--host-bin", required=True)
    parser.add_argument("--runner", choices=["linux", "wine"], default="linux")
    parser.add_argument("--runs", type=int, default=20)
    parser.add_argument("--closed-runs", type=int, default=5)
    parser.add_argument("--hung-runs", type=int, default=3)
    parser.add_argument("--cold-runs", type=int, default=5)
    parser.add_argument("--json", default="")
    parser.add_argument("--scenario", default="all")
    args = parser.parse_args()

    harness = Harness(args)
    results = {}

    def want(name):
        return args.scenario in ("all", name)

    if want("hello_up") or want("add_job_up"):
        harness.prepare()
        stub = harness.start_stub("normal")
        try:
            if want("hello_up"):
                times = []
                replies = []
                for _ in range(args.runs):
                    frame, ms = harness.round_trip("hello", {"extVersion": "1.0.2", "protocol": 1})
                    times.append(ms)
                    replies.append(frame)
                results["hello_up"] = summarize(times)
                results["hello_up"]["sample"] = replies[0]
            if want("add_job_up"):
                times = []
                for _ in range(args.runs):
                    frame, ms = harness.round_trip(
                        "enqueue",
                        {"url": "https://example.com/f.bin", "preset": "best"},
                    )
                    times.append(ms)
                results["add_job_up"] = summarize(times)
        finally:
            harness.stop_stub(stub)

    if want("hello_closed"):
        harness.prepare()
        times = []
        codes = []
        for _ in range(args.closed_runs):
            frame, ms = harness.round_trip("hello", {"protocol": 1})
            times.append(ms)
            codes.append(frame.get("payload", {}).get("code") if frame else None)
        results["hello_closed"] = summarize(times)
        results["hello_closed"]["codes"] = codes

    if want("cold_start"):
        times = []
        outcomes = []
        for index in range(args.cold_runs):
            harness.prepare()
            log_path = os.path.join(harness.root, "stub-cold-%d.log" % index)
            env = {
                "ZYLRA_APP_PATH": harness.stub_app_path(),
                "ZYLRA_STUB_MODE": "delayed",
                "ZYLRA_STUB_DELAY_MS": "800",
                "ZYLRA_STUB_LOG": ("Z:" + log_path) if args.runner == "wine" else log_path,
            }
            frame, ms = harness.round_trip(
                "enqueue",
                {"url": "https://example.com/f.bin", "preset": "best"},
                timeout=20.0,
                extra_env=env,
            )
            times.append(ms)
            outcomes.append(frame.get("type") if frame else None)
        results["cold_start_800ms"] = summarize(times)
        results["cold_start_800ms"]["outcomes"] = outcomes

    if want("hung"):
        harness.prepare()
        stub = harness.start_stub("hung")
        times = []
        codes = []
        try:
            for _ in range(args.hung_runs):
                frame, ms = harness.round_trip("hello", {"protocol": 1}, timeout=25.0)
                times.append(ms)
                codes.append(frame.get("payload", {}).get("code") if frame else "NO_FRAME_25S")
        finally:
            harness.stop_stub(stub)
        results["hung"] = summarize(times)
        results["hung"]["codes"] = codes

    if want("hello_delayed_prereq"):
        # The package gates cover "pipe appears after 0/300/900 ms".
        for delay in (0, 300, 900):
            times = []
            outcomes = []
            for _ in range(args.cold_runs):
                harness.prepare()
                env = {
                    "ZYLRA_APP_PATH": harness.stub_app_path(),
                    "ZYLRA_STUB_MODE": "delayed",
                    "ZYLRA_STUB_DELAY_MS": str(delay),
                }
                frame, ms = harness.round_trip("hello", {"protocol": 1}, timeout=20.0, extra_env=env)
                times.append(ms)
                outcomes.append(frame.get("type") if frame else None)
            results[f"hello_pipe_after_{delay}ms"] = summarize(times)
            results[f"hello_pipe_after_{delay}ms"]["outcomes"] = outcomes

    text = json.dumps(results, indent=2)
    print(text)
    if args.json:
        with open(args.json, "w", encoding="utf-8") as handle:
            handle.write(text + "\n")
    shutil.rmtree(harness.root, ignore_errors=True)
    return 0


if __name__ == "__main__":
    sys.exit(main())
