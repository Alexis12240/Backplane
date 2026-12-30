"""first.py PORT SHOTS: a window opened on the board, 3D pressed, and how long until SexyRendr's first picture, with pictures of the light page going over
into it: after a while on the board, again, and at once."""
import json
import os
import shutil
import subprocess
import sys
import time
from pathlib import Path

shutil.rmtree("placa-de-ejemplo/.kicad-mcp", ignore_errors=True)  # never prepared
from PIL import Image, ImageGrab


def look():
    return ImageGrab.grab((989, 88, 1689, 962)).resize((350, 437))


STEPS = [{"select": 0}, {"wait": 3000}, {"click": "rail:Board"}, {"wait": 25000}, {"mark": "go"}, {"view": "3d"}, {"wait": 90000}]
Path("first.json").write_text(json.dumps(STEPS))
Path("at-once.json").write_text(json.dumps([s for s in STEPS if s != {"wait": 25000}]))
for n, name in enumerate(("first time", "opened again", "at once")):
    seen = []
    log = Path("first.log")
    with log.open("wb") as out:
        t = time.monotonic()
        p = subprocess.Popen(["app/backplane-gpui.exe", "--url", f"ws://127.0.0.1:{sys.argv[1]}", "--token-file", "datos/token", "--theme", "dark",
                              "--script", "at-once.json" if name == "at once" else "first.json", "--exit-after", "200"], stdout=out, stderr=out, env={**os.environ, "BACKPLANE_STUDIO_TIMING": "1", "BACKPLANE_STUDIO_TIMES": "3d.log"})
        go = done = ahead = None
        while p.poll() is None and time.monotonic() - t < 180 and not done:
            said, now = log.read_bytes(), time.monotonic()
            pictured = b"GPUI Studio" in said
            if go is None and b'"go"' in said:
                go, ahead = now, pictured
            if go and pictured:
                done = now
                for _ in range(11):
                    seen.append(look())
                    time.sleep(0.05)
                print(f"  11 looks in {time.monotonic() - now:.2f} s")
            elif go and not seen and now - go > 0.7:
                seen.append(look())
            time.sleep(0.02)
        p.kill()
        p.wait()
    if seen:
        sheet = Image.new("RGB", (6 * 350, 2 * 437))
        for i, picture in enumerate(seen[:12]):
            sheet.paste(picture, (i % 6 * 350, i // 6 * 437))
        sheet.save(Path(sys.argv[2]) / f"5-transicion-{n + 1}.png")
    print(f"3D, {name}: " + (f"SexyRendr's first picture {done - go:.1f} s after the press" if done else "no picture") + (" (it had drawn before)" if ahead else ""), flush=True)
    print(Path("3d.log").read_text() if Path("3d.log").exists() else "no 3d.log", flush=True)
    Path("3d.log").unlink(missing_ok=True)
    time.sleep(8)
