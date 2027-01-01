"""hands.py LOG SHOTS: the parts of the board `boton` worked with the real mouse on the 3D page: a button held and let go, a potentiometer turned, a plug
pulled and put back, and the board turned from beside them. LOG is the window's, which says what each hand did. Its places are of a 1600x950 window."""
import ctypes
import json
import sys
import time
from pathlib import Path

from PIL import ImageChops, ImageGrab, ImageStat

log, shots = Path(sys.argv[1]), Path(sys.argv[2])
user = ctypes.windll.user32
user.SetProcessDPIAware()
SLOW = 25  # s the renderer may take to answer without a graphics card


def said():
    lines = log.read_text(encoding="utf-8", errors="replace").splitlines()
    return [json.loads(x.split("GPUI_LOG ", 1)[1]) for x in lines if "GPUI_LOG " in x and '"power_live' in x]


def sets():
    return [(x["n"], x["to"]) for x in said() if x["event"] == "power_live_set"]


def to(x, y):
    user.SetCursorPos(int(x), int(y))
    user.mouse_event(1, 1, 0, 0, 0)
    time.sleep(0.15)


def down():
    user.mouse_event(2, 0, 0, 0, 0)


def up():
    user.mouse_event(4, 0, 0, 0, 0)


def shot(name):
    ImageGrab.grab().save(shots / f"{name}.png")


def wait(ok, limit=SLOW):
    end = time.monotonic() + limit
    while time.monotonic() < end:
        if ok():
            return True
        time.sleep(0.05)
    return False


def settle(limit=60, still=12):
    """Waits for the picture to be drawn in full: nothing in it changes for `still` seconds."""
    was, since, end = None, time.monotonic(), time.monotonic() + limit
    while time.monotonic() < end and time.monotonic() - since < still:
        now = ImageGrab.grab().convert("L").crop((840, 140, 1430, 880))
        if was is None or max(ImageStat.Stat(ImageChops.difference(now, was)).extrema[0]) > 12:
            was, since = now, time.monotonic()
        time.sleep(1)


def press(n, x, y):
    """The button down on part `n`, looked for about (x, y). Where it was found, still held."""
    for dx, dy in ((0, 0), (0, 10), (0, -10), (12, 0), (-12, 0), (0, 22), (0, -22)):
        was, t = len(sets()), time.monotonic()
        to(x + dx, y + dy)
        down()
        if wait(lambda: any(s[0] == n for s in sets()[was:])):
            print(f"part {n}: answered {1000 * (time.monotonic() - t):.0f} ms after the press, at {x + dx},{y + dy}", flush=True)
            return x + dx, y + dy
        up()
        time.sleep(0.5)
    print(f"part {n}: NOT FOUND about {x},{y}", flush=True)
    return None


print("starts:", [x for x in said() if x["event"] == "power_live"][-1:], flush=True)
button = press(0, 915, 422)
if button:
    settle()
    shot("5h-1-boton-oprimido")
    up()
    print("let go:", wait(lambda: sets()[-1] == (0, 0.0)), flush=True)
    was = len(sets())
    to(*button), down(), time.sleep(0.03), up()
    wait(lambda: len(sets()) >= was + 2)
    print("a quick click:", sets()[was:], flush=True)
# the dial answers only when it is moved
was = len(sets())
to(1087, 390), down(), time.sleep(12)
for i in range(1, 11):
    to(1087 - 8 * i, 390)
    time.sleep(0.5)
wait(lambda: len(sets()) > was)
time.sleep(1)
shot("5h-2-potenciometro")
up()
print("the dial:", sets()[was:][-1:], flush=True)
time.sleep(1)
plug = press(2, 926, 508)
up()
time.sleep(4)
if plug and button:
    to(*button), down(), settle()
    shot("5h-3-sin-conector")
    up()
    time.sleep(1)
    was = len(sets())
    to(*plug), down(), time.sleep(0.1), up()
    print("the plug back:", wait(lambda: (2, 1.0) in sets()[was:]), flush=True)
was = len(sets())
to(1200, 640), down(), time.sleep(1)
for i in range(1, 11):
    to(1200 - 12 * i, 640)
time.sleep(3)
up()
shot("5h-4-girada")
print("beside the parts, set:", sets()[was:], "(none is right)", flush=True)
