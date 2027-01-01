"""livetry.py HUB KICAD...: the circuit that is worked while it runs (livesim.rs), in the simulator of each KiCad: a button closed half way through."""
import json
import subprocess
import sys
import threading
import time
from pathlib import Path

LINES = ["live", "V1 vcc 0 dc 5", "R1 vcc a 1k", "Sa a 0 ctl 0 SWM", ".model SWM sw(vt=0.5 vh=0 ron=0.1 roff=100meg)", "Vactl0 ctl 0 dc 0 external", "Rctl ctl 0 1meg", "C1 a 0 1u", ".tran 0.01 1800 0 0.01 uic", ".end"]
POLY = ["E1 b 0 poly(1) a 0 0 2"]  # which is one of the code models'
for root in map(Path, sys.argv[2:]):
    library = next((f for f in (root / "bin/ngspice.dll", root / "bin/libngspice-0.dll") if f.is_file()), None)
    models = sorted((root / "lib/ngspice").glob("*.cm"))
    print(f"--- {root}: {library}; {len(models)} code models", flush=True)
    if not library:
        continue
    p = subprocess.Popen([sys.argv[1], "--live-sim"], stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
    said, began = [], time.monotonic()
    threading.Thread(target=lambda: [said.append((time.monotonic() - began, x)) for x in p.stdout], daemon=True).start()
    p.stdin.write((json.dumps({"library": f"{root}/bin/{library.name}", "models": [str(m) for m in models], "lines": LINES[:-2] + POLY[:len(models)] + LINES[-2:], "read": ["a", "b"][:1 + min(1, len(models))], "at": [0.0], "chips": []}) + "\n").encode())
    p.stdin.flush()
    time.sleep(20)
    alive = p.poll() is None
    if alive:
        p.stdin.write(b"set 0 1\n")
        p.stdin.flush()
        time.sleep(3)
    print(f"alive after 20 s: {alive}, exit {p.poll()}, {len(said)} lines", flush=True)
    for at, x in said[:2] + said[-2:]:
        print(f"  {at:.2f} s {x[:300].decode('utf-8', 'replace').strip()}", flush=True)
    p.kill()
