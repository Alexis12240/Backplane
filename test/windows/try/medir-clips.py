"""medir-clips.py [APP]: how long this computer takes to save a 4K film with SexyRendr, drawn and traced, and traced from half the size,
how long each step of the start takes, and how fast a view turns.
Started by "Medir clips 4K.cmd", beside it in the folder that holds `app`. Writes resultado-clips-4k.txt there, and the films in clips-4k."""
import json
import os
import platform
import shutil
import subprocess
import sys
import threading
import time
from pathlib import Path

here = Path(__file__).resolve().parent
app = Path(sys.argv[1]).resolve() if len(sys.argv) > 1 else next((d for d in (here / "app", here) if (d / "sexcrandr-assets").is_dir()), here / "app")
windows = os.name == "nt"
exe = app / ("backplane-sexcrandr.exe" if windows else "backplane-sexcrandr")
out, report = here / "clips-4k", here / "resultado-clips-4k.txt"
SECONDS, MOST = float(os.environ.get("MEDIR_SEGUNDOS", 2)), float(os.environ.get("MEDIR_LIMITE", 150))  # of film; of waiting for one
SIZE = os.environ.get("MEDIR_TAMANO", "3840x2160").split("x")
quiet = {"creationflags": subprocess.CREATE_NO_WINDOW} if windows else {}
lines = []


def say(text=""):
    print(text, flush=True)
    lines.append(text)
    report.write_text("\n".join(lines) + "\n", encoding="utf-8-sig")  # as it goes: a run cut short leaves what it had


def give_up(text):
    say(text)
    sys.exit(1)


def kicads():
    for root in {os.environ.get("ProgramFiles", r"C:\Program Files"), str(Path(os.environ.get("LOCALAPPDATA", "")) / "Programs")}:
        yield from sorted(Path(root, "KiCad").glob("*/bin/kicad-cli.exe"), reverse=True)
    if found := shutil.which("kicad-cli"):
        yield Path(found)


def scene():
    """KiCad's own example board, prepared as the app does it (and at once when the app has)."""
    if given := os.environ.get("MEDIR_ESCENA"):
        return given
    board = next((b for b in (here / "placa-de-ejemplo/pic_programmer.kicad_pcb", app / "demo/pic_programmer/pic_programmer.kicad_pcb") if b.exists()), None)
    if not board:
        give_up("No encuentro la placa de ejemplo pic_programmer.")
    cli = next(kicads(), None)
    if not cli:
        give_up("No encuentro KiCad 10 o 9 instalado en Archivos de programa.")
    print("Preparando la placa de ejemplo...", flush=True)
    p = subprocess.run([sys.executable, "-I", "-X", "utf8", str(app / "sexcrandr-py/cli.py"), "prepare", "--pcb", str(board), "--kicad-cli", str(cli)],
                       stdin=subprocess.DEVNULL, capture_output=True, text=True, encoding="utf-8", errors="replace", **quiet)
    for line in reversed(p.stdout.splitlines()):
        if line.startswith("{") and "scene_json" in line:
            return json.loads(line)["scene_json"]
    give_up("No se pudo preparar la placa:\n" + "\n".join((p.stdout + p.stderr).splitlines()[-12:]))


def card(fields):
    """What NVIDIA's own tool says of the card, or nothing."""
    try:
        p = subprocess.run(["nvidia-smi", "--query-gpu=" + fields, "--format=csv,noheader,nounits"], capture_output=True, text=True, timeout=10, **quiet)
        return [v.strip() for v in p.stdout.splitlines()[0].split(",")] if p.returncode == 0 and p.stdout.strip() else []
    except (OSError, subprocess.TimeoutExpired, IndexError):
        return []


def steps_of(said):
    """The steps of the start that took a while, from the renderer's `step NAME SECONDS s`."""
    steps = [s[5:].rsplit(" ", 2) for s in said if s.startswith("step ") and s.endswith(" s")]
    return ", ".join(f"{name} {float(took):.2f}" for name, took, _ in steps if float(took) >= 0.01)


def turn(width, height, seconds=4.0):
    """Turns the view as the app does: each picture is asked for when the one before has arrived."""
    env = {**{k: v for k, v in os.environ.items() if not k.startswith("SEXCRANDR_")}, "SEXCRANDR_ASSETS_DIR": str(app / "sexcrandr-assets"), "BACKPLANE_STUDIO_TIMING": "1"}
    start, said, times = time.monotonic(), [], []
    p = subprocess.Popen([str(exe), "--headless", "--scene", board, "--serve", "--raw", "--studio", "dark", "--width", str(width), "--height", str(height)],
                         env=env, stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, **quiet)
    stop = threading.Timer(MOST, p.kill)
    stop.start()

    def picture():
        while line := p.stdout.readline():
            words = line.split()
            if words[:1] == [b"raw"]:
                left = int(words[1])
                while left and (piece := p.stdout.read(left)):
                    left -= len(piece)
                if left or words[4] == b"0":  # not one of a view at rest, traced
                    return not left
                continue
            said.append(line.decode("utf-8", "replace").strip()[:300])
        return False

    first = None
    try:
        if picture():
            first = last = time.monotonic()
            while last - first < seconds:
                p.stdin.write(b"orbit 2 0.3\n")
                p.stdin.flush()
                if not picture():
                    break
                times.append(time.monotonic() - last)
                last = time.monotonic()
    except OSError:
        pass
    stop.cancel()
    p.kill()
    p.wait()
    say(f"Girar la vista a {width}x{height}:")
    if not times:
        return say("  NO SALIO: " + " | ".join(said[-6:]))
    times = sorted(times[len(times) // 5:])  # the first ones wake the card up
    say(f"  primera imagen a los {first - start:.1f} s; luego {len(times) / sum(times):.1f} imagenes por segundo ({times[len(times) // 2] * 1000:.1f} ms cada una, la mas lenta {times[-1] * 1000:.0f})")
    say("  arranque por pasos, en s: " + steps_of([s for s in said if not s.startswith("step picture")]))


def film(name, file, seconds, traced, **settings):
    """Saves one. Says its seconds a picture, from the times that the renderer says `play`, and how busy the card was meanwhile."""
    script, movie = out / "guion.json", out / (file + ".mp4")
    script.write_text(json.dumps({"shots": [{"seconds": seconds, "path": [{"look": "board", "yaw": -30, "pitch": 36}, {"yaw": -30 + 9 * seconds, "pitch": 36 - 3 * seconds}]}]}), encoding="utf-8")
    movie.unlink(missing_ok=True)
    env = {**{k: v for k, v in os.environ.items() if not k.startswith("SEXCRANDR_")}, "SEXCRANDR_ASSETS_DIR": str(app / "sexcrandr-assets"), "BACKPLANE_STUDIO_TIMING": "1", **settings}
    print(f"{name}...", flush=True)
    start, began, half, end, said, over, busy = time.monotonic(), None, None, None, [], [], []
    p = subprocess.Popen([str(exe), "--headless", "--scene", board, "--play", str(script), "--save", str(movie), "--studio", "dark", "--width", SIZE[0], "--height", SIZE[1],
                          *(["--pathtrace"] if traced else [])], env=env, stdin=subprocess.DEVNULL, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, **quiet)

    def late():
        over.append(1)
        p.kill()

    def watch():
        while p.poll() is None:
            if began and len(v := card("utilization.gpu,memory.used,power.draw,clocks.gr,temperature.gpu")) == 5:
                busy.append(v)
            time.sleep(0.5)

    stop = threading.Timer(MOST, late)
    stop.start()
    threading.Thread(target=watch, daemon=True).start()
    for line in p.stdout:
        now, line = time.monotonic(), line.decode("utf-8", "replace").strip()
        words = line.split()
        if words[:1] == ["play"] and len(words) > 1:
            if words[1] == "began":
                began = now
            elif words[1].isdigit():
                half = half or now
            elif words[1] == "ok":
                end = now
        said.append(line[:300])
    p.wait()
    stop.cancel()
    pictures = round(seconds * 30)
    cores = any("ray tracing cores" in s for s in said)
    say(f"{name}:")
    if end and began and movie.exists():
        say(f"  {(end - start):.1f} s en total para {pictures} imagenes ({movie.stat().st_size / 1e6:.1f} MB); arranque {began - start:.1f} s")
        say(f"  {(end - began) / pictures:.3f} s por imagen, con la primera")
        if half and pictures > 30:
            each = (end - half) / (pictures - 30)
            say(f"  {each:.3f} s por imagen ya en marcha: un minuto de clip serian {each * 1800 / 60:.1f} min")
    elif over:
        say(f"  PASO DEL LIMITE de {MOST:.0f} s" + (f"; la imagen 30 salio a los {half - began:.1f} s de empezar" if half and began else ", sin llegar a la imagen 30" if began else ", sin empezar"))
    else:
        say(f"  NO SALIO (codigo {p.returncode})")
    say(f"  nucleos de trazado en uso: {'si' if cores else 'no'}")
    if busy:
        number = [[float(v) for v in col if v.replace(".", "", 1).isdigit()] for col in zip(*busy)]
        mean = [f"{sum(c) / len(c):.0f}" if c else "?" for c in number]
        most = [f"{max(c):.0f}" if c else "?" for c in number]
        say(f"  tarjeta: trabajo medio {mean[0]} %, memoria hasta {most[1]} MB, {mean[2]} W, {mean[3]} MHz, hasta {most[4]} grados")
    if steps := steps_of(said):
        say("  arranque por pasos, en s: " + steps)
    passes = {}
    for s in said:
        w = s.split()
        if w[:1] == ["pass"] and len(w) == 3:
            passes.setdefault(w[1], []).append(float(w[2]))
    if passes:
        names = {"clean": "limpiar", "trace": "trazar", "between": "armar un cuadro intermedio (4 veces)", "fetch": "traer la imagen", "write": "codificar el video", "picture": "desenfoque y color"}
        say("  por etapa, en ms: " + ", ".join(f"{names.get(k, k)} {sorted(v)[len(v) // 2]:.1f}" for k, v in passes.items()))
    if limits := [s.split() for s in said if s.startswith("limit ") and len(s.split()) == 4]:
        names = {"straight": "rayos desde el ojo", "scattered": "rayos en cualquier direccion", "shadows": "rayos de sombra", "surfaces": "rayos con el material de lo que tocan", "each": "rayos que pide cada punto de la imagen", "traced": "rayos en la imagen real", "sums": "calculo", "memory": "memoria",
                 "whole": "una muestra con todo en un solo programa", "waves": "la misma por etapas", "wave_first": "luz directa", "wave_begin": "primer rebote", "wave_again": "mas miradas a las piezas claras",
                 "wave_onSurfaces": "rebotes", "wave_inside": "dentro de las piezas claras", "wave_last": "guardar"}
        say("  limites de esta tarjeta: " + ", ".join(f"{names.get(n, n)} {float(v):.1f} {unit}" for _, n, v, unit in limits))
    for which in ("Film written by", "temporal denoiser", "Denoising from picture"):
        if line := next((s for s in said if which in s), None):
            say("  " + line.replace("[sexcrandr_wgpu] ", ""))
    rest = [s for s in said if s and s.split()[0] not in ("play", "pass", "step")]
    say("  el motor dijo: " + " | ".join(rest[:6] if end else rest[-12:]))
    for part in out.glob(".*.part.mp4"):
        part.unlink(missing_ok=True)


if not exe.exists():
    give_up("Pon estos dos archivos en la carpeta donde esta \"Probar Backplane\" y vuelve a abrirlo. Aqui no encuentro el motor.")
out.mkdir(exist_ok=True)
version = next((f.read_text(encoding="utf-8").strip()[:9] for f in (here / "VERSION.txt",) if f.exists()), "?")
say(f"SexyRendr, clips de {SIZE[0]}x{SIZE[1]} a 30 imagenes por segundo. Version {version}, {platform.system()} {platform.release()}, {os.cpu_count()} hilos")
say("Tarjeta NVIDIA: " + (", ".join(card("name,driver_version,memory.total,power.limit")) or "nvidia-smi no respondio"))
board = scene()
before = time.monotonic()
REST = float(os.environ.get("MEDIR_PAUSA", 10))  # s between films, for a laptop's card to cool a little
for n, (name, file, seconds, traced, how) in enumerate((
    ("1. Dibujado", "1-dibujado", SECONDS, False, {}),
    ("2. Trazado", "2-trazado", SECONDS, True, {}),
    ("3. Trazado a mitad de resolucion y armado en 4K", "3-trazado-a-la-mitad", SECONDS, True, {"SEXCRANDR_LARGER": "2"}),
    ("4. Trazado, todos los cuadros", "4-trazado-todos", SECONDS, True, {"SEXCRANDR_BETWEEN": "0"}),
    ("5. Por etapas: dibujado (mas lento, cada etapa se espera)", "5-etapas-dibujado", 0.2, False, {"SEXCRANDR_PROFILE": "1"}),
    ("6. Por etapas: trazado", "6-etapas-trazado", 0.2, True, {"SEXCRANDR_PROFILE": "1", "SEXCRANDR_LIMITS": "1"}),
    ("7. Por etapas: trazado a la mitad", "7-etapas-mitad", 0.2, True, {"SEXCRANDR_PROFILE": "1", "SEXCRANDR_LARGER": "2"}),
)):
    time.sleep(REST if n else 0)
    film(name, file, seconds, traced, **how)
for width, height in ((1280, 720), (1920, 1080), (3840, 2160)):
    turn(width, height)
say(f"Terminado en {(time.monotonic() - before) / 60:.1f} min.")
