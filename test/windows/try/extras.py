"""extras.py SCENE SHOTS: what SexyRendr has besides the view: a film of the board, and each room's light. Run in the folder that holds `app`."""
import base64
import json
import os
import subprocess
import sys
import time
from pathlib import Path

scene, shots = sys.argv[1], Path(sys.argv[2])
exe, assets = "app/backplane-sexcrandr.exe", "app/sexcrandr-assets"

film = Path("film-é.mp4").resolve()  # as a person's folder may be named
film.unlink(missing_ok=True)
p = subprocess.Popen([exe, "--serve", "--scene", scene, "--assets", assets, "--width", "320", "--height", "240"],
                     env={**os.environ, "SEXCRANDR_SOFTWARE": "1"},  # few samples a picture: there is no graphics card here
                     stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
t = time.monotonic()
p.stdin.write(f"1\nfilm 0.2 {film}\n".encode())
p.stdin.flush()
while line := p.stdout.readline():
    words = line.split()
    if words and words[0] == b"frame":
        p.stdout.read(int(words[1]))
        continue
    print("  " + line.decode("utf-8", "replace").strip()[:200], flush=True)
    if words[:2] in ([b"film", b"ok"], [b"film", b"failed"]) or time.monotonic() - t > 600:
        break
p.kill()
p.wait()
print(f"film: {time.monotonic() - t:.0f} s, {film.stat().st_size if film.exists() else 'no'} bytes", flush=True)
if film.exists() and film.stat().st_size < 6_000_000:
    print("FILM\n" + base64.encodebytes(film.read_bytes()).decode() + "FILMEND")

schema = json.loads(Path(assets, "ui_schema.json").read_text(encoding="utf-8"))
from PIL import Image

sheet = Image.new("RGB", (5 * 400, 3 * 260))
for i, (label, file, *_) in enumerate(schema["hdris"]):
    if i not in (0, 12):  # all fourteen were looked at on 2026-12-30
        continue
    out = Path(f"room-{i}.png").resolve()
    t = time.monotonic()
    r = subprocess.run([exe, "--scene", scene, "--assets", assets, "--headless", "--out", out, "--hdri", str(i), "--width", "400", "--height", "260",
                        "--samples", "16", "--pathtrace", "--oidn"], stdout=subprocess.PIPE, stderr=subprocess.STDOUT, timeout=600)
    print(f"room {i} {label} ({file}): exit {r.returncode}, {time.monotonic() - t:.0f} s, file {'there' if not file or Path(assets, file).is_file() else 'MISSING'}", flush=True)
    if out.exists():
        sheet.paste(Image.open(out).convert("RGB"), (i % 5 * 400, i // 5 * 260))
sheet.save(shots / "11-ambientes.png")
