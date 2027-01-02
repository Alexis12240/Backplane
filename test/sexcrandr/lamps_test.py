"""The light of a board's lamps in a traced picture (native/sexcrandr_wgpu/shaders/pathtrace.wgsl): each counts once, however many there are.

Needs a built bundle and a prepared board, or KiCad to prepare one, and runs on software Vulkan:
  SEXCRANDR=<bundle folder> SEXCRANDR_SCENE=<scene.json> python lamps_test.py
  SEXCRANDR=<bundle folder> BP_E2E_KICAD=<KiCad runtime> python lamps_test.py
"""

import base64
import json
import os
import shutil
import struct
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

import numpy as np

ROOT = Path(__file__).resolve().parents[2]
BUNDLE, KICAD, SCENE = (os.environ.get(n) for n in ("SEXCRANDR", "BP_E2E_KICAD", "SEXCRANDR_SCENE"))
BOARD = ROOT / "test/files/fixtures/plot/ecc83-pp.kicad_pcb"
# Stands for ffmpeg and keeps the pictures as they come.
KEEPS = '#!/bin/sh\nfor a; do out=$a; done\ncat > "$RAW"\n: > "$out"\n'
WIDE, TALL = 240, 136
RESIN = {"name": "lens", "pbrMetallicRoughness": {"baseColorFactor": [0.9, 0.5, 0.01, 1], "metallicFactor": 0, "roughnessFactor": 0.2},
         "extensions": {"KHR_materials_volume": {"thicknessFactor": 0.001, "attenuationDistance": 0.0022},
                        "KHR_materials_transmission": {"transmissionFactor": 1}}}  # fmt: skip


def block(x, y, z, wide, tall):
    """A box of resin standing on (x, y, z), in metres: its corners and their normals, and its triangles."""
    points, normals, triangles = [], [], []
    for axis in range(3):
        for side in (-1, 1):
            n = np.zeros(3)
            n[axis] = side
            u, v = np.roll(n, 1) * side, np.roll(n, 2)
            at = len(points)
            for a, b in ((-1, -1), (1, -1), (1, 1), (-1, 1)):
                corner = (n + a * u + b * v) * [wide / 2, tall / 2, wide / 2]
                points.append(corner + [x, y + tall / 2, z])
                normals.append(n)
            turn = np.dot(np.cross(u, v), n) > 0
            triangles += [[at, at + 1, at + 2], [at, at + 2, at + 3]] if turn else [[at, at + 2, at + 1], [at, at + 3, at + 2]]
    return np.float32(points), np.float32(normals), np.uint32(triangles)


def with_lamps(scene, out, lamps):
    """A copy of a prepared board on which these lamps stand as well: what they are called, and their `block`."""
    shutil.copytree(Path(scene).parent, out)
    file = Path(json.loads(Path(scene).read_text())["assets"]["components_glb"])
    raw = (out / file.name).read_bytes()
    size = struct.unpack("<I", raw[12:16])[0]
    doc, data = json.loads(raw[20:20 + size]), bytearray(raw[28 + size:])

    def put(values, kind, code):
        data.extend(b"\0" * (-len(data) % 4))
        doc["bufferViews"].append({"buffer": 0, "byteOffset": len(data), "byteLength": values.nbytes})
        data.extend(values.tobytes())
        flat = values.reshape(-1, {"SCALAR": 1, "VEC3": 3}[kind])
        doc["accessors"].append({"bufferView": len(doc["bufferViews"]) - 1, "componentType": code, "count": len(flat), "type": kind,
                                 "min": flat.min(0).tolist(), "max": flat.max(0).tolist()})
        return len(doc["accessors"]) - 1

    doc["materials"].append(RESIN)
    for ref, where in lamps.items():
        points, normals, triangles = block(*where)
        doc["meshes"][0]["primitives"].append({
            "attributes": {"POSITION": put(points, "VEC3", 5126), "NORMAL": put(normals, "VEC3", 5126)},
            "indices": put(triangles, "SCALAR", 5125), "material": len(doc["materials"]) - 1, "extras": {"parts": [[ref, triangles.size]]}})
    data.extend(b"\0" * (-len(data) % 4))
    doc["buffers"][0]["byteLength"] = len(data)
    said = json.dumps(doc).encode()
    said += b" " * (-len(said) % 4)
    (out / file.name).write_bytes(struct.pack("<4sIIII", b"glTF", 2, 28 + len(said) + len(data), len(said), 0x4E4F534A) + said
                                  + struct.pack("<II", len(data), 0x004E4942) + data)
    return out / Path(scene).name


@unittest.skipUnless(BUNDLE and (KICAD or SCENE) and sys.platform == "linux", "SEXCRANDR, and SEXCRANDR_SCENE or BP_E2E_KICAD, are not given")
class Lamps(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.tmp = tempfile.TemporaryDirectory()
        cls.addClassCleanup(cls.tmp.cleanup)
        cls.dir = Path(cls.tmp.name)
        cls.scene = SCENE
        if not SCENE:
            board = cls.dir / BOARD.name
            shutil.copy(BOARD, board)
            prepared = subprocess.run(
                [sys.executable, "-I", "-B", ROOT / "deploy/sexcrandr/cli.py", "prepare", "--pcb", board,
                 "--kicad-cli", Path(KICAD) / "bin/kicad-cli"], check=True, stdout=subprocess.PIPE)
            cls.scene = json.loads(prepared.stdout)["scene_json"]
        (cls.dir / "bin").mkdir()
        (cls.dir / "bin/ffmpeg").write_text(KEEPS)
        (cls.dir / "bin/ffmpeg").chmod(0o755)

    def picture(self, name, lamps, levels):
        scene = with_lamps(self.scene, self.dir / name, lamps)
        refs = [*lamps]
        (self.dir / "map.json").write_text(json.dumps({
            "copper": True, "live": True, "case": "", "kind": "voltage", "at": [0], "x0": 0, "y0": 0, "pitch": 0.1, "nx": 1, "ny": 1,
            "frames": [base64.b64encode(bytes([0, 1])).decode()], "range": [0, 5], "nets": ["A"], "colors": {"dark": ["#000000", "#ffffff"]},
            "steps": [0, 5], "ticks": [], "marks": [], "lamps": [{"ref": r, "amps": 0.02} for r in refs], "acts": [], "parts": refs}))
        (self.dir / "live.json").write_text(json.dumps({"hz": 30, "frames": [{"nets": {}, "lights": levels}] * 2}))
        (self.dir / "film.json").write_text(json.dumps({"shots": [{"seconds": 0.1, "live": 0, "path": [
            {"look": "Z1", "width": 26, "yaw": -26, "pitch": 30}]}]}))
        raw = self.dir / "raw"
        said = subprocess.run(
            [Path(BUNDLE) / "backplane-sexcrandr", "--headless", "--scene", scene, "--map", self.dir / "map.json", "--live",
             self.dir / "live.json", "--play", self.dir / "film.json", "--save", self.dir / "film.mp4", "--pathtrace", "--samples", "8",
             "--width", str(WIDE), "--height", str(TALL)],
            stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True, timeout=300,
            env={**os.environ, "SEXCRANDR_SOFTWARE": "1", "SEXCRANDR_LARGER": "1", "SEXCRANDR_BETWEEN": "0", "RAW": str(raw),
                 "PATH": f"{self.dir / 'bin'}:{os.environ['PATH']}"}).stdout
        self.assertIn("play ok", said)
        return np.fromfile(raw, np.uint8).reshape(-1, TALL, WIDE, 4)[0, ..., :3].astype(int)

    def test_a_lamp_lights_the_same_however_many_there_are(self):
        board = json.loads(Path(self.scene).read_text())
        x, z, far, _ = (v * 0.001 for v in board["board_bbox_mm"])
        top = board["board_y_mm"][1] * 0.001
        lamp = {"Z1": (x + 0.007, top + 0.004, z + 0.007, 0.003, 0.004)}
        # Out of the picture, hardly lit, and before it in the list.
        others = {f"A{i:02}": (far + 0.02, top, z + 0.005 * i, 0.003, 0.004) for i in range(20)}
        dark = self.picture("dark", lamp, {"Z1": 0})
        alone = self.picture("alone", lamp, {"Z1": 1})
        among = self.picture("among", {**others, **lamp}, {**{ref: 0.0002 for ref in others}, "Z1": 1})
        self.assertGreater((alone - dark).mean(), 5, "the lamp gives no light")
        self.assertLess(np.abs(among - alone).mean(), 0.05)


if __name__ == "__main__":
    unittest.main()
