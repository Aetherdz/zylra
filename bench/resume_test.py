#!/usr/bin/env python3
"""Gate 2 resume test for the real Zylra engine (dev-only).

Two scenarios against bench/engine-bench with throttled Range server:
  1. server killed mid-transfer -> restart -> resume -> hash equals source
  2. engine process SIGKILLed mid-transfer -> resume -> hash equals source

A resumed run must transfer strictly fewer bytes than the full file, proving
the engine continued from persisted segment offsets instead of starting over.
On-disk job/resume formats are the existing SegmentRecord JSON + `.part.seg`.
"""
import hashlib
import json
import os
import shutil
import socket
import subprocess
import sys
import threading
import time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

BENCH_DIR = "/tmp/opencode/bench"
ENGINE_BIN = os.environ.get(
    "ENGINE_BIN", "/tmp/opencode/target-bench/release/engine-bench"
)
FILE_SIZE = 24 * 1024 * 1024
PER_CONN_RATE = 1024 * 1024  # bytes/sec per connection
CONNECTIONS = 4


class State:
    def __init__(self, payload: bytes):
        self.payload = payload
        self.lock = threading.Lock()
        self.requests = 0
        self.bytes_sent = 0
        self.conns = set()
        self.stop_flag = False


def make_handler(state: State):
    class Handler(BaseHTTPRequestHandler):
        protocol_version = "HTTP/1.1"

        def log_message(self, *args):
            return

        def setup(self):
            super().setup()
            with state.lock:
                state.conns.add(self.connection)

        def finish(self):
            with state.lock:
                state.conns.discard(self.connection)
            try:
                super().finish()
            except OSError:
                pass

        def do_GET(self):
            if self.path == "/__stats":
                body = json.dumps(
                    {
                        "requests": state.requests,
                        "bytes_sent": state.bytes_sent,
                    }
                ).encode()
                self.send_response(200)
                self.send_header("Content-Type", "application/json")
                self.send_header("Content-Length", str(len(body)))
                self.end_headers()
                self.wfile.write(body)
                return
            with state.lock:
                state.requests += 1
            total = len(state.payload)
            range_header = self.headers.get("Range")
            parsed = None
            if range_header and range_header.startswith("bytes="):
                spec = range_header[len("bytes="):].split(",")[0]
                start_text, _, end_text = spec.partition("-")
                try:
                    start = int(start_text)
                    end = int(end_text) if end_text else total - 1
                    end = min(end, total - 1)
                    if 0 <= start <= end:
                        parsed = (start, end)
                except ValueError:
                    parsed = None
            if parsed:
                start, end = parsed
                status = "206 Partial Content"
            else:
                start, end = 0, total - 1
                status = "200 OK"
            length = end - start + 1
            self.send_response(206 if parsed else 200)
            self.send_header("Content-Type", "application/octet-stream")
            self.send_header("Content-Length", str(length))
            self.send_header("Accept-Ranges", "bytes")
            self.send_header("ETag", '"resume-etag"')
            if parsed:
                self.send_header(
                    "Content-Range", "bytes %d-%d/%d" % (start, end, total)
                )
            self.end_headers()
            sent = 0
            position = start
            chunk = 64 * 1024
            started = time.monotonic()
            try:
                while sent < length and not state.stop_flag:
                    take = min(chunk, length - sent)
                    piece = state.payload[position:position + take]
                    self.wfile.write(piece)
                    self.wfile.flush()
                    position += len(piece)
                    sent += len(piece)
                    with state.lock:
                        state.bytes_sent += len(piece)
                    # Simple per-connection pacing.
                    due = started + sent / PER_CONN_RATE
                    delay = due - time.monotonic()
                    if delay > 0:
                        time.sleep(min(delay, 0.2))
            except (BrokenPipeError, ConnectionResetError, OSError):
                self.close_connection = True

    return Handler


class RangeServer:
    def __init__(self, payload: bytes, port: int = 0):
        self.state = State(payload)
        handler = make_handler(self.state)
        self.httpd = ThreadingHTTPServer(("127.0.0.1", port), handler)
        self.httpd.daemon_threads = True
        self.httpd.allow_reuse_address = True
        self.port = self.httpd.server_address[1]
        self.thread = threading.Thread(target=self.httpd.serve_forever, daemon=True)
        self.thread.start()

    def stop(self):
        self.state.stop_flag = True
        try:
            self.httpd.shutdown()
        except Exception:
            pass
        with self.state.lock:
            conns = list(self.state.conns)
        for conn in conns:
            try:
                conn.shutdown(socket.SHUT_RDWR)
            except OSError:
                pass
            try:
                conn.close()
            except OSError:
                pass
        try:
            self.httpd.server_close()
        except Exception:
            pass


def sha256_file(path):
    digest = hashlib.sha256()
    with open(path, "rb") as handle:
        while True:
            block = handle.read(1024 * 1024)
            if not block:
                break
            digest.update(block)
    return digest.hexdigest()


def state_downloaded(path):
    try:
        rows = json.load(open(path))
    except (OSError, ValueError):
        return 0
    return sum(int(row.get("downloaded", 0)) for row in rows)


def run_engine(url, dest, state_path):
    proc = subprocess.Popen(
        [
            ENGINE_BIN,
            "--url", url,
            "--dest", dest,
            "--connections", str(CONNECTIONS),
            "--state", state_path,
        ],
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        text=True,
    )
    return proc


def finish(proc, timeout=60):
    out, err = proc.communicate(timeout=timeout)
    report = None
    for line in out.splitlines():
        line = line.strip()
        if line.startswith("{"):
            try:
                report = json.loads(line)
            except ValueError:
                pass
    return report, err


def setup_dir(name):
    root = os.path.join(BENCH_DIR, "resume", name)
    shutil.rmtree(root, ignore_errors=True)
    os.makedirs(root, exist_ok=True)
    return root


def scenario_server_kill(payload, source_hash):
    root = setup_dir("server-kill")
    dest = os.path.join(root, "out.bin")
    state_path = os.path.join(root, "state.json")
    server = RangeServer(payload)
    url = "http://127.0.0.1:%d/file.bin" % server.port
    proc = run_engine(url, dest, state_path)
    time.sleep(1.6)
    server.stop()
    report1, err1 = finish(proc)
    downtime_downloaded = state_downloaded(state_path)
    assert downtime_downloaded > 0, "no persisted progress before the server died"
    assert os.path.exists(dest + ".part.seg"), "scratch file missing after failure"
    # Restart on the same port so the URL stays identical.
    server2 = RangeServer(payload, port=server.port)
    try:
        proc2 = run_engine(url, dest, state_path)
        report2, err2 = finish(proc2)
        elapsed = report2.get("wallMs") if report2 else None
    finally:
        server2.stop()
    assert report2 and report2.get("outcomes") == ["completed"], (
        f"resume failed: {report2} {err2}"
    )
    assert report2.get("resumed") is True, "engine reported a fresh download"
    assert sha256_file(dest) == source_hash, "resumed file hash mismatch"
    assert server2.state.bytes_sent < len(payload), (
        "resumed run re-downloaded the whole file: "
        f"{server2.state.bytes_sent} >= {len(payload)}"
    )
    return {
        "scenario": "server_killed_mid_transfer",
        "first_outcomes": report1.get("outcomes") if report1 else None,
        "persisted_downloaded_before_resume": downtime_downloaded,
        "resume_bytes_sent": server2.state.bytes_sent,
        "file_size": len(payload),
        "resume_wall_ms": elapsed,
        "resumed": report2.get("resumed"),
        "hash_ok": sha256_file(dest) == source_hash,
    }


def scenario_app_kill(payload, source_hash):
    root = setup_dir("app-kill")
    dest = os.path.join(root, "out.bin")
    state_path = os.path.join(root, "state.json")
    server = RangeServer(payload)
    url = "http://127.0.0.1:%d/file.bin" % server.port
    try:
        proc = run_engine(url, dest, state_path)
        deadline = time.time() + 15
        while time.time() < deadline:
            if state_downloaded(state_path) > 4 * 1024 * 1024:
                break
            time.sleep(0.05)
        saved = state_downloaded(state_path)
        assert saved > 0, "engine did not persist segment progress"
        proc.kill()  # SIGKILL: no graceful pause, mimics a crash/kill.
        proc.wait(timeout=10)
        first_bytes = server.state.bytes_sent
        before = server.state.bytes_sent
        proc2 = run_engine(url, dest, state_path)
        report2, err2 = finish(proc2)
        second_run_bytes = server.state.bytes_sent - before
    finally:
        server.stop()
    assert report2 and report2.get("outcomes") == ["completed"], (
        f"resume after kill failed: {report2} {err2}"
    )
    assert report2.get("resumed") is True, "engine reported a fresh download"
    assert sha256_file(dest) == source_hash, "resumed file hash mismatch"
    assert second_run_bytes < len(payload), (
        "resume after kill re-downloaded the whole file: "
        f"{second_run_bytes} >= {len(payload)}"
    )
    return {
        "scenario": "app_killed_mid_transfer",
        "persisted_downloaded_before_kill": saved,
        "first_run_bytes_sent": first_bytes,
        "resume_bytes_sent": second_run_bytes,
        "file_size": len(payload),
        "resumed": report2.get("resumed"),
        "hash_ok": sha256_file(dest) == source_hash,
    }


def main():
    os.makedirs(BENCH_DIR, exist_ok=True)
    payload_path = os.path.join(BENCH_DIR, "resume.bin")
    if not os.path.exists(payload_path) or os.path.getsize(payload_path) != FILE_SIZE:
        block = os.urandom(1024 * 1024)
        with open(payload_path, "wb") as handle:
            for _ in range(FILE_SIZE // len(block)):
                handle.write(block)
    payload = open(payload_path, "rb").read()
    source_hash = hashlib.sha256(payload).hexdigest()
    rows = [
        scenario_server_kill(payload, source_hash),
        scenario_app_kill(payload, source_hash),
    ]
    print(json.dumps(rows, indent=2))
    return 0


if __name__ == "__main__":
    sys.exit(main())
