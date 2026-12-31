"""The renderer draws the board pictures (native/sexcrandr_wgpu/src/Pictures.cpp) as NumPy does (textures.py): no value of
any file more than one level of 255 away, and few of them: those that sit on the limit between two.

    <python with numpy, pillow, pymupdf> -I test/sexcrandr/native_test.py PATH/TO/backplane-sexcrandr

Needs no KiCad and no graphics card.
"""

import os
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path
from unittest import mock

sys.dont_write_bytecode = True
sys.path.insert(0, str(Path(__file__).resolve().parent))

import numpy as np  # noqa: E402
from PIL import Image  # noqa: E402
from strips_test import board, textures  # noqa: E402

PROGRAM = sys.argv.pop(1) if len(sys.argv) > 1 else os.environ.get("BACKPLANE_SEXCRANDR", "")


def pictures(inputs, program):
    with tempfile.TemporaryDirectory() as out, mock.patch.dict(os.environ, {"SEXCRANDR_PAINTER": program}):
        textures.synthesize_board_textures(out_dir=Path(out), **inputs)
        return {f.name: np.asarray(Image.open(f)).astype(int) for f in Path(out).iterdir()}


@unittest.skipUnless(PROGRAM, "the renderer's path is not given")
class Native(unittest.TestCase):
    def same(self, inputs):
        with mock.patch.object(textures, "_Native", wraps=textures._Native) as used:
            native = pictures(inputs, PROGRAM)
        used.assert_called_once()
        numpy = pictures(inputs, "")
        self.assertEqual(sorted(native), sorted(numpy))
        for name, want in numpy.items():
            off = np.abs(native[name] - want)
            self.assertLessEqual(off.max(), 1, name)
            self.assertLess((off > 0).mean(), 0.01, name)

    def test_every_size_and_finish(self):
        for w, h, mm_per_px, style in (
            (421, 397, 0.0246, {"soldermask": "green", "silkscreen": "white", "finish": "enig"}),
            (300, 531, 0.0127, {"soldermask": "matte_black", "silkscreen": "yellow", "finish": "hasl"}),
            (333, 301, 0.0015, {"soldermask": "white", "silkscreen": "black", "finish": "osp"}),
            (4096, 300, 0.08, {"soldermask": "purple", "silkscreen": "white", "finish": "enig"}),
        ):
            with self.subTest(size=(w, h), mm_per_px=mm_per_px):
                self.same({**board(w, h, mm_per_px), "style": style})

    def test_bare_board(self):
        self.same({**board(300, 200, 0.02), "components": None, "pcb_ast": ["kicad_pcb"]})

    def test_what_is_no_painter_leaves_the_work_to_numpy(self):
        inputs = board(300, 200, 0.02)
        for program in (sys.executable, "/nowhere/at/all"):
            self.assertEqual(len(pictures(inputs, program)), 8)

    def test_it_ends_when_it_is_left_alone(self):
        done = subprocess.run([PROGRAM, "--board-pictures"], stdin=subprocess.DEVNULL, capture_output=True, timeout=20)
        self.assertEqual((done.returncode, done.stdout), (0, b"pictures 1\n"))


if __name__ == "__main__":
    unittest.main()
