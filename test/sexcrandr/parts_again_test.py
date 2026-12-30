"""A board saved with other tracks keeps the parts of its last scene (deploy/sexcrandr prepare.py).

    <python> -I test/sexcrandr/parts_again_test.py
"""

import json
import sys
import tempfile
import unittest
from pathlib import Path

sys.dont_write_bytecode = True
sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "deploy/sexcrandr"))

from kicad_mcp.sexcrandr import prepare  # noqa: E402

BOARD = ["kicad_pcb", ["general", ["thickness", "1.6"]], ["footprint", "R", ["at", "1", "2"]], ["segment", ["start", "0", "0"]]]


class PartsAgain(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.dir = Path(self.tmp.name)
        self.pcb = self.dir / "a.kicad_pcb"
        self.pcb.write_text('(model "r.step")')

    def digest(self, ast=BOARD, options="1"):
        return prepare._parts_digest(ast, self.pcb, options)

    def test_tracks_say_nothing_of_the_parts(self):
        routed = [*BOARD, ["via", ["at", "3", "3"]], ["zone"], ["arc"], ["net", "1", "GND"]]
        self.assertEqual(self.digest(routed), self.digest())
        for other in (
            [*BOARD, ["gr_line", ["layer", "Edge.Cuts"]]],
            [BOARD[0], ["general", ["thickness", "0.8"]], *BOARD[2:]],
            [*BOARD[:2], ["footprint", "R", ["at", "1", "3"]], *BOARD[3:]],
        ):
            self.assertNotEqual(self.digest(other), self.digest())
        self.assertNotEqual(self.digest(options="2"), self.digest())
        before = self.digest()
        (self.dir / "r.step").write_text("a model that has come since")
        self.assertNotEqual(self.digest(), before)

    def test_only_a_whole_scene_with_the_same_parts_is_taken(self):
        def scene(name, digest, solder=b"glTF"):
            folder = self.dir / name
            folder.mkdir()
            (folder / "c.glb").write_bytes(b"glTF")
            (folder / "s.glb").write_bytes(solder)
            (folder / "scene.json").write_text(json.dumps(
                {"parts_digest": digest, "assets": {"components_glb": "c.glb", "solder_glb": "s.glb"}}))
            return folder

        scene("other", "x")
        scene("cut-short", "y", b"")
        old = self.dir / "old"
        old.mkdir()
        (old / "scene.json").write_text("{}")
        self.assertIsNone(prepare._same_parts(self.dir, "y"))
        good = scene("good", "y")
        self.assertEqual(prepare._same_parts(self.dir, "y")[0], good)


if __name__ == "__main__":
    unittest.main()
