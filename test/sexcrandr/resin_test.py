"""Where the light of a chip leaves the resin round it, by following it there: what cloudedGoes in native/sexcrandr_wgpu/shaders/lamps.wgsl
and the way through the resin in src/Heat.cpp (writeLamps) were taken from.

    <python with numpy> test/sexcrandr/resin_test.py
"""

import re
import unittest
from pathlib import Path

import numpy as np

ENGINE = Path(__file__).resolve().parents[2] / "native/sexcrandr_wgpu"
INDEX, ONWARD, PASSES = 1.5, 0.7, 0.8  # PASSES: what 4 mm of the resin leave
# Its radius and height, the chip's way to the tip as a share of the height, and from one scatter to the next: mm.
BODIES = {"5 mm": (2.5, 8.6, 0.58, 2.2), "5 mm, cloudier": (2.5, 8.6, 0.58, 1.0), "3 mm": (1.5, 5.3, 0.58, 2.2), "flat": (1.5, 1.6, 0.7, 2.2)}


def unit(v):
    return v / np.maximum(np.linalg.norm(v, axis=1), 1e-9)[:, None]


def scattered(rng, way):
    """Ways on from a grain (Henyey and Greenstein, 1941)."""
    n, g = len(way), ONWARD
    q = (1 - g * g) / (1 + g * (1 - 2 * rng.random(n)))
    c, turn = np.clip((1 + g * g - q * q) / (2 * g), -1, 1), 2 * np.pi * rng.random(n)
    u = unit(np.cross(way, np.where(np.abs(way[:, :1]) > 0.9, [[0, 1.0, 0]], [[1.0, 0, 0]])))
    v, r = np.cross(way, u), np.sqrt(1 - c * c)
    return u * (r * np.cos(turn))[:, None] + v * (r * np.sin(turn))[:, None] + way * c[:, None]


def skin(at, way, radius, ball):
    """How far it is to the skin of a cylinder under half a ball, and the skin's normal there."""
    a, b = (way[:, :2] ** 2).sum(1), (at[:, :2] * way[:, :2]).sum(1)
    side = (-b + np.sqrt(np.maximum(b * b - a * ((at[:, :2] ** 2).sum(1) - radius**2), 0))) / np.maximum(a, 1e-12)
    q = at - [0, 0, ball]
    b = (q * way).sum(1)
    dome = -b + np.sqrt(np.maximum(b * b - (q * q).sum(1) + radius**2, 0))
    floor = np.where(way[:, 2] < 0, -at[:, 2] / np.minimum(way[:, 2], -1e-12), np.inf)
    domed = at[:, 2] + side * way[:, 2] > ball
    far = np.where(domed, dome, side)
    low, far = floor < far, np.minimum(floor, far)
    there = at + way * far[:, None]
    return far, np.where(low[:, None], [[0, 0, -1.0]], unit(np.where(domed[:, None], there - [0, 0, ball], there * [1, 1, 0])))


def leaves(radius, height, share, apart, n=200_000):
    """Of what leaves the body: the cosine with its axis, how much is left of it, and whether it was scattered. The chip is as chipIntensity has it."""
    rng = np.random.default_rng(1)
    c = np.where(rng.random(n) < 0.8, np.sqrt(rng.random(n)), 1 - 2 * rng.random(n))
    turn, r = 2 * np.pi * rng.random(n), np.sqrt(1 - c * c)
    way = np.stack([r * np.cos(turn), r * np.sin(turn), c], 1)
    off, turn = 0.2 * radius * np.sqrt(rng.random(n)), 2 * np.pi * rng.random(n)
    at = np.stack([off * np.cos(turn), off * np.sin(turn), np.full(n, height * (1 - share))], 1)
    left, met, out = np.ones(n), np.zeros(n, bool), []
    while len(at) > 50:
        far, normal = skin(at, way, radius, height - radius)
        free = rng.exponential(apart, len(at))
        grain = free < far
        on = np.minimum(free, far)
        left, at = left * PASSES ** (on / 4), at + way * on[:, None]
        c = np.clip((way * normal).sum(1), 1e-4, 1)
        over = INDEX**2 * (1 - c * c)
        beyond = np.sqrt(np.maximum(1 - over, 0))
        back = np.where(over >= 1, 1, 0.5 * (((INDEX * c - beyond) / (INDEX * c + beyond)) ** 2 + ((c - INDEX * beyond) / (c + INDEX * beyond)) ** 2))
        gone = ~grain & (rng.random(len(at)) > back)
        out.append(((INDEX * way + (beyond - INDEX * c)[:, None] * normal)[gone, 2], left[gone], met[gone]))
        way = np.where(grain[:, None], scattered(rng, way), way - 2 * c[:, None] * normal)
        at, met = at - normal * 1e-6 * ~grain[:, None], met | grain
        stay = ~gone & (left > 1e-3)
        at, way, left, met = at[stay], way[stay], left[stay], met[stay]
    return [np.concatenate(v) for v in zip(*out, strict=True)]


class Resin(unittest.TestCase):
    def test_the_engine_has_what_leaves_it(self):
        lamps, heat = (ENGINE / "shaders/lamps.wgsl").read_text(), (ENGINE / "src/Heat.cpp").read_text()
        said = re.search(r"fn cloudedGoes\(c : f32\) -> f32 \{ return (.*); \}", lamps).group(1)
        longer = float(re.search(r"std::pow\(l\.resin\[0\], -([\d.]+)f \* deep", heat).group(1))
        middle = np.arange(-0.9, 1, 0.2)
        goes = eval(said, {"c": middle})  # noqa: S307 - a sum in the shader
        self.assertAlmostEqual(goes.mean(), 1, delta=0.02)
        every = []
        for name, (radius, height, share, apart) in BODIES.items():
            with self.subTest(name):
                c, left, met = leaves(radius, height, share, apart)
                shape = np.histogram(c[met], 10, (-1, 1), weights=left[met])[0]
                every.append(shape / shape.mean())
                self.assertLess(np.abs(every[-1] - goes)[:-1].max(), 0.35)  # but along the axis, where the beam is
                self.assertAlmostEqual(left.sum() / 200_000, PASSES ** (longer * share * height / 4), delta=0.05)
        self.assertLess(np.abs(np.mean(every, 0) - goes)[:-1].max(), 0.15)


if __name__ == "__main__":
    unittest.main()
