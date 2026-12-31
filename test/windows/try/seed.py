"""seed.py HOME DEMO: a fresh hub home with three projects: KiCad's own demo board pic_programmer, with example currents and watts for its Power panel,
and a flasher of two lamps with its simulation in time ("a circuit at work"), and a board with a button, a potentiometer and a plug to be worked by hand.
A home already in use is left alone. The watts and currents are examples, and say so."""
import json
import shutil
import sys
import time
from pathlib import Path

home, demo = (Path(p).resolve() for p in sys.argv[1:3])
if (home / "events.jsonl").exists():
    sys.exit(0)
(home / "mgmt" / "power").mkdir(parents=True, exist_ok=True)
now = int(time.time())
events = []


def digest(path):
    def h(m, a):
        for c in map(ord, path):
            a = (a * m + c) % 2**32
        return f"{a:08x}"
    return h(31, 7) + h(131, 3)


def project(n, name, folder, power, at):
    board = home.parent / folder
    if not board.exists():
        shutil.copytree(demo / name, board)
    events.append({"$": "ProjectCreated", "id": f"p{n}", "title": name, "root": str(board), "at": at})
    events.append({"$": "ThreadCreated", "id": f"t{n}", "project": f"p{n}", "title": name, "env": "local", "branch": "", "worktree": "", "provider": "claude", "model": "", "at": at})
    kept = json.loads((demo / power).read_text(encoding="utf-8"))
    sheets = "".join(p.read_text(encoding="utf-8") for p in sorted(board.glob("*.kicad_sch")))
    for case in kept["cases"]:  # simulated on the schematic as it is here
        case["sch"] = digest(sheets)
    pro = str(board / f"{name}.kicad_pro")
    for path in {pro, pro.replace("\\", "/"), f"{board}/{name}.kicad_pro"}:  # however the hub writes it
        (home / "mgmt" / "power" / f"{digest(path)}.json").write_text(json.dumps({"project": path, **kept}), encoding="utf-8")


project(1, "pic_programmer", "placa-de-ejemplo", "power.json", now)
project(2, "destellador", "placa-destellador", "destellador.json", now - 60)
project(3, "boton", "placa-boton", "boton.json", now - 120)
(home / "events.jsonl").write_text("".join(json.dumps(e, separators=(",", ":")) + "\n" for e in events), encoding="utf-8", newline="\n")
