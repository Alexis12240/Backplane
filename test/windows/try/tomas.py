"""tomas.py SCENE SHOTS: a script of shots played as the hub plays it (agents/sexcrandr/shots.rs) while Backplane's window is open: whether its window comes
up over the others, and whether the film is saved in a folder with an accent. Run in the folder that holds `app`."""
import ctypes
import json
import os
import subprocess
import sys
import threading
import time
from pathlib import Path

from PIL import ImageGrab

scene, shots = sys.argv[1], Path(sys.argv[2])
user = ctypes.windll.user32
user.SetProcessDPIAware()


def front():
    """The title of the window on top in the middle of the screen."""
    user.WindowFromPoint.restype = user.GetAncestor.restype = ctypes.c_void_p
    user.WindowFromPoint.argtypes = [ctypes.c_longlong]
    w = user.GetAncestor(ctypes.c_void_p(user.WindowFromPoint((500 << 32) | 960)), 2)
    name = ctypes.create_unicode_buffer(200)
    user.GetWindowTextW(ctypes.c_void_p(w), name, 200)
    return name.value


def watch():
    """Says what is on top each time that it is another, with a picture of the first time that it is the film's."""
    was, seen = "", False
    while True:
        now = front().split(" — ")[0].split(" (")[0]
        if now != was:
            print(f"  {time.monotonic() - t:.1f} s: on top is {now!r}", flush=True)
            was = now
        if now == "SexyRendr" and not seen:
            seen = True
            time.sleep(6)
            ImageGrab.grab().save(shots / "5i-1-tomas-en-vivo.png")
        time.sleep(0.5)


out = Path("tomas-canción").resolve()
out.mkdir(exist_ok=True)
film, script = out / "película.mp4", out / "guión.json"
script.write_text(json.dumps({"shots": [
    {"seconds": 0.3, "build": ["copper", "mask", "silkscreen", "solder", "parts"], "path": [{"look": "board", "yaw": 0, "pitch": 60}]},
    {"seconds": 0.2, "path": [{"look": "RV1", "yaw": 30, "pitch": 35}]}]}), encoding="utf-8")
print("before:", front(), flush=True)
t = time.monotonic()
p = subprocess.Popen(["app/backplane-sexcrandr.exe", "--scene", scene, "--play", script, "--studio", "dark", "--width", "640", "--height", "360", "--save", film,
                      "--fullscreen"], env={**os.environ, "SEXCRANDR_SOFTWARE": "1", "SEXCRANDR_ASSETS_DIR": str(Path("app/sexcrandr-assets").resolve())},
                     stdin=subprocess.DEVNULL, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, creationflags=subprocess.CREATE_NEW_PROCESS_GROUP)
threading.Timer(140, p.kill).start()  # it stays open on the board once it has ended
for line in p.stdout:
    line = line.decode("utf-8", "replace").strip()
    if not line.startswith("play "):
        continue
    print(f"  {time.monotonic() - t:.1f} s: {line}", flush=True)
    if line.startswith("play began"):
        threading.Thread(target=watch, daemon=True).start()
    if line.split()[1] in ("ok", "failed", "stopped"):
        break
user.keybd_event(0x1B, 0, 0, 0), time.sleep(0.05), user.keybd_event(0x1B, 0, 2, 0)  # Escape, which no window of its own is given
try:
    p.wait(15)
    print("Escape closed it:", p.returncode, flush=True)
except subprocess.TimeoutExpired:
    print("Escape did NOT close it", flush=True)
    p.kill()
    p.wait()
print("the film:", film.stat().st_size if film.exists() else "NOT THERE", "bytes; in its folder:", sorted(x.name for x in out.iterdir()), flush=True)
os._exit(0)
