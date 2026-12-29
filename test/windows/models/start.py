"""start.py APP BOARD KICAD_CLI: how long SexyRendr takes to open a board, step by step, each step twice. APP holds the renderer and sexcrandr-py."""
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


def serve(name, scene):
    t = time.monotonic()
    p = subprocess.Popen([app / "backplane-sexcrandr.exe", "--serve", "--scene", scene, "--assets", app / "sexcrandr-assets", "--width", "700", "--height", "780"],
                         stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.PIPE)

    def said():
        for line in p.stderr:
            print(f"  {time.monotonic() - t:6.1f} s {line.decode('utf-8', 'replace').strip()[:200]}")
    threading.Thread(target=said, daemon=True).start()
    p.stdin.write(b"1\n")
    p.stdin.flush()
    first = False
    while line := p.stdout.readline().split():
        if line[0] != b"frame":
            continue
        p.stdout.read(int(line[1]))
        if not first:
            first = True
            print(f"{name}: first picture {time.monotonic() - t:.1f} s", flush=True)
        if line[4] != b"0":
            print(f"{name}: first traced picture {time.monotonic() - t:.1f} s", flush=True)
            break
    p.stdin.close()
    p.kill()
    p.wait()


scene = prepare("prepare, first time")
prepare("prepare, made already")
serve("renderer, first time", scene)
serve("renderer, second time", scene)
# where no model is found the parts' export ends about when the board's does
text = board.read_text(encoding="utf-8").replace("3DMODEL_DIR}/", "3DMODEL_DIR}/none/")
bare = board.parent.parent / "bare" / board.name
bare.parent.mkdir()
bare.write_text(text, encoding="utf-8")
now, board = board, bare
new = app / "sexcrandr-py"
print("made anew without models, now:", sum(prepare(f"{i}", "--force") is None for i in range(8)), "of 8 failed", flush=True)
new.rename(app / "new-py")
(app / "old-py").rename(new)
print("made anew without models, before:", sum(prepare(f"{i}", "--force") is None for i in range(8)), "of 8 failed", flush=True)
