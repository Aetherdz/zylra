#!/usr/bin/env python3
"""Windows control-plane benchmark harness (dev-only, CI workflow_dispatch).

Runs the same Phase 0 scenarios against the freshly built zylra-host.exe on a
native Windows runner. The compiled Rust stub (bench/win-stub) serves the named
pipe. Numbers from this script are real Windows timings; Wine/Linux numbers are
not and must not be reported as such.

  python bench/control_plane_windows.py --host-bin path\\zylra-host.exe \\
      --stub-bin path\\stub_app_windows.exe --runs 20 --json out.json
"""
import argparse
import json
import os
import queue
import shutil
import struct
import subprocess
import sys
import tempfile
import threading
import time

TOKEN = "a" * 64


def pack_frame(envelope):
    body = json.dumps(envelope, separators=(",", ":")).encode("utf-8")
    return struct.pack("<I", len(body)) + body


def read_exact(stream, count):
    data = b""
    while len(data) < count:
        chunk = stream.read(count - len(data))
        if not chunk:
            raise EOFError
        data += chunk
    return data


def read_frame(stream):
    (length,) = struct.unpack("<I", read_exact(stream, 4))
    return json.loads(read_exact(stream, length).decode("utf-8"))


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


def kill_tree(proc):
    if proc is None:
        return
    try:
        subprocess.run(
            ["taskkill", "/F", "/T", "/PID", str(proc.pid)],
            stdout=subprocess.DEVNULL,
            stderr=subprocess.DEVNULL,
            check=False,
        )
    except OSError:
        pass
    try:
        proc.kill()
        proc.wait(timeout=5)
    except Exception:
        pass


class Harness:
    def __init__(self, args):
        self.args = args
        self.root = tempfile.mkdtemp(prefix="zylra-cp-")
        self.appdata = os.path.join(self.root, "AppData")
        self.app_data = os.path.join(self.appdata, "app.zylra.desktop")
        self.log_path = os.path.join(self.root, "stub.log")

    def prepare(self):
        shutil.rmtree(self.app_data, ignore_errors=True)
        os.makedirs(self.app_data, exist_ok=True)
        with open(os.path.join(self.app_data, "extension_token"), "w", encoding="utf-8") as handle:
            handle.write(TOKEN)
        for path in (self.log_path,):
            try:
                os.unlink(path)
            except OSError:
                pass

    def env(self, extra=None):
        env = dict(os.environ)
        env["APPDATA"] = self.appdata
        env["ZYLRA_STUB_APP_DATA"] = self.app_data
        env.pop("ZYLRA_APP_PATH", None)
        if extra:
            env.update(extra)
        return env

    def start_stub(self, mode="normal", delay_ms=0):
        extra = {
            "ZYLRA_STUB_MODE": mode,
            "ZYLRA_STUB_DELAY_MS": str(delay_ms),
            "ZYLRA_STUB_LOG": self.log_path,
        }
        proc = subprocess.Popen(
            [self.args.stub_bin],
            env=self.env(extra),
            stdin=subprocess.DEVNULL,
            stdout=subprocess.DEVNULL,
            stderr=subprocess.DEVNULL,
        )
        deadline = time.time() + 5
        while time.time() < deadline:
            if os.path.exists(self.log_path):
                with open(self.log_path, "r", encoding="utf-8") as handle:
                    if "listening" in handle.read():
                        return proc
            time.sleep(0.01)
        return proc

    def spawn_host(self, extra=None):
        return subprocess.Popen(
            [self.args.host_bin],
            env=self.env(extra),
            stdin=subprocess.PIPE,
            stdout=subprocess.PIPE,
            stderr=subprocess.DEVNULL,
        )

    def round_trip(self, kind, payload, timeout=20.0, extra=None):
        proc = self.spawn_host(extra)
        started = time.perf_counter()
        frames = queue.Queue()
        error = {}

        def reader():
            try:
                frames.put(read_frame(proc.stdout))
            except Exception as exc:  # EOF or timeout after kill
                error["error"] = str(exc)

        thread = threading.Thread(target=reader, daemon=True)
        thread.start()
        try:
            proc.stdin.write(
                pack_frame({"v": 1, "id": "req-1", "type": kind, "payload": payload})
            )
            proc.stdin.flush()
            try:
                frame = frames.get(timeout=timeout)
                elapsed = (time.perf_counter() - started) * 1000.0
                return frame, elapsed
            except queue.Empty:
                return None, timeout * 1000.0
        finally:
            kill_tree(proc)


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--host-bin", required=True)
    parser.add_argument("--stub-bin", required=True)
    parser.add_argument("--runs", type=int, default=20)
    parser.add_argument("--closed-runs", type=int, default=5)
    parser.add_argument("--hung-runs", type=int, default=3)
    parser.add_argument("--json", default="")
    args = parser.parse_args()

    if os.name != "nt":
        print("control_plane_windows.py must run on Windows", file=sys.stderr)
        return 2

    harness = Harness(args)
    results = {}

    harness.prepare()
    stub = harness.start_stub("normal")
    try:
        times = []
        replies = []
        for _ in range(args.runs):
            frame, ms = harness.round_trip("hello", {"extVersion": "1.0.3", "protocol": 1})
            times.append(ms)
            replies.append(frame)
        results["hello_up"] = summarize(times)
        results["hello_up"]["sample"] = replies[0]

        times = []
        for _ in range(args.runs):
            _frame, ms = harness.round_trip(
                "enqueue", {"url": "https://example.com/f.bin", "preset": "best"}
            )
            times.append(ms)
        results["add_job_up"] = summarize(times)
    finally:
        kill_tree(stub)

    harness.prepare()
    times = []
    states = []
    versions = []
    for _ in range(args.closed_runs):
        frame, ms = harness.round_trip("hello", {"protocol": 1})
        times.append(ms)
        payload = (frame or {}).get("payload", {})
        states.append(
            {
                "appRunning": payload.get("appRunning"),
                "appStarting": payload.get("appStarting"),
            }
        )
        versions.append(payload.get("hostVersion"))
    results["hello_closed"] = summarize(times)
    results["hello_closed"]["states"] = states
    results["hello_closed"]["hostVersions"] = versions

    harness.prepare()
    stub = harness.start_stub("hung")
    try:
        times = []
        codes = []
        for _ in range(args.hung_runs):
            frame, ms = harness.round_trip("hello", {"protocol": 1}, timeout=25.0)
            times.append(ms)
            codes.append((frame or {}).get("payload", {}).get("code", "NO_FRAME"))
        results["hung"] = summarize(times)
        results["hung"]["codes"] = codes
    finally:
        kill_tree(stub)

    text = json.dumps(results, indent=2)
    print(text)
    if args.json:
        with open(args.json, "w", encoding="utf-8") as handle:
            handle.write(text + "\n")
    return 0


if __name__ == "__main__":
    sys.exit(main())
