#!/usr/bin/env python3
import json
import subprocess
import sys
import time

sys.path.insert(0, str(__import__("pathlib").Path(__file__).resolve().parent))
import measure_history as mh


def snap(env, label):
    out = mh.RUNS / f"probe-stage-{label}.json"
    subprocess.run(
        [sys.executable, str(mh.MEASURE), "--app", "zylra", "--samples", "5",
         "--interval", "0.5", "--cpu", "--json", str(out)],
        env=env, check=False, capture_output=True,
    )
    s = json.loads(out.read_text())["summary"]
    print(label, json.dumps({
        "median_mib": round(s["median_total_bytes"] / 1048576, 1),
        "roles": {k: round(v / 1048576, 1) for k, v in s["median_by_role"].items()},
        "ui_cpu": s.get("median_ui_cpu_percent"),
    }), flush=True)


def field_click(env, wid):
    info = subprocess.run(["xwininfo", "-id", wid], env=env, capture_output=True, text=True).stdout
    x = int(info.split("Absolute upper-left X:")[1].split()[0])
    y = int(info.split("Absolute upper-left Y:")[1].split()[0])
    subprocess.run(["xdotool", "mousemove", str(x + 600), str(y + 145), "click", "1"], env=env)


home = mh.WORK / "probe-search"
mh.ensure_display()
mh.seed_home(home, 10000)
proc, host = mh.launch(home, "probe-search.log")
try:
    time.sleep(4)
    wid = mh.open_history(home)
    env = mh.env_for(home)
    time.sleep(20)
    snap(env, "A-top")
    field_click(env, wid)
    time.sleep(10)
    snap(env, "B-focused")
    subprocess.run(["xdotool", "type", "--delay", "30", "zzz"], env=env)
    time.sleep(10)
    snap(env, "C-nomatch")
    subprocess.run(["xdotool", "key", "--clearmodifiers", "ctrl+a"], env=env)
    subprocess.run(["xdotool", "key", "--clearmodifiers", "BackSpace"], env=env)
    time.sleep(10)
    snap(env, "D-cleared")
    subprocess.run(["xdotool", "type", "--delay", "30", "Archive item 9999"], env=env)
    time.sleep(10)
    snap(env, "E-match")
finally:
    if host is not None:
        mh.kill_tree(host)
    mh.kill_tree(proc)
