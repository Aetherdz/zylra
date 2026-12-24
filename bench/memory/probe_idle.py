#!/usr/bin/env python3
import json
import subprocess
import sys
import time

sys.path.insert(0, str(__import__("pathlib").Path(__file__).resolve().parent))
import measure_history as mh

home = mh.WORK / "probe-idle-current"
mh.ensure_display()
mh.seed_home(home, 10000)
proc, host = mh.launch(home, "probe-idle-current.log")
try:
    time.sleep(24)
    env = mh.env_for(home)
    out = mh.RUNS / "probe-idle-current.json"
    subprocess.run(
        [sys.executable, str(mh.MEASURE), "--app", "zylra", "--samples", "20",
         "--interval", "0.5", "--cpu", "--json", str(out)],
        env=env, check=False, capture_output=True,
    )
    s = json.loads(out.read_text())["summary"]
    print("idle-current", round(s["median_total_bytes"] / 1048576, 1),
          {k: round(v / 1048576, 1) for k, v in s["median_by_role"].items()},
          "ui_cpu", s.get("median_ui_cpu_percent"))
finally:
    if host is not None:
        mh.kill_tree(host)
    mh.kill_tree(proc)
