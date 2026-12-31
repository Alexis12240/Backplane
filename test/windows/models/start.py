"""start.py APP BOARD KICAD_CLI: how long SexyRendr takes to open a board, step by step, each step twice. APP holds the renderer and sexcrandr-py."""
import os
import json
import subprocess
import sys
import threading
import time
from pathlib import Path

app, board, cli = (Path(a).resolve() for a in sys.argv[1:4])


def prepare(name, *more):
    t = time.monotonic()
    p = subprocess.Popen([sys.executable, "-I", "-B", app / "sexcrandr-py/cli.py", "prepare", "--pcb", board, "--kicad-cli", cli, *more],
                         stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True, encoding="utf-8")
    out = []
    reader = threading.Thread(target=lambda: out.append(p.stdout.read()))
    reader.start()
    last = []
    for line in p.stderr:
        last = [*last[-25:], line]
        if line.startswith("SEXCRANDR_STAGE"):
            print(f"  {time.monotonic() - t:6.1f} s {line.strip()}")
    p.wait()
    reader.join()
    print(f"{name}: {time.monotonic() - t:.1f} s, exit {p.returncode}", flush=True)
    if p.returncode:
        print("".join(last))
        return None
    return json.loads(out[0].strip().splitlines()[-1])["scene_json"]


def serve(name, scene, ahead):
    """The time to the first picture and the first traced one: from the start, or (`ahead`) from a scene given to a renderer that has waited."""
    how = ["--wait"] if ahead else ["--scene", scene]
    p = subprocess.Popen([app / "backplane-sexcrandr.exe", "--serve", *how, "--assets", app / "sexcrandr-assets", "--width", "700", "--height", "780"], env={**os.environ, "BACKPLANE_STUDIO_TIMING": "1"},
                         stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
    t = time.monotonic()
    if ahead:
        time.sleep(ahead)
        t = time.monotonic()
        p.stdin.write(f"load {scene}\n".encode())
    p.stdin.write(b"1\n")
    p.stdin.flush()
    first = None
    said = []
    while line := p.stdout.readline():
        words = line.split()
        if not words or words[0] != b"frame":
            said.append(line.decode("utf-8", "replace").strip()[:200])
            continue
        p.stdout.read(int(words[1]))
        first = first or time.monotonic() - t
        if words[4] != b"0":
            print(f"{name}: first picture {first:.1f} s, first traced {time.monotonic() - t:.1f} s", flush=True)
            break
    else:
        print(f"{name}: ended with {p.wait()}", flush=True)
    print("  " + " | ".join(said[:60]), flush=True)
    p.stdin.close()
    p.kill()
    p.wait()


prepare("prepare")
scene = prepare("prepare again, from nothing", "--force")
dll = app / "dxcompiler.dll"
for compiler in ("DXC",):  # FXC: lights.py
    if compiler == "FXC" and dll.exists():
        dll.rename(app / "off.dll")
    if compiler == "DXC":
        assert dll.exists()
    serve(f"{compiler}, from the start", scene, 0)
    serve(f"{compiler}, waiting 40 s", scene, 40)
    serve(f"{compiler}, a scene at once", scene, 0.05)
