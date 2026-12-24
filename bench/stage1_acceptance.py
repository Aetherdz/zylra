#!/usr/bin/env python3
"""Stage 1 acceptance checks for the real IDM engine (dev-only).

Runs the engine-bench driver against bench/server.py and verifies the Stage 1
acceptance criteria that need a real process boundary:

  reset_chaos   -- server resets 30% of responses; download still completes and
                   the SHA-256 matches the source.
  max_conns     -- server allows 4 concurrent connections while the engine asks
                   for 12; download completes without error and the hash matches.
  sigkill       -- 20 rounds of SIGKILL at seeded random moments, then resume;
                   every resumed result matches the source hash. This does NOT
                   simulate power loss; ordering is checked by Rust tests.

Usage:
  python3 bench/stage1_acceptance.py \
      --engine-bin /path/to/engine-bench \
      [--work /tmp/opencode/stage1-acceptance] \
      [--scenarios reset_chaos,max_conns,sigkill] \
      [--kill-rounds 20] \
      [--report bench/stage1-report.json]

The work directory is disposable scratch (large payloads); nothing important is
stored there.
"""
import argparse
import hashlib
import json
import os
import random
import shutil
import subprocess
import sys
import time
import urllib.request
from pathlib import Path

REPO = Path(__file__).resolve().parent.parent
SERVER = Path(__file__).resolve().parent / "server.py"


def sha256(path: Path) -> str:
    digest = hashlib.sha256()
    with path.open("rb") as handle:
        for chunk in iter(lambda: handle.read(1024 * 1024), b""):
            digest.update(chunk)
    return digest.hexdigest()


def make_blob(path: Path, size: int, seed: int) -> str:
    rng = random.Random(seed)
    chunk = 1024 * 1024
    with path.open("wb") as handle:
        remaining = size
        while remaining > 0:
            take = min(chunk, remaining)
            handle.write(rng.randbytes(take) if hasattr(rng, "randbytes") else bytes(
                rng.getrandbits(8) for _ in range(take)
            ))
            remaining -= take
    return sha256(path)


class BenchServer:
    def __init__(self, big: Path, small: Path, work: Path, extra: list):
        self.info = work / "server-info.json"
        if self.info.exists():
            self.info.unlink()
        cmd = [
            sys.executable,
            str(SERVER),
            "--big",
            str(big),
            "--small",
            str(small),
            "--info-file",
            str(self.info),
            *extra,
        ]
        self.proc = subprocess.Popen(
            cmd, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True
        )
        deadline = time.time() + 10
        while time.time() < deadline:
            if self.info.exists():
                try:
                    self.port = json.loads(self.info.read_text())["port"]
                    break
                except (ValueError, KeyError):
                    pass
            if self.proc.poll() is not None:
                out, err = self.proc.communicate()
                raise RuntimeError(f"server exited early: {out} {err}")
            time.sleep(0.05)
        else:
            self.close()
            raise RuntimeError("server did not announce its port")
        self.base = f"http://127.0.0.1:{self.port}"

    def stats(self):
        with urllib.request.urlopen(self.base + "/__stats", timeout=5) as resp:
            return json.loads(resp.read().decode())

    def close(self):
        if self.proc.poll() is None:
            self.proc.terminate()
            try:
                self.proc.wait(timeout=5)
            except subprocess.TimeoutExpired:
                self.proc.kill()
                self.proc.wait()


def run_engine(engine, base, dest: Path, state: Path, connections: int, timeout: int):
    cmd = [
        str(engine),
        "--url",
        base + "/big.bin",
        "--dest",
        str(dest),
        "--connections",
        str(connections),
        "--state",
        str(state),
    ]
    proc = subprocess.run(cmd, capture_output=True, text=True, timeout=timeout)
    report = {}
    for line in reversed(proc.stdout.strip().splitlines()):
        try:
            report = json.loads(line)
            break
        except ValueError:
            continue
    return proc, report


def scenario_reset_chaos(engine, work: Path):
    payload = work / "reset.bin"
    source = make_blob(payload, 16 * 1024 * 1024, 7)
    source_hash = sha256(payload)
    small = work / "small.bin"
    small.write_bytes(b"x" * 1024)
    server = BenchServer(payload, small, work, ["--reset-prob", "0.3"])
    try:
        dest = work / "reset-out.bin"
        state = work / "reset-state.json"
        for leftover in (dest, Path(str(dest) + ".part.seg"), state):
            if leftover.exists():
                leftover.unlink()
        proc, report = run_engine(engine, server.base, dest, state, 8, 120)
        stats = server.stats()
        assert proc.returncode == 0, proc.stderr
        assert report.get("outcomes") == ["completed"], report
        assert dest.exists() and sha256(dest) == source_hash, "hash mismatch"
        assert stats.get("resets", 0) > 0, stats
        return {
            "ok": True,
            "bytes": report.get("bytes"),
            "wallMs": report.get("wallMs"),
            "resets": stats.get("resets"),
            "requests": stats.get("requests"),
        }
    finally:
        server.close()


def scenario_max_conns(engine, work: Path):
    payload = work / "conns.bin"
    make_blob(payload, 16 * 1024 * 1024, 11)
    source_hash = sha256(payload)
    small = work / "small.bin"
    small.write_bytes(b"x" * 1024)
    server = BenchServer(
        payload,
        small,
        work,
        ["--max-conns", "4", "--status-code", "429", "--retry-after", "1"],
    )
    try:
        dest = work / "conns-out.bin"
        state = work / "conns-state.json"
        for leftover in (dest, Path(str(dest) + ".part.seg"), state):
            if leftover.exists():
                leftover.unlink()
        proc, report = run_engine(engine, server.base, dest, state, 12, 180)
        stats = server.stats()
        assert proc.returncode == 0, proc.stderr
        assert report.get("outcomes") == ["completed"], report
        assert dest.exists() and sha256(dest) == source_hash, "hash mismatch"
        return {
            "ok": True,
            "bytes": report.get("bytes"),
            "wallMs": report.get("wallMs"),
            "rejectedConnections": stats.get("rejected_connections"),
            "failures": stats.get("failures"),
            "requests": stats.get("requests"),
        }
    finally:
        server.close()


def scenario_sigkill(engine, work: Path, rounds: int):
    payload = work / "kill.bin"
    size = 8 * 1024 * 1024
    make_blob(payload, size, 23)
    source_hash = sha256(payload)
    small = work / "small.bin"
    small.write_bytes(b"x" * 1024)
    rng = random.Random(20261224)
    results = []
    # One server for all rounds; per-conn pacing keeps each round long enough
    # to kill mid-transfer while still finishing quickly on resume.
    server = BenchServer(
        payload,
        small,
        work,
        ["--per-conn-rate", str(384 * 1024), "--ranges", "on"],
    )
    try:
        for index in range(rounds):
            dest = work / f"kill-out-{index}.bin"
            state = work / f"kill-state-{index}.json"
            for leftover in (dest, Path(str(dest) + ".part.seg"), state):
                if leftover.exists():
                    leftover.unlink()
            delay = rng.uniform(0.4, 3.0)
            cmd = [
                str(engine),
                "--url",
                server.base + "/big.bin",
                "--dest",
                str(dest),
                "--connections",
                "6",
                "--state",
                str(state),
            ]
            child = subprocess.Popen(cmd, stdout=subprocess.PIPE, stderr=subprocess.PIPE)
            time.sleep(delay)
            if child.poll() is None:
                child.send_signal(9)
                child.wait(timeout=10)
                killed = True
            else:
                killed = False
            saved = []
            if state.exists():
                try:
                    saved = json.loads(state.read_text())
                except ValueError:
                    saved = []
            # Anything recorded as durable must be inside its segment and not
            # exceed the file size; parsed state is what the engine will trust.
            for record in saved:
                length = record.get("end", 0) - record.get("start", 0) + 1
                assert 0 <= record.get("downloaded", 0) <= length, record
                assert record.get("downloaded", 0) <= size, record
            proc, report = run_engine(engine, server.base, dest, state, 6, 180)
            assert proc.returncode == 0, proc.stderr
            assert report.get("outcomes") == ["completed"], (index, report)
            assert dest.exists(), f"round {index}: missing output"
            actual = sha256(dest)
            assert actual == source_hash, f"round {index}: hash mismatch"
            results.append(
                {
                    "round": index,
                    "delay": round(delay, 3),
                    "killed": killed,
                    "savedSegments": len(saved),
                    "savedBytes": sum(r.get("downloaded", 0) for r in saved),
                    "resumed": bool(report.get("resumed")),
                    "bytes": report.get("bytes"),
                }
            )
            for leftover in (dest, Path(str(dest) + ".part.seg"), Path(str(dest) + ".part")):
                if leftover.exists():
                    leftover.unlink()
        return {
            "ok": True,
            "rounds": rounds,
            "resumedRounds": sum(1 for r in results if r["resumed"]),
            "results": results,
        }
    finally:
        server.close()


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument(
        "--engine-bin",
        default=os.environ.get(
            "ENGINE_BIN", str(REPO / "bench/engine-bench/target/release/engine-bench")
        ),
    )
    parser.add_argument(
        "--work",
        default=os.environ.get("STAGE1_WORK", "/tmp/opencode/stage1-acceptance"),
    )
    parser.add_argument(
        "--scenarios",
        default="reset_chaos,max_conns,sigkill",
    )
    parser.add_argument("--kill-rounds", type=int, default=20)
    parser.add_argument("--report", default="")
    args = parser.parse_args()
    engine = Path(args.engine_bin).resolve()
    if not engine.exists():
        raise SystemExit(f"engine binary not found: {engine}")
    work = Path(args.work)
    work.mkdir(parents=True, exist_ok=True)
    if args.scenarios == "all":
        names = ["reset_chaos", "max_conns", "sigkill"]
    else:
        names = [name.strip() for name in args.scenarios.split(",") if name.strip()]
    report = {"engine": str(engine), "work": str(work), "scenarios": {}}
    failed = False
    for name in names:
        started = time.time()
        try:
            if name == "reset_chaos":
                result = scenario_reset_chaos(engine, work)
            elif name == "max_conns":
                result = scenario_max_conns(engine, work)
            elif name == "sigkill":
                result = scenario_sigkill(engine, work, args.kill_rounds)
            else:
                raise SystemExit(f"unknown scenario: {name}")
            result["wallSec"] = round(time.time() - started, 2)
            report["scenarios"][name] = result
            print(f"[PASS] {name}: {json.dumps(result)[:400]}")
        except Exception as error:  # noqa: BLE001 - report and continue
            failed = True
            report["scenarios"][name] = {
                "ok": False,
                "error": str(error),
                "wallSec": round(time.time() - started, 2),
            }
            print(f"[FAIL] {name}: {error}")
    if args.report:
        Path(args.report).write_text(json.dumps(report, indent=2))
    print(json.dumps({"ok": not failed, "scenarios": list(report["scenarios"])}))
    raise SystemExit(1 if failed else 0)


if __name__ == "__main__":
    main()
