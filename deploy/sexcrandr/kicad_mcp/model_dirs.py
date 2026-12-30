"""Where this machine keeps KiCad's 3D model library.

A board names its parts' models as `${KICAD10_3DMODEL_DIR}/<Library>.3dshapes/<part>.step`. KiCad's command line takes that folder from the
environment, then from the person's settings, then from its own install, and draws nothing for a model that is not there: one stale variable, or
a KiCad without the library, and every part of the board is a simple shape. So the folder is chosen here by what is in it."""

from __future__ import annotations

import json
import os
import re
from pathlib import Path

_REF = re.compile(rb'\(model\s+"(?:\$\{|\$\()(KICAD\d*_3DMODEL_DIR|KISYS3DMOD)(?:\}|\))[/\\]+([^"]+)"')
_STEP = (".step", ".stp", ".STEP", ".STP")


def _version(name: str) -> list[int]:
    return [int(p) if p.isdigit() else 0 for p in re.split(r"[.-]", name)]


def _config_dirs(var: str) -> list[Path]:
    """The folder set in KiCad's own Configure Paths, the newest KiCad's first."""
    home = Path.home()
    roots = [home / ".config/kicad", home / "Library/Preferences/kicad"]
    if appdata := os.environ.get("APPDATA"):
        roots.insert(0, Path(appdata, "kicad"))
    out = []
    for root in roots:
        for conf in sorted(root.glob("*/kicad_common.json"), key=lambda p: _version(p.parent.name), reverse=True):
            try:
                value = ((json.loads(conf.read_text(encoding="utf-8")).get("environment") or {}).get("vars") or {}).get(var)
            except (OSError, ValueError, AttributeError):
                continue
            if isinstance(value, str) and value:
                out.append(Path(value))
    return out


def _installed(cli: str) -> list[Path]:
    """The library of the KiCad `cli` belongs to, then of every other KiCad found."""
    out = []
    if cli:
        here = Path(cli).resolve().parent
        out += [here / "share/kicad/3dmodels", here.parent / "share/kicad/3dmodels", here.parent / "SharedSupport/3dmodels"]
    installs = []
    if local := os.environ.get("LOCALAPPDATA"):
        installs += Path(local, "Backplane/kicad").glob("*")
        installs += Path(local, "Programs/KiCad").glob("*")
    for key in ("ProgramW6432", "ProgramFiles"):
        if root := os.environ.get(key):
            installs += Path(root, "KiCad").glob("*")
    out += [p / "share/kicad/3dmodels" for p in sorted(installs, key=lambda p: _version(p.name), reverse=True)]
    out += [Path("/usr/share/kicad/3dmodels"), Path("/usr/local/share/kicad/3dmodels")]
    out += [app / "Contents/SharedSupport/3dmodels" for app in (Path("/Applications/KiCad/KiCad.app"), Path("/Applications/KiCad.app"))]
    return out


def _there(root: Path, rel: str) -> bool:
    path = root / rel
    return path.is_file() or (path.suffix.lower() == ".wrl" and any(path.with_suffix(e).is_file() for e in _STEP))


def choose(cli: str, board: bytes) -> dict:
    """Set each library variable of `board` to the folder that holds most of its models, for the KiCad started next. One that already serves
    as well as any stays. Returns whether no library with any of them was found, the models still
    not found, and the folders looked in when there are any."""
    wanted: dict[str, set[str]] = {}
    for var, rel in _REF.findall(board):
        wanted.setdefault(var.decode(), set()).add(rel.decode("utf-8", "replace").replace("\\", "/"))
    missing: set[str] = set()
    looked: list[str] = []
    none = False
    for var, rels in wanted.items():
        given = [Path(os.environ[var])] if os.environ.get(var) else []
        dirs = list(dict.fromkeys(d for d in (*given, *_config_dirs(var), *_installed(cli)) if d.is_dir()))
        looked += [str(d) for d in dirs if str(d) not in looked]
        found = [sum(_there(d, rel) for rel in rels) for d in dirs]
        if found and max(found):
            best = dirs[found.index(max(found))]
            os.environ[var] = str(best)
            missing.update(rel for rel in rels if not _there(best, rel))
        else:
            none = True
            missing.update(rels)
    return {"none": none, "missing": sorted(missing), "looked": looked if missing else []}
