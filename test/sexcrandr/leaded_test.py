"""Leaded parts without a model are drawn as what they are (deploy/sexcrandr through_hole.py).

    <python with numpy, pillow, pymupdf> -I test/sexcrandr/leaded_test.py
"""

import sys
import unittest
from pathlib import Path

sys.dont_write_bytecode = True
sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "deploy/sexcrandr"))

import numpy as np  # noqa: E402

from kicad_mcp.sexcrandr import fallback_models as fallback  # noqa: E402
from kicad_mcp.sexcrandr import materials, through_hole  # noqa: E402


def footprint(name, ref, value, holes, fab):
    (x0, z0), (x1, z1) = fab
    pads = [["pad", str(i + 1), "thru_hole", "circle", ["at", x, z], ["size", 1.6, 1.6], ["drill", 0.8],
             ["layers", "*.Cu", "*.Mask"]] for i, (x, z) in enumerate(holes)]  # fmt: skip
    return ["footprint", "Lib:" + name, ["layer", "F.Cu"], ["at", 50, 50], ["property", "Reference", ref],
            ["property", "Value", value], ["fp_rect", ["start", x0, z0], ["end", x1, z1], ["layer", "F.Fab"]], *pads]  # fmt: skip


def row(n, pitch=2.54, other=None):
    line = [(0, i * pitch) for i in range(n)]
    return line + [(other, z) for _, z in reversed(line)] if other else [(z, 0) for _, z in line]


PARTS = {
    "R_Axial_DIN0207_L6.3mm_D2.5mm_P10.16mm_Horizontal": ("R1", "220", [(0, 0), (10.16, 0)], ((0, -1.25), (10.16, 1.25))),
    "R_Axial_DIN0207_L6.3mm_D2.5mm_P2.54mm_Vertical": ("R1", "4K7", [(0, 0), (2.54, 0)], ((-1.25, -1.25), (1.25, 1.25))),
    "CP_Axial_L18.0mm_D6.5mm_P25.00mm_Horizontal": ("C1", "100uF", [(0, 0), (25, 0)], ((0, -3.25), (25, 3.25))),
    "CP_Radial_D10.0mm_P5.00mm": ("C1", "1mF", [(0, 0), (5, 0)], ((-2.5, -5), (7.5, 5))),
    "C_Disc_D5.1mm_W3.2mm_P5.00mm": ("C1", "100n", [(0, 0), (5, 0)], ((-0.05, -1.6), (5.05, 1.6))),
    "C_Rect_L7.2mm_W3.5mm_P5.00mm": ("C1", "100n", [(0, 0), (5, 0)], ((-1.1, -1.75), (6.1, 1.75))),
    "D_DO-35_SOD27_P7.62mm_Horizontal": ("D1", "1N4148", [(0, 0), (7.62, 0)], ((0, -1), (7.62, 1))),
    "LED_D5.0mm": ("D1", "GREEN-LED", [(0, 0), (2.54, 0)], ((-1.23, -2.9), (4.17, 2.9))),
    "DIP-14_W7.62mm": ("U1", "74HC125", row(7, other=7.62), ((0.64, -1.27), (6.98, 16.51))),
    "DIP-14_W7.62mm_Socket": ("U1", "74HC125", row(7, other=7.62), ((-1.27, -1.33), (8.89, 16.57))),
    "PinSocket_1x08_P2.54mm_Vertical": ("J1", "A", row(8), ((-1.27, -1.27), (19.05, 1.27))),
    "TO-92": ("Q1", "BC307", [(0, 0), (1.27, -1.27), (2.54, 0)], ((-1.21, -2.48), (3.75, 1.75))),
    "TO-220-3_Horizontal_TabDown": ("U1", "7805", row(3), ((-2.46, -19.46), (7.54, 0))),
    "TO-220-3_Vertical": ("U1", "7805", row(3), ((-2.46, -3.15), (7.54, 1.25))),
    "TO-247-3_Vertical": ("Q1", "IRFP460", row(3, 5.45), ((-2.5, -2.33), (13.4, 2.7))),
    "L_Radial_D7.8mm_P5.00mm_Fastron_07HCP": ("L1", "22uH", [(0, 0), (5, 0)], ((-1.4, -3.9), (6.4, 3.9))),
    "Crystal_HC49-U_Vertical": ("Y1", "16MHz", [(0, 0), (4.88, 0)], ((-3, -2.3), (7.9, 2.3))),
    "TerminalBlock_Altech_AK300-2_P5.00mm": ("J1", "A", [(0, 0), (5, 0)], ((-2.5, -6), (7.5, 6.5))),
    "DSUB-9_Socket_Horizontal_Housed_MountingHolesOffset9.12mm":
        ("J1", "A", [(i * 2.77, 0) for i in range(5)] + [(1.4 + i * 2.77, 2.84) for i in range(4)], ((-9.9, -1), (21, 11.6))),
}  # fmt: skip


def drawn(name):
    ref, value, holes, fab = PARTS[name]
    fp = footprint(name, ref, value, holes, fab)
    (part,) = fallback.populated_parts(["kicad_pcb", fp])
    model = fallback._Model()
    done = through_hole.model(model, name.lower(), value, fallback._outline(fp, True)[0], part.pads, fp, True, 1.6)
    return done, model


class LeadedTest(unittest.TestCase):
    def test_each_package_is_drawn_over_its_outline_and_faces_out(self):
        for name, (_, _, holes, fab) in PARTS.items():
            with self.subTest(name):
                done, model = drawn(name)
                self.assertTrue(done)
                chunks = [c for group in model.groups.values() for c in group]
                points = np.concatenate([p for p, _, _ in chunks])
                self.assertTrue(np.isfinite(points).all())
                lo, hi = points.min(0), points.max(0)
                self.assertLess(lo[1], -1.6, "the leads go through the board")
                self.assertGreater(hi[1], 1.5)
                reach = [min(fab[0][i], *(h[i] for h in holes)) - 7 for i in (0, 1)]
                self.assertGreater(lo[0], reach[0])
                self.assertGreater(lo[2], reach[1])
                for pos, normal, index in chunks:
                    a, b, c = pos[index.reshape(-1, 3)].transpose(1, 0, 2)
                    out = (np.cross(b - a, c - a) * normal[index.reshape(-1, 3)].sum(1)).sum(1)
                    self.assertGreater((out > 0).mean(), 0.99)

    def test_a_resistor_wears_the_bands_of_its_value(self):
        code = through_hole.CODE
        self.assertEqual(through_hole.resistor_bands("220")[0], [code[2], code[2], code[1], through_hole.GOLD])
        self.assertEqual(through_hole.resistor_bands("4K7")[0], [code[4], code[7], code[2], through_hole.GOLD])
        self.assertEqual(through_hole.resistor_bands("10K 1%"), ([code[1], code[0], code[0], code[2], code[1]], True))
        self.assertEqual(through_hole.resistor_bands("0R47")[0][2], through_hole.SILVER)
        self.assertEqual(through_hole.resistor_bands("0")[0], [code[0]])
        self.assertEqual(through_hole.resistor_bands("DNP")[0], [])

    def test_a_lamp_takes_the_colour_its_value_says(self):
        _, model = drawn("LED_D5.0mm")
        self.assertIn("lens#0fae3a", model.groups)
        self.assertIsNone(through_hole.led_colour("LED"))

    def test_an_older_board_keeps_the_value_in_a_text(self):
        fp = ["footprint", "R", ["fp_text", "reference", "R1"], ["fp_text", "value", "10K"]]
        self.assertEqual((fallback.reference(fp), fallback.value(fp)), ("R1", "10K"))

    def test_every_finish_is_in_the_library(self):
        for name in PARTS:
            for finish in drawn(name)[1].groups:
                self.assertIn(finish.partition("#")[0], materials.LIBRARY)

    def test_only_kicads_own_models_of_value_parts_are_redrawn(self):
        says = through_hole.SAYS_VALUE.match
        self.assertTrue(says("${KICAD10_3DMODEL_DIR}/Resistor_THT.3dshapes/R_Axial_DIN0207_L6.3mm.step"))
        self.assertTrue(says("${KICAD9_3DMODEL_DIR}/LED_THT.3dshapes/LED_D5.0mm.step"))
        self.assertFalse(says("${KIPRJMOD}/parts/R_Axial_DIN0207.step"))
        self.assertFalse(says("${KICAD10_3DMODEL_DIR}/Resistor_SMD.3dshapes/R_0603_1608Metric.step"))

    def test_a_mounting_hole_is_still_not_a_part(self):
        for name in ("MountingHole_3.2mm_M3", "MountingHole_3.2mm_M3_Pad"):
            fp = footprint(name, "X1", "", [(0, 0), (3, 0)], ((-1, -1), (4, 1)))
            self.assertEqual(list(fallback.populated_parts(["kicad_pcb", fp])), [])


if __name__ == "__main__":
    unittest.main()
