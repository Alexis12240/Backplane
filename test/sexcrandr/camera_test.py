"""The live camera of the renderer (`--serve`): zooming about a part, and how far it goes.

Needs a built bundle and KiCad, and runs on software Vulkan:
  SEXCRANDR=<bundle folder> BP_E2E_KICAD=<KiCad runtime> python camera_test.py
"""

import io
import json
import os
import shutil
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

import numpy as np
from PIL import Image

ROOT = Path(__file__).resolve().parents[2]
BUNDLE, KICAD = os.environ.get("SEXCRANDR"), os.environ.get("BP_E2E_KICAD")
BOARD = ROOT / "test/files/fixtures/plot/ecc83-pp.kicad_pcb"


@unittest.skipUnless(BUNDLE and KICAD, "SEXCRANDR and BP_E2E_KICAD name the renderer and KiCad")
class Camera(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.tmp = tempfile.TemporaryDirectory()
        board = Path(cls.tmp.name) / BOARD.name
        shutil.copy(BOARD, board)
        prepared = subprocess.run(
            [sys.executable, "-I", "-B", ROOT / "deploy/sexcrandr/cli.py", "prepare", "--pcb", board,
             "--kicad-cli", Path(KICAD) / "bin/kicad-cli"], check=True, stdout=subprocess.PIPE)
        cls.scene = json.loads(prepared.stdout)["scene_json"]

    @classmethod
    def tearDownClass(cls):
        cls.tmp.cleanup()

    def setUp(self):
        self.live = subprocess.Popen(
            [Path(BUNDLE) / "backplane-sexcrandr", "--serve", "--scene", self.scene, "--width", "480", "--height", "320"],
            stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL,
            env={**os.environ, "SEXCRANDR_SOFTWARE": "1"})
        self.say("1", "set dof 0")
        self.start = self.rest()

    def tearDown(self):
        self.live.stdin.close()
        self.live.kill()
        self.live.wait()
        self.live.stdout.close()

    def say(self, *lines):
        self.live.stdin.write("".join(line + "\n" for line in lines).encode())
        self.live.stdin.flush()

    def rest(self):
        """The next traced picture. By then the scene can be asked what is under the pointer."""
        while line := self.live.stdout.readline().split():
            if line[0] != b"frame":
                continue
            jpeg = self.live.stdout.read(int(line[1]))
            if line[4] != b"0":
                return np.asarray(Image.open(io.BytesIO(jpeg)).convert("RGB"), dtype=float)
        self.fail("the renderer stopped")

    def test_out_undoes_in(self):
        # As deep as the part under the pointer, so the way back is the way there.
        self.say(*["zoom 1.3 0.1 -0.1"] * 6)
        near = self.rest()
        self.say(*[f"zoom {1 / 1.3} 0.1 -0.1"] * 6)
        self.assertGreater(np.abs(near - self.start).mean(), 5)
        self.assertLess(np.abs(self.rest() - self.start).mean(), 2)

    def test_the_board_stays_in_sight(self):
        def lit(picture):
            return (picture.max(axis=2) > 60).mean()
        self.say(*["zoom 0.5 0 0"] * 12)
        far = self.rest()
        self.assertGreater(lit(far), lit(self.start) / 12)
        # And the way in from there is as long as it was out: two steps, not twelve.
        self.say("zoom 2 0 0")
        self.assertGreater(lit(self.rest()), lit(self.start) / 3)

    def test_it_stops_short_of_the_part(self):
        self.say(*["zoom 2 0 0"] * 5)
        near = self.rest()
        self.say(*["zoom 2 0 0"] * 5)
        nearest = self.rest()
        self.say("zoom 2 0 0")
        self.assertLess(np.abs(self.rest() - nearest).mean(), 2)
        self.assertGreater(near.std(), 1)


if __name__ == "__main__":
    unittest.main()
