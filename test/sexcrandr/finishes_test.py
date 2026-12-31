"""A part keeps the colours of its own model (deploy/sexcrandr glb.py, materials.py).

    <python with numpy, pillow, pymupdf> -I test/sexcrandr/finishes_test.py
"""

import sys
import tempfile
import unittest
from pathlib import Path

sys.dont_write_bytecode = True
sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "deploy/sexcrandr"))

import numpy as np  # noqa: E402

from kicad_mcp.sexcrandr import glb, materials  # noqa: E402

RED, PIN = (0.448, 0.010, 0.004), (0.645, 0.638, 0.572)
BLUE = (0.017, 0.134, 0.487)
RESISTOR = (0.753, 0.464, 0.207)  # KiCad's RES-THT-01, linear


def box(x, y, z, size):
    corners = np.array([[i, j, k] for i in (0, 1) for j in (0, 1) for k in (0, 1)], np.float32)
    quads = [(0, 1, 3, 2), (4, 6, 7, 5), (0, 4, 5, 1), (2, 3, 7, 6), (0, 2, 6, 4), (1, 5, 7, 3)]
    faces = [t for a, b, c, d in quads for t in ((a, b, c), (a, c, d))]
    return (corners * size + [x, y, z]).astype(np.float32) * 0.001, np.array(faces, np.uint32).ravel()


def upgraded(ref, footprint, colours):
    """The finished colours of one part whose model has a box for each of `colours`, in that order."""
    bb = glb._BinBuilder()
    prims, mats = [], []
    for i, rgb in enumerate(colours):
        pos, idx = box(0, 4 - 3 * i, 0, [5, 5, 5] if i == 0 else [0.5, 3, 0.5])
        prims.append({"mode": 4, "material": i, "indices": bb.add(idx, 5125, "SCALAR", 34963),
                      "attributes": {"POSITION": bb.add(pos, 5126, "VEC3", 34962, True)}})
        mats.append({"name": f"wrl_{i}", "pbrMetallicRoughness": {"baseColorFactor": [*rgb, 1]}})
    doc = {"asset": {"version": "2.0"}, "scene": 0, "scenes": [{"nodes": [0]}],
           "nodes": [{"name": ref, "mesh": 0}], "meshes": [{"name": "model", "primitives": prims}],
           "materials": mats, "accessors": bb.accessors, "bufferViews": bb.buffer_views,
           "buffers": [{"byteLength": len(bb.buf)}]}
    with tempfile.TemporaryDirectory() as tmp:
        src, out = Path(tmp) / "in.glb", Path(tmp) / "out.glb"
        glb.write_glb(src, doc, bytes(bb.buf))
        part = {"ref": ref, "footprint": footprint, "mount": "tht", "pos_mm": [0, 0], "rot_deg": 0}
        glb.upgrade_components_glb(src, out, components=[part], assembly_realism=False)
        made, _ = glb.read_glb(out)
    return [m["pbrMetallicRoughness"]["baseColorFactor"][:3] for m in made["materials"]]


class FinishesTest(unittest.TestCase):
    def has(self, colours, rgb):
        self.assertTrue(any(np.allclose(c, rgb, atol=0.02) for c in colours), f"{rgb} not in {colours}")

    def test_a_tinted_body_keeps_its_colour_when_its_pins_come_after(self):
        self.has(upgraded("D1", "LED_THT:LED_D5.0mm", [RED, PIN]), RED)
        self.has(upgraded("C1", "Capacitor_THT:CP_Axial_L18.0mm_D6.5mm", [BLUE, PIN]), BLUE)

    def test_an_axial_resistor_is_not_black(self):
        self.has(upgraded("R1", "Resistor_THT:R_Axial_DIN0207", [RESISTOR, PIN]), RESISTOR)

    def test_a_chip_resistor_still_has_its_black_overcoat(self):
        colours = upgraded("R1", "Resistor_SMD:R_0603", [(0.01, 0.01, 0.01), PIN])
        self.assertLess(min(max(c) for c in colours), 0.02)

    def test_what_is_metal_is_not_taken_for_plastic(self):
        def finish(ref, footprint, colour, **where):
            return materials.classify(materials.package(ref, footprint, "", "smd"), colour, **where)

        # a tactile switch's stamped cover, a connector's bronze contacts, a potentiometer's legs
        self.assertEqual(finish("SW1", "Button_Switch_SMD:SW_Push", (0.221, 0.221, 0.221)), "steel")
        self.assertEqual(finish("J1", "Connector_JST:JST_SH", (0.429, 0.328, 0.242)), "bright_tin")
        self.assertEqual(finish("RV1", "Potentiometer_THT:P", (0.604, 0.507, 0.263), low_mm=-3), "bright_tin")
        # and bodies stay bodies
        self.assertEqual(finish("SW1", "Button_Switch_SMD:SW_Push", (0.02, 0.02, 0.02)), "pbt_black")
        self.assertEqual(finish("J1", "Connector_JST:JST_SH", (0.871, 0.791, 0.604)), "pbt_beige")
        self.assertEqual(finish("RV1", "Potentiometer_THT:P", (0.604, 0.507, 0.263)), "pbt_beige")


if __name__ == "__main__":
    unittest.main()
