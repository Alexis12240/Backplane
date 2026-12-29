"""seed.py HOME DEMO: a fresh hub home with one project, KiCad's own demo board pic_programmer, and example currents and watts for its Power panel.
A home already in use is left alone. The watts and currents are examples, and say so."""
import json
import shutil
import sys
import time
from pathlib import Path

home, demo = (Path(p).resolve() for p in sys.argv[1:3])
if (home / "events.jsonl").exists():
    sys.exit(0)
board = home.parent / "placa-de-ejemplo"
if not board.exists():
    shutil.copytree(demo / "pic_programmer", board)
(home / "mgmt" / "power").mkdir(parents=True, exist_ok=True)
now = int(time.time())
events = [
    {"$": "ProjectCreated", "id": "p1", "title": "pic_programmer", "root": str(board), "at": now},
    {"$": "ThreadCreated", "id": "t1", "project": "p1", "title": "pic_programmer", "env": "local", "branch": "", "worktree": "", "provider": "claude", "model": "", "at": now},
]


def digest(path):
    def h(m, a):
        for c in map(ord, path):
            a = (a * m + c) % 2**32
        return f"{a:08x}"
    return h(31, 7) + h(131, 3)


kept = json.loads((demo / "power.json").read_text(encoding="utf-8"))
sheets = "".join(p.read_text(encoding="utf-8") for p in sorted(board.glob("*.kicad_sch")))
for case in kept["cases"]:  # simulated on the schematic as it is here
    case["sch"] = digest(sheets)
pro = str(board / "pic_programmer.kicad_pro")
for path in {pro, pro.replace("\\", "/"), str(board) + "/pic_programmer.kicad_pro"}:  # however the hub writes it
    (home / "mgmt" / "power" / f"{digest(path)}.json").write_text(json.dumps({"project": path, **kept}), encoding="utf-8")
(home / "events.jsonl").write_text("".join(json.dumps(e, separators=(",", ":")) + "\n" for e in events), encoding="utf-8", newline="\n")
