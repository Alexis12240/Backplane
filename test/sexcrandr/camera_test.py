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
        self.begin("--scene", self.scene)
        self.say("1", "set dof 0")
        self.start = self.rest()

    def begin(self, *how):
        self.live = subprocess.Popen(
            [Path(BUNDLE) / "backplane-sexcrandr", "--serve", *how, "--width", "480", "--height", "320"],
            stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL,
            env={**os.environ, "SEXCRANDR_SOFTWARE": "1", "BACKPLANE_STUDIO_TIMING": "1"})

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

    def assertSame(self, picture, wanted):
        apart = np.abs(picture - wanted).mean()
        if apart >= 2 and (out := os.environ.get("CAMERA_OUT")):  # a folder to look at them in
            for name, pixels in (("is", picture), ("wanted", wanted)):
                Image.fromarray(pixels.astype(np.uint8)).save(Path(out) / f"{self._testMethodName}-{name}.png")
        self.assertLess(apart, 2)

    def test_scenes_come_and_go_without_a_trace(self):
        held = set()
        for _ in range(6):
            self.say(f"load {self.scene}")
            while (line := self.live.stdout.readline().split())[:1] != [b"held"]:
                self.assertTrue(line, "the renderer stopped")
                if line[0] == b"frame":
                    self.live.stdout.read(int(line[1]))
            held.add(tuple(line))
            self.rest()
        self.assertEqual(len(held), 1, held)

    def pick(self, x, y):
        self.say(f"pick {x} {y}")
        while line := self.live.stdout.readline().split():
            if line[0] == b"picked":
                return b" ".join(line[1:]).decode()
            if line[0] == b"frame":
                self.live.stdout.read(int(line[1]))
        self.fail("the renderer stopped")

    def test_every_triangle_is_somebodys(self):
        data = Path(self.scene).with_name("components.glb").read_bytes()
        gltf = json.loads(data[20:20 + int.from_bytes(data[12:16], "little")])
        named = set()
        for primitive in (p for mesh in gltf["meshes"] for p in mesh["primitives"]):
            runs = primitive["extras"]["parts"]
            self.assertEqual(sum(n for _, n in runs), gltf["accessors"][primitive["indices"]]["count"])
            named |= {ref for ref, _ in runs}
        scene = json.loads(Path(self.scene).read_text())
        self.assertLessEqual(named, {part["ref"] for part in scene["components"]})
        self.assertGreater(len(named), 3)

    def test_a_click_names_the_part_and_its_outline_leaves_no_trace(self):
        found = {self.pick(x / 20, y / 20): (x / 20, y / 20) for x in range(-10, 11) for y in range(-8, 9)}
        refs = {part["ref"] for part in json.loads(Path(self.scene).read_text())["components"]}
        self.assertLessEqual(set(found), refs | {""})
        self.assertGreater(len(found), 3)
        self.assertEqual(self.pick(0, -0.49), "")
        ref = next(name for name in found if name)
        self.say(f"lit {ref}")
        self.assertGreater(np.abs(self.rest() - self.start).max(), 60)
        self.assertEqual(self.pick(*found[ref]), ref)
        self.say("lit")
        self.assertLess(np.abs(self.rest() - self.start).mean(), 0.5)

    def test_it_takes_over_a_view(self):
        x, z = json.loads(Path(self.scene).read_text())["board_size_mm"][:2]
        wide = np.hypot(x, z) / 1000
        self.say("shot top")
        self.assertGreater(np.abs(self.rest() - self.start).mean(), 5)
        # the opening view, as the light page says it
        self.say(f"look -23 33 0 {2.45 * wide} {-0.015 * wide} 0.0035 0")
        self.assertLess(np.abs(self.rest() - self.start).mean(), 2)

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

    def test_one_that_waited_for_its_scene_shows_the_same(self):
        self.tearDown()
        self.begin("--wait")
        while (line := self.live.stdout.readline().strip()) != b"waiting":
            self.assertTrue(line, "the renderer stopped")
        self.say("1", "set dof 0", f"load {self.scene}")
        self.assertSame(self.rest(), self.start)
        # A save of the same board keeps the view it is seen from.
        self.say("zoom 1.3 0 0")
        near = self.rest()
        self.say(f"load {self.scene}")
        self.assertLess(np.abs(self.rest() - near).mean(), 2)

    def test_what_is_cut_away_is_neither_seen_nor_picked(self):
        spots = [(x / 20, y / 20) for x in range(-10, 11) for y in range(-8, 9)]
        whole = {self.pick(*spot) for spot in spots}
        self.say("put minX 0", "put maxX 50", "set clipX 1")
        self.assertGreater(np.abs(self.rest() - self.start).mean(), 2)
        half = {self.pick(*spot) for spot in spots}
        self.assertTrue(half - {""})
        self.assertLess(half, whole)
        self.say("set clipX 0")
        self.assertLess(np.abs(self.rest() - self.start).mean(), 0.5)

    def film(self, until, file):
        self.say(f"film 0.1 {file}")
        said = []
        while line := self.live.stdout.readline().split():
            if line[0] == b"frame":
                self.live.stdout.read(int(line[1]))
            elif line[0] == b"film":
                said.append(b" ".join(line[1:]).decode())
                if said[-1] == until:
                    self.say("film stop")
                if not said[-1][0].isdigit():
                    return said
        self.fail("the renderer stopped")

    def play(self, shots, save):
        script = Path(self.tmp.name) / "shots.json"
        script.write_text(json.dumps(shots))
        ran = subprocess.run(
            [Path(BUNDLE) / "backplane-sexcrandr", "--scene", self.scene, "--headless", "--width", "320", "--height", "180",
             "--play", script, "--save", save], stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, text=True,
            env={**os.environ, "SEXCRANDR_SOFTWARE": "1"})
        return [line[5:] for line in ran.stdout.splitlines() if line.startswith("play ")]

    @unittest.skipUnless(shutil.which("ffmpeg"), "ffmpeg writes the film here")
    def test_shots_build_the_board_and_end_with_all_of_it(self):
        save = Path(self.tmp.name) / "shots.mp4"
        still = {"seconds": 0.1, "path": [{"look": "board", "width": 90, "yaw": 0, "pitch": 60}]}
        self.assertEqual(self.play({"shots": [
            {**still, "seconds": 0.5, "build": ["copper", "mask", "silkscreen", "solder", "parts"]}, still]}, save)[-1], "ok")
        raw = subprocess.run(["ffmpeg", "-loglevel", "error", "-i", save, "-f", "rawvideo", "-pix_fmt", "rgb24", "-"],
                             check=True, stdout=subprocess.PIPE).stdout
        film = np.frombuffer(raw, np.uint8).reshape(-1, 180, 320, 3).astype(float)
        self.assertEqual(len(film), 18)
        self.assertEqual(self.play({"shots": [still]}, save)[-1], "ok")
        raw = subprocess.run(["ffmpeg", "-loglevel", "error", "-i", save, "-f", "rawvideo", "-pix_fmt", "rgb24", "-"],
                             check=True, stdout=subprocess.PIPE).stdout
        whole = np.frombuffer(raw, np.uint8).reshape(-1, 180, 320, 3).astype(float)
        # Pictures drawn from few samples, so not to the last grain.
        end, start = (np.abs(film[i] - whole[-1]).mean() for i in (-1, 0))
        self.assertLess(end, 4)
        self.assertGreater(start, 3 * end)

    def test_a_script_that_cannot_be_played_says_why_and_leaves_no_file(self):
        save = Path(self.tmp.name) / "none.mp4"
        for shots, why in (({"shots": []}, "at least one shot"), ({"shots": [{"zoom": 2}]}, "no such key `zoom`"),
                           ({"shots": [{"path": [{"look": "Q99"}]}]}, "there is no part Q99"),
                           ({"shots": [{"apart": True}]}, "`apart` goes with")):
            said = self.play(shots, save)
            self.assertEqual(len(said), 1)
            self.assertIn(why, said[0])
        self.assertFalse(save.exists())

    @unittest.skipUnless(shutil.which("ffmpeg"), "ffmpeg writes the film here")
    def test_a_film_goes_once_around_and_a_stopped_one_leaves_no_file(self):
        file = Path(self.tmp.name) / "around.mp4"
        self.assertEqual(self.film(None, file), ["0 3", "1 3", "2 3", "3 3", "ok"])
        self.assertIn(b"ftyp", file.read_bytes()[:12])
        self.rest()  # the film's last picture, as the pane showed it
        self.assertLess(np.abs(self.rest() - self.start).mean(), 0.5)
        file.unlink()
        self.assertEqual(self.film("1 3", file)[-1], "stopped")
        self.assertEqual(list(file.parent.glob("*.mp4*")), [])


if __name__ == "__main__":
    unittest.main()
