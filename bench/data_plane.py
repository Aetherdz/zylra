#!/usr/bin/env python3
"""Data-plane benchmark harness for the Zylra engine (dev-only).

Starts bench/server.py with scenario knobs, runs bench/engine-bench (the real
idm_engine compiled headlessly) or curl, samples throughput, verifies the output
hash and prints one JSON row per scenario.
"""
import argparse
import hashlib
import json
import os
import resource
import shutil
import signal
import subprocess
import sys
import threading
import time
import urllib.request

HERE = os.path.dirname(os.path.abspath(__file__))
BENCH_DIR = "/tmp/opencode/bench"
BIG_BYTES = 1024 * 1024 * 1024
SMALL_BYTES = 512 * 1024 * 1024
SMALL_COUNT = 2000
SMALL_SLICE = 256 * 1024
ENGINE_BIN = os.environ.get(
    "ENGINE_BIN", "/tmp/opencode/target-bench/release/engine-bench"
)

HASH_CACHE = {}


def ensure_blobs():
    os.makedirs(BENCH_DIR, exist_ok=True)
    big = os.path.join(BENCH_DIR, "big.bin")
    small = os.path.join(BENCH_DIR, "small.bin")
    if not os.path.exists(big) or os.path.getsize(big) != BIG_BYTES:
        block = os.urandom(1024 * 1024)
        with open(big, "wb") as handle:
            for _ in range(BIG_BYTES // len(block)):
                handle.write(block)
    if not os.path.exists(small) or os.path.getsize(small) != SMALL_BYTES:
        block = os.urandom(1024 * 1024)
        block = bytes((b + 17) & 0xFF for b in block)
        with open(small, "wb") as handle:
            for _ in range(SMALL_BYTES // len(block)):
                handle.write(block)
    return big, small


def sha256_range(path, offset, length):
    key = (path, offset, length)
    if key in HASH_CACHE:
        return HASH_CACHE[key]
    digest = hashlib.sha256()
    with open(path, "rb") as handle:
        handle.seek(offset)
        remaining = length
        while remaining > 0:
            chunk = handle.read(min(4 * 1024 * 1024, remaining))
            if not chunk:
                break
            digest.update(chunk)
            remaining -= len(chunk)
    value = digest.hexdigest()
    HASH_CACHE[key] = value
    return value


def sha256_file(path):
    digest = hashlib.sha256()
    with open(path, "rb") as handle:
        while True:
            chunk = handle.read(4 * 1024 * 1024)
            if not chunk:
                break
            digest.update(chunk)
    return digest.hexdigest()


def start_server(big, small, extra):
    info = os.path.join(BENCH_DIR, "server-info.json")
    try:
        os.unlink(info)
    except FileNotFoundError:
        pass
    cmd = [
        sys.executable,
        os.path.join(HERE, "server.py"),
        "--big", big,
        "--small", small,
        "--info-file", info,
    ] + extra
    proc = subprocess.Popen(
        cmd,
        stdout=subprocess.DEVNULL,
        stderr=subprocess.DEVNULL,
        start_new_session=True,
    )
    deadline = time.time() + 10
    while time.time() < deadline:
        if os.path.exists(info):
            with open(info) as handle:
                port = json.load(handle)["port"]
            if port:
                return proc, port
        time.sleep(0.02)
    raise RuntimeError("server did not start")


def server_stats(port):
    with urllib.request.urlopen("http://127.0.0.1:%d/__stats" % port, timeout=5) as r:
        return json.loads(r.read().decode())


class Sampler(threading.Thread):
    def __init__(self, port):
        super().__init__(daemon=True)
        self.port = port
        self.samples = []
        self.stop_flag = threading.Event()

    def run(self):
        import http.client

        conn = http.client.HTTPConnection("127.0.0.1", self.port, timeout=5)
        while not self.stop_flag.is_set():
            try:
                conn.request("GET", "/__stats")
                response = conn.getresponse()
                stats = json.loads(response.read().decode())
                self.samples.append((time.monotonic(), stats["bytes_sent"]))
            except Exception:
                try:
                    conn.close()
                except Exception:
                    pass
                conn = http.client.HTTPConnection("127.0.0.1", self.port, timeout=5)
            self.stop_flag.wait(0.5)
        conn.close()

    def worst_window(self, seconds=5):
        if len(self.samples) < 2:
            return 0.0
        rates = []
        j = 0
        for i in range(len(self.samples)):
            t0, b0 = self.samples[i]
            if j < i:
                j = i
            while j < len(self.samples) and self.samples[j][0] - t0 < seconds - 0.01:
                j += 1
            if j >= len(self.samples):
                break
            t1, b1 = self.samples[j]
            if t1 - t0 <= 0:
                continue
            rates.append((b1 - b0) / (t1 - t0) / 1_000_000)
        return min(rates) if rates else 0.0


def run_engine(url, dest, connections, batch=None, timeout=900):
    cmd = [ENGINE_BIN, "--url", url, "--dest", dest, "--connections", str(connections)]
    if batch:
        cmd += ["--batch", str(batch)]
    started = time.monotonic()
    before = resource.getrusage(resource.RUSAGE_CHILDREN)
    proc = subprocess.Popen(cmd, stdout=subprocess.PIPE, stderr=subprocess.PIPE)
    out, err = proc.communicate(timeout=timeout)
    after = resource.getrusage(resource.RUSAGE_CHILDREN)
    wall = time.monotonic() - started
    cpu = (after.ru_utime - before.ru_utime) + (after.ru_stime - before.ru_stime)
    report = {}
    for line in out.decode().splitlines():
        line = line.strip()
        if line.startswith("{"):
            report = json.loads(line)
    report["stderr"] = err.decode()[-500:]
    report["processWallSec"] = wall
    report["cpuPct"] = round(cpu / wall * 100.0, 1) if wall > 0 else 0.0
    report["returncode"] = proc.returncode
    return report


def run_curl(url, dest, timeout=900):
    started = time.monotonic()
    before = resource.getrusage(resource.RUSAGE_CHILDREN)
    proc = subprocess.Popen(
        ["curl", "-sS", "-o", dest, url],
        stdout=subprocess.DEVNULL,
        stderr=subprocess.PIPE,
    )
    _, err = proc.communicate(timeout=timeout)
    after = resource.getrusage(resource.RUSAGE_CHILDREN)
    wall = time.monotonic() - started
    cpu = (after.ru_utime - before.ru_utime) + (after.ru_stime - before.ru_stime)
    return {
        "returncode": proc.returncode,
        "processWallSec": wall,
        "cpuPct": round(cpu / wall * 100.0, 1) if wall > 0 else 0.0,
        "stderr": err.decode()[-300:],
    }


def scenario(name, big, small, server_extra, url_path, connections, mode="engine",
             batch=None, out_name="out.bin", source="big", timeout=900):
    server, port = start_server(big, small, server_extra)
    sampler = Sampler(port)
    out_dir = os.path.join(BENCH_DIR, "out")
    shutil.rmtree(out_dir, ignore_errors=True)
    os.makedirs(out_dir, exist_ok=True)
    dest = os.path.join(out_dir, out_name)
    url = "http://127.0.0.1:%d%s" % (port, url_path)
    try:
        sampler.start()
        before = server_stats(port)
        started = time.monotonic()
        if mode == "curl":
            report = run_curl(url, dest, timeout=timeout)
        else:
            report = run_engine(url, dest, connections, batch=batch, timeout=timeout)
        wall = time.monotonic() - started
        sampler.stop_flag.set()
        sampler.join(timeout=2)
        after = server_stats(port)
        bytes_sent = after["bytes_sent"] - before["bytes_sent"]
        row = {
            "scenario": name,
            "mode": mode,
            "connections_arg": connections,
            "wall_sec": round(wall, 3),
            "mean_mb_s": round(bytes_sent / wall / 1e6, 2),
            "worst_5s_mb_s": round(sampler.worst_window(5), 2),
            "connections_opened": after["connections"] - before["connections"],
            "requests": after["requests"] - before["requests"],
            "resets": after["resets"] - before["resets"],
            "cpu_pct": report.get("cpuPct"),
        }
        if batch:
            completed = report.get("outcomes", []).count("completed")
            first_ok = (
                os.path.exists(os.path.join(dest, "file-0.bin"))
                and sha256_file(os.path.join(dest, "file-0.bin"))
                == sha256_range(small, 0, SMALL_SLICE)
            )
            last_ok = (
                os.path.exists(os.path.join(dest, "file-%d.bin" % (batch - 1)))
                and sha256_file(os.path.join(dest, "file-%d.bin" % (batch - 1)))
                == sha256_range(small, (batch - 1) * SMALL_SLICE, SMALL_SLICE)
            )
            row["batch_completed"] = completed
            row["hash_ok"] = completed == batch and first_ok and last_ok
            row["peak_rss_mb"] = round(report.get("peakRssKb", 0) / 1024.0, 1)
            row["progress_events_per_sec"] = round(report.get("eventsPerSec", 0), 2)
            if not row["hash_ok"]:
                row["outcomes"] = report.get("outcomes", [])[:3]
                row["stderr"] = report.get("stderr", "")
        else:
            expected_len = BIG_BYTES if source == "big" else BIG_BYTES // 2
            expected_hash = sha256_range(big, 0, expected_len)
            row["hash_ok"] = (
                report.get("returncode") == 0
                and os.path.exists(dest)
                and sha256_file(dest) == expected_hash
            )
            row["peak_rss_mb"] = (
                round(report.get("peakRssKb", 0) / 1024.0, 1)
                if report.get("peakRssKb")
                else None
            )
            row["progress_events_per_sec"] = (
                round(report.get("eventsPerSec", 0), 2)
                if "eventsPerSec" in report
                else None
            )
            if not row["hash_ok"]:
                row["stderr"] = report.get("stderr", "")
                row["outcomes"] = report.get("outcomes", [])[:2]
        return row
    finally:
        sampler.stop_flag.set()
        try:
            os.killpg(server.pid, signal.SIGKILL)
        except OSError:
            pass
        server.wait(timeout=5)
        shutil.rmtree(out_dir, ignore_errors=True)


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--only", default="")
    parser.add_argument("--json", default="")
    parser.add_argument("--connections", type=int, default=8)
    args = parser.parse_args()

    big, small = ensure_blobs()
    rows = []

    def want(name):
        return not args.only or name in args.only.split(",")

    if want("single_curl"):
        rows.append(
            scenario(
                "single_curl", big, small, ["--ranges", "on"], "/big", 1,
                mode="curl", source="big",
            )
        )
    if want("single_engine"):
        rows.append(
            scenario(
                "single_engine", big, small, ["--ranges", "on"], "/big", 1,
                source="big",
            )
        )
    if want("scaling"):
        n = args.connections
        rows.append(
            scenario(
                "scaling_%d" % n, big, small,
                ["--ranges", "on", "--per-conn-rate", str(2 * 1024 * 1024),
                 "--latency-ms", "80"],
                "/big", n, source="big",
            )
        )
    if want("small_files"):
        rows.append(
            scenario(
                "small_files_2000", big, small,
                ["--ranges", "on"], "/small/{i}", 4, batch=SMALL_COUNT,
                out_name="small-out",
            )
        )
    if want("no_ranges"):
        rows.append(
            scenario(
                "no_ranges", big, small, ["--ranges", "ignore"], "/half", 8,
                source="half",
            )
        )
    if want("flaky"):
        rows.append(
            scenario(
                "flaky", big, small,
                ["--ranges", "on", "--per-conn-rate", str(2 * 1024 * 1024),
                 "--latency-ms", "80", "--reset-prob", "0.02"],
                "/half", args.connections, source="half",
            )
        )

    text = json.dumps(rows, indent=2)
    print(text)
    if args.json:
        with open(args.json, "w") as handle:
            handle.write(text + "\n")


if __name__ == "__main__":
    main()
