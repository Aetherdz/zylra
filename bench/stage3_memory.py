#!/usr/bin/env python3
"""Stage 3 real-memory measurement harness (Linux PSS, release app).

Measures the current Zylra app against the read-only reference numbers in
``docs/perf/memory-baseline.md`` using ``scripts/measure-memory`` (PSS from
``/proc/<pid>/smaps_rollup``; never RSS and never synthetic/fabricated data).
The measured process set includes the app process tree (WebKit processes),
the separately launched ``zylra-host`` sidecar (the browser-launched bridge
host, role ``bridge-host``), and external tool children such as yt-dlp/ffmpeg.

Scenarios (select with ``--scenarios``; default is all six core scenarios):

  idle       Window open, wait 8 s, sample 20 x 0.5 s (10 s).
  hidden     ``--hidden`` launch with no window: no WebKit renderer may exist.
             By default also checks close-to-tray: launch visible with
             ``minimize_to_tray=1``, close the window, wait until the renderer
             exits and the app stays alive, then sample. Disable that variant
             with ``--no-tray-close``.
  downloads  3 active direct downloads from ``bench/server.py`` with
             ``--per-conn-rate 100000``; wait for 3 ``downloading`` rows, sample.
  history    Two fresh homes, both with the History tab open (Ctrl+2) and a
             20 s settle: empty History tab vs 10,000 history rows. The only
             numeric history criterion is ``delta <= +30 MiB``; the newer
             Phase 1 history reference numbers are recorded for context only.
  ytdlp      Three queued yt-dlp jobs (managed ``<app-data>/bin/yt-dlp`` and
             ``<app-data>/bin/ffmpeg``, per-row template ``video-N.%(ext)s``,
             ``--per-conn-rate 300000``). Current app code caps yt-dlp at 2
             concurrent jobs; the harness waits for at least 2 running jobs
             (+ the remaining queued) and reports that honestly. If no
             runnable yt-dlp binary is found the scenario is ``passed: false``
             with the probe errors, never a fake pass.
  7z         One completed queue row pointing at a 256 MiB random file and one
             pending ``archive_jobs`` row (``format='sevenz'``) linked through
             ``archive_job_items``; wait for ``archive_jobs.state='running'``
             and sample 10 s.
  fragments  Optional ``concurrent_fragments`` sweep (default 4, 8, 16) of the
             same three-job yt-dlp scenario. Enable with ``--fragments`` or by
             naming ``fragments`` in ``--scenarios``.

Result fields: every scenario has ``baseline``, ``after``, ``delta``,
``threshold``, ``passed`` and ``reason``. Values are MiB of PSS. For documented
scenarios the baseline is the Phase 0 median and ``threshold`` is the allowed
positive delta up to the top of the documented run range (for example idle:
baseline 224.4, max 226.1 -> threshold 0.17 MiB? see exact table below, stored
with full precision from the doc). The History scenario measures its own
baseline (empty History tab) and uses the explicit +30 MiB delta threshold.
``threshold`` is always the maximum allowed ``after - baseline`` in MiB;
``limit_mib`` is ``baseline + threshold``.

Only real runs count: a missing app binary, host sidecar, runnable yt-dlp,
server failure, partial measurement, missing bridge-host, or a measurement that
does not match the requested sample count yields ``passed: false`` (with
``after: null`` where no complete measurement exists).

Requirements: release Zylra build with Tauri's ``custom-protocol`` feature and
built frontend assets, Xvfb, openbox, xdotool, scrot optional, and a runnable
yt-dlp + ffmpeg for the yt-dlp scenarios. Use ``--app-bin`` or ``ZYLRA_BIN`` to
point at the binary (default ``src-tauri/target/release/zylra``). Host sidecar
override: ``--host-bin`` or ``ZYLRA_HOST``. Managed tool source overrides:
``--yt-dlp-bin`` / ``ZYLRA_YTDLP`` and ``--ffmpeg-bin`` / ``ZYLRA_FFMPEG``.
"""
from __future__ import annotations

import argparse
import json
import os
import re
import shutil
import signal
import sqlite3
import subprocess
import sys
import tempfile
import time
import urllib.request
from dataclasses import dataclass, field
from datetime import datetime, timezone
from pathlib import Path
from typing import Any, Callable, Iterable, Optional

sys.path.insert(0, str(Path(__file__).resolve().parent))
import phase1_progress as p1  # noqa: E402

REPO = p1.REPO
MEASURE = REPO / "scripts" / "measure-memory"
DISPLAY = p1.DISPLAY
BRIDGE = p1.BRIDGE
BENCH_PORT = p1.BENCH_PORT
MIB = 1024 * 1024
DOC_PATH = REPO / "docs" / "perf" / "memory-baseline.md"

DEFAULT_BIN = REPO / "src-tauri" / "target" / "release" / "zylra"
DEFAULT_WORK = Path(
    os.environ.get(
        "ZYLRA_STAGE3_WORK",
        str(Path(tempfile.gettempdir()) / "zylra-stage3-memory"),
    )
)
DEFAULT_SAMPLES = 20
DEFAULT_INTERVAL = 0.5
IDLE_SETTLE = 8.0
HIDDEN_SETTLE = 5.0
HISTORY_SETTLE = 20.0
DOWNLOAD_SETTLE = 2.0
YTDLP_SETTLE = 1.5
HISTORY_ROWS = 10_000
HISTORY_DELTA_THRESHOLD_MIB = 30.0
YTDLP_JOBS = 3
FRAGMENT_VALUES_DEFAULT = (4, 8, 16)
SEVENZ_BYTES = 256 * MIB
BENCH_BIG_BYTES = 300 * MIB
BENCH_SMALL_BYTES = 10 * MIB
DOWNLOAD_RATE = 100_000
YTDLP_RATE = 300_000
CORE_SCENARIOS = ("idle", "hidden", "downloads", "history", "ytdlp", "7z")
SCENARIO_ALIASES = {
    "7zip": "7z",
    "archive": "7z",
    "archive7z": "7z",
    "sevenz": "7z",
    "yt-dlp": "ytdlp",
    "tray": "hidden",
    "fragment": "fragments",
}

# Read-only fallback values transcribed from docs/perf/memory-baseline.md
# ("Zylra 0.6.3 results", lines 78-84, and "Phase 1: History view windowing").
# load_doc_reference() re-reads the document and replaces these with the
# values currently printed there; the document is never modified.
DOC_CASE_SPECS = {
    "idle": {
        "number": 1,
        "label": "Window open, idle",
        "median_mib": 224.4,
        "min_mib": 223.5,
        "max_mib": 226.1,
        "doc_line": 78,
    },
    "hidden": {
        "number": 2,
        "label": "Hidden in tray",
        "median_mib": 49.5,
        "min_mib": 49.2,
        "max_mib": 49.6,
        "doc_line": 79,
    },
    "downloads": {
        "number": 3,
        "label": "3 active direct downloads",
        "median_mib": 254.5,
        "min_mib": 251.8,
        "max_mib": 254.9,
        "doc_line": 80,
    },
    "history_old": {
        "number": 5,
        "label": "History with 10,000 items",
        "median_mib": 955.7,
        "min_mib": 954.8,
        "max_mib": 956.0,
        "doc_line": 82,
    },
    "ytdlp": {
        "number": 6,
        "label": "3 concurrent yt-dlp jobs",
        "median_mib": 369.5,
        "min_mib": 366.9,
        "max_mib": 370.3,
        "doc_line": 83,
    },
    "7z": {
        "number": 7,
        "label": "7z of 256 MiB file",
        "median_mib": 327.6,
        "min_mib": 326.6,
        "max_mib": 330.3,
        "doc_line": 84,
    },
}
PHASE1_HISTORY_FALLBACK_MIB = 229.4
PHASE1_IDLE_CONTROL_FALLBACK_MIB = 221.4


def load_doc_reference() -> dict[str, Any]:
    """Read the reference table/Phase 1 numbers from the doc (read-only)."""
    cases = {name: dict(spec) for name, spec in DOC_CASE_SPECS.items()}
    phase1_history = PHASE1_HISTORY_FALLBACK_MIB
    phase1_idle_control = PHASE1_IDLE_CONTROL_FALLBACK_MIB
    parsed_cases = 0
    parsed_phase1 = 0
    text = ""
    try:
        text = DOC_PATH.read_text(encoding="utf-8")
    except OSError:
        pass
    if text:
        for name, spec in DOC_CASE_SPECS.items():
            pattern = re.compile(
                rf"^\|\s*{spec['number']}\s*\|\s*{re.escape(spec['label'])}\s*\|\s*"
                rf"([0-9]+(?:\.[0-9]+)?)\s*\|\s*"
                rf"([0-9]+(?:\.[0-9]+)?)\s*[–-]\s*([0-9]+(?:\.[0-9]+)?)\s*\|\s*",
                re.MULTILINE,
            )
            match = pattern.search(text)
            if not match:
                continue
            cases[name] = {
                **spec,
                "median_mib": float(match.group(1)),
                "min_mib": float(match.group(2)),
                "max_mib": float(match.group(3)),
            }
            parsed_cases += 1
        match = re.search(
            r"Median of the three run medians:\s*\*\*([0-9]+(?:\.[0-9]+)?)\s*MiB\*\*",
            text,
        )
        if match:
            phase1_history = float(match.group(1))
            parsed_phase1 += 1
        match = re.search(
            r"same-session idle control.*?measured\s+([0-9]+(?:\.[0-9]+)?)\s+MiB",
            text,
            re.DOTALL,
        )
        if match:
            phase1_idle_control = float(match.group(1))
            parsed_phase1 += 1
    if parsed_cases == len(DOC_CASE_SPECS) and parsed_phase1 == 2:
        source = "docs/perf/memory-baseline.md"
    elif parsed_cases or parsed_phase1:
        source = "docs/perf/memory-baseline.md (partial parse + embedded fallback)"
    else:
        source = "embedded fallback constants from docs/perf/memory-baseline.md"
    for case in cases.values():
        case["threshold_mib"] = round(case["max_mib"] - case["median_mib"], 2)
        case["limit_mib"] = case["max_mib"]
    return {
        "path": "docs/perf/memory-baseline.md",
        "source": source,
        "parsed_cases": parsed_cases,
        "phase0": cases,
        "phase1": {
            "history_10k_mib": phase1_history,
            "history_idle_control_mib": phase1_idle_control,
        },
        "history_10k_old_mib": cases["history_old"]["median_mib"],
        "history_delta_threshold_mib": HISTORY_DELTA_THRESHOLD_MIB,
    }


REFERENCE = load_doc_reference()


def round_mib(value: Optional[float], digits: int = 2) -> Optional[float]:
    if value is None:
        return None
    return round(float(value), digits)


def utc_now() -> str:
    return datetime.now(timezone.utc).isoformat()


def read_tail(path: Path, limit: int = 700) -> str:
    try:
        text = path.read_text(encoding="utf-8", errors="replace").strip()
    except OSError:
        return ""
    return text[-limit:]


class ScenarioError(RuntimeError):
    """A scenario could not produce a valid measurement or assertion."""


def scenario_reference(name: str) -> dict[str, Any]:
    return REFERENCE["phase0"][name]


def result_for_doc_scenario(name: str) -> dict[str, Any]:
    ref = scenario_reference(name)
    spec = DOC_CASE_SPECS[name]
    return {
        "scenario": name,
        "metric": "pss_mib",
        "baseline": ref["median_mib"],
        "after": None,
        "delta": None,
        "threshold": ref["threshold_mib"],
        "threshold_kind": "max_delta_mib",
        "limit_mib": ref["limit_mib"],
        "passed": False,
        "reason": None,
        "reference": {
            "source": REFERENCE["source"],
            "doc_path": REFERENCE["path"],
            "label": spec["label"],
            "median_mib": ref["median_mib"],
            "range_mib": [ref["min_mib"], ref["max_mib"]],
        },
        "measurements": {},
        "raw_reports": [],
    }


DEFAULT_JSON = REPO / "docs" / "perf" / "stage3-memory.json"
DOWNLOAD_JOBS = 3
SETTLE_DEFAULTS = {
    "idle": IDLE_SETTLE,
    "hidden": HIDDEN_SETTLE,
    "history": HISTORY_SETTLE,
    "downloads": DOWNLOAD_SETTLE,
    "ytdlp": YTDLP_SETTLE,
    "tray_close": 1.0,
    "7z": 0.0,
}
SETTLE_KEY_ALIASES = {
    "7zip": "7z",
    "archive": "7z",
    "sevenz": "7z",
    "tray": "tray_close",
}


@dataclass
class Config:
    app_bin: Path
    host_bin: Path
    yt_dlp_bin: Optional[Path]
    ffmpeg_bin: Optional[Path]
    work_dir: Path
    json_out: Path
    samples: int = DEFAULT_SAMPLES
    interval: float = DEFAULT_INTERVAL
    timeout: float = 30.0
    settles: dict[str, float] = field(default_factory=lambda: dict(SETTLE_DEFAULTS))
    fragment_values: tuple[int, ...] = FRAGMENT_VALUES_DEFAULT
    keep: bool = False
    no_tray_close: bool = False

    def settle(self, key: str) -> float:
        return float(self.settles.get(key, SETTLE_DEFAULTS[key]))


@dataclass
class RunContext:
    run_id: str
    run_dir: Path
    homes_dir: Path
    logs_dir: Path

    def report_path(self, name: str) -> Path:
        return self.run_dir / f"{name}.report.json"


# ---------------------------------------------------------------------------
# Pure argument / configuration helpers (importable without side effects)
# ---------------------------------------------------------------------------


def normalize_scenario_name(raw: str) -> str:
    key = str(raw).strip().lower()
    if not key:
        raise ValueError("empty scenario name")
    key = SCENARIO_ALIASES.get(key, key)
    valid = (*CORE_SCENARIOS, "fragments")
    if key not in valid:
        raise ValueError(
            f"unknown scenario {raw!r}; valid: {', '.join(valid)} "
            f"(aliases: {', '.join(sorted(SCENARIO_ALIASES))})"
        )
    return key


def parse_scenarios(raw: Optional[str], fragments: bool = False) -> list[str]:
    text = raw if raw is not None else ",".join(CORE_SCENARIOS)
    names: list[str] = []
    for part in text.split(","):
        part = part.strip()
        if not part:
            continue
        name = normalize_scenario_name(part)
        if name not in names:
            names.append(name)
    if fragments and "fragments" not in names:
        names.append("fragments")
    if not names:
        raise ValueError("no scenarios selected")
    return names


def parse_fragment_values(raw: Optional[str]) -> tuple[int, ...]:
    text = (
        raw
        if raw is not None and raw.strip()
        else ",".join(str(value) for value in FRAGMENT_VALUES_DEFAULT)
    )
    values: list[int] = []
    for part in text.split(","):
        piece = part.strip()
        if not piece:
            raise ValueError("empty value in --fragment-values")
        try:
            value = int(piece)
        except ValueError as exc:
            raise ValueError(
                f"invalid fragment value {piece!r}; expected integer 1..32"
            ) from exc
        if not 1 <= value <= 32:
            raise ValueError(
                f"invalid fragment value {value}; concurrent fragments must be 1..32"
            )
        if value not in values:
            values.append(value)
    if not values:
        raise ValueError("no fragment values")
    return tuple(values)


def normalize_settle_key(raw: str) -> str:
    key = raw.strip().lower().replace("-", "_")
    key = SETTLE_KEY_ALIASES.get(key, key)
    if key not in SETTLE_DEFAULTS:
        raise ValueError(
            f"unknown settle key {raw!r}; valid: {', '.join(SETTLE_DEFAULTS)}"
        )
    return key


def parse_settle_overrides(raw: Optional[str]) -> dict[str, float]:
    text = (raw or "").strip()
    overrides: dict[str, float] = {}
    if not text:
        return overrides
    for part in text.split(","):
        piece = part.strip()
        if not piece:
            continue
        if "=" not in piece:
            raise ValueError(
                f"invalid settle override {piece!r}; expected key=seconds"
            )
        key_raw, value_raw = piece.split("=", 1)
        key = normalize_settle_key(key_raw)
        try:
            seconds = float(value_raw.strip())
        except ValueError as exc:
            raise ValueError(
                f"invalid settle seconds in {piece!r}; expected a number"
            ) from exc
        if not (seconds >= 0.0) or seconds > 3600.0:
            raise ValueError(
                f"settle seconds for {key} must be between 0 and 3600 (got {value_raw!r})"
            )
        overrides[key] = seconds
    return overrides


# ---------------------------------------------------------------------------
# Pure measurement evaluation helpers
# ---------------------------------------------------------------------------


def _bytes_to_mib(summary: dict[str, Any], key: str) -> Optional[float]:
    value = summary.get(key)
    if isinstance(value, bool) or not isinstance(value, (int, float)):
        return None
    return round_mib(float(value) / MIB, 2)


def summarize_measurement(
    report: dict[str, Any], requested_samples: int, interval: float
) -> dict[str, Any]:
    summary = report.get("summary")
    if not isinstance(summary, dict):
        summary = {}
    roles_bytes = summary.get("median_by_role")
    if not isinstance(roles_bytes, dict):
        roles_bytes = {}
    roles_mib = {
        str(role): round_mib(float(value) / MIB, 2)
        for role, value in sorted(roles_bytes.items())
        if isinstance(value, (int, float)) and not isinstance(value, bool)
    }
    processes: list[dict[str, Any]] = []
    raw_processes = summary.get("median_processes")
    if isinstance(raw_processes, list):
        for proc in raw_processes:
            if not isinstance(proc, dict):
                continue
            median_bytes = proc.get("median_bytes")
            max_bytes = proc.get("max_bytes")
            processes.append(
                {
                    "pid": proc.get("pid"),
                    "name": proc.get("name"),
                    "role": proc.get("role"),
                    "median_mib": round_mib(float(median_bytes) / MIB, 2)
                    if isinstance(median_bytes, (int, float))
                    else None,
                    "max_mib": round_mib(float(max_bytes) / MIB, 2)
                    if isinstance(max_bytes, (int, float))
                    else None,
                    "median_cpu_percent": proc.get("median_cpu_percent"),
                }
            )
    selection = report.get("selection")
    if not isinstance(selection, dict):
        selection = {}
    return {
        "requested_samples": requested_samples,
        "sample_count": summary.get("sample_count"),
        "interval_sec": interval,
        "duration_sec": report.get("duration_sec"),
        "metric": report.get("metric"),
        "platform": report.get("platform"),
        "median_mib": _bytes_to_mib(summary, "median_total_bytes"),
        "mean_mib": _bytes_to_mib(summary, "mean_total_bytes"),
        "min_mib": _bytes_to_mib(summary, "min_total_bytes"),
        "max_mib": _bytes_to_mib(summary, "max_total_bytes"),
        "median_bytes": summary.get("median_total_bytes"),
        "roles_mib": roles_mib,
        "ui_cpu_percent": summary.get("median_ui_cpu_percent"),
        "total_cpu_percent": summary.get("median_total_cpu_percent"),
        "processes": processes,
        "selected_pids": selection.get("pids"),
        "roots": selection.get("roots"),
    }


def _count_ytdlp_processes(processes: list[dict[str, Any]]) -> int:
    count = 0
    for proc in processes:
        if not isinstance(proc, dict):
            continue
        role = proc.get("role")
        if role == "tool:yt-dlp":
            count += 1
            continue
        if role in ("helper", "tool:yt-dlp"):
            command = str(proc.get("command") or "").lower()
            name = str(proc.get("name") or "").lower()
            if "yt-dlp" in command or "yt-dlp" in name:
                count += 1
    return count


def evaluate_measurement(
    report: Optional[dict[str, Any]],
    expected_samples: int,
    *,
    required_roles: tuple[str, ...] = ("app", "bridge-host"),
    forbidden_roles: tuple[str, ...] = (),
    expected_app_pid: Optional[int] = None,
    expected_host_pid: Optional[int] = None,
    min_ytdlp_processes: int = 0,
) -> list[str]:
    """Validate a measure-memory report; return a list of problems (empty = ok)."""
    if not isinstance(report, dict):
        return ["no measurement report produced"]
    problems: list[str] = []
    if report.get("schema") != 1:
        problems.append(f"unexpected report schema {report.get('schema')!r}")
    if report.get("platform") != "linux":
        problems.append(f"measurement platform is {report.get('platform')!r}, not linux")
    if report.get("metric") != "pss":
        problems.append(f"measurement metric is {report.get('metric')!r}, not Linux PSS")
    samples = report.get("samples")
    if not isinstance(samples, list):
        problems.append("report has no samples list")
        samples = []
    if len(samples) != expected_samples:
        problems.append(
            f"expected {expected_samples} samples, got {len(samples)}"
        )
    summary = report.get("summary")
    if not isinstance(summary, dict):
        problems.append("report summary missing")
        summary = {}
    if summary.get("sample_count") != expected_samples:
        problems.append(
            f"summary.sample_count is {summary.get('sample_count')!r}, expected {expected_samples}"
        )
    roles = summary.get("median_by_role")
    if not isinstance(roles, dict) or not roles:
        problems.append("summary.median_by_role missing or empty")
        roles = {}
    for role in required_roles:
        value = roles.get(role, 0)
        if not isinstance(value, (int, float)) or value <= 0:
            problems.append(f"required process role missing from measurement: {role}")
    for role in forbidden_roles:
        value = roles.get(role, 0)
        if isinstance(value, (int, float)) and value > 0:
            problems.append(f"forbidden process role present in measurement: {role}")

    missing_app: list[int] = []
    missing_host: list[int] = []
    extra_hosts: set[int] = set()
    forbidden_seen: set[str] = set()
    ytdlp_counts: list[int] = []
    for index, sample in enumerate(samples):
        if not isinstance(sample, dict):
            problems.append(f"sample {index} is not an object")
            continue
        processes = sample.get("processes")
        if not isinstance(processes, list) or not processes:
            problems.append(f"sample {index} has no processes")
            continue
        total = sample.get("total_bytes")
        if isinstance(total, bool) or not isinstance(total, (int, float)) or total <= 0:
            problems.append(f"sample {index} has invalid total_bytes {total!r}")
        by_pid = {
            proc.get("pid"): proc for proc in processes if isinstance(proc, dict)
        }
        if expected_app_pid is not None:
            proc = by_pid.get(expected_app_pid)
            if not isinstance(proc, dict) or proc.get("role") != "app":
                missing_app.append(index)
        if expected_host_pid is not None:
            proc = by_pid.get(expected_host_pid)
            if not isinstance(proc, dict) or proc.get("role") != "bridge-host":
                missing_host.append(index)
            for pid, other in by_pid.items():
                if pid != expected_host_pid and isinstance(other, dict) and other.get("role") == "bridge-host":
                    if isinstance(pid, int):
                        extra_hosts.add(pid)
        for proc in by_pid.values():
            if not isinstance(proc, dict):
                continue
            role = str(proc.get("role") or "")
            if role in forbidden_roles:
                forbidden_seen.add(role)
        if min_ytdlp_processes:
            ytdlp_counts.append(_count_ytdlp_processes([p for p in processes if isinstance(p, dict)]))
    if missing_app:
        problems.append(
            f"app pid {expected_app_pid} missing or not role app in sample(s) {missing_app[:5]}"
            + (" ..." if len(missing_app) > 5 else "")
        )
    if missing_host:
        problems.append(
            f"launched zylra-host pid {expected_host_pid} missing or not role bridge-host in sample(s) {missing_host[:5]}"
            + (" ..." if len(missing_host) > 5 else "")
        )
    if extra_hosts:
        problems.append(
            "measurement includes other bridge-host process(es) besides the launched host: "
            + ", ".join(str(pid) for pid in sorted(extra_hosts))
        )
    if forbidden_seen:
        problems.append(
            "forbidden process role seen in sample processes: "
            + ", ".join(sorted(forbidden_seen))
        )
    if min_ytdlp_processes:
        if not ytdlp_counts:
            problems.append("no samples available to verify yt-dlp child processes")
        else:
            if ytdlp_counts[-1] < min_ytdlp_processes:
                problems.append(
                    f"expected at least {min_ytdlp_processes} running yt-dlp process(es) in final sample, saw {ytdlp_counts[-1]}"
                )
            if any(count == 0 for count in ytdlp_counts):
                problems.append("yt-dlp child processes were absent in at least one sample")
    return problems


def apply_doc_measurement(
    result: dict[str, Any],
    report: Optional[dict[str, Any]],
    problems: list[str],
    raw_path: Optional[Path],
    *,
    requested_samples: int,
    interval: float,
    extra_failures: Optional[list[str]] = None,
    notes: Optional[list[str]] = None,
) -> None:
    """Apply a validated doc-scenario measurement to its result dict in place."""
    extra = list(extra_failures or [])
    note_list = list(notes or [])
    measurements = result.setdefault("measurements", {})
    if raw_path is not None:
        result.setdefault("raw_reports", []).append(str(raw_path))
    if isinstance(report, dict):
        summary = summarize_measurement(report, requested_samples, interval)
        measurements.update(summary)
        measurements["raw_report"] = str(raw_path) if raw_path is not None else None
    if problems or not isinstance(report, dict):
        result["passed"] = False
        result["after"] = None
        result["delta"] = None
        messages = list(problems) if problems else ["no measurement report produced"]
        if extra:
            messages.extend(extra)
        result["reason"] = "; ".join(messages)
        measurements["validation_errors"] = list(problems)
        if extra:
            measurements["assertion_failures"] = extra
        return
    summary = report.get("summary") if isinstance(report.get("summary"), dict) else {}
    median_bytes = summary.get("median_total_bytes")
    if (
        isinstance(median_bytes, bool)
        or not isinstance(median_bytes, (int, float))
        or median_bytes <= 0
    ):
        result["passed"] = False
        result["after"] = None
        result["delta"] = None
        result["reason"] = "measurement summary has no valid median_total_bytes"
        measurements["validation_errors"] = list(problems)
        return
    after_raw = float(median_bytes) / MIB
    baseline = float(result["baseline"])
    threshold = float(result["threshold"])
    delta_raw = after_raw - baseline
    within_threshold = delta_raw <= threshold + 1e-9
    result["after"] = round_mib(after_raw, 2)
    result["delta"] = round_mib(delta_raw, 2)
    measurements["validation_errors"] = list(problems)
    measurements["assertion_failures"] = extra
    result["passed"] = bool(within_threshold and not extra)
    if not within_threshold:
        reason = (
            f"PSS median {after_raw:.2f} MiB exceeds baseline {baseline:.2f} + "
            f"threshold {threshold:.2f} MiB (limit {result.get('limit_mib')} MiB; "
            f"delta {delta_raw:+.2f} MiB)"
        )
        if extra:
            reason += "; " + "; ".join(extra)
        result["reason"] = reason
    elif extra:
        result["reason"] = "measurement complete but assertion failed: " + "; ".join(extra)
    else:
        reason = (
            f"PSS median {after_raw:.2f} MiB within baseline {baseline:.2f} + "
            f"{threshold:.2f} MiB (limit {result.get('limit_mib')} MiB; "
            f"delta {delta_raw:+.2f} MiB)"
        )
        if note_list:
            reason += "; " + "; ".join(note_list)
        result["reason"] = reason


def result_for_history() -> dict[str, Any]:
    return {
        "scenario": "history",
        "metric": "pss_mib",
        "baseline": None,
        "after": None,
        "delta": None,
        "threshold": HISTORY_DELTA_THRESHOLD_MIB,
        "threshold_kind": "max_delta_mib",
        "limit_mib": None,
        "passed": False,
        "reason": None,
        "reference": {
            "source": REFERENCE["source"],
            "doc_path": REFERENCE["path"],
            "criterion": "history_10k_median - empty_history_tab_median <= +30 MiB",
            "threshold_mib": HISTORY_DELTA_THRESHOLD_MIB,
            "phase1_history_10k_mib": REFERENCE["phase1"]["history_10k_mib"],
            "phase1_idle_control_mib": REFERENCE["phase1"]["history_idle_control_mib"],
            "phase0_history_10k_old_mib": REFERENCE["history_10k_old_mib"],
            "note": "Phase 1 numbers are context only; not a pass/fail target",
        },
        "measurements": {},
        "raw_reports": [],
    }


def result_for_fragments() -> dict[str, Any]:
    return {
        "scenario": "fragments",
        "metric": "pss_mib",
        "baseline": None,
        "after": None,
        "delta": None,
        "threshold": None,
        "threshold_kind": "diagnostic_sweep",
        "limit_mib": None,
        "passed": False,
        "reason": None,
        "reference": {
            "source": REFERENCE["source"],
            "doc_path": REFERENCE["path"],
            "fragment_values": list(FRAGMENT_VALUES_DEFAULT),
            "note": "Diagnostic concurrent_fragments sweep; no pass/fail threshold in the docs.",
        },
        "measurements": {"fragments": []},
        "raw_reports": [],
    }


def _history_half_valid(
    half: dict[str, Any],
) -> tuple[Optional[float], list[str]]:
    problems = list(half.get("problems") or [])
    report = half.get("report")
    if not isinstance(report, dict):
        if not problems:
            problems.append("no measurement report produced")
        return None, problems
    summary = report.get("summary")
    median_bytes = summary.get("median_total_bytes") if isinstance(summary, dict) else None
    if (
        isinstance(median_bytes, bool)
        or not isinstance(median_bytes, (int, float))
        or median_bytes <= 0
    ):
        problems.append("measurement summary has no valid median_total_bytes")
        return None, problems
    return float(median_bytes) / MIB, problems


def apply_history_measurement(
    result: dict[str, Any],
    empty_half: dict[str, Any],
    rows_half: dict[str, Any],
    *,
    requested_samples: int,
    interval: float,
) -> None:
    measurements = result.setdefault("measurements", {})
    raw_reports = result.setdefault("raw_reports", [])
    for label, half in (
        ("empty_history_tab", empty_half),
        ("history_10k", rows_half),
    ):
        report = half.get("report")
        raw_path = half.get("raw_path")
        problems = list(half.get("problems") or [])
        if raw_path is not None and str(raw_path) not in raw_reports:
            raw_reports.append(str(raw_path))
        entry: dict[str, Any] = {}
        if isinstance(report, dict):
            entry.update(summarize_measurement(report, requested_samples, interval))
            entry["raw_report"] = str(raw_path) if raw_path is not None else None
        entry["validation_errors"] = problems
        if half.get("history_rows") is not None:
            entry["history_rows"] = half.get("history_rows")
        if half.get("notes"):
            entry["notes"] = list(half.get("notes") or [])
        measurements[label] = entry

    empty_mib, empty_problems = _history_half_valid(empty_half)
    rows_mib, rows_problems = _history_half_valid(rows_half)
    threshold = float(HISTORY_DELTA_THRESHOLD_MIB)
    if empty_mib is not None:
        result["baseline"] = round_mib(empty_mib, 2)
        result["limit_mib"] = round_mib(empty_mib + threshold, 2)
    if rows_mib is not None:
        result["after"] = round_mib(rows_mib, 2)
    result["passed"] = False
    if empty_mib is not None and rows_mib is not None:
        delta_raw = rows_mib - empty_mib
        result["delta"] = round_mib(delta_raw, 2)
        if delta_raw <= threshold + 1e-9:
            result["passed"] = True
            result["reason"] = (
                f"History tab delta {delta_raw:+.2f} MiB <= +{threshold:.0f} MiB threshold "
                f"(empty tab {empty_mib:.2f} MiB, 10,000 rows {rows_mib:.2f} MiB)"
            )
        else:
            result["reason"] = (
                f"History tab delta {delta_raw:+.2f} MiB exceeds +{threshold:.0f} MiB threshold "
                f"(empty tab {empty_mib:.2f} MiB, 10,000 rows {rows_mib:.2f} MiB)"
            )
        return
    result["delta"] = None
    reasons: list[str] = []
    if empty_problems:
        reasons.append("empty History tab run failed: " + "; ".join(empty_problems))
    if rows_problems:
        reasons.append("10,000-row History run failed: " + "; ".join(rows_problems))
    if not reasons:
        reasons.append("history baseline or 10,000-row measurement incomplete")
    result["reason"] = "; ".join(reasons)


# ---------------------------------------------------------------------------
# Process, filesystem and wait helpers
# ---------------------------------------------------------------------------


def app_data_dir(home: Path) -> Path:
    return home / ".local" / "share" / "app.zylra.desktop"


def db_path(home: Path) -> Path:
    return app_data_dir(home) / "zylra.db"


def _safe_rmtree(cfg: Config, path: Path) -> None:
    try:
        resolved = path.resolve()
        work = cfg.work_dir.resolve()
    except OSError:
        return
    if resolved == work or work not in resolved.parents:
        raise ScenarioError(f"refusing to remove path outside work dir: {path}")
    if resolved.exists():
        shutil.rmtree(resolved)


def make_home(cfg: Config, ctx: RunContext, homes: list[Path], label: str) -> Path:
    safe_label = re.sub(r"[^A-Za-z0-9_.-]+", "-", label).strip("-") or "scenario"
    home = ctx.homes_dir / f"{ctx.run_id}-{safe_label}"
    _safe_rmtree(cfg, home)
    homes.append(home)
    return home


def cleanup_homes(cfg: Config, homes: list[Path]) -> None:
    if cfg.keep:
        return
    for home in homes:
        try:
            _safe_rmtree(cfg, home)
        except Exception:
            pass


def _collect_descendants(root_pid: int) -> list[int]:
    children: dict[int, list[int]] = {}
    try:
        entries = os.listdir("/proc")
    except OSError:
        return []
    for entry in entries:
        if not entry.isdigit():
            continue
        pid = int(entry)
        try:
            stat = Path(f"/proc/{pid}/stat").read_text(encoding="utf-8", errors="replace")
            rparen = stat.rfind(")")
            if rparen < 0:
                continue
            fields = stat[rparen + 2 :].split()
            ppid = int(fields[1])
        except (OSError, IndexError, ValueError):
            continue
        children.setdefault(ppid, []).append(pid)
    descendants: list[int] = []
    seen: set[int] = set()
    stack = [root_pid]
    while stack:
        parent = stack.pop()
        for child in children.get(parent, []):
            if child not in seen:
                seen.add(child)
                descendants.append(child)
                stack.append(child)
    return descendants


def kill_tree_with_descendants(proc: subprocess.Popen) -> None:
    """Kill a process started by this harness plus every descendant it spawned.

    yt-dlp is spawned by the app in its own process group, so killing only the
    app's group can leave it behind. Descendants are found through /proc ppid
    links rooted at the exact PID this harness spawned.
    """
    try:
        root_pid = proc.pid
    except Exception:
        return
    descendants = _collect_descendants(root_pid)
    own_group = os.getpgrp()
    groups: set[int] = set()
    for child in descendants:
        try:
            pgid = os.getpgid(child)
        except (ProcessLookupError, PermissionError, OSError):
            continue
        if pgid > 0 and pgid not in (own_group, root_pid):
            groups.add(pgid)
    for pgid in sorted(groups):
        try:
            os.killpg(pgid, signal.SIGKILL)
        except (ProcessLookupError, PermissionError, OSError):
            pass
    for child in descendants:
        try:
            os.kill(child, signal.SIGKILL)
        except (ProcessLookupError, PermissionError, OSError):
            pass
    p1.kill_tree(proc)
    for child in descendants:
        try:
            os.kill(child, signal.SIGKILL)
        except (ProcessLookupError, PermissionError, OSError):
            pass


class ProcessTracker:
    """Tracks every child process this harness spawns, for strict cleanup."""

    def __init__(self, logs_dir: Path):
        self.logs_dir = logs_dir
        self.logs_dir.mkdir(parents=True, exist_ok=True)
        self._entries: list[tuple[subprocess.Popen, Any, Path]] = []

    def spawn(
        self,
        argv: list[Any],
        *,
        log_path: Path,
        env: Optional[dict[str, str]] = None,
        stdin: Any = None,
    ) -> subprocess.Popen:
        log_path.parent.mkdir(parents=True, exist_ok=True)
        log = open(log_path, "wb")
        try:
            proc = subprocess.Popen(
                [str(arg) for arg in argv],
                env=env,
                stdin=stdin,
                stdout=log,
                stderr=log,
                start_new_session=True,
            )
        except Exception:
            log.close()
            raise
        self._entries.append((proc, log, log_path))
        return proc

    def log_path(self, proc: subprocess.Popen) -> Optional[Path]:
        for candidate, _log, log_path in self._entries:
            if candidate is proc:
                return log_path
        return None

    def kill_all(self) -> None:
        for proc, _log, _path in reversed(self._entries):
            kill_tree_with_descendants(proc)
        for proc, log, _path in self._entries:
            try:
                if proc.stdin is not None:
                    proc.stdin.close()
            except Exception:
                pass
            try:
                log.close()
            except Exception:
                pass
        self._entries.clear()


def log_tail_safe(path: Optional[Path], home: Optional[Path] = None, limit: int = 500) -> str:
    if path is None:
        return ""
    text = read_tail(path, limit + 200)
    if home is not None:
        try:
            token = (app_data_dir(home) / "bridge_token").read_text(
                encoding="utf-8"
            ).strip()
        except OSError:
            token = ""
        if token:
            text = text.replace(token, "[redacted]")
    return text[-limit:]


def wait_bridge_down(cfg: Config, timeout: float = 3.0) -> None:
    deadline = time.time() + timeout
    while time.time() < deadline:
        try:
            with urllib.request.urlopen(f"{BRIDGE}/health", timeout=0.5) as response:
                response.read(1)
        except Exception:
            return
        time.sleep(0.15)
    raise ScenarioError(
        f"Zylra bridge {BRIDGE}/health still answers after cleanup; another Zylra instance is running"
    )


def _wait_bridge_down_quiet(timeout: float = 3.0) -> None:
    deadline = time.time() + timeout
    while time.time() < deadline:
        try:
            with urllib.request.urlopen(f"{BRIDGE}/health", timeout=0.5) as response:
                response.read(1)
        except Exception:
            return
        time.sleep(0.15)


def wait_http_ready(
    url: str,
    timeout: float,
    *,
    proc: Optional[subprocess.Popen] = None,
    log_path: Optional[Path] = None,
    home: Optional[Path] = None,
    what: str = "HTTP endpoint",
) -> None:
    deadline = time.time() + timeout
    last_error = ""
    while time.time() < deadline:
        if proc is not None and proc.poll() is not None:
            tail = log_tail_safe(log_path, home)
            raise ScenarioError(
                f"{what} process exited before it was ready (exit {proc.returncode})"
                + (f": {tail}" if tail else "")
            )
        try:
            with urllib.request.urlopen(url, timeout=1.0) as response:
                if response.status == 200:
                    return
        except Exception as exc:
            last_error = str(exc)
        time.sleep(0.2)
    raise ScenarioError(
        f"{what} at {url} did not become ready within {timeout:.1f}s"
        + (f" ({last_error})" if last_error else "")
    )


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


def wait_window(
    env: dict[str, str],
    timeout: float,
    *,
    proc: Optional[subprocess.Popen] = None,
    log_path: Optional[Path] = None,
    home: Optional[Path] = None,
) -> str:
    deadline = time.time() + timeout
    while time.time() < deadline:
        if proc is not None and proc.poll() is not None:
            tail = log_tail_safe(log_path, home)
            raise ScenarioError(
                f"Zylra exited before its main window appeared (exit {proc.returncode})"
                + (f": {tail}" if tail else "")
            )
        ids = find_windows(env)
        if ids:
            return ids[-1]
        time.sleep(0.25)
    raise ScenarioError(f"Zylra main window did not appear within {timeout:.1f}s")


def run_xdotool(
    args: list[str],
    env: dict[str, str],
    *,
    timeout: float = 10.0,
    what: Optional[str] = None,
) -> subprocess.CompletedProcess:
    try:
        result = subprocess.run(
            ["xdotool", *args],
            env=env,
            capture_output=True,
            text=True,
            timeout=timeout,
        )
    except FileNotFoundError as exc:
        raise ScenarioError("xdotool is not installed") from exc
    except subprocess.TimeoutExpired as exc:
        raise ScenarioError(
            f"xdotool {what or ' '.join(args)} timed out after {timeout:.1f}s"
        ) from exc
    if result.returncode != 0:
        detail = ((result.stderr or "") + " " + (result.stdout or "")).strip()[-300:]
        raise ScenarioError(
            f"xdotool {what or ' '.join(args)} failed (exit {result.returncode})"
            + (f": {detail}" if detail else "")
        )
    return result


def open_history_tab(env: dict[str, str], wid: str) -> None:
    run_xdotool(
        ["windowactivate", "--sync", wid], env, timeout=10.0, what="windowactivate"
    )
    time.sleep(0.4)
    run_xdotool(
        ["key", "--clearmodifiers", "ctrl+2"],
        env,
        timeout=10.0,
        what="Ctrl+2 (History tab)",
    )


def window_still_exists(env: dict[str, str], wid: str) -> bool:
    try:
        result = subprocess.run(
            ["xdotool", "getwindowgeometry", "--shell", wid],
            env=env,
            capture_output=True,
            text=True,
            timeout=5.0,
        )
    except (OSError, subprocess.TimeoutExpired):
        return False
    return result.returncode == 0


def webkit_processes(home: Path) -> list[str]:
    """Return cmdlines of WebKit processes whose environment HOME is `home`."""
    found: list[str] = []
    prefix = f"HOME={home}".encode()
    for entry in Path("/proc").iterdir():
        if not entry.name.isdigit():
            continue
        try:
            env = (entry / "environ").read_bytes()
            if prefix not in env.split(b"\0"):
                continue
            cmdline = (
                (entry / "cmdline")
                .read_bytes()
                .replace(b"\0", b" ")
                .decode("utf-8", "replace")
                .strip()
            )
            if "WebKit" in cmdline:
                found.append(cmdline)
        except (OSError, PermissionError):
            continue
    return sorted(found)


def renderer_processes(home: Path) -> list[str]:
    return [cmdline for cmdline in webkit_processes(home) if "WebKitWebProcess" in cmdline]


def measure_list_processes(
    cfg: Config, home: Path, app_pid: int, host_pid: int
) -> dict[str, Any]:
    command = [
        sys.executable,
        str(MEASURE),
        "--app",
        "zylra",
        "--pid",
        str(app_pid),
        "--pid",
        str(host_pid),
        "--list",
    ]
    try:
        result = subprocess.run(
            command,
            env=p1.env_for(home),
            capture_output=True,
            text=True,
            timeout=max(15.0, min(cfg.timeout, 30.0)),
        )
    except subprocess.TimeoutExpired:
        return {"ok": False, "rc": None, "roles": {}, "pids": {}, "error": "timeout"}
    except OSError as exc:
        return {"ok": False, "rc": None, "roles": {}, "pids": {}, "error": str(exc)}
    roles: dict[str, int] = {}
    pids: dict[int, str] = {}
    pattern = re.compile(r"^\s*(\d+)\s+ppid=\d+\s+.*?\[([^\]]+)\]\s")
    for line in result.stdout.splitlines():
        match = pattern.match(line)
        if not match:
            continue
        pid = int(match.group(1))
        role = match.group(2).strip()
        pids[pid] = role
        roles[role] = roles.get(role, 0) + 1
    return {
        "ok": result.returncode == 0,
        "rc": result.returncode,
        "roles": roles,
        "pids": pids,
        "error": (result.stderr or "").strip()[-300:] if result.returncode != 0 else "",
    }


# ---------------------------------------------------------------------------
# Scratch HOME seeding, bench server, app/host launch
# ---------------------------------------------------------------------------


def seed_scratch_home(
    cfg: Config,
    home: Path,
    *,
    extra_settings: Optional[dict[str, Any]] = None,
    log_name: str = "seed",
) -> Path:
    _safe_rmtree(cfg, home)
    home.mkdir(parents=True, exist_ok=True)
    (home / "Downloads").mkdir(parents=True, exist_ok=True)
    wait_bridge_down(cfg)
    env = p1.env_for(home)
    cfg.work_dir.mkdir(parents=True, exist_ok=True)
    log_path = cfg.work_dir / "logs" / f"{home.name}-{log_name}.log"
    log_path.parent.mkdir(parents=True, exist_ok=True)
    log = open(log_path, "wb")
    proc = subprocess.Popen(
        [str(cfg.app_bin), "--hidden"],
        env=env,
        stdout=log,
        stderr=log,
        start_new_session=True,
    )
    try:
        deadline = time.time() + cfg.timeout
        while time.time() < deadline and not db_path(home).exists():
            if proc.poll() is not None:
                raise ScenarioError(
                    f"seed launch of Zylra exited early (exit {proc.returncode}): "
                    f"{log_tail_safe(log_path, home)}"
                )
            time.sleep(0.2)
        if not db_path(home).exists():
            raise ScenarioError(
                f"seed database was not created at {db_path(home)} within {cfg.timeout:.1f}s"
            )
        wait_http_ready(
            f"{BRIDGE}/health",
            cfg.timeout,
            proc=proc,
            log_path=log_path,
            home=home,
            what="Zylra bridge health",
        )
    finally:
        kill_tree_with_descendants(proc)
        log.close()
    time.sleep(0.4)
    _wait_bridge_down_quiet(3.0)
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
        if extra_settings:
            updates.update(extra_settings)
        missing = [key for key in updates if key not in columns]
        if missing:
            raise ScenarioError(
                "settings table lacks expected column(s): " + ", ".join(sorted(missing))
            )
        for key, value in updates.items():
            conn.execute(f"UPDATE settings SET {key} = ? WHERE id = 1", (value,))
        conn.commit()
    finally:
        conn.close()
    return db_path(home)


def _require_db_columns(
    conn: sqlite3.Connection, table: str, columns: Iterable[str]
) -> None:
    present = {row[1] for row in conn.execute(f"PRAGMA table_info({table})")}
    missing = sorted(set(columns) - present)
    if missing:
        raise ScenarioError(
            f"database table {table} lacks expected column(s): {', '.join(missing)}"
        )


def insert_history_rows(home: Path, rows_count: int) -> None:
    if rows_count <= 0:
        return
    conn = sqlite3.connect(db_path(home))
    try:
        _require_db_columns(
            conn,
            "history",
            ("queue_id", "url", "title", "extractor", "video_id", "file_path", "thumbnail_url", "completed_at"),
        )
        now = int(time.time())
        rows = [
            (
                None,
                f"https://example.com/file/{index}.zip",
                f"Archive item {index}",
                "generic",
                f"vid{index}",
                f"/tmp/x/file-{index}.zip",
                "",
                now - index * 60,
            )
            for index in range(rows_count)
        ]
        conn.executemany(
            "INSERT INTO history (queue_id, url, title, extractor, video_id, file_path, "
            "thumbnail_url, completed_at) VALUES (?,?,?,?,?,?,?,?)",
            rows,
        )
        conn.commit()
    finally:
        conn.close()


def seed_ytdlp_queue_rows(
    cfg: Config, home: Path, port: int, fragments: int
) -> list[str]:
    conn = sqlite3.connect(db_path(home))
    try:
        _require_db_columns(
            conn,
            "queue",
            (
                "url", "title", "extractor", "video_id", "status", "preset", "template",
                "download_dir", "concurrent_fragments", "sponsorblock_enabled",
                "sponsorblock_mode", "sponsorblock_categories", "created_at", "updated_at",
                "engine", "allow_playlist", "category",
            ),
        )
        now = int(time.time())
        urls: list[str] = []
        for index in range(YTDLP_JOBS):
            url = f"http://127.0.0.1:{port}/big.bin?i={index}"
            urls.append(url)
            conn.execute(
                "INSERT INTO queue (url, title, extractor, video_id, status, preset, template, "
                "download_dir, concurrent_fragments, sponsorblock_enabled, sponsorblock_mode, "
                "sponsorblock_categories, created_at, updated_at, engine, allow_playlist, category) "
                "VALUES (?, ?, 'generic', ?, 'queued', 'best', ?, ?, ?, 0, 'disabled', '', ?, ?, 'ytdlp', 0, '')",
                (
                    url,
                    f"video-{index + 1}",
                    f"bench-video-{index + 1}",
                    f"video-{index + 1}.%(ext)s",
                    str(home / "Downloads"),
                    fragments,
                    now,
                    now,
                ),
            )
        conn.commit()
        return urls
    finally:
        conn.close()


def seed_7z_job(cfg: Config, home: Path) -> dict[str, Any]:
    """Write a 256 MiB random file and seed one completed row + pending 7z job."""
    downloads = home / "Downloads"
    downloads.mkdir(parents=True, exist_ok=True)
    large = downloads / "large.bin"
    free = shutil.disk_usage(downloads).free
    required = SEVENZ_BYTES + 64 * MIB
    if free < required:
        raise ScenarioError(
            f"not enough free disk space for the 7z scenario: {free / MIB:.1f} MiB free, "
            f"need at least {required / MIB:.1f} MiB (256 MiB random file + archive + margin)"
        )
    chunk = os.urandom(MIB)
    written = 0
    with open(large, "wb") as handle:
        while written < SEVENZ_BYTES:
            piece = chunk[: min(MIB, SEVENZ_BYTES - written)]
            handle.write(piece)
            written += len(piece)
    if large.stat().st_size != SEVENZ_BYTES:
        raise ScenarioError(f"failed to write {SEVENZ_BYTES} bytes to {large}")
    now = int(time.time())
    batch_id = "bench-7z-batch"
    conn = sqlite3.connect(db_path(home))
    try:
        _require_db_columns(
            conn,
            "queue",
            (
                "url", "title", "extractor", "video_id", "status", "preset", "template",
                "download_dir", "concurrent_fragments", "sponsorblock_enabled",
                "sponsorblock_mode", "sponsorblock_categories", "created_at", "updated_at",
                "file_path", "progress", "batch_id", "total_bytes", "downloaded_bytes",
            ),
        )
        _require_db_columns(
            conn,
            "archive_jobs",
            (
                "batch_id", "group_id", "name", "format", "state", "progress", "total_bytes",
                "done_bytes", "entry_count", "path", "error", "failures_json", "created_at",
                "updated_at",
            ),
        )
        _require_db_columns(conn, "archive_job_items", ("job_id", "queue_id"))
        cursor = conn.execute(
            "INSERT INTO queue (url, title, extractor, video_id, status, preset, template, "
            "download_dir, concurrent_fragments, sponsorblock_enabled, sponsorblock_mode, "
            "sponsorblock_categories, created_at, updated_at, file_path, progress, batch_id, "
            "total_bytes, downloaded_bytes) "
            "VALUES (?, 'large.bin', 'generic', 'bench-7z', 'completed', 'best', "
            "'%(title)s.%(ext)s', ?, 4, 0, 'disabled', '', ?, ?, ?, 100, ?, ?, ?)",
            (
                "http://127.0.0.1:19090/big.bin?i=7z",
                str(downloads),
                now,
                now,
                str(large),
                batch_id,
                SEVENZ_BYTES,
                SEVENZ_BYTES,
            ),
        )
        queue_id = cursor.lastrowid
        job_cursor = conn.execute(
            "INSERT INTO archive_jobs (batch_id, group_id, name, format, state, progress, "
            "total_bytes, done_bytes, entry_count, path, error, failures_json, created_at, updated_at) "
            "VALUES (?, '', 'large-7z.7z', 'sevenz', 'pending', 0, ?, 0, 0, '', '', '[]', ?, ?)",
            (batch_id, SEVENZ_BYTES, now, now),
        )
        job_id = job_cursor.lastrowid
        conn.execute(
            "INSERT INTO archive_job_items (job_id, queue_id) VALUES (?, ?)",
            (job_id, queue_id),
        )
        conn.commit()
        return {
            "large_file": str(large),
            "large_bytes": SEVENZ_BYTES,
            "queue_id": queue_id,
            "job_id": job_id,
            "job_name": "large-7z.7z",
            "format": "sevenz",
            "batch_id": batch_id,
        }
    finally:
        conn.close()


def ensure_bench_files(cfg: Config) -> tuple[Path, Path]:
    cfg.work_dir.mkdir(parents=True, exist_ok=True)
    big = cfg.work_dir / "big.bin"
    small = cfg.work_dir / "small.bin"
    if not big.exists() or big.stat().st_size < BENCH_BIG_BYTES:
        with open(big, "wb") as handle:
            handle.truncate(BENCH_BIG_BYTES)
    if not small.exists() or small.stat().st_size < BENCH_SMALL_BYTES:
        with open(small, "wb") as handle:
            handle.truncate(BENCH_SMALL_BYTES)
    return big, small


def start_bench_server(
    cfg: Config, tracker: ProcessTracker, rate: int, label: str
) -> dict[str, Any]:
    server_py = REPO / "bench" / "server.py"
    if not server_py.is_file():
        raise ScenarioError(f"bench server not found at {server_py}")
    big, small = ensure_bench_files(cfg)
    info_path = tracker.logs_dir / f"{label}.server-info.json"
    try:
        info_path.unlink()
    except FileNotFoundError:
        pass
    log_path = tracker.logs_dir / f"{label}.server.log"
    proc = tracker.spawn(
        [
            sys.executable,
            server_py,
            "--port",
            "0",
            "--big",
            big,
            "--small",
            small,
            "--per-conn-rate",
            str(rate),
            "--info-file",
            info_path,
        ],
        log_path=log_path,
    )
    deadline = time.time() + cfg.timeout
    port: Optional[int] = None
    while time.time() < deadline:
        if proc.poll() is not None:
            raise ScenarioError(
                f"bench server exited early (exit {proc.returncode}): {log_tail_safe(log_path)}"
            )
        if info_path.is_file():
            try:
                data = json.loads(info_path.read_text(encoding="utf-8"))
                port = int(data["port"])
                break
            except (OSError, ValueError, KeyError, TypeError):
                pass
        time.sleep(0.1)
    if port is None:
        raise ScenarioError(
            f"bench server did not report its port within {cfg.timeout:.1f}s"
        )
    stats_url = f"http://127.0.0.1:{port}/__stats"
    wait_http_ready(
        stats_url,
        cfg.timeout,
        proc=proc,
        log_path=log_path,
        what="bench server",
    )
    return {
        "port": port,
        "url": f"http://127.0.0.1:{port}",
        "stats_url": stats_url,
        "log_path": log_path,
        "info_path": info_path,
        "rate": rate,
        "proc": proc,
    }


def fetch_server_stats(server: dict[str, Any]) -> dict[str, int]:
    try:
        with urllib.request.urlopen(server["stats_url"], timeout=5.0) as response:
            data = json.loads(response.read().decode("utf-8", "replace"))
    except Exception as exc:
        raise ScenarioError(f"cannot read bench server stats: {exc}") from exc
    if not isinstance(data, dict):
        raise ScenarioError("bench server stats response is not a JSON object")
    stats: dict[str, int] = {}
    for key, value in data.items():
        if isinstance(value, (int, float)) and not isinstance(value, bool):
            stats[str(key)] = int(value)
    return stats


def launch_app(
    cfg: Config,
    tracker: ProcessTracker,
    home: Path,
    *,
    hidden: bool = False,
    log_name: str = "app",
) -> tuple[subprocess.Popen, dict[str, str], Path]:
    wait_bridge_down(cfg)
    env = p1.env_for(home)
    log_path = tracker.logs_dir / f"{log_name}.log"
    argv = [str(cfg.app_bin)] + (["--hidden"] if hidden else [])
    proc = tracker.spawn(argv, env=env, log_path=log_path)
    wait_http_ready(
        f"{BRIDGE}/health",
        cfg.timeout,
        proc=proc,
        log_path=log_path,
        home=home,
        what="Zylra bridge health",
    )
    return proc, env, log_path


def launch_host(
    cfg: Config,
    tracker: ProcessTracker,
    home: Path,
    env: dict[str, str],
    *,
    log_name: str = "host",
) -> tuple[subprocess.Popen, Path]:
    if not cfg.host_bin.is_file() or not os.access(cfg.host_bin, os.X_OK):
        raise ScenarioError(
            f"zylra-host sidecar not found or not executable: {cfg.host_bin}"
        )
    log_path = tracker.logs_dir / f"{log_name}.log"
    proc = tracker.spawn(
        [str(cfg.host_bin)],
        env=env,
        log_path=log_path,
        stdin=subprocess.PIPE,
    )
    time.sleep(0.25)
    if proc.poll() is not None:
        raise ScenarioError(
            f"zylra-host exited immediately (exit {proc.returncode}): "
            f"{log_tail_safe(log_path, home)}"
        )
    return proc, log_path


def launch_session(
    cfg: Config,
    tracker: ProcessTracker,
    home: Path,
    *,
    hidden: bool = False,
    log_prefix: str = "app",
) -> dict[str, Any]:
    app, env, log_path = launch_app(
        cfg, tracker, home, hidden=hidden, log_name=f"{log_prefix}.app"
    )
    host, host_log_path = launch_host(
        cfg, tracker, home, env, log_name=f"{log_prefix}.host"
    )
    return {
        "app": app,
        "host": host,
        "env": env,
        "log_path": log_path,
        "host_log_path": host_log_path,
    }


def read_bridge_token(home: Path) -> str:
    path = app_data_dir(home) / "bridge_token"
    try:
        token = path.read_text(encoding="utf-8").strip()
    except OSError as exc:
        raise ScenarioError(f"cannot read bridge token from scratch home: {exc}") from exc
    if not token:
        raise ScenarioError("bridge token file is empty")
    return token


def bridge_add_urls(home: Path, urls: list[str]) -> dict[str, Any]:
    token = read_bridge_token(home)
    request = urllib.request.Request(
        f"{BRIDGE}/add",
        data=json.dumps({"urls": urls}).encode("utf-8"),
        headers={
            "Authorization": f"Bearer {token}",
            "Content-Type": "application/json",
        },
        method="POST",
    )
    try:
        with urllib.request.urlopen(request, timeout=15.0) as response:
            body = response.read().decode("utf-8", "replace")
    except urllib.error.HTTPError as exc:
        detail = ""
        try:
            detail = exc.read().decode("utf-8", "replace")[:200]
        except Exception:
            pass
        raise ScenarioError(
            f"POST {BRIDGE}/add failed with HTTP {exc.code}" + (f": {detail}" if detail else "")
        ) from exc
    except Exception as exc:
        raise ScenarioError(f"POST {BRIDGE}/add failed: {exc}") from exc
    try:
        parsed = json.loads(body) if body else {}
    except ValueError:
        parsed = {}
    return parsed if isinstance(parsed, dict) else {}


# ---------------------------------------------------------------------------
# Prerequisites and tool resolution
# ---------------------------------------------------------------------------


def _probe_tool(
    path: Path,
    args: list[str],
    *,
    expect_substring: Optional[str] = None,
    timeout: float = 10.0,
) -> tuple[bool, str, str]:
    if not path.exists():
        return False, "", "not found"
    if not path.is_file():
        return False, "", "not a regular file"
    if not os.access(path, os.X_OK):
        return False, "", "not executable"
    try:
        result = subprocess.run(
            [str(path), *args], capture_output=True, text=True, timeout=timeout
        )
    except subprocess.TimeoutExpired:
        return False, "", f"timed out after {timeout:.0f}s"
    except OSError as exc:
        return False, "", f"cannot execute: {exc}"
    output = ((result.stdout or "") + "\n" + (result.stderr or "")).strip()
    if result.returncode != 0:
        last = ""
        for line in output.splitlines():
            if line.strip():
                last = line.strip()
        if len(last) > 160:
            last = last[:160] + "..."
        return False, "", f"exit {result.returncode}: {last or 'no output'}"
    first = ""
    for line in output.splitlines():
        if line.strip():
            first = line.strip()
            break
    if not first:
        return False, "", "exit 0 but no version output"
    if len(first) > 160:
        first = first[:160] + "..."
    if expect_substring and expect_substring.lower() not in output.lower():
        return False, "", f"unexpected output (missing {expect_substring!r}): {first}"
    return True, first, ""


def _resolve_tool_source(
    name: str,
    explicit: Optional[Path],
    probe_args: list[str],
    *,
    expect_substring: Optional[str] = None,
) -> dict[str, Any]:
    candidates: list[Path] = []
    if explicit is not None:
        candidates.append(Path(explicit).expanduser())
    else:
        found = shutil.which(name)
        if found:
            candidates.append(Path(found))
    attempts: list[dict[str, Any]] = []
    seen: set[str] = set()
    selected: Optional[Path] = None
    version: Optional[str] = None
    for candidate in candidates:
        key = str(candidate)
        if key in seen:
            continue
        seen.add(key)
        ok, probed_version, error = _probe_tool(
            candidate, probe_args, expect_substring=expect_substring
        )
        attempts.append(
            {
                "path": key,
                "ok": ok,
                "version": probed_version or None,
                "error": error or None,
            }
        )
        if ok and selected is None:
            try:
                selected = candidate.resolve()
            except OSError:
                selected = candidate
            version = probed_version
    if selected is None:
        if attempts:
            error = "; ".join(
                f"{item['path']}: {item['error']}" for item in attempts
            )
        else:
            error = f"no {name} candidate found on PATH (pass an override or install it)"
        return {
            "ok": False,
            "name": name,
            "path": None,
            "version": None,
            "candidates": attempts,
            "error": error,
        }
    return {
        "ok": True,
        "name": name,
        "path": str(selected),
        "version": version,
        "candidates": attempts,
        "error": None,
    }


def _check_app_binary(path: Path) -> dict[str, Any]:
    info: dict[str, Any] = {
        "path": str(path),
        "exists": False,
        "executable": False,
        "is_elf": False,
        "size_bytes": None,
        "profile": "unknown",
        "detail": "",
        "ok": False,
    }
    if not path.exists():
        info["detail"] = f"missing app binary: {path}"
        return info
    info["exists"] = True
    try:
        info["size_bytes"] = path.stat().st_size
    except OSError:
        pass
    info["executable"] = path.is_file() and os.access(path, os.X_OK)
    if not path.is_file():
        info["detail"] = f"app binary path is not a regular file: {path}"
        return info
    try:
        with open(path, "rb") as handle:
            info["is_elf"] = handle.read(4) == b"\x7fELF"
    except OSError:
        info["is_elf"] = False
    resolved_parts = [part.lower() for part in path.resolve().parts]
    if "release" in resolved_parts:
        info["profile"] = "release"
    elif "debug" in resolved_parts:
        info["profile"] = "debug"
    if not info["executable"]:
        info["detail"] = f"app binary is not executable: {path}"
        return info
    if not info["is_elf"]:
        info["detail"] = f"app binary is not an ELF executable: {path}"
        return info
    if info["profile"] == "debug":
        info["detail"] = (
            f"app binary path looks like a debug build ({path}); a release build is required"
        )
        return info
    if info["profile"] == "release":
        info["detail"] = "exists, executable, release profile path"
    else:
        info["detail"] = (
            "exists, executable; build profile not detectable from path "
            "(release build required)"
        )
    info["ok"] = True
    return info


def _check_host_binary(path: Path) -> dict[str, Any]:
    info: dict[str, Any] = {
        "path": str(path),
        "exists": path.exists(),
        "executable": False,
        "version": None,
        "detail": "",
        "ok": False,
    }
    if not path.exists():
        info["detail"] = f"missing host sidecar: {path}"
        return info
    if not path.is_file() or not os.access(path, os.X_OK):
        info["detail"] = f"host sidecar is not executable: {path}"
        return info
    info["executable"] = True
    ok, version, error = _probe_tool(
        path, ["--version"], expect_substring="zylra-host", timeout=5.0
    )
    if not ok:
        info["detail"] = f"host sidecar probe failed ({path}): {error}"
        return info
    info["version"] = version
    info["ok"] = True
    info["detail"] = f"ok ({version})"
    return info


def _check_display_tools() -> dict[str, Any]:
    names = ("Xvfb", "openbox", "xdotool", "scrot")
    found = {name: shutil.which(name) for name in names}
    required = ("Xvfb", "openbox", "xdotool")
    missing = [name for name in required if not found.get(name)]
    xvfb_running = False
    openbox_running = False
    try:
        xvfb_running = (
            subprocess.run(
                ["pgrep", "-f", "Xvfb :99"], capture_output=True, timeout=5.0
            ).returncode
            == 0
        )
    except (OSError, subprocess.TimeoutExpired):
        pass
    try:
        openbox_running = (
            subprocess.run(
                ["pgrep", "-x", "openbox"], capture_output=True, timeout=5.0
            ).returncode
            == 0
        )
    except (OSError, subprocess.TimeoutExpired):
        pass
    detail = (
        f"Xvfb={found.get('Xvfb') or 'missing'}, openbox={found.get('openbox') or 'missing'}, "
        f"xdotool={found.get('xdotool') or 'missing'}, scrot={found.get('scrot') or 'optional/missing'}"
    )
    if missing:
        detail += "; missing required display tool(s): " + ", ".join(missing)
    return {
        "ok": not missing,
        "tools": found,
        "missing": missing,
        "xvfb_running": xvfb_running,
        "openbox_running": openbox_running,
        "detail": detail,
    }


def _nearest_existing_ancestor(path: Path) -> Path:
    current = path
    while not current.exists() and current != current.parent:
        current = current.parent
    return current


def collect_prereqs(cfg: Config) -> dict[str, Any]:
    app = _check_app_binary(cfg.app_bin)
    host = _check_host_binary(cfg.host_bin)
    display = _check_display_tools()
    measure_ok = MEASURE.is_file() and os.access(MEASURE, os.R_OK)
    server_py = REPO / "bench" / "server.py"
    server_ok = server_py.is_file() and os.access(server_py, os.R_OK)
    ancestor = _nearest_existing_ancestor(cfg.work_dir)
    try:
        free_bytes = int(shutil.disk_usage(ancestor).free)
    except OSError:
        free_bytes = 0
    required_7z = SEVENZ_BYTES + 64 * MIB
    disk = {
        "path": str(ancestor),
        "free_bytes": free_bytes,
        "free_mib": round_mib(free_bytes / MIB, 1),
        "required_7z_bytes": required_7z,
        "required_7z_mib": round_mib(required_7z / MIB, 1),
        "sevenz_ok": free_bytes >= required_7z,
    }
    yt_dlp = _resolve_tool_source(
        "yt-dlp",
        cfg.yt_dlp_bin,
        ["--version"],
    )
    ffmpeg = _resolve_tool_source(
        "ffmpeg",
        cfg.ffmpeg_bin,
        ["-version"],
        expect_substring="ffmpeg version",
    )
    platform_ok = sys.platform.startswith("linux")
    return {
        "platform": {
            "ok": platform_ok,
            "value": sys.platform,
            "detail": "Linux PSS measurement" if platform_ok else "Linux is required for PSS measurement",
        },
        "app": app,
        "host": host,
        "display": display,
        "measure": {
            "ok": measure_ok,
            "path": str(MEASURE),
            "detail": "ok" if measure_ok else f"missing or unreadable: {MEASURE}",
        },
        "bench_server": {
            "ok": server_ok,
            "path": str(server_py),
            "detail": "ok" if server_ok else f"missing or unreadable: {server_py}",
        },
        "disk": disk,
        "tools": {"yt_dlp": yt_dlp, "ffmpeg": ffmpeg},
    }


def scenario_prereq_issues(
    cfg: Config, scenario: str, prereqs: dict[str, Any]
) -> list[str]:
    issues: list[str] = []
    if not prereqs["platform"]["ok"]:
        issues.append("platform: " + prereqs["platform"]["detail"])
    if not prereqs["app"]["ok"]:
        issues.append("app binary: " + prereqs["app"]["detail"])
    if not prereqs["host"]["ok"]:
        issues.append("host sidecar: " + prereqs["host"]["detail"])
    if not prereqs["display"]["ok"]:
        issues.append("display: " + prereqs["display"]["detail"])
    if not prereqs["measure"]["ok"]:
        issues.append("measure-memory: " + prereqs["measure"]["detail"])
    if scenario in ("downloads", "ytdlp", "fragments"):
        if not prereqs["bench_server"]["ok"]:
            issues.append("bench server: " + prereqs["bench_server"]["detail"])
    if scenario in ("ytdlp", "fragments"):
        tools = prereqs["tools"]
        if not tools["yt_dlp"]["ok"]:
            issues.append("yt-dlp: " + (tools["yt_dlp"]["error"] or "unavailable"))
        if not tools["ffmpeg"]["ok"]:
            issues.append("ffmpeg: " + (tools["ffmpeg"]["error"] or "unavailable"))
    if scenario == "7z":
        disk = prereqs["disk"]
        if not disk["sevenz_ok"]:
            issues.append(
                f"disk: only {disk['free_mib']} MiB free at {disk['path']}; "
                f"need at least {disk['required_7z_mib']} MiB"
            )
    return issues


def prepare_managed_tools(
    cfg: Config, home: Path, tools: dict[str, Any]
) -> dict[str, str]:
    app_data = app_data_dir(home)
    bin_dir = app_data / "bin"
    bin_dir.mkdir(parents=True, exist_ok=True)
    managed: dict[str, str] = {}
    for name, key in (("yt-dlp", "yt_dlp"), ("ffmpeg", "ffmpeg")):
        resolution = tools.get(key) or {}
        if not resolution.get("ok") or not resolution.get("path"):
            raise ScenarioError(
                f"no runnable {name} binary available: {resolution.get('error')}"
            )
        source = Path(resolution["path"])
        if not source.exists() or not os.access(source, os.X_OK):
            raise ScenarioError(f"{name} source binary is not executable: {source}")
        destination = bin_dir / name
        try:
            if destination.exists() or destination.is_symlink():
                destination.unlink()
            os.symlink(str(source), str(destination))
        except OSError:
            shutil.copy2(source, destination)
            os.chmod(destination, 0o755)
        if not os.access(destination, os.X_OK):
            raise ScenarioError(f"managed {name} is not executable: {destination}")
        managed[name] = str(destination)
    return managed


# ---------------------------------------------------------------------------
# Measurement invocation and DB polling helpers
# ---------------------------------------------------------------------------


def run_measurement(
    cfg: Config,
    home: Path,
    app_pid: int,
    host_pid: int,
    report_path: Path,
    *,
    label: str = "measurement",
) -> tuple[Optional[dict[str, Any]], list[str], Optional[Path]]:
    try:
        if report_path.exists():
            report_path.unlink()
    except OSError:
        pass
    command = [
        sys.executable,
        str(MEASURE),
        "--app",
        "zylra",
        "--samples",
        str(cfg.samples),
        "--interval",
        str(cfg.interval),
        "--cpu",
        "--json",
        str(report_path),
        "--pid",
        str(app_pid),
        "--pid",
        str(host_pid),
    ]
    timeout = max(60.0, cfg.samples * cfg.interval + 60.0)
    try:
        result = subprocess.run(
            command,
            env=p1.env_for(home),
            capture_output=True,
            text=True,
            timeout=timeout,
        )
    except subprocess.TimeoutExpired:
        raw_path = report_path if report_path.is_file() else None
        report = _load_report(report_path) if raw_path is not None else None
        return report, [f"measure-memory timed out after {timeout:.0f}s"], raw_path
    except OSError as exc:
        return None, [f"cannot run measure-memory: {exc}"], None
    raw_path = report_path if report_path.is_file() else None
    report: Optional[dict[str, Any]] = None
    problems: list[str] = []
    if raw_path is not None:
        try:
            parsed = json.loads(raw_path.read_text(encoding="utf-8"))
            if isinstance(parsed, dict):
                report = parsed
            else:
                problems.append("measurement JSON is not an object")
        except Exception as exc:
            problems.append(f"cannot parse measurement JSON: {exc}")
    if result.returncode != 0:
        detail = ((result.stderr or "") + " " + (result.stdout or "")).strip()[-300:]
        problems.append(
            f"measure-memory exited {result.returncode}" + (f": {detail}" if detail else "")
        )
    if report is None and raw_path is None and not problems:
        problems.append("measure-memory did not write a JSON report")
    return report, problems, raw_path


def _load_report(path: Path) -> Optional[dict[str, Any]]:
    try:
        parsed = json.loads(path.read_text(encoding="utf-8"))
    except Exception:
        return None
    return parsed if isinstance(parsed, dict) else None


def _combined_problems(
    base_problems: list[str],
    report: Optional[dict[str, Any]],
    cfg: Config,
    **kwargs: Any,
) -> list[str]:
    problems = list(base_problems)
    if report is None:
        if not problems:
            problems.append("no measurement report produced")
        return problems
    problems.extend(
        evaluate_measurement(report, cfg.samples, **kwargs)
    )
    return problems


def _read_queue_rows(home: Path) -> list[dict[str, Any]]:
    conn = sqlite3.connect(db_path(home))
    try:
        conn.row_factory = sqlite3.Row
        rows = conn.execute("SELECT * FROM queue ORDER BY id").fetchall()
        return [{key: row[key] for key in row.keys()} for row in rows]
    finally:
        conn.close()


def _queue_row_summary(row: dict[str, Any]) -> dict[str, Any]:
    return {
        "id": row.get("id"),
        "status": row.get("status"),
        "progress": row.get("progress"),
        "speed_bps": row.get("speed_bps"),
        "downloaded_bytes": row.get("downloaded_bytes"),
        "total_bytes": row.get("total_bytes"),
        "file_path": row.get("file_path"),
        "error": row.get("error"),
    }


def wait_queue_downloads(
    cfg: Config, home: Path, expected: int, timeout: Optional[float] = None
) -> list[dict[str, Any]]:
    deadline = time.time() + (timeout if timeout is not None else cfg.timeout)
    rows: list[dict[str, Any]] = []
    last_error = ""
    while time.time() < deadline:
        try:
            rows = _read_queue_rows(home)
        except sqlite3.Error as exc:
            last_error = str(exc)
            time.sleep(0.25)
            continue
        if len(rows) == expected and all(row.get("status") == "downloading" for row in rows):
            return rows
        failed = [row for row in rows if row.get("status") in ("error", "failed")]
        if failed:
            raise ScenarioError(
                "download failed before the queue reached downloading: "
                + "; ".join(
                    f"id={row.get('id')} status={row.get('status')} error={row.get('error')}"
                    for row in failed
                )
            )
        time.sleep(0.25)
    summary = ", ".join(
        f"id={row.get('id')}:{row.get('status')}" for row in rows
    ) or "no queue rows"
    raise ScenarioError(
        f"queue did not reach {expected} downloading rows within "
        f"{(timeout if timeout is not None else cfg.timeout):.1f}s ({summary})"
        + (f"; last db error: {last_error}" if last_error else "")
    )


def wait_ytdlp_active(
    cfg: Config, home: Path, timeout: Optional[float] = None
) -> list[dict[str, Any]]:
    deadline = time.time() + (timeout if timeout is not None else cfg.timeout)
    rows: list[dict[str, Any]] = []
    last_error = ""
    while time.time() < deadline:
        try:
            rows = _read_queue_rows(home)
        except sqlite3.Error as exc:
            last_error = str(exc)
            time.sleep(0.25)
            continue
        statuses = [str(row.get("status") or "") for row in rows]
        downloading = sum(1 for status in statuses if status == "downloading")
        allowed = all(status in ("downloading", "queued", "scheduled") for status in statuses)
        if len(rows) == YTDLP_JOBS and downloading >= 2 and allowed:
            return rows
        failed = [row for row in rows if row.get("status") in ("error", "failed")]
        if failed:
            raise ScenarioError(
                "yt-dlp job failed before reaching the active state: "
                + "; ".join(
                    f"id={row.get('id')} status={row.get('status')} error={row.get('error')}"
                    for row in failed
                )
            )
        time.sleep(0.25)
    summary = ", ".join(
        f"id={row.get('id')}:{row.get('status')}" for row in rows
    ) or "no queue rows"
    raise ScenarioError(
        f"yt-dlp queue did not reach >=2 downloading rows plus remaining queued within "
        f"{(timeout if timeout is not None else cfg.timeout):.1f}s ({summary})"
        + (f"; last db error: {last_error}" if last_error else "")
    )


def read_archive_job(home: Path, job_id: int) -> Optional[dict[str, Any]]:
    conn = sqlite3.connect(db_path(home))
    try:
        conn.row_factory = sqlite3.Row
        row = conn.execute(
            "SELECT state, error, progress, total_bytes, done_bytes, entry_count, path "
            "FROM archive_jobs WHERE id = ?",
            (job_id,),
        ).fetchone()
        if row is None:
            return None
        return {key: row[key] for key in row.keys()}
    finally:
        conn.close()


def wait_archive_running(
    cfg: Config, home: Path, job_id: int, timeout: Optional[float] = None
) -> dict[str, Any]:
    deadline = time.time() + (timeout if timeout is not None else cfg.timeout)
    last: Optional[dict[str, Any]] = None
    last_error = ""
    while time.time() < deadline:
        try:
            last = read_archive_job(home, job_id)
        except sqlite3.Error as exc:
            last_error = str(exc)
            time.sleep(0.25)
            continue
        if last is not None:
            state = last.get("state")
            if state == "running":
                return last
            if state in ("failed", "canceled"):
                raise ScenarioError(
                    f"archive job {job_id} reached state {state!r}: {last.get('error') or 'no error message'}"
                )
            if state == "done":
                raise ScenarioError(
                    f"archive job {job_id} completed before sampling could start"
                )
        time.sleep(0.25)
    state = last.get("state") if last else "missing"
    raise ScenarioError(
        f"archive job {job_id} did not reach state 'running' within "
        f"{(timeout if timeout is not None else cfg.timeout):.1f}s (last state: {state})"
        + (f"; last db error: {last_error}" if last_error else "")
    )


def update_setting(home: Path, key: str, value: Any) -> None:
    conn = sqlite3.connect(db_path(home))
    try:
        _require_db_columns(conn, "settings", (key,))
        conn.execute(f"UPDATE settings SET {key} = ? WHERE id = 1", (value,))
        conn.commit()
    finally:
        conn.close()


# ---------------------------------------------------------------------------
# Scenario runners
# ---------------------------------------------------------------------------


def run_idle(
    cfg: Config,
    ctx: RunContext,
    tracker: ProcessTracker,
    homes: list[Path],
    result: dict[str, Any],
) -> None:
    home = make_home(cfg, ctx, homes, "idle")
    seed_scratch_home(cfg, home)
    session = launch_session(cfg, tracker, home, log_prefix="idle")
    wid = wait_window(
        session["env"],
        cfg.timeout,
        proc=session["app"],
        log_path=session["log_path"],
        home=home,
    )
    time.sleep(cfg.settle("idle"))
    if session["app"].poll() is not None:
        raise ScenarioError(
            f"Zylra exited during the idle settle (exit {session['app'].returncode}): "
            f"{log_tail_safe(session['log_path'], home)}"
        )
    if not window_still_exists(session["env"], wid):
        raise ScenarioError("Zylra main window disappeared before idle sampling")
    report, problems, raw_path = run_measurement(
        cfg, home, session["app"].pid, session["host"].pid, ctx.report_path("idle")
    )
    result["measurements"]["workload"] = {
        "settle_sec": cfg.settle("idle"),
        "window_id": wid,
        "window_open": True,
    }
    all_problems = _combined_problems(
        problems,
        report,
        cfg,
        required_roles=("app", "webview", "bridge-host"),
        expected_app_pid=session["app"].pid,
        expected_host_pid=session["host"].pid,
    )
    apply_doc_measurement(
        result,
        report,
        all_problems,
        raw_path,
        requested_samples=cfg.samples,
        interval=cfg.interval,
    )


def _tray_close_variant(
    cfg: Config,
    ctx: RunContext,
    tracker: ProcessTracker,
    homes: list[Path],
    result: dict[str, Any],
) -> dict[str, Any]:
    home = make_home(cfg, ctx, homes, "hidden-tray")
    seed_scratch_home(
        cfg, home, extra_settings={"minimize_to_tray": 1}, log_name="tray-seed"
    )
    session = launch_session(
        cfg, tracker, home, hidden=False, log_prefix="hidden-tray"
    )
    app = session["app"]
    host = session["host"]
    env = session["env"]
    wid = wait_window(
        env, cfg.timeout, proc=app, log_path=session["log_path"], home=home
    )
    deadline = time.time() + cfg.timeout
    renderer_before: Optional[dict[str, Any]] = None
    while time.time() < deadline:
        if app.poll() is not None:
            raise ScenarioError(
                f"Zylra exited before the close-to-tray check (exit {app.returncode}): "
                f"{log_tail_safe(session['log_path'], home)}"
            )
        listing = measure_list_processes(cfg, home, app.pid, host.pid)
        if listing["ok"] and int(listing["roles"].get("webview", 0)) > 0:
            renderer_before = listing
            break
        time.sleep(0.25)
    if renderer_before is None:
        raise ScenarioError(
            "WebKit renderer did not appear before the close-to-tray check"
        )
    time.sleep(0.5)
    # A real window-manager close (WM_DELETE_WINDOW), not xdotool windowclose
    # which destroys the X window behind GTK's back. Alt+F4 is openbox's
    # standard close binding and reaches Tauri's CloseRequested handler.
    run_xdotool(
        ["windowactivate", "--sync", wid], env, timeout=10.0, what="windowactivate"
    )
    time.sleep(0.3)
    run_xdotool(
        ["key", "--clearmodifiers", "alt+F4"],
        env,
        timeout=10.0,
        what="alt+F4 (close-to-tray)",
    )
    deadline = time.time() + cfg.timeout
    last_state: dict[str, Any] = {}
    roles_after: dict[str, int] = {}
    renderers_after: list[str] = []
    exited = False
    while time.time() < deadline:
        if app.poll() is not None:
            raise ScenarioError(
                f"Zylra exited after closing the main window with minimize_to_tray=1 "
                f"(exit {app.returncode}); close-to-tray was not honored"
            )
        window_alive = window_still_exists(env, wid)
        listing = measure_list_processes(cfg, home, app.pid, host.pid)
        roles = listing.get("roles") or {}
        renderers = renderer_processes(home)
        last_state = {
            "window_exists": window_alive,
            "roles": roles,
            "renderers": len(renderers),
            "listing_ok": listing["ok"],
            "listing_error": listing.get("error") or "",
        }
        if (
            not window_alive
            and listing["ok"]
            and int(roles.get("app", 0)) >= 1
            and not renderers
        ):
            roles_after = roles
            renderers_after = renderers
            exited = True
            break
        time.sleep(0.3)
    if not exited:
        raise ScenarioError(
            f"close-to-tray did not destroy the window and exit WebKitWebProcess within "
            f"{cfg.timeout:.1f}s: {json.dumps(last_state, sort_keys=True)}"
        )
    helpers_after = [
        cmdline.split("/")[-1].split(" ")[0]
        for cmdline in webkit_processes(home)
    ]
    update_setting(home, "minimize_to_tray", 0)
    time.sleep(cfg.settle("tray_close"))
    if app.poll() is not None:
        raise ScenarioError(
            f"Zylra exited after close-to-tray before sampling (exit {app.returncode}): "
            f"{log_tail_safe(session['log_path'], home)}"
        )
    report, problems, raw_path = run_measurement(
        cfg,
        home,
        app.pid,
        host.pid,
        ctx.report_path("hidden-tray-close"),
        label="hidden-tray-close",
    )
    if raw_path is not None and str(raw_path) not in result.get("raw_reports", []):
        result.setdefault("raw_reports", []).append(str(raw_path))
    eval_problems = _combined_problems(
        problems,
        report,
        cfg,
        required_roles=("app", "bridge-host"),
        expected_app_pid=app.pid,
        expected_host_pid=host.pid,
    )
    entry: dict[str, Any] = {
        "variant": (
            "close-to-tray (visible launch, minimize_to_tray=1, openbox Alt+F4) "
            "— renderer must exit; a remaining WebKit helper process is allowed "
            "and measured"
        ),
        "app_alive": True,
        "window_destroyed": True,
        "renderer_exited": True,
        "renderer_before_roles": renderer_before["roles"],
        "renderer_after_roles": roles_after,
        "webkit_helpers_after": helpers_after,
        "minimize_to_tray_restored": True,
        "settle_sec": cfg.settle("tray_close"),
        "validation_errors": eval_problems,
        "raw_report": str(raw_path) if raw_path is not None else None,
    }
    if isinstance(report, dict):
        entry.update(summarize_measurement(report, cfg.samples, cfg.interval))
        entry["raw_report"] = str(raw_path) if raw_path is not None else None
    if eval_problems or not isinstance(report, dict):
        entry["passed"] = False
        entry["reason"] = "; ".join(
            eval_problems or ["no measurement report produced"]
        )
        return entry
    summary = report.get("summary") if isinstance(report.get("summary"), dict) else {}
    median_bytes = summary.get("median_total_bytes")
    if (
        isinstance(median_bytes, bool)
        or not isinstance(median_bytes, (int, float))
        or median_bytes <= 0
    ):
        entry["passed"] = False
        entry["reason"] = "measurement summary has no valid median_total_bytes"
        return entry
    median_raw = float(median_bytes) / MIB
    baseline = float(result["baseline"])
    delta_raw = median_raw - baseline
    entry["median_mib"] = round_mib(median_raw, 2)
    entry["delta_mib"] = round_mib(delta_raw, 2)
    entry["passed"] = True
    entry["reason"] = (
        f"renderer exited, window destroyed, app stayed alive; measured PSS median "
        f"{median_raw:.2f} MiB (vs {baseline:.2f} MiB hidden-start baseline, "
        f"{delta_raw:+.2f} MiB); remaining WebKit helper(s): "
        f"{', '.join(helpers_after) or 'none'} (reported, not treated as renderer)"
    )
    return entry


def run_hidden(
    cfg: Config,
    ctx: RunContext,
    tracker: ProcessTracker,
    homes: list[Path],
    result: dict[str, Any],
) -> None:
    home = make_home(cfg, ctx, homes, "hidden")
    seed_scratch_home(cfg, home)
    session = launch_session(cfg, tracker, home, hidden=True, log_prefix="hidden")
    time.sleep(cfg.settle("hidden"))
    if session["app"].poll() is not None:
        raise ScenarioError(
            f"Zylra exited during the hidden settle (exit {session['app'].returncode}): "
            f"{log_tail_safe(session['log_path'], home)}"
        )
    report, problems, raw_path = run_measurement(
        cfg,
        home,
        session["app"].pid,
        session["host"].pid,
        ctx.report_path("hidden-launch"),
        label="hidden-launch",
    )
    result["measurements"]["workload"] = {
        "variant": "--hidden launch (no window)",
        "settle_sec": cfg.settle("hidden"),
    }
    all_problems = _combined_problems(
        problems,
        report,
        cfg,
        required_roles=("app", "bridge-host"),
        forbidden_roles=("webview",),
        expected_app_pid=session["app"].pid,
        expected_host_pid=session["host"].pid,
    )
    apply_doc_measurement(
        result,
        report,
        all_problems,
        raw_path,
        requested_samples=cfg.samples,
        interval=cfg.interval,
    )
    primary_passed = bool(result["passed"])
    primary_reason = str(result["reason"] or "")
    if cfg.no_tray_close:
        result["measurements"]["tray_close"] = {
            "skipped": True,
            "reason": "--no-tray-close",
        }
        return
    # Stop the hidden instance before starting the visible close-to-tray run.
    tracker.kill_all()
    _wait_bridge_down_quiet(3.0)
    time.sleep(0.2)
    try:
        tray = _tray_close_variant(cfg, ctx, tracker, homes, result)
    except ScenarioError as exc:
        tray = {"passed": False, "reason": str(exc)}
    except Exception as exc:
        tray = {
            "passed": False,
            "reason": f"unexpected error: {type(exc).__name__}: {exc}",
        }
    result["measurements"]["tray_close"] = tray
    if not tray.get("passed"):
        result["passed"] = False
        failure = f"close-to-tray variant failed: {tray.get('reason')}"
        result["reason"] = (
            failure if primary_passed else f"{primary_reason}; {failure}"
        )
    elif primary_passed:
        result["reason"] = (
            f"{primary_reason}; close-to-tray variant passed "
            f"(median {tray.get('median_mib')} MiB)"
        )


def run_downloads(
    cfg: Config,
    ctx: RunContext,
    tracker: ProcessTracker,
    homes: list[Path],
    result: dict[str, Any],
) -> None:
    home = make_home(cfg, ctx, homes, "downloads")
    seed_scratch_home(cfg, home)
    server = start_bench_server(cfg, tracker, DOWNLOAD_RATE, "downloads")
    session = launch_session(cfg, tracker, home, log_prefix="downloads")
    wid = wait_window(
        session["env"],
        cfg.timeout,
        proc=session["app"],
        log_path=session["log_path"],
        home=home,
    )
    urls = [
        f"{server['url']}/big.bin?i={index}" for index in range(DOWNLOAD_JOBS)
    ]
    bridge_add_urls(home, urls)
    wait_queue_downloads(cfg, home, DOWNLOAD_JOBS)
    time.sleep(cfg.settle("downloads"))
    rows_settled = _read_queue_rows(home)
    stats_before = fetch_server_stats(server)
    report, problems, raw_path = run_measurement(
        cfg,
        home,
        session["app"].pid,
        session["host"].pid,
        ctx.report_path("downloads"),
        label="downloads",
    )
    stats_after = fetch_server_stats(server)
    rows_after = _read_queue_rows(home)
    bytes_delta = int(stats_after.get("bytes_sent", 0)) - int(
        stats_before.get("bytes_sent", 0)
    )
    requests_delta = int(stats_after.get("requests", 0)) - int(
        stats_before.get("requests", 0)
    )
    range_delta = int(stats_after.get("range_requests", 0)) - int(
        stats_before.get("range_requests", 0)
    )
    extra: list[str] = []
    if bytes_delta <= 0:
        extra.append("bench server sent no bytes during the downloads sample window")
    settled_active = sum(
        1 for row in rows_settled if row.get("status") == "downloading"
    )
    if settled_active != DOWNLOAD_JOBS:
        extra.append(
            f"downloads were not all active right before sampling: "
            f"{settled_active}/{DOWNLOAD_JOBS} downloading "
            f"({', '.join(f'id={row.get('id')}:{row.get('status')}' for row in rows_settled)})"
        )
    after_active = sum(1 for row in rows_after if row.get("status") == "downloading")
    if after_active != DOWNLOAD_JOBS:
        extra.append(
            f"downloads did not stay active during the sample window: "
            f"{after_active}/{DOWNLOAD_JOBS} downloading after sampling "
            f"({', '.join(f'id={row.get('id')}:{row.get('status')}' for row in rows_after)})"
        )
    result["measurements"]["workload"] = {
        "window_id": wid,
        "download_jobs": DOWNLOAD_JOBS,
        "per_conn_rate": DOWNLOAD_RATE,
        "settle_sec": cfg.settle("downloads"),
        "urls": urls,
        "server_port": server["port"],
        "server_stats_before": stats_before,
        "server_stats_after": stats_after,
        "bytes_sent_delta": bytes_delta,
        "requests_delta": requests_delta,
        "range_requests_delta": range_delta,
        "queue_before_sample": [_queue_row_summary(row) for row in rows_settled],
        "queue_after_sample": [_queue_row_summary(row) for row in rows_after],
    }
    all_problems = _combined_problems(
        problems,
        report,
        cfg,
        required_roles=("app", "webview", "bridge-host"),
        expected_app_pid=session["app"].pid,
        expected_host_pid=session["host"].pid,
    )
    notes = [
        f"{after_active}/{DOWNLOAD_JOBS} downloads active during sampling",
        f"server sent {bytes_delta} bytes during sampling",
    ]
    apply_doc_measurement(
        result,
        report,
        all_problems,
        raw_path,
        requested_samples=cfg.samples,
        interval=cfg.interval,
        extra_failures=extra,
        notes=notes,
    )


def _run_history_half(
    cfg: Config,
    ctx: RunContext,
    homes: list[Path],
    label: str,
    rows_count: int,
    report_name: str,
) -> dict[str, Any]:
    half: dict[str, Any] = {
        "report": None,
        "problems": [],
        "raw_path": None,
        "history_rows": rows_count,
        "notes": [],
    }
    tracker = ProcessTracker(ctx.logs_dir)
    try:
        home = make_home(cfg, ctx, homes, label)
        seed_scratch_home(cfg, home, log_name=f"{label}-seed")
        if rows_count:
            insert_history_rows(home, rows_count)
        conn = sqlite3.connect(db_path(home))
        try:
            actual = int(conn.execute("SELECT COUNT(*) FROM history").fetchone()[0])
        finally:
            conn.close()
        if actual != rows_count:
            raise ScenarioError(
                f"history seed count mismatch for {label}: expected {rows_count}, got {actual}"
            )
        session = launch_session(cfg, tracker, home, log_prefix=label)
        wid = wait_window(
            session["env"],
            cfg.timeout,
            proc=session["app"],
            log_path=session["log_path"],
            home=home,
        )
        open_history_tab(session["env"], wid)
        half["notes"].append(f"opened History tab with Ctrl+2 (window {wid})")
        time.sleep(cfg.settle("history"))
        if session["app"].poll() is not None:
            raise ScenarioError(
                f"Zylra exited during the History settle (exit {session['app'].returncode}): "
                f"{log_tail_safe(session['log_path'], home)}"
            )
        if not window_still_exists(session["env"], wid):
            raise ScenarioError("Zylra main window disappeared during the History settle")
        report, problems, raw_path = run_measurement(
            cfg,
            home,
            session["app"].pid,
            session["host"].pid,
            ctx.report_path(report_name),
            label=report_name,
        )
        half["report"] = report
        half["raw_path"] = raw_path
        half["problems"] = _combined_problems(
            problems,
            report,
            cfg,
            required_roles=("app", "webview", "bridge-host"),
            expected_app_pid=session["app"].pid,
            expected_host_pid=session["host"].pid,
        )
        return half
    except ScenarioError as exc:
        half["problems"] = [str(exc)]
        return half
    except Exception as exc:
        half["problems"] = [f"unexpected error: {type(exc).__name__}: {exc}"]
        return half
    finally:
        tracker.kill_all()
        _wait_bridge_down_quiet(3.0)


def run_history(
    cfg: Config,
    ctx: RunContext,
    tracker: ProcessTracker,
    homes: list[Path],
    result: dict[str, Any],
) -> None:
    empty = _run_history_half(cfg, ctx, homes, "history-empty", 0, "history-empty")
    rows = _run_history_half(
        cfg, ctx, homes, "history-10k", HISTORY_ROWS, "history-10k"
    )
    apply_history_measurement(
        result,
        empty,
        rows,
        requested_samples=cfg.samples,
        interval=cfg.interval,
    )
    result["measurements"]["tab"] = "history (Ctrl+2)"
    result["measurements"]["settle_sec"] = cfg.settle("history")


def run_ytdlp(
    cfg: Config,
    ctx: RunContext,
    tracker: ProcessTracker,
    homes: list[Path],
    result: dict[str, Any],
) -> None:
    home = make_home(cfg, ctx, homes, "ytdlp")
    seed_scratch_home(cfg, home)
    prereqs = collect_prereqs(cfg)
    tools = prereqs.get("tools") or {}
    managed = prepare_managed_tools(cfg, home, tools)
    server = start_bench_server(cfg, tracker, YTDLP_RATE, "ytdlp")
    urls = seed_ytdlp_queue_rows(cfg, home, server["port"], 4)
    session = launch_session(cfg, tracker, home, log_prefix="ytdlp")
    wid = wait_window(
        session["env"],
        cfg.timeout,
        proc=session["app"],
        log_path=session["log_path"],
        home=home,
    )
    rows_active = wait_ytdlp_active(cfg, home)
    time.sleep(cfg.settle("ytdlp"))
    rows_settled = _read_queue_rows(home)
    stats_before = fetch_server_stats(server)
    report, problems, raw_path = run_measurement(
        cfg,
        home,
        session["app"].pid,
        session["host"].pid,
        ctx.report_path("ytdlp"),
        label="ytdlp",
    )
    stats_after = fetch_server_stats(server)
    rows_after = _read_queue_rows(home)
    bytes_delta = int(stats_after.get("bytes_sent", 0)) - int(
        stats_before.get("bytes_sent", 0)
    )
    requests_delta = int(stats_after.get("requests", 0)) - int(
        stats_before.get("requests", 0)
    )
    active_before = sum(
        1 for row in rows_settled if row.get("status") == "downloading"
    )
    active_after = sum(
        1 for row in rows_after if row.get("status") == "downloading"
    )
    extra: list[str] = []
    if bytes_delta <= 0:
        extra.append("bench server sent no bytes during the yt-dlp sample window")
    if active_before < 2:
        extra.append(
            f"yt-dlp queue did not have >=2 active rows right before sampling: "
            f"{active_before}/{YTDLP_JOBS} downloading"
        )
    if active_after < 2:
        extra.append(
            f"yt-dlp queue did not keep >=2 active rows during sampling: "
            f"{active_after}/{YTDLP_JOBS} downloading after sampling"
        )
    result["measurements"]["workload"] = {
        "window_id": wid,
        "jobs": YTDLP_JOBS,
        "concurrent_fragments": 4,
        "per_conn_rate": YTDLP_RATE,
        "settle_sec": cfg.settle("ytdlp"),
        "urls": urls,
        "managed_tools": managed,
        "server_port": server["port"],
        "server_stats_before": stats_before,
        "server_stats_after": stats_after,
        "bytes_sent_delta": bytes_delta,
        "requests_delta": requests_delta,
        "queue_before_sample": [_queue_row_summary(row) for row in rows_settled],
        "queue_after_sample": [_queue_row_summary(row) for row in rows_after],
        "active_rows_at_wait": [_queue_row_summary(row) for row in rows_active],
    }
    all_problems = _combined_problems(
        problems,
        report,
        cfg,
        required_roles=("app", "webview", "bridge-host"),
        expected_app_pid=session["app"].pid,
        expected_host_pid=session["host"].pid,
        min_ytdlp_processes=2,
    )
    notes = [
        f"{active_after}/{YTDLP_JOBS} yt-dlp jobs downloading after sampling",
        f"server sent {bytes_delta} bytes during sampling",
        "current app may cap concurrent yt-dlp jobs at 2; >=2 active is the acceptance gate",
    ]
    apply_doc_measurement(
        result,
        report,
        all_problems,
        raw_path,
        requested_samples=cfg.samples,
        interval=cfg.interval,
        extra_failures=extra,
        notes=notes,
    )


def run_7z(
    cfg: Config,
    ctx: RunContext,
    tracker: ProcessTracker,
    homes: list[Path],
    result: dict[str, Any],
) -> None:
    home = make_home(cfg, ctx, homes, "7z")
    seed_scratch_home(cfg, home)
    seeded = seed_7z_job(cfg, home)
    session = launch_session(cfg, tracker, home, log_prefix="7z")
    wid = wait_window(
        session["env"],
        cfg.timeout,
        proc=session["app"],
        log_path=session["log_path"],
        home=home,
    )
    archive_state = wait_archive_running(cfg, home, int(seeded["job_id"]))
    if cfg.settle("7z") > 0:
        time.sleep(cfg.settle("7z"))
    report, problems, raw_path = run_measurement(
        cfg,
        home,
        session["app"].pid,
        session["host"].pid,
        ctx.report_path("7z"),
        label="7z",
    )
    state_after = None
    state_error = None
    try:
        state_after = read_archive_job(home, int(seeded["job_id"]))
    except sqlite3.Error as exc:
        state_error = str(exc)
    extra: list[str] = []
    if not isinstance(archive_state, dict) or archive_state.get("state") != "running":
        extra.append("archive job was not running when sampling started")
    result["measurements"]["workload"] = {
        "window_id": wid,
        "job_id": seeded.get("job_id"),
        "queue_id": seeded.get("queue_id"),
        "batch_id": seeded.get("batch_id"),
        "job_name": seeded.get("job_name"),
        "format": seeded.get("format"),
        "large_file": seeded.get("large_file"),
        "large_bytes": seeded.get("large_bytes"),
        "state_at_sample_start": archive_state,
        "state_after_sample": state_after,
        "state_after_error": state_error,
        "settle_sec": cfg.settle("7z"),
    }
    all_problems = _combined_problems(
        problems,
        report,
        cfg,
        required_roles=("app", "webview", "bridge-host"),
        expected_app_pid=session["app"].pid,
        expected_host_pid=session["host"].pid,
    )
    notes = [f"archive job {seeded.get('job_id')} was running when sampling started"]
    if isinstance(state_after, dict):
        notes.append(f"archive state after sampling: {state_after.get('state')}")
    apply_doc_measurement(
        result,
        report,
        all_problems,
        raw_path,
        requested_samples=cfg.samples,
        interval=cfg.interval,
        extra_failures=extra,
        notes=notes,
    )


def _run_fragment_value(
    cfg: Config,
    ctx: RunContext,
    homes: list[Path],
    fragments: int,
) -> dict[str, Any]:
    entry: dict[str, Any] = {
        "concurrent_fragments": fragments,
        "passed": False,
        "reason": None,
        "measurements": {},
        "raw_report": None,
        "workload": {},
    }
    tracker = ProcessTracker(ctx.logs_dir)
    try:
        home = make_home(cfg, ctx, homes, f"fragments-{fragments}")
        seed_scratch_home(cfg, home)
        prereqs = collect_prereqs(cfg)
        tools = prereqs.get("tools") or {}
        managed = prepare_managed_tools(cfg, home, tools)
        server = start_bench_server(cfg, tracker, YTDLP_RATE, f"fragments-{fragments}")
        urls = seed_ytdlp_queue_rows(cfg, home, server["port"], fragments)
        session = launch_session(cfg, tracker, home, log_prefix=f"fragments-{fragments}")
        wait_window(
            session["env"],
            cfg.timeout,
            proc=session["app"],
            log_path=session["log_path"],
            home=home,
        )
        rows_active = wait_ytdlp_active(cfg, home)
        time.sleep(cfg.settle("ytdlp"))
        rows_settled = _read_queue_rows(home)
        stats_before = fetch_server_stats(server)
        report, problems, raw_path = run_measurement(
            cfg,
            home,
            session["app"].pid,
            session["host"].pid,
            ctx.report_path(f"fragments-{fragments}"),
            label=f"fragments-{fragments}",
        )
        stats_after = fetch_server_stats(server)
        rows_after = _read_queue_rows(home)
        bytes_delta = int(stats_after.get("bytes_sent", 0)) - int(
            stats_before.get("bytes_sent", 0)
        )
        active_after = sum(
            1 for row in rows_after if row.get("status") == "downloading"
        )
        extra: list[str] = []
        if bytes_delta <= 0:
            extra.append("bench server sent no bytes during the fragments sample window")
        if active_after < 2:
            extra.append(
                f"fewer than 2 yt-dlp jobs remained active during sampling: {active_after}/{YTDLP_JOBS}"
            )
        all_problems = _combined_problems(
            problems,
            report,
            cfg,
            required_roles=("app", "webview", "bridge-host"),
            expected_app_pid=session["app"].pid,
            expected_host_pid=session["host"].pid,
            min_ytdlp_processes=2,
        )
        entry["workload"] = {
            "concurrent_fragments": fragments,
            "jobs": YTDLP_JOBS,
            "per_conn_rate": YTDLP_RATE,
            "urls": urls,
            "managed_tools": managed,
            "server_port": server["port"],
            "bytes_sent_delta": bytes_delta,
            "active_rows_at_wait": [_queue_row_summary(row) for row in rows_active],
            "queue_before_sample": [_queue_row_summary(row) for row in rows_settled],
            "queue_after_sample": [_queue_row_summary(row) for row in rows_after],
        }
        if raw_path is not None:
            entry["raw_report"] = str(raw_path)
        if isinstance(report, dict):
            entry["measurements"] = summarize_measurement(
                report, cfg.samples, cfg.interval
            )
            entry["measurements"]["validation_errors"] = list(all_problems)
            entry["measurements"]["assertion_failures"] = list(extra)
        else:
            entry["measurements"] = {
                "validation_errors": list(all_problems),
                "assertion_failures": list(extra),
            }
        if all_problems or extra or not isinstance(report, dict):
            messages = list(all_problems) if all_problems else []
            messages.extend(extra)
            if not messages:
                messages.append("no measurement report produced")
            entry["passed"] = False
            entry["reason"] = "; ".join(messages)
            return entry
        median = entry["measurements"].get("median_mib")
        entry["passed"] = True
        entry["reason"] = (
            f"PSS median {median} MiB with concurrent_fragments={fragments} "
            f"({active_after}/{YTDLP_JOBS} jobs active after sampling, "
            f"{bytes_delta} bytes sent during sampling)"
        )
        return entry
    except ScenarioError as exc:
        entry["passed"] = False
        entry["reason"] = str(exc)
        entry["measurements"]["validation_errors"] = [str(exc)]
        return entry
    except Exception as exc:
        entry["passed"] = False
        entry["reason"] = f"unexpected error: {type(exc).__name__}: {exc}"
        entry["measurements"]["validation_errors"] = [entry["reason"]]
        return entry
    finally:
        tracker.kill_all()
        _wait_bridge_down_quiet(3.0)


def run_fragments(
    cfg: Config,
    ctx: RunContext,
    tracker: ProcessTracker,
    homes: list[Path],
    result: dict[str, Any],
) -> None:
    # `tracker` is unused: each fragment value uses its own tracker for isolation.
    del tracker
    entries: list[dict[str, Any]] = []
    for value in cfg.fragment_values:
        entries.append(_run_fragment_value(cfg, ctx, homes, value))
    result["measurements"]["fragments"] = entries
    result["measurements"]["fragment_values"] = list(cfg.fragment_values)
    result["raw_reports"] = [
        entry["raw_report"] for entry in entries if entry.get("raw_report")
    ]
    measured = [entry for entry in entries if entry.get("passed")]
    failed = [entry for entry in entries if not entry.get("passed")]
    result["passed"] = len(failed) == 0 and len(measured) == len(entries)
    if result["passed"]:
        parts = []
        for entry in entries:
            median = ((entry.get("measurements") or {}).get("median_mib"))
            parts.append(f"{entry.get('concurrent_fragments')}={median} MiB")
        result["reason"] = "diagnostic fragments sweep measured: " + ", ".join(parts)
    else:
        problems = []
        for entry in failed:
            problems.append(
                f"fragments={entry.get('concurrent_fragments')}: {entry.get('reason')}"
            )
        result["reason"] = "; ".join(problems) if problems else "fragments sweep incomplete"


# ---------------------------------------------------------------------------
# CLI / orchestration
# ---------------------------------------------------------------------------


SCENARIO_RUNNERS: dict[str, Callable[[Config, RunContext, ProcessTracker, list[Path], dict[str, Any]], None]] = {
    "idle": run_idle,
    "hidden": run_hidden,
    "downloads": run_downloads,
    "history": run_history,
    "ytdlp": run_ytdlp,
    "7z": run_7z,
    "fragments": run_fragments,
}


def build_parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(
        description=(
            "Measure real Zylra release PSS against docs/perf/memory-baseline.md. "
            "Only real measurements are recorded; prereq/measurement failures become "
            "passed:false entries (never fake passes)."
        )
    )
    parser.add_argument(
        "--scenarios",
        default=",".join(CORE_SCENARIOS),
        help=(
            "Comma-separated scenarios to run. "
            f"Default: {','.join(CORE_SCENARIOS)}. "
            "Valid: idle,hidden,downloads,history,ytdlp,7z,fragments "
            "(aliases: 7zip/archive/sevenz, yt-dlp, tray, fragment)."
        ),
    )
    parser.add_argument(
        "--fragments",
        action="store_true",
        help="Include the diagnostic concurrent_fragments yt-dlp sweep.",
    )
    parser.add_argument(
        "--fragment-values",
        default=None,
        help=(
            "Comma-separated concurrent_fragments values for the fragments sweep "
            f"(default: {','.join(str(v) for v in FRAGMENT_VALUES_DEFAULT)})."
        ),
    )
    parser.add_argument(
        "--no-tray-close",
        action="store_true",
        help="Skip the hidden-scenario close-to-tray variant.",
    )
    parser.add_argument(
        "--app-bin",
        default=os.environ.get("ZYLRA_BIN", str(DEFAULT_BIN)),
        help="Path to the release Zylra binary (env: ZYLRA_BIN).",
    )
    parser.add_argument(
        "--host-bin",
        default=os.environ.get("ZYLRA_HOST"),
        help=(
            "Path to zylra-host sidecar (env: ZYLRA_HOST). "
            "Default: native-host/target/release/zylra-host or next to --app-bin."
        ),
    )
    parser.add_argument(
        "--yt-dlp-bin",
        default=os.environ.get("ZYLRA_YTDLP"),
        help="Source yt-dlp binary to copy/symlink into the scratch app-data/bin (env: ZYLRA_YTDLP).",
    )
    parser.add_argument(
        "--ffmpeg-bin",
        default=os.environ.get("ZYLRA_FFMPEG"),
        help="Source ffmpeg binary to copy/symlink into the scratch app-data/bin (env: ZYLRA_FFMPEG).",
    )
    parser.add_argument(
        "--json",
        default=str(DEFAULT_JSON),
        help=f"Output JSON report path (default: {DEFAULT_JSON}).",
    )
    parser.add_argument(
        "--work-dir",
        default=os.environ.get("ZYLRA_STAGE3_WORK", str(DEFAULT_WORK)),
        help="Scratch work directory for homes/logs/bench files (env: ZYLRA_STAGE3_WORK).",
    )
    parser.add_argument(
        "--samples",
        type=int,
        default=DEFAULT_SAMPLES,
        help=f"measure-memory sample count per scenario (default: {DEFAULT_SAMPLES}).",
    )
    parser.add_argument(
        "--interval",
        type=float,
        default=DEFAULT_INTERVAL,
        help=f"measure-memory sample interval seconds (default: {DEFAULT_INTERVAL}).",
    )
    parser.add_argument(
        "--timeout",
        type=float,
        default=30.0,
        help="Per-step timeout in seconds for startup/waits (default: 30).",
    )
    parser.add_argument(
        "--settle",
        default=None,
        help=(
            "Comma-separated settle overrides key=seconds "
            "(keys: idle,hidden,history,downloads,ytdlp,tray_close,7z)."
        ),
    )
    parser.add_argument(
        "--keep",
        action="store_true",
        help="Keep scratch HOME directories under the work dir for debugging.",
    )
    parser.add_argument(
        "--list",
        action="store_true",
        help="List available scenarios and exit.",
    )
    return parser


def _default_host_bin(app_bin: Path) -> Path:
    env = os.environ.get("ZYLRA_HOST")
    if env:
        return Path(env)
    candidates = [
        REPO / "native-host" / "target" / "release" / "zylra-host",
        app_bin.resolve().parent / "zylra-host",
    ]
    for candidate in candidates:
        if candidate.exists():
            return candidate
    return candidates[0]


def _make_run_id() -> str:
    stamp = datetime.now(timezone.utc).strftime("%Y%m%dT%H%M%SZ")
    return f"{stamp}-{os.getpid()}"


def _write_json_atomic(path: Path, data: dict[str, Any]) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    tmp = path.with_name(path.name + ".tmp")
    tmp.write_text(json.dumps(data, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")
    tmp.replace(path)


def _result_for_scenario(name: str) -> dict[str, Any]:
    if name == "history":
        return result_for_history()
    if name == "fragments":
        return result_for_fragments()
    return result_for_doc_scenario(name)


def _prereq_failure_result(name: str, issues: list[str], prereqs: dict[str, Any]) -> dict[str, Any]:
    result = _result_for_scenario(name)
    result["passed"] = False
    result["reason"] = "prerequisites missing: " + "; ".join(issues)
    result["measurements"]["prereq_failures"] = list(issues)
    result["measurements"]["prereqs"] = prereqs
    return result


def _scenario_error_result(name: str, exc: BaseException) -> dict[str, Any]:
    result = _result_for_scenario(name)
    result["passed"] = False
    result["reason"] = f"scenario error: {type(exc).__name__}: {exc}"
    result["measurements"]["error"] = {
        "type": type(exc).__name__,
        "message": str(exc),
    }
    return result


def _print_summary(report: dict[str, Any]) -> None:
    scenarios = report.get("scenarios") or []
    passed = sum(1 for item in scenarios if isinstance(item, dict) and item.get("passed"))
    total = len(scenarios)
    print(f"Stage 3 memory report: {report.get('json_path')}")
    print(f"Scenarios: {passed}/{total} passed")
    for item in scenarios:
        if not isinstance(item, dict):
            continue
        name = item.get("scenario")
        status = "PASS" if item.get("passed") else "FAIL"
        after = item.get("after")
        delta = item.get("delta")
        detail = f"after={after} MiB delta={delta} MiB" if after is not None else "after=n/a"
        reason = item.get("reason") or ""
        print(f"- {status} {name}: {detail} :: {reason}")


def build_config(args: argparse.Namespace) -> Config:
    app_bin = Path(args.app_bin).expanduser()
    host_arg = args.host_bin
    host_bin = Path(host_arg).expanduser() if host_arg else _default_host_bin(app_bin)
    yt_dlp_bin = Path(args.yt_dlp_bin).expanduser() if args.yt_dlp_bin else None
    ffmpeg_bin = Path(args.ffmpeg_bin).expanduser() if args.ffmpeg_bin else None
    work_dir = Path(args.work_dir).expanduser()
    json_out = Path(args.json).expanduser()
    samples = int(args.samples)
    if samples <= 0:
        raise ValueError("--samples must be > 0")
    interval = float(args.interval)
    if interval <= 0:
        raise ValueError("--interval must be > 0")
    timeout = float(args.timeout)
    if timeout <= 0:
        raise ValueError("--timeout must be > 0")
    settles = dict(SETTLE_DEFAULTS)
    settles.update(parse_settle_overrides(args.settle))
    fragment_values = parse_fragment_values(args.fragment_values)
    return Config(
        app_bin=app_bin,
        host_bin=host_bin,
        yt_dlp_bin=yt_dlp_bin,
        ffmpeg_bin=ffmpeg_bin,
        work_dir=work_dir,
        json_out=json_out,
        samples=samples,
        interval=interval,
        timeout=timeout,
        settles=settles,
        fragment_values=fragment_values,
        keep=bool(args.keep),
        no_tray_close=bool(args.no_tray_close),
    )


def main(argv: Optional[list[str]] = None) -> int:
    parser = build_parser()
    args = parser.parse_args(argv)

    if args.list:
        print("Core scenarios: " + ", ".join(CORE_SCENARIOS))
        print("Optional scenarios: fragments")
        print("Aliases: " + ", ".join(f"{k}={v}" for k, v in sorted(SCENARIO_ALIASES.items())))
        return 0

    try:
        scenarios = parse_scenarios(args.scenarios, fragments=bool(args.fragments))
        cfg = build_config(args)
    except ValueError as exc:
        print(f"error: {exc}", file=sys.stderr)
        return 2

    run_id = _make_run_id()
    run_dir = cfg.work_dir / "runs" / run_id
    homes_dir = run_dir / "homes"
    logs_dir = run_dir / "logs"
    ctx = RunContext(run_id=run_id, run_dir=run_dir, homes_dir=homes_dir, logs_dir=logs_dir)

    prereqs = collect_prereqs(cfg)
    report: dict[str, Any] = {
        "schema": 1,
        "kind": "stage3-memory",
        "started_at": utc_now(),
        "finished_at": None,
        "run_id": run_id,
        "work_dir": str(cfg.work_dir),
        "run_dir": str(run_dir),
        "json_path": str(cfg.json_out),
        "app_bin": str(cfg.app_bin),
        "host_bin": str(cfg.host_bin),
        "config": {
            "samples": cfg.samples,
            "interval_sec": cfg.interval,
            "timeout_sec": cfg.timeout,
            "settles": dict(cfg.settles),
            "fragment_values": list(cfg.fragment_values),
            "keep": cfg.keep,
            "no_tray_close": cfg.no_tray_close,
            "scenarios": list(scenarios),
        },
        "reference": {
            "source": REFERENCE["source"],
            "doc_path": REFERENCE["path"],
            "history_delta_threshold_mib": HISTORY_DELTA_THRESHOLD_MIB,
        },
        "prereqs": prereqs,
        "scenarios": [],
        "summary": {},
    }

    homes: list[Path] = []
    interrupted: dict[str, Any] = {"signal": None}
    previous_handlers: dict[int, Any] = {}

    def _handle_signal(signum: int, _frame: Any) -> None:
        interrupted["signal"] = signum
        raise KeyboardInterrupt(f"signal {signum}")

    for sig in (signal.SIGINT, signal.SIGTERM):
        try:
            previous_handlers[sig] = signal.getsignal(sig)
            signal.signal(sig, _handle_signal)
        except Exception:
            pass

    exit_code = 0
    try:
        for name in scenarios:
            issues = scenario_prereq_issues(cfg, name, prereqs)
            if issues:
                report["scenarios"].append(_prereq_failure_result(name, issues, prereqs))
                continue
            result = _result_for_scenario(name)
            tracker = ProcessTracker(ctx.logs_dir)
            try:
                runner = SCENARIO_RUNNERS[name]
                runner(cfg, ctx, tracker, homes, result)
            except ScenarioError as exc:
                # Runner may have partially populated result; preserve it but mark failure.
                result["passed"] = False
                result["reason"] = str(exc)
                measurements = result.setdefault("measurements", {})
                errors = measurements.setdefault("errors", [])
                if isinstance(errors, list):
                    errors.append(str(exc))
            except KeyboardInterrupt:
                raise
            except Exception as exc:
                err = _scenario_error_result(name, exc)
                # preserve any raw reports/result shape info if useful? keep simple.
                result = err
            finally:
                try:
                    tracker.kill_all()
                except Exception:
                    pass
                _wait_bridge_down_quiet(3.0)
            report["scenarios"].append(result)
    except KeyboardInterrupt as exc:
        exit_code = 130
        report["interrupted"] = {
            "signal": interrupted.get("signal"),
            "message": str(exc),
        }
        # Mark unrun scenarios as not executed.
        ran = {item.get("scenario") for item in report["scenarios"] if isinstance(item, dict)}
        for name in scenarios:
            if name not in ran:
                item = _result_for_scenario(name)
                item["passed"] = False
                item["reason"] = "not run: interrupted"
                report["scenarios"].append(item)
    finally:
        try:
            # Last-resort cleanup for any stray bridge.
            _wait_bridge_down_quiet(1.0)
        except Exception:
            pass
        cleanup_homes(cfg, homes)
        for sig, handler in previous_handlers.items():
            try:
                signal.signal(sig, handler)
            except Exception:
                pass

    report["finished_at"] = utc_now()
    scenario_results = [s for s in report.get("scenarios", []) if isinstance(s, dict)]
    passed = sum(1 for s in scenario_results if s.get("passed"))
    failed = sum(1 for s in scenario_results if not s.get("passed"))
    report["summary"] = {
        "total": len(scenario_results),
        "passed": passed,
        "failed": failed,
        "all_passed": failed == 0 and len(scenario_results) == len(scenarios),
        "selected_scenarios": list(scenarios),
    }
    if report["summary"]["all_passed"] is False and exit_code == 0:
        exit_code = 1

    _write_json_atomic(cfg.json_out, report)
    report["json_path"] = str(cfg.json_out)
    _print_summary(report)
    if interrupted.get("signal") is not None and exit_code == 0:
        exit_code = 130
    return exit_code


if __name__ == "__main__":
    raise SystemExit(main())

