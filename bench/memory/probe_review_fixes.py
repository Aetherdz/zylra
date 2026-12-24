#!/usr/bin/env python3
import json
import subprocess
import sys
import time

sys.path.insert(0, str(__import__("pathlib").Path(__file__).resolve().parent))
import measure_history as mh


def win_geo(env, wid):
    info = subprocess.run(["xwininfo", "-id", wid], env=env, capture_output=True, text=True).stdout
    x = int(info.split("Absolute upper-left X:")[1].split()[0])
    y = int(info.split("Absolute upper-left Y:")[1].split()[0])
    w = int(info.split("Width:")[1].split()[0])
    h = int(info.split("Height:")[1].split()[0])
    return x, y, w, h


def resize(env, wid, width, height=800):
    subprocess.run(["xdotool", "windowsize", wid, str(width), str(height)], env=env)
    time.sleep(1.8)


def drag_scrollbar(env, wid, frac):
    x, y, w, h = win_geo(env, wid)
    sx = x + w - 6
    top = y + 12
    subprocess.run(["xdotool", "mousemove", str(sx), str(top)], env=env)
    subprocess.run(["xdotool", "mousedown", "1"], env=env)
    target = top + int((h - 24) * frac)
    steps = 25
    for i in range(1, steps + 1):
        yy = top + (target - top) * i // steps
        subprocess.run(["xdotool", "mousemove", str(sx), str(yy)], env=env)
        time.sleep(0.02)
    subprocess.run(["xdotool", "mouseup", "1"], env=env)


def test_resize():
    home = mh.WORK / "probe-resize"
    mh.seed_home(home, 10000)
    proc, host = mh.launch(home, "probe-resize.log")
    try:
        time.sleep(4)
        wid = mh.open_history(home)
        env = mh.env_for(home)
        time.sleep(15)
        resize(env, wid, 1260)
        print("geo 1260:", win_geo(env, wid), flush=True)
        drag_scrollbar(env, wid, 0.92)
        time.sleep(2.0)
        mh.screenshot(home, "probe-resize-a-before.png")
        resize(env, wid, 1100)
        print("geo 1100:", win_geo(env, wid), flush=True)
        mh.screenshot(home, "probe-resize-b-after.png")
        resize(env, wid, 1260)
        mh.screenshot(home, "probe-resize-c-back.png")
    finally:
        if host is not None:
            mh.kill_tree(host)
        mh.kill_tree(proc)


def test_focus_scroll():
    home = mh.WORK / "probe-focus"
    mh.seed_home(home, 10000)
    proc, host = mh.launch(home, "probe-focus.log")
    try:
        time.sleep(4)
        wid = mh.open_history(home)
        env = mh.env_for(home)
        time.sleep(15)
        x, y, w, h = win_geo(env, wid)
        print("geo:", (x, y, w, h), flush=True)
        # Focus a button on the first row ("Copy link").
        subprocess.run(
            ["xdotool", "mousemove", str(x + 953), str(y + 294), "click", "1"],
            env=env,
        )
        time.sleep(0.6)
        mh.screenshot(home, "probe-focus-0-clicked.png")
        # Keep focus on the button and jump to the end of the list.
        subprocess.run(["xdotool", "key", "End"], env=env)
        time.sleep(1.0)
        subprocess.run(["xdotool", "key", "End"], env=env)
        time.sleep(3.0)
        mh.screenshot(home, "probe-focus-1-scrolled.png")
        out = mh.RUNS / "probe-focus-scrolled.json"
        subprocess.run(
            [sys.executable, str(mh.MEASURE), "--app", "zylra", "--samples", "10",
             "--interval", "0.5", "--cpu", "--json", str(out)],
            env=env, check=False, capture_output=True,
        )
        s = json.loads(out.read_text())["summary"]
        print("focus-scroll", json.dumps({
            "median_mib": round(s["median_total_bytes"] / 1048576, 1),
            "roles_mib": {k: round(v / 1048576, 1) for k, v in s["median_by_role"].items()},
            "ui_cpu": s.get("median_ui_cpu_percent"),
        }), flush=True)
    finally:
        if host is not None:
            mh.kill_tree(host)
        mh.kill_tree(proc)


if __name__ == "__main__":
    which = sys.argv[1] if len(sys.argv) > 1 else "both"
    mh.ensure_display()
    if which in ("resize", "both"):
        test_resize()
    if which in ("focus", "both"):
        test_focus_scroll()
