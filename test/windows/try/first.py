"""first.py PORT: a window opened on the board, 3D pressed after a while on it, and how long until SexyRendr's first picture; then all again."""
import json
import os
import shutil
import subprocess
import sys
import time
from pathlib import Path

shutil.rmtree("placa-de-ejemplo/.kicad-mcp", ignore_errors=True)  # never prepared
Path("first.json").write_text(json.dumps([{"select": 0}, {"wait": 3000}, {"click": "rail:Board"}, {"wait": 25000}, {"mark": "go"}, {"view": "3d"}, {"wait": 90000}]))
for name in ("first time", "opened again"):
    log = Path("first.log")
    with log.open("wb") as out:
        t = time.monotonic()
        p = subprocess.Popen(["app/backplane-gpui.exe", "--url", f"ws://127.0.0.1:{sys.argv[1]}", "--token-file", "datos/token", "--theme", "dark",
                              "--script", "first.json", "--exit-after", "200"], stdout=out, stderr=out, env={**os.environ, "BACKPLANE_STUDIO_TIMING": "1", "BACKPLANE_STUDIO_TIMES": "3d.log"})
        go = done = ahead = None
        while p.poll() is None and time.monotonic() - t < 180 and not done:
            said, now = log.read_bytes(), time.monotonic()
            pictured = b"GPUI Studio" in said
            if go is None and b'"go"' in said:
                go, ahead = now, pictured
            if go and pictured:
                done = now
            time.sleep(0.02)
        p.kill()
        p.wait()
    print(f"3D, {name}: " + (f"SexyRendr's first picture {done - go:.1f} s after the press" if done else "no picture") + (" (it had drawn before)" if ahead else ""), flush=True)
    print(Path("3d.log").read_text() if Path("3d.log").exists() else "no 3d.log", flush=True)
    Path("3d.log").unlink(missing_ok=True)
    time.sleep(8)
