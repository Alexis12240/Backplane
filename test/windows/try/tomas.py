"""tomas.py SCENE SHOTS: a script of shots played as the hub plays it (agents/sexcrandr/shots.rs) while Backplane's window is open: whether its window comes
up over the others, and whether the film is saved in a folder with an accent. Run in the folder that holds `app`."""
import ctypes
import json
import os
import subprocess
import sys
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


def ways(pid):
    """Temporary: what brings its window before the others, from outside of it."""
    found, proc = [], ctypes.WINFUNCTYPE(ctypes.c_bool, ctypes.c_void_p, ctypes.c_void_p)

    def each(w, _):
        who = ctypes.c_ulong()
        user.GetWindowThreadProcessId(ctypes.c_void_p(w), ctypes.byref(who))
        if who.value == pid and user.IsWindowVisible(ctypes.c_void_p(w)):
            found.append(w)
        return True

    user.EnumWindows(proc(each), None)
    user.GetForegroundWindow.restype = ctypes.c_void_p
    for w in found:
        h, name = ctypes.c_void_p(w), ctypes.create_unicode_buffer(99)
        user.GetWindowTextW(h, name, 99)
        print(f"  {name.value!r}: style {user.GetWindowLongW(h, -16) & 0xFFFFFFFF:x}, extended {user.GetWindowLongW(h, -20) & 0xFFFFFFFF:x}", flush=True)

        def say(what, got=""):
            time.sleep(0.7)
            print(f"  {what} {got}: on top {front()!r}, in use {'it' if user.GetForegroundWindow() == w else 'another'}", flush=True)

        def place(after):
            return user.SetWindowPos(h, ctypes.c_void_p(after), 0, 0, 0, 0, 0x13)

        say("topmost", place(-1)), say("no longer topmost", place(-2)), say("at the bottom", place(1))
        say("SetForegroundWindow", user.SetForegroundWindow(h)), place(1)
        me, it = ctypes.windll.kernel32.GetCurrentThreadId(), user.GetWindowThreadProcessId(ctypes.c_void_p(user.GetForegroundWindow()), None)
        user.AttachThreadInput(me, it, True)
        got = user.SetForegroundWindow(h)
        user.AttachThreadInput(me, it, False)
        say("joined", got)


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
import threading

threading.Timer(85, p.kill).start()  # it stays open on the board once it has ended
for line in p.stdout:
    line = line.decode("utf-8", "replace").strip()
    if not line.startswith("play "):
        continue
    print(f"  {time.monotonic() - t:.1f} s: {line}", flush=True)
    if line.startswith("play began"):
        time.sleep(4)
        print("in front:", front(), flush=True)
        ways(p.pid)
        ImageGrab.grab().save(shots / "5i-1-tomas-en-vivo.png")
    if line.split()[1] in ("ok", "failed", "stopped"):
        break
p.kill()
p.wait()
print("the film:", film.stat().st_size if film.exists() else "NOT THERE", "bytes; in its folder:", sorted(x.name for x in out.iterdir()), flush=True)
os._exit(0)
