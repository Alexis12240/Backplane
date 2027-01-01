"""CLI entrypoint for Backplane's native sexcrandr host toolset."""
from __future__ import annotations

import argparse
import gc
import json
import os
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))


def say_why(pcb: Path, kicad: str) -> None:
    """Of a board that was not prepared: whether a newer KiCad than `kicad` saved it, which that one cannot read. One line for the hub."""
    import re
    import subprocess

    try:
        with pcb.open("rb") as f:
            head = f.read(4096)
        made = re.search(rb'\(generator_version\s+"(\d+)\.(\d+)[^"]*"\)', head)
        here = subprocess.run([kicad, "version"], capture_output=True, text=True, timeout=30).stdout.strip()
        mine = re.match(r"(\d+)\.(\d+)", here)
        if made and mine and tuple(map(int, made.groups())) > tuple(map(int, mine.groups())):
            by = b".".join(made.groups()).decode()
            print("SEXCRANDR_WHY:" + json.dumps({"why": "newer", "board": by, "kicad": here}), file=sys.stderr, flush=True)
    except (OSError, subprocess.SubprocessError):
        pass


def main() -> int:
    parser = argparse.ArgumentParser(prog="sexcrandr-prep")
    sub = parser.add_subparsers(dest="cmd", required=True)

    p_prep = sub.add_parser("prepare")
    p_prep.add_argument("--pcb", required=True)
    p_prep.add_argument("--kicad-cli", default="")
    p_prep.add_argument("--force", action="store_true")

    p_wm = sub.add_parser("watermark")
    p_wm.add_argument("--png", required=True)
    p_wm.add_argument("--scene", required=True)
    p_wm.add_argument("--board", required=True)
    p_wm.add_argument("--renderer", required=True)
    p_wm.add_argument("--shot", default="hero")

    args = parser.parse_args()
    if args.cmd == "prepare":
        # A parsed board is millions of lists that stay until this short run
        # ends. Collecting among them again and again only costs time.
        gc.disable()
        from kicad_mcp import model_dirs, safety
        from kicad_mcp.sexcrandr.integration import find_kicad_cli
        from kicad_mcp.sexcrandr.prepare import file_stamp, model_paths, prepare_scene

        pcb = Path(args.pcb).resolve()
        if args.kicad_cli:
            os.environ["KICAD_CLI"] = args.kicad_cli
        try:
            kicad = find_kicad_cli()
        except FileNotFoundError:
            kicad = ""  # preparation says so, unless the scene is made already
        # before the inputs are listed: they are the models this finds
        library = model_dirs.choose(kicad, pcb.read_bytes())
        cache = safety.ProjectCache()
        # Record inputs before digest computation. The hub checks them again
        # after publication, including model candidates which do not exist yet.
        inputs = {str(pcb): file_stamp(pcb)}
        fab = pcb.with_suffix(".fab.json")
        inputs[str(fab)] = file_stamp(fab, regular_only=True)
        inputs.update({str(p): file_stamp(p) for p in model_paths(pcb, pcb.read_bytes())})
        try:
            res = prepare_scene(cache, pcb=str(pcb), force=args.force)
        except Exception as e:
            said = getattr(e, "stderr", None)
            if said:  # of a program that it ran
                print(said.decode("utf-8", "replace") if isinstance(said, bytes) else said, file=sys.stderr)
            if kicad:
                say_why(pcb, kicad)
            raise
        scene_json = Path(res["scene_json"]).resolve()
        meta = res
        print(
            json.dumps(
                {
                    "inputs": inputs,
                    "schema": meta["schema_version"],
                    "assets": list(meta["assets"].values()),
                    "scene_dir": str(scene_json.parent),
                    "scene_json": str(scene_json),
                    "board_size_mm": meta.get("board_size_mm"),
                    "layer_count": meta.get("layer_count", 0),
                    "component_count": len(meta.get("components", [])),
                    # parts with no 3D model, drawn as simple shapes
                    "standins": (meta.get("fallback_models") or {}).get("generated_refs", []),
                    # of KiCad's own library: models not found, and the folders looked in
                    "library": library,
                }
            )
        )
        return 0

    if args.cmd == "watermark":
        from kicad_mcp.sexcrandr.watermark import apply_watermark

        apply_watermark(
            Path(args.png),
            board_name=args.board,
            renderer=args.renderer,
            shot=args.shot,
            scene_json=Path(args.scene),
        )
        print(json.dumps({"watermarked": args.png}))
        return 0

    return 2


if __name__ == "__main__":
    raise SystemExit(main())
