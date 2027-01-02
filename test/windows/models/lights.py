"""lights.py APP SCENE MAP SHOTS: the lit LEDs of a board with each of Direct3D 12's shader compilers: the moving picture, the traced one and a traced
film put together from smaller pictures. APP holds the renderer. Ends with 1 when one of them is missing or a shader was refused."""
import base64
import io
import json
import math
import os
import subprocess
import struct
import sys
import threading
import time
from pathlib import Path

from PIL import Image

app, scene, field, shots = (Path(a).resolve() for a in sys.argv[1:5])
exe, assets = app / "backplane-sexcrandr.exe", app / "sexcrandr-assets"
env = {**os.environ, "SEXCRANDR_SOFTWARE": "1", "SEXCRANDR_ASSETS_DIR": str(assets), "BACKPLANE_STUDIO_TIMING": "1"}
lit = {"nets": {}, "lights": {f"D{i}": 1 for i in range(1, 9)}}
bad = []
wait = 330  # s for one of them


def refused(name, said):
    # A Windows without Vulkan says this of each card asked for before Direct3D's own answers.
    said = [x for x in said if "Adapter request failed: Validation Error" not in x]
    wrong = [x for x in said if any(w in x.lower() for w in ("error", "panick", "invalid", "not supported", "came with another build"))]
    if wrong:
        bad.append(name)
        print(f"{name}: SAID\n  " + "\n  ".join(wrong[:12]), flush=True)


def view(name):
    t, said, moving = time.monotonic(), [], None
    traced = None
    p = subprocess.Popen([exe, "--serve", "--scene", scene, "--assets", assets, "--width", "720", "--height", "450"], env=env,
                         stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
    stop = threading.Timer(wait, p.kill)
    stop.start()
    cx, cy = json.loads(scene.read_text(encoding="utf-8"))["board_center_mm"]
    at = f"{(117 - cx) / 1000:.6f} 0.002 {(113 - cy) / 1000:.6f}"

    def send(*lines):
        p.stdin.write(("\n".join(lines) + "\n").encode())
        p.stdin.flush()

    send("1", f"map {field}", "now " + json.dumps(lit), *(f"look {-24 + k * 0.2:.1f} 38 0 0.06 {at}" for k in range(6)))
    turning = time.monotonic() + (75 if name == "DXC" else 0)

    def turn():  # the view kept moving: how long until a clear body is seen through, which waits for the path tracer's shader
        k = 0
        while time.monotonic() < turning and p.poll() is None:
            time.sleep(1.5)
            k += 1
            try:
                send(f"look {-23 + k % 2 * 0.2:.1f} 38 0 0.06 {at}")
            except OSError:
                return

    threading.Thread(target=turn, daemon=True).start()
    seen = []
    while line := p.stdout.readline():
        words = line.split()
        if words and words[0] in (b"frame", b"raw"):
            picture = p.stdout.read(int(words[1]))
            if words[4] == b"0":
                moving = picture
                if name == "DXC":
                    lens = Image.open(io.BytesIO(picture)).convert("RGB").crop((610, 60, 680, 140)).resize((1, 1), Image.BOX).getpixel((0, 0))
                    seen.append(f"{time.monotonic() - t:.0f} s {lens}")
            elif moving and time.monotonic() > turning:
                traced, n = picture, int(words[4])
                if n >= 2:
                    break
            continue
        said.append(line.decode("utf-8", "replace").strip()[:1500])
    stop.cancel()
    try:
        p.wait(1)  # one that ended by itself says with what
    except subprocess.TimeoutExpired:
        p.kill()
        p.wait()
    if moving:
        (shots / f"{name}-moving.jpg").write_bytes(moving)
    if traced:
        (shots / f"{name}-traced.jpg").write_bytes(traced)
    print(f"{name}: moving {'yes' if moving else 'NO'}, traced {f'{n} samples' if traced else 'NO'}, {time.monotonic() - t:.0f} s", flush=True)
    print("  the clear LED's lens as it turns: " + "; ".join(seen[:60]), flush=True)
    print(f"  ended with {p.returncode}; " + " | ".join(said[:40]), flush=True)
    refused(name, said)
    if not (moving and traced):
        bad.append(name)


def film(name, larger, size=("640", "360"), traced=True, seconds=0.1, shown=False, args=(), **more):
    out, script, t = shots / f"{name}-film.mp4", shots / "film.json", time.monotonic()
    script.write_text(json.dumps({"shots": [{"seconds": seconds, "path": [{"look": "board", "yaw": -24, "pitch": 34}, {"yaw": -20, "pitch": 36}]}]}))
    p = subprocess.Popen([exe, "--scene", scene, "--play", script, "--save", out, *(["--pathtrace"] if traced else []), "--studio", "dark", "--width", size[0], "--height", size[1], *args],
                         env={k: v for k, v in {**env, "SEXCRANDR_LARGER": "2" if larger else "1", **more}.items() if v is not None}, stdin=subprocess.DEVNULL, stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
    stop = threading.Timer(wait, p.kill)
    stop.start()
    said = []
    for line in p.stdout:
        said.append(line.decode("utf-8", "replace").strip()[:1500])
        if said[-1].split()[:2] in (["play", "ok"], ["play", "failed"], ["play", "stopped"]):
            break
    stop.cancel()
    if not said or not said[-1].startswith("play "):  # it ended by itself
        try:
            print(f"{name}: ended with {p.wait(5):#x}", flush=True)
        except subprocess.TimeoutExpired:
            pass
    p.kill()
    p.wait()
    large = out.stat().st_size if out.exists() else 0
    print(f"{name}, film{' from smaller pictures' if larger else ''}: {large} bytes, {time.monotonic() - t:.0f} s", flush=True)
    print("  " + " | ".join(said[-12:]), flush=True)
    for line in said:
        if line.startswith("limit ") or "came with another build" in line:
            print("  " + line, flush=True)
    refused(name + " film", said)
    if not large or not said or not said[-1].startswith("play ok"):
        bad.append(name + " film")
    elif large < 3_000_000 and (shown or size[1] == "360"):
        print("FILM\n" + base64.encodebytes(out.read_bytes()).decode() + "FILMEND")


def heat():
    """A heat film, invented: 25 C at first, and in four seconds D5 at 160 C with the board under it at 90."""
    n, nx, ny, scale, warm = 5, 38, 26, 0.005, (0, 0.5, 0.8, 0.95, 1)
    cells = lambda rises: base64.b64encode(struct.pack(f"<{len(rises)}H", *(round(c / scale) for c in rises))).decode()
    near = [65 * math.exp(-((x + 0.5 - 15.3) ** 2 + (y + 0.5 - 18) ** 2) / 20) for y in range(ny) for x in range(nx)]
    body = {"back": False, "high": 8.7, "box": [114.8, 115.5, 119.8, 120.5], "reach": 0.0, "nx": 2, "ny": 2,
            "cells": cells([135 * w for w in warm for _ in range(2 * 2 * 6)])}
    (shots / "heat.json").write_text(json.dumps({
        "ambient_c": 25, "high": 200, "at": list(range(n)), "x0": 102, "y0": 100, "pitch": 1.0, "nx": nx, "ny": ny, "scale": scale,
        "colors": ["#2c1156", "#641a80", "#a1307e", "#de4968", "#fb8861", "#fec287", "#fcfdbf"],
        "faces": cells([c * w for w in warm for _ in "fb" for c in near]), "bodies": {"D5": body}, "events": []}))
    # The window leaves --heat out as it plays shots.
    return ("--headless", "--heat", str(shots / "heat.json"), "--heat-rate", "10", "--no-smoke")


dll, off = app / "dxcompiler.dll", app / "off.dll"
for compiler in ("DXC", "FXC"):
    wait = 330 if compiler == "DXC" else 800  # FXC takes minutes over the tracing shaders
    if compiler == "FXC":
        dll.rename(off)
    else:
        assert dll.exists()
    try:
        view(compiler)
        film(compiler, larger=compiler == "DXC")
        # The shaders' tracing, in steps (waves.wgsl) and all in one: the two are to look the same.
        for waves in ("1", "0"):
            film(f"{compiler} traced SEXCRANDR_WAVES={waves}", False, shown=True, SEXCRANDR_CPU="0", SEXCRANDR_WAVES=waves)
        if compiler == "DXC":  # what the processor does by itself, and without it
            film("4K", True, ("3840", "2160"))
            film("4K without SEXCRANDR_CPU", True, ("3840", "2160"), SEXCRANDR_CPU="0")
            film("4K, not told that there is no card", True, ("3840", "2160"), SEXCRANDR_SOFTWARE=None, SEXCRANDR_LARGER=None)
            # The same drawn film with its pictures handed to the encoder as RGB, and as NV12, which a card does by itself: the two are to look
            # the same.
            for size in (("1280", "720"),):
                for packed in ("0", "1"):
                    film(f"drawn {size[1]} SEXCRANDR_PACKED={packed}", False, size, traced=False, seconds=0.2, shown=True,
                         SEXCRANDR_CPU="0", SEXCRANDR_PACKED=packed)
            # A traced film most of whose pictures are made of their neighbours, and what the "card" can do at most.
            film("traced, in-between pictures", False, seconds=0.2, shown=True, SEXCRANDR_PROFILE="1")
            film("traced, limits", False, shown=True, SEXCRANDR_SOFTWARE="0", SEXCRANDR_LIMITS="1")
            # Ten simulated seconds in one of film: D5 is to warm up for 0.4 s of the film, and then to stay as it is.
            for traced in (False, True):
                film(f"heat {'traced' if traced else 'drawn'}", False, traced=traced, seconds=0.5, shown=True, args=heat())
    finally:
        if off.exists():
            off.rename(dll)
print("refused or missing:", bad or "none", flush=True)
sys.exit(1 if bad else 0)
