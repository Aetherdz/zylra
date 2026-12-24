#!/usr/bin/env python3
import os
import subprocess
import sys
import time

sys.path.insert(0, str(__import__("pathlib").Path(__file__).resolve().parent))
import measure_history as mh

DISPLAY = ":98"
home = mh.WORK / "probe-narrow"


def env98(h):
    env = mh.env_for(h)
    env["DISPLAY"] = DISPLAY
    return env


xvfb = subprocess.Popen(
    ["Xvfb", DISPLAY, "-screen", "0", "1280x1000x24", "-nolisten", "tcp"],
    stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, start_new_session=True,
)
time.sleep(1.5)
mh.seed_home(home, 10000)
env = env98(home)
log = open(mh.WORK / "probe-narrow.log", "wb")
proc = subprocess.Popen([str(mh.BIN)], env=env, stdout=log, stderr=log, start_new_session=True)
try:
    mh.wait_bridge()
    time.sleep(4)
    wids = subprocess.run(
        ["xdotool", "search", "--onlyvisible", "--name", "^Zylra$"],
        env=env, capture_output=True, text=True,
    ).stdout.split()
    print("wids", wids, flush=True)
    wid = wids[-1]
    # Select the History tab with a click at the sidebar position (window is
    # at 0,0 without a WM; Ctrl+2 also works when focused).
    subprocess.run(["xdotool", "windowfocus", "--sync", wid], env=env, timeout=10)
    subprocess.run(["xdotool", "key", "--clearmodifiers", "ctrl+2"], env=env, timeout=10)
    time.sleep(3)
    for width, label in [(700, "w700"), (600, "w600")]:
        subprocess.run(["xdotool", "windowsize", wid, str(width), "800"], env=env, timeout=10)
        time.sleep(2.5)
        info = subprocess.run(["xwininfo", "-id", wid], env=env, capture_output=True, text=True).stdout
        w = int(info.split("Width:")[1].split()[0])
        h = int(info.split("Height:")[1].split()[0])
        print(label, "actual", w, h, flush=True)
        subprocess.run(
            ["scrot", "-o", str(mh.RUNS / f"zylra-case5-after-{label}.png")],
            env=env, timeout=15, check=False,
        )
finally:
    mh.kill_tree(proc)
    try:
        os.killpg(os.getpgid(xvfb.pid), 9)
    except Exception:
        xvfb.kill()
