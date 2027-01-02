"""A film's pictures are finished on the processor itself (native/sexcrandr_wgpu/src/CpuFinish.cpp) as the shaders finish them
(past.wgsl, accum_tonemap.wgsl), and traced there (CpuTrace.cpp) as pathtrace.wgsl traces them.

Needs a built bundle and a prepared board, or KiCad to prepare one, and runs on software Vulkan:
  SEXCRANDR=<bundle folder> SEXCRANDR_SCENE=<scene.json> python finish_test.py
  SEXCRANDR=<bundle folder> BP_E2E_KICAD=<KiCad runtime> python finish_test.py
"""

import json
import os
import shutil
import subprocess
import sys
import tempfile
import unittest
import unittest.mock
from pathlib import Path

import numpy as np

ROOT = Path(__file__).resolve().parents[2]
BUNDLE, KICAD, SCENE = (os.environ.get(n) for n in ("SEXCRANDR", "BP_E2E_KICAD", "SEXCRANDR_SCENE"))
BOARD = ROOT / "test/files/fixtures/plot/ecc83-pp.kicad_pcb"
FILM = {"shots": [{"seconds": 0.19, "path": [{"look": "board", "yaw": -30, "pitch": 36}, {"yaw": -28, "pitch": 35.5}]}]}
# Stands for ffmpeg and keeps the pictures as they come.
KEEPS = '#!/bin/sh\nfor a; do out=$a; done\ncat > "$RAW"\n: > "$out"\n'


@unittest.skipUnless(BUNDLE and (KICAD or SCENE) and sys.platform == "linux", "SEXCRANDR, and SEXCRANDR_SCENE or BP_E2E_KICAD, are not given")
class Finish(unittest.TestCase):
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
        (cls.dir / "film.json").write_text(json.dumps(FILM))
        (cls.dir / "bin").mkdir()
        (cls.dir / "bin/ffmpeg").write_text(KEEPS)
        (cls.dir / "bin/ffmpeg").chmod(0o755)

    def film(self, by_hand, width, height, larger, *how, software="1", packed=False):
        raw = self.dir / "raw"
        larger = {"SEXCRANDR_LARGER": str(larger)} if larger else {}
        said = subprocess.run(
            [Path(BUNDLE) / "backplane-sexcrandr", "--headless", "--scene", self.scene, "--play", self.dir / "film.json",
             "--save", self.dir / "film.mp4", "--samples", "1", "--width", str(width), "--height", str(height), *how],
            stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True, timeout=300,
            env={**os.environ, "SEXCRANDR_SOFTWARE": software, "SEXCRANDR_CPU": str(int(by_hand)), "SEXCRANDR_PACKED": str(int(packed)), **larger,
                 "RAW": str(raw), "PATH": f"{self.dir / 'bin'}:{os.environ['PATH']}"}).stdout
        self.assertIn("play ok", said)
        self.said = said
        self.no_card = "llvmpipe" in said
        return np.fromfile(raw, np.uint8).reshape(-1, *((height * 3 // 2, width) if packed else (height, width, 4))).astype(int)

    def same(self, rms, far, *how):
        by_hand, by_shader = self.film(True, *how), self.film(False, *how)
        self.assertEqual(by_hand.shape, by_shader.shape)
        self.assertGreater(len(by_hand), 4)
        off = np.abs(by_hand - by_shader)
        self.assertGreater(off.max(), 0, "both were made the same way")
        for i, picture in enumerate(off):
            with self.subTest(picture=i):
                self.assertLess(np.sqrt((picture[..., :3] ** 2).mean()), rms)
                self.assertLess((picture.max(-1) > 4).mean(), far)
                self.assertEqual(picture[..., 3].max(), 0)

    def test_drawn(self):
        self.same(0.5, 0.002, 1280, 720, 2)

    def test_by_a_part(self):
        self.same(0.5, 0.002, 1280, 720, 1.33333)

    def test_traced(self):  # with another grain
        self.same(1.5, 0.02, 1280, 720, 2, "--pathtrace")

    def test_pictures_between_two_traced_ones(self):  # Between.h
        films = {}
        for between in ("0", "15"):
            with unittest.mock.patch.dict(os.environ, {"SEXCRANDR_BETWEEN": between, "SEXCRANDR_PROFILE": "1"}):
                films[between] = self.film(True, 640, 360, 1, "--pathtrace", "--samples", "4")
            self.assertEqual("pass between" in self.said, between != "0")
        self.assertEqual(films["0"].shape, films["15"].shape)
        for i, (each, some) in enumerate(zip(films["0"], films["15"])):
            with self.subTest(picture=i):
                self.assertLess(np.sqrt(((each - some)[..., :3] ** 2).mean()), 4)
                self.assertEqual(some[..., 3].min(), 255)

    def test_made_ready_for_the_encoder(self):  # Packed.h, against BT.709
        plain, packed = (self.film(False, 640, 360, 1, packed=p) for p in (False, True))
        self.assertEqual(len(plain), len(packed))
        weights = np.array([0.2126, 0.7152, 0.0722])
        for i, (picture, made) in enumerate(zip(plain[..., :3] / 255, packed)):
            wide = np.pad(picture, ((0, 0), (1, 1), (0, 0)), "edge")
            pair = (wide[0::2] + wide[1::2]) / 2
            four = (pair[:, 0:-2:2] + 2 * pair[:, 1:-1:2] + pair[:, 2::2]) / 4
            light = four @ weights
            colour = np.stack([(four[..., 2] - light) / 1.8556, (four[..., 0] - light) / 1.5748], -1) * 224 + 128
            with self.subTest(picture=i):
                self.assertLess(np.abs(picture @ weights * 219 + 16 - made[:360]).max(), 0.6)
                self.assertLess(np.abs(colour - made[360:].reshape(180, 320, 2)).max(), 0.6)

    def test_it_knows_by_itself_that_there_is_no_card(self):
        alone = self.film(True, 1920, 1200, None, software="")
        if not self.no_card:
            self.skipTest("this computer has one")
        np.testing.assert_array_equal(alone, self.film(True, 1920, 1200, None))


if __name__ == "__main__":
    unittest.main()
