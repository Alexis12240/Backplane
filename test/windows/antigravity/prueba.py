"""prueba.py: one board by Backplane's agent with nothing on screen, and what it cost. Standard library only; runs beside `app` (the hub).
It starts the hub on a home of its own in this folder, asks for the board once, waits for the turn to end and leaves `resultado.zip`.
The agent is the person's own `agy`, signed in as it is in a terminal. One run a folder: a second one would spend the account again."""
import base64, collections, json, os, shutil, socket, struct, subprocess, sys, time, urllib.request, zipfile
from pathlib import Path

HERE = Path(__file__).resolve().parent
HOME, BOARD, OUT = HERE / "datos", HERE / "proyecto", HERE / "resultado"
WIN = os.name == "nt"
EXE = ".exe" if WIN else ""
MODEL = "gemini-4-neon"
REQUEST = ("Diseña en KiCad una PCB pequeña de 2 capas: un sensor de temperatura y humedad SHT31 con un ESP32-C3, alimentado por USB-C con un regulador "
           "de 3.3 V. Haz el esquemático, la placa, la colocación y el ruteo, y revisa ERC y DRC. No me hagas preguntas: decide tú lo que falte y "
           "termina en un solo turno.")
LIMIT = int(os.environ.get("PRUEBA_LIMITE", "2700"))
QUIET = {"creationflags": 0x08000000} if WIN else {}  # no console window


def say(text):
    line = f"{time.strftime('%H:%M:%S')} {text}"
    print(line, flush=True)
    OUT.mkdir(exist_ok=True)
    with open(OUT / "avance.txt", "a", encoding="utf-8") as f:
        f.write(line + "\n")


def stop(why):
    say("NO SE PUDO: " + why)
    sys.exit(2)


def environment():
    env = dict(os.environ)
    # this may run in a terminal of Antigravity itself: what it says of its own conversation is not for the agent that the hub starts
    gone = [k for k in env if k.upper().startswith(("ANTIGRAVITY_", "AGY_", "VSCODE_", "ELECTRON_", "CHROME_CRASHPAD", "BACKPLANE_", "TERM_PROGRAM", "CLAUDE", "ANTHROPIC_", "OPENAI_", "CODEX_")) and not k.startswith("AGY_SCRIPT")]
    for k in gone:
        del env[k]
    for k in ("BACKPLANE_AGENTS", "BACKPLANE_KICAD_CLI"):  # the rehearsal's, by names of its own
        if os.environ.get("PRUEBA_" + k):
            env[k] = os.environ["PRUEBA_" + k]
    if env.get("BACKPLANE_AGENTS"):
        env["PATH"] = env["BACKPLANE_AGENTS"] + os.pathsep + env.get("PATH", "")
    # names, icons and summaries are asked of Claude or Codex where one is signed in: here both look signed out, so only Antigravity is spent
    for k, d in (("CLAUDE_CONFIG_DIR", "claude"), ("CODEX_HOME", "codex")):
        env[k] = str(HERE / "sin-cuenta" / d)
        Path(env[k]).mkdir(parents=True, exist_ok=True)
    if WIN:
        git = shutil.which("git")
        spots = [Path(git).resolve().parents[1]] if git else []
        spots += [Path(os.environ.get(v, "C:/")) / d for v, d in (("ProgramFiles", "Git"), ("LOCALAPPDATA", "Programs/Git"))]
        sh = next((s / "bin" for s in spots if (s / "bin/sh.exe").is_file()), None)
        if not sh:
            stop("falta Git para Windows (https://git-scm.com/download/win): Antigravity usa su `sh` para hablar con Backplane.")
        env["PATH"] = f"{sh};{env.get('PATH', '')}"
    env.update(BACKPLANE_NO_UPDATE="1", BACKPLANE_NO_TAILSCALE="1", BACKPLANE_AGY_LOG=str(OUT / "agy.jsonl"))
    return env, gone


def kicad():
    given = os.environ.get("PRUEBA_BACKPLANE_KICAD_CLI")
    if given:
        return Path(given)
    root = Path(os.environ.get("LOCALAPPDATA", "")) / "Backplane/kicad"
    found = sorted(root.glob("**/bin/kicad-cli.exe"), key=lambda p: p.stat().st_mtime) if WIN else []
    return found[-1] if found else None


def agent(env):
    """The agy that the hub will find, and that it is signed in: its list of models costs no tokens."""
    look = env.get("BACKPLANE_AGENTS") or os.pathsep.join([env.get("PATH", ""), str(Path(os.environ.get("LOCALAPPDATA", "")) / "agy/bin")])
    agy = shutil.which("agy", path=look)
    if not agy:
        stop("no encuentro el programa `agy` (Antigravity CLI).")
    try:
        version = subprocess.run([agy, "--version"], capture_output=True, text=True, errors="replace", timeout=60, env=env, stdin=subprocess.DEVNULL, **QUIET).stdout.strip()
        models = subprocess.run([agy, "models"], capture_output=True, text=True, errors="replace", timeout=120, env=env, stdin=subprocess.DEVNULL, **QUIET)
    except (OSError, subprocess.TimeoutExpired) as e:
        stop(f"`agy` no respondió: {e}")
    if MODEL not in models.stdout:
        stop(f"`agy models` no muestra {MODEL}. ¿Está iniciada la sesión? Dijo: {(models.stdout + models.stderr).strip()[:300]}")
    return version


def port():
    with socket.socket() as s:
        s.bind(("127.0.0.1", 0))
        return s.getsockname()[1]


class Hub:
    """The hub's WebSocket: it takes a JSON text frame {id, m, p}. What happened is read in its event log."""
    def __init__(self, at, token):
        self.s = socket.create_connection(("127.0.0.1", at), timeout=30)
        key = base64.b64encode(os.urandom(16)).decode()
        self.s.sendall(f"GET /ws?token={token} HTTP/1.1\r\nHost: 127.0.0.1:{at}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: {key}\r\nSec-WebSocket-Version: 13\r\n\r\n".encode())
        head = b""
        while b"\r\n\r\n" not in head:
            got = self.s.recv(4096)
            if not got:
                raise ConnectionError("the hub closed the handshake")
            head += got
        if b" 101 " not in head.split(b"\r\n")[0]:
            raise ConnectionError(head.split(b"\r\n")[0].decode())
        self.n = 0
        self.s.settimeout(0.2)

    def drain(self):
        try:
            while self.s.recv(1 << 20):
                pass
        except OSError:
            pass

    def send(self, method, params):
        self.n += 1
        data, mask = json.dumps({"id": self.n, "m": method, "p": params}).encode(), os.urandom(4)
        size = bytes([0x80 | len(data)]) if len(data) < 126 else bytes([0xFE]) + struct.pack(">H", len(data))
        self.drain()
        self.s.sendall(b"\x81" + size + mask + bytes(b ^ mask[i % 4] for i, b in enumerate(data)))


def events():
    try:
        text = (HOME / "events.jsonl").read_text(encoding="utf-8", errors="replace")
    except OSError:
        return []
    found = []
    for line in text.splitlines():
        try:
            found.append(json.loads(line))
        except ValueError:
            pass  # the line being written
    return found


def wait(what, seconds, look):
    end = time.monotonic() + seconds
    while time.monotonic() < end:
        got = look()
        if got:
            return got
        time.sleep(0.5)
    stop(f"Backplane no respondió a tiempo ({what}). Mira resultado/hub.log.")


def count(log, thread):
    used, calls, began, ended, state = collections.Counter(), {}, None, None, "running"
    for e in log:
        if e.get("thread") != thread and e.get("id") != thread:
            continue
        kind = e.get("$")
        if kind == "TurnUsage":
            used.update(contexto=e["input"] + e["cread"] + e["cwrite"], de_cache=e["cread"], salida=e["output"])
        elif kind == "ActivityLogged" and e.get("tone") == "tool":
            calls[e["act"]] = f"{e.get('kind')} {e.get('summary')}"[:160]
        elif kind == "TurnChanged":
            state = e["state"]
            began, ended = began or e["at"], e["at"]
    return dict(estado=state, contexto=used["contexto"], de_cache=used["de_cache"], salida=used["salida"], llamadas=len(calls), segundos=(ended or 0) - (began or 0)), calls


def board_report(cli):
    """Pictures, DRC and ERC by the same KiCad, for whoever reads the result; never fatal."""
    for pcb in sorted(BOARD.glob("**/*.kicad_pcb")):
        sch = pcb.with_suffix(".kicad_sch")
        for args in (["pcb", "drc", "--severity-all", "--schematic-parity", "--format", "json", "-o", OUT / f"{pcb.stem}-drc.json", pcb],
                     ["sch", "erc", "--severity-all", "--format", "json", "-o", OUT / f"{pcb.stem}-erc.json", sch],
                     ["sch", "export", "pdf", "-o", OUT / f"{pcb.stem}-esquematico.pdf", sch],
                     ["pcb", "render", "--side", "top", "-w", "1600", "--height", "1200", "-o", OUT / f"{pcb.stem}-arriba.png", pcb],
                     ["pcb", "render", "--side", "bottom", "-w", "1600", "--height", "1200", "-o", OUT / f"{pcb.stem}-abajo.png", pcb]):
            try:
                subprocess.run([str(cli), *map(str, args)], capture_output=True, timeout=180, stdin=subprocess.DEVNULL, **QUIET)
            except (OSError, subprocess.TimeoutExpired):
                pass
        try:
            d = json.loads((OUT / f"{pcb.stem}-drc.json").read_text(encoding="utf-8"))
            e = json.loads((OUT / f"{pcb.stem}-erc.json").read_text(encoding="utf-8"))
            bad = lambda rows: sum(v["severity"] == "error" for v in rows)
            say(f"{pcb.name}: DRC {bad(d['violations'])} errores, {len(d['violations']) - bad(d['violations'])} avisos, {len(d['unconnected_items'])} sin conectar, "
                f"{len(d.get('schematic_parity', []))} diferencias con el esquemático; ERC {bad([v for s in e['sheets'] for v in s['violations']])} errores")
        except (OSError, ValueError, KeyError):
            say(f"{pcb.name}: KiCad no dio su revisión")


def pack():
    with zipfile.ZipFile(HERE / "resultado.zip", "w", zipfile.ZIP_DEFLATED) as z:
        for f in [HERE / "VERSION.txt", HOME / "events.jsonl", *sorted(OUT.glob("*")), *sorted(p for p in BOARD.glob("**/*") if ".git" not in p.parts)]:
            if f.is_file():
                z.write(f, f.relative_to(HERE))
    return HERE / "resultado.zip"


def main():
    if (HERE / "ya-corrio.txt").exists():
        print("Esta prueba ya se corrió una vez en esta carpeta. No se repite, para no gastar otra vez la cuenta. El resultado es resultado.zip.")
        return 3
    env, gone = environment()
    cli = kicad()
    if not cli or not cli.is_file():
        stop("no encuentro el KiCad de Backplane. Abre Backplane una vez e instálalo en Ajustes > KiCad.")
    version = agent(env)
    OUT.mkdir(exist_ok=True)
    (OUT / "equipo.txt").write_text(f"agy {version}\nkicad {cli.parents[1].name}\nmodelo {MODEL}\nvariables quitadas: {' '.join(gone) or 'ninguna'}\n", encoding="utf-8")
    say(f"Todo en su lugar: agy {version}, KiCad {cli.parents[1].name}")
    if "--revisar" in sys.argv:
        return 0
    HOME.mkdir(exist_ok=True)
    BOARD.mkdir(exist_ok=True)
    at = port()
    log = open(OUT / "hub.log", "ab")
    hub = subprocess.Popen([str(HERE / "app" / f"backplane-hub{EXE}"), "--home", str(HOME), "--port", str(at), "--no-tailscale", "--foreground"],
                           env=env, cwd=str(HERE), stdin=subprocess.DEVNULL, stdout=log, stderr=log, **QUIET)
    try:
        def up():
            if hub.poll() is not None:
                stop(f"Backplane se cerró al abrir (código {hub.returncode}). Mira resultado/hub.log.")
            try:
                return urllib.request.build_opener(urllib.request.ProxyHandler({})).open(f"http://127.0.0.1:{at}/hello", timeout=3).status == 200
            except OSError:
                return False
        wait("arranque", 120, up)
        ws = Hub(at, (HOME / "token").read_text().strip())
        ws.send("project.add", {"path": str(BOARD)})
        project = wait("proyecto", 60, lambda: next((e for e in events() if e.get("$") == "ProjectCreated" and Path(e["root"]).name == BOARD.name), None))
        ws.send("setting.set", {"key": f"project.icon.{project['id']}", "value": "chip"})  # a project with no icon asks another agent for one
        # this account alone: a turn that Antigravity cannot take ends there, and never moves on to another agent of the person's
        ws.send("setting.set", {"key": "fallback.on", "value": "off"})
        wait("ajustes", 30, lambda: any(e.get("key") == "fallback.on" and e.get("value") == "off" for e in events()))
        ws.send("thread.create", {"project": project["id"], "title": "sensor", "env": "local", "provider": "antigravity", "model": MODEL})
        thread = wait("hilo", 60, lambda: next((e for e in events() if e.get("$") == "ThreadCreated" and e["title"] == "sensor"), None))["id"]  # a new project has an empty thread already
        ws.send("thread.modes", {"thread": thread, "runtime": "full-access"})
        ws.send("thread.rename", {"thread": thread, "title": "sensor"})  # a thread with no name of its own asks another agent for one
        wait("nombre", 30, lambda: any(e.get("$") == "ThreadRenamed" and e.get("title") == "sensor" for e in events()))
        (HERE / "ya-corrio.txt").write_text(time.strftime("%Y-%m-%d %H:%M:%S\n"))
        ws.send("turn.start", {"thread": thread, "text": REQUEST})
        say("El agente ya está trabajando. Suele tardar entre 5 y 20 minutos; no hay que tocar nada.")
        began, told = time.monotonic(), 0
        while True:
            time.sleep(3)
            ws.drain()
            got, calls = count(events(), thread)
            if got["estado"] != "running" and got["segundos"] >= 0 and any(e.get("$") == "TurnChanged" and e.get("thread") == thread for e in events()):
                break
            past = time.monotonic() - began
            if hub.poll() is not None:
                say("Backplane se cerró a la mitad.")
                break
            if past > LIMIT:
                say("Se acabó el tiempo; se detiene el turno.")
                ws.send("turn.interrupt", {"thread": thread})
                time.sleep(10)
                break
            if past - told >= 30:
                told = past
                say(f"{int(past)} s, {len(calls)} llamadas; la última: {list(calls.values())[-1][:90] if calls else 'ninguna todavía'}")
        time.sleep(5)  # the turn's usage and the hub's own last writes
        got, calls = count(events(), thread)
    finally:
        hub.terminate()
        try:
            hub.wait(30)
        except subprocess.TimeoutExpired:
            hub.kill()
        log.close()
    (OUT / "resumen.json").write_text(json.dumps({**got, "pasos": list(calls.values())}, ensure_ascii=False, indent=1), encoding="utf-8")
    board_report(cli)
    say(f"Terminó ({got['estado']}): {got['contexto']:,} tokens de contexto ({got['de_cache']:,} de caché), {got['salida']:,} de salida, {got['llamadas']} llamadas, {got['segundos']} s")
    say(f"LISTO. Archivo para mandar: {pack()}")
    return 0 if got["estado"] == "completed" else 1


if __name__ == "__main__":
    sys.stdout.reconfigure(encoding="utf-8", errors="replace")
    sys.exit(main())
