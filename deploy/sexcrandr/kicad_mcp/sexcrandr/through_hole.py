"""Shapes for leaded parts whose model file is missing.

fallback_models draws every package from its pads and outline. That works for chips
on lands, but an axial resistor, a radial capacitor or a TO-220 came out as a slab.
KiCad's footprint names carry the package and its size (R_Axial_DIN0207_L6.3mm_D2.5mm),
and the Fab outline carries the body, so the plan view is the footprint's own.

Heights are not in a footprint. They are the ones of KiCad's packages3D models of the
same package, in the notes beside each number. Colours nothing states are the usual ones.
Millimetres, footprint-local: x and z on the board, y up from the mounting face.
"""

from __future__ import annotations

import math
import re

import numpy as np

from .. import board, sexpr
from . import markings

TAU = math.tau
SEAT = 0.05  # clearance under a body that lies on the board

# ---------------------------------------------------------------- solids


def _solid(pos, normal, tris):
    """Drop collapsed triangles and wind the rest to agree with the normals."""
    pos, normal = np.asarray(pos, float), np.asarray(normal, float)
    tris = np.asarray(tris, np.int64).reshape(-1, 3)
    a, b, c = pos[tris].transpose(1, 0, 2)
    face = np.cross(b - a, c - a)
    keep = np.linalg.norm(face, axis=1) > 1e-9
    tris, face = tris[keep], face[keep]
    flip = (face * normal[tris].sum(axis=1)).sum(axis=1) < 0
    tris[flip] = tris[flip][:, ::-1]
    normal /= np.maximum(np.linalg.norm(normal, axis=1, keepdims=True), 1e-12)
    return pos, normal, tris.ravel()


def _grid(rows, columns, wrap):
    i, j = np.mgrid[: rows - 1, : columns if wrap else columns - 1]
    k = (j + 1) % columns
    a, b, c, d = (i * columns + j, i * columns + k, (i + 1) * columns + k, (i + 1) * columns + j)
    return np.stack((a, b, c, a, c, d), axis=-1).reshape(-1, 3)


def lathe(profile, count=32, start=0.0, sweep=TAU):
    """Turn (radius, height) pairs, bottom to top, about Y. Corners over 35 degrees stay sharp."""
    p = np.array(profile, float)
    d = np.diff(p, axis=0)
    p = p[np.concatenate(([True], np.hypot(*d.T) > 1e-6))]
    d = np.diff(p, axis=0)
    seg = np.column_stack((d[:, 1], -d[:, 0])) / np.hypot(*d.T)[:, None]
    points, normals, rows = [], [], []
    run = []
    for i in range(len(seg)):
        smooth = i > 0 and seg[i] @ seg[i - 1] > 0.82
        if not smooth:
            if run:
                rows.append(run)
            run = [len(points)]
            points.append(p[i])
            normals.append(seg[i])
        else:
            normals[-1] = seg[i] + seg[i - 1]
        run.append(len(points))
        points.append(p[i + 1])
        normals.append(seg[i])
    rows.append(run)
    full = sweep >= TAU - 1e-6
    theta = start + np.linspace(0, sweep, count, endpoint=not full)
    c, s = np.cos(theta), np.sin(theta)
    points, normals = np.array(points), np.array(normals)
    pos = np.stack((np.outer(points[:, 0], c), np.repeat(points[:, 1:], count, 1), np.outer(points[:, 0], s)), -1)
    nrm = np.stack((np.outer(normals[:, 0], c), np.repeat(normals[:, 1:], count, 1), np.outer(normals[:, 0], s)), -1)
    tris = [_grid(len(r), count, full) + r[0] * count for r in rows]
    return _solid(pos.reshape(-1, 3), nrm.reshape(-1, 3), np.concatenate(tris))


def prism(outline, levels):
    """Stack one outline (star-shaped about its middle) at (height, inset) levels, with both lids."""
    o = np.array(outline, float)
    middle = (o.max(0) + o.min(0)) / 2
    half = np.maximum((o.max(0) - o.min(0)) / 2, 1e-6)
    rings = [
        np.column_stack((middle[0] + (o[:, 0] - middle[0]) * (1 - inset / half[0]), np.full(len(o), y),
                         middle[1] + (o[:, 1] - middle[1]) * (1 - inset / half[1])))
        for y, inset in levels
    ]  # fmt: skip
    n = len(o)
    area = np.sum(o[:, 0] * np.roll(o[:, 1], -1) - np.roll(o[:, 0], -1) * o[:, 1])
    pos, nrm, tris = [], [], []
    for lo, hi in zip(rings, rings[1:]):
        nxt, up = np.roll(lo, -1, 0) - lo, hi - lo
        face = np.cross(up, nxt) * (1 if area < 0 else -1)
        face /= np.maximum(np.linalg.norm(face, axis=1, keepdims=True), 1e-12)
        before, after = np.roll(face, 1, 0), np.roll(face, -1, 0)
        near = np.where(((face * before).sum(1) > 0.82)[:, None], face + before, face)
        far = np.where(((face * after).sum(1) > 0.82)[:, None], face + after, face)
        base = sum(map(len, pos))
        pos += [lo, np.roll(lo, -1, 0), np.roll(hi, -1, 0), hi]
        nrm += [near, far, far, near]
        i = np.arange(n) + base
        tris += [np.stack((i, i + n, i + 2 * n), 1), np.stack((i, i + 2 * n, i + 3 * n), 1)]
    for ring, side in ((rings[0], -1), (rings[-1], 1)):
        base = sum(map(len, pos))
        hub = [[middle[0], ring[0, 1], middle[1]]]
        pos += [ring, np.array(hub)]
        nrm.append(np.tile([0, side, 0], (n + 1, 1)))
        i = np.arange(n)
        tris.append(np.stack((i + base, (i + 1) % n + base, np.full(n, n + base)), 1))
    return _solid(np.concatenate(pos), np.concatenate(nrm), np.concatenate(tris))


def holed_plate(x0, x1, z0, z1, hole, lo, hi):
    """A rectangle with a round hole (x, z, radius) through it."""
    hx, hz, r = hole
    corners = [math.atan2(z - hz, x - hx) for x in (x0, x1) for z in (z0, z1)]
    theta = np.sort(np.concatenate((np.linspace(-math.pi, math.pi, 36, endpoint=False), corners)))
    c, s = np.cos(theta), np.sin(theta)
    with np.errstate(divide="ignore"):
        reach = np.minimum(np.where(c > 0, (x1 - hx) / c, (x0 - hx) / np.where(c == 0, -1e-12, c)),
                           np.where(s > 0, (z1 - hz) / s, (z0 - hz) / np.where(s == 0, -1e-12, s)))  # fmt: skip
    inner = np.column_stack((hx + r * c, hz + r * s))
    outer = np.column_stack((hx + reach * c, hz + reach * s))
    n = len(theta)
    pos, nrm, tris = [], [], []

    def strip(a, ya, b, yb, normal):
        base = sum(map(len, pos))
        pos.extend((np.insert(a, 1, ya, axis=1), np.insert(b, 1, yb, axis=1)))
        nrm.extend((normal, normal))
        tris.append(_grid(2, n, True) + base)

    strip(inner, hi, outer, hi, np.tile([0.0, 1, 0], (n, 1)))
    strip(inner, lo, outer, lo, np.tile([0.0, -1, 0], (n, 1)))
    strip(inner, lo, inner, hi, np.column_stack((-c, np.zeros(n), -s)))
    p, m, i = _solid(np.concatenate(pos), np.concatenate(nrm), np.concatenate(tris))
    q, k, j = prism([(x0, z0), (x1, z0), (x1, z1), (x0, z1)], [(lo, 0), (hi, 0)])
    walls = j.reshape(-1, 3)
    walls = walls[abs(k[walls].sum(1)[:, 1]) < 1.5].ravel()  # its lids would close the hole
    return np.concatenate((p, q)), np.concatenate((m, k)), np.concatenate((i, walls + len(p)))


def bent(points, radius):
    """Round the corners of a wire's path."""
    p = [np.array(q, float) for q in points]
    out = [p[0]]
    for a, b, c in zip(p, p[1:], p[2:]):
        u, v = a - b, c - b
        lu, lv = np.linalg.norm(u), np.linalg.norm(v)
        cut = min(radius, lu * 0.45, lv * 0.45)
        s, e = b + u / lu * cut, b + v / lv * cut
        out += [(1 - t) ** 2 * s + 2 * t * (1 - t) * b + t**2 * e for t in np.linspace(0, 1, 6)]
    return np.array([*out, p[-1]])


def wire(points, radius, bend=0.6, count=10):
    path = bent(points, bend)
    d = np.gradient(path, axis=0)
    d /= np.linalg.norm(d, axis=1, keepdims=True)
    side = np.cross(d[0], [0, 0, 1] if abs(d[0][2]) < 0.9 else [1, 0, 0])
    theta = np.arange(count) * TAU / count
    pos, nrm = [], []
    for q, t in zip(path, d):
        side = side - t * (side @ t)
        side /= np.linalg.norm(side)
        n = np.outer(np.cos(theta), side) + np.outer(np.sin(theta), np.cross(t, side))
        pos.append(q + radius * n)
        nrm.append(n)
    rows = len(path)
    tris = [_grid(rows, count, True)]
    for end, q, t in ((0, path[0], -d[0]), (rows - 1, path[-1], d[-1])):  # the cut ends
        base = sum(map(len, pos))
        pos.append(np.vstack((pos[end], q)))
        nrm.append(np.tile(t, (count + 1, 1)))
        i = np.arange(count)
        tris.append(np.stack((i + base, (i + 1) % count + base, np.full(count, count + base)), 1))
    return _solid(np.concatenate(pos), np.concatenate(nrm), np.concatenate(tris))


def strap(points, widths, thickness):
    """A flat lead: a path in the (x, y) plane and its width along z at each point."""
    p = np.array(points, float)
    d = np.gradient(p, axis=0)
    d /= np.linalg.norm(d, axis=1, keepdims=True)
    n = np.column_stack((-d[:, 1], d[:, 0])) * thickness / 2
    w = np.array(widths, float) / 2
    a, b = p + n, p - n
    ring = np.stack([np.column_stack((e, s * w)) for e, s in ((a, -1), (a, 1), (b, 1), (b, -1))], 1)
    pos, nrm, tris = [], [], []
    flat = np.column_stack((n, np.zeros(len(p))))
    for k, normal in enumerate((flat, np.tile([0.0, 0, 1], (len(p), 1)), -flat, np.tile([0.0, 0, -1], (len(p), 1)))):
        base = sum(map(len, pos))
        pos.append(np.stack((ring[:, k], ring[:, (k + 1) % 4]), 1).reshape(-1, 3))
        nrm.append(np.repeat(normal, 2, 0))
        tris.append(_grid(len(p), 2, False) + base)
    for end, sign in ((0, -1), (-1, 1)):
        base = sum(map(len, pos))
        pos.append(ring[end])
        nrm.append(np.tile([*(d[end] * sign), 0], (4, 1)))
        tris.append(np.array([[0, 1, 2], [0, 2, 3]]) + base)
    return _solid(np.concatenate(pos), np.concatenate(nrm), np.concatenate(tris))


def turned(shape, matrix, offset=(0, 0, 0)):
    """Carry x, y and z to the three given axes, then move."""
    p, n, idx = shape
    m = np.array(matrix, float).T
    if np.linalg.det(m) < 0:  # a mirror image: keep the triangles facing out
        idx = np.asarray(idx).reshape(-1, 3)[:, ::-1].ravel()
    return p @ m.T + offset, n @ m.T, idx


ALONG_X = [(0, -1, 0), (1, 0, 0), (0, 0, 1)]  # y goes to x
ALONG_Z = [(1, 0, 0), (0, 0, 1), (0, -1, 0)]  # y goes to z


def _soft_corners(outline, cut):
    """Round a convex outline's corners, `cut` back along each side."""
    p = np.array(outline, float)
    ring = []
    for a, b, c in zip(np.roll(p, 1, 0), p, np.roll(p, -1, 0)):
        s, e = (b + (q - b) * cut / np.linalg.norm(q - b) for q in (a, c))
        ring += [(1 - t) ** 2 * s + 2 * t * (1 - t) * b + t * t * e for t in np.linspace(0, 1, 6)]
    return np.array(ring)


def _rounded(radius, lo, hi, edge):
    """A cylinder's profile with both rims rounded."""
    t = np.linspace(0, math.pi / 2, 5)
    foot = [(radius - edge + edge * math.sin(a), lo + edge - edge * math.cos(a)) for a in t]
    head = [(radius - edge + edge * math.cos(a), hi - edge + edge * math.sin(a)) for a in t]
    return [(0, lo), *foot, *head, (0, hi)]


# ---------------------------------------------------------------- what a footprint says


def _number(pattern, name):
    m = re.search(pattern, name)
    return float(m[1]) if m else None


def _fab_points(fp, top):
    layer = ("F." if top else "B.") + "Fab"
    points = []
    for g in fp[2:]:
        if not isinstance(g, list) or not g or not str(g[0]).startswith("fp_") or sexpr.scalar(g, "layer") != layer:
            continue
        if g[0] in ("fp_line", "fp_rect"):
            (x0, z0), (x1, z1) = board.xy(g, "start"), board.xy(g, "end")
            points += [(x0, z0), (x1, z1)] + ([(x0, z1), (x1, z0)] if g[0] == "fp_rect" else [])
        elif g[0] == "fp_poly":
            points += [tuple(map(float, p[1:3])) for p in sexpr.find(sexpr.first(g, "pts") or [], "xy")]
    return points


def _paint(finish, colour):
    return f"{finish}#{colour}"


# IEC 60062 colour code, as sRGB paints.
CODE = ("1b1a19", "5e3218", "b0201c", "d8661a", "e2bd22", "2c7a3a", "2450a0", "6b4698", "85878a", "e9e7e0")
GOLD, SILVER = "ad8a3c", "a8aaad"


def resistor_bands(value):
    """The bands of a resistor of this value, and whether it is a 1 % one."""
    text = value.strip().removeprefix("R_").replace(",", ".")
    fine = bool(re.search(r"(?<![\d.])(?:0?\.\d+|1|2) ?%", text))
    ohms = markings._value(
        re.split(r"[/_ ;(]", text, maxsplit=1)[0],
        {"": 0, "R": 0, "r": 0, "m": -3, "k": 3, "K": 3, "M": 6, "G": 9},
        r"(?:ohms?|[\u03a9\u2126])",
    )
    if ohms is None:
        return [], fine
    if ohms == 0:
        return [CODE[0]], False
    for digits in (3,) if fine else (2, 3):
        power = ohms.adjusted() - digits + 1
        mantissa = ohms.scaleb(-power)
        if mantissa == int(mantissa) and -2 <= power <= 9:
            scale = {-1: GOLD, -2: SILVER}.get(power) or CODE[power]
            return [*(CODE[int(c)] for c in str(int(mantissa))), scale, CODE[1] if digits == 3 else GOLD], digits == 3
    return [], fine


LED_COLOURS = (
    (r"red|rojo|rouge|rot", "e01708"),
    (r"green|verde|vert|gr[uü]n", "0fae3a"),
    (r"blue|azul|bleu|blau", "1c4fe8"),
    (r"yellow|amarillo|jaune|gelb", "f2b705"),
    (r"orange|naranja|amber", "f0690a"),
    (r"white|blanco|clear|infra|(?:^|[-_ ])ir(?:$|[-_ ])", "eef1f3"),
)


def led_colour(*texts):
    for text in texts:
        for pattern, colour in LED_COLOURS:
            if re.search(pattern, text.lower()):
                return colour
    return None


# ---------------------------------------------------------------- packages


def _axial(m, name, value, pads, points, thickness):
    p, q = np.array([pads[0].x, pads[0].z]), np.array([pads[1].x, pads[1].z])
    pitch = float(np.linalg.norm(q - p))
    if pitch < 1:
        return False
    d = (q - p) / pitch
    angle = math.atan2(d[1], d[0])
    diameter, length = _number(r"_d(\d+(?:\.\d+)?)mm", name), _number(r"_l(\d+(?:\.\d+)?)mm", name)
    upright = "vertical" in name
    if points and not upright and not (diameter and length):
        uv = (np.array(points) - p) @ np.array([[d[0], -d[1]], [d[1], d[0]]])
        diameter = 2 * abs(uv[:, 1]).max()
        body = uv[abs(uv[:, 1]) > diameter * 0.4]
        length = float(np.ptp(body[:, 0])) if len(body) else None
        if length and length > pitch - 0.4:  # the outline took in the leads
            length = None
    # JEDEC outlines for the verticals, whose footprint only draws the diameter: length, diameter.
    for case, size in {"do_35": (3.9, 1.9), "do_34": (3.0, 1.6), "do_41": (5.2, 2.7), "do_15": (7.6, 3.6),
                       "do_201": (9.5, 5.3), "a_405": (5.2, 2.7), "t_1_": (3.2, 2.7), "p600": (9.1, 9.1)}.items():  # fmt: skip
        if case in name.replace("-", "_") and not (diameter and length):
            length, diameter = size
    if not diameter or not length or (not upright and length > pitch - 0.4):
        return False
    r = diameter / 2
    lead = min(0.8 if diameter > 4 else 0.6, (min(pads[0].drill, pads[1].drill) or 1) * 0.85) / 2
    tail = -thickness - 1.2

    if upright:
        base = 1.0
        to_body = np.eye(3)
        offset = [0, base, 0]
        over = base + length + max(1.0, lead * 4)
        m.add("bright_tin", wire([(0, tail, 0), (0, base + 0.2, 0)], lead), p[0], p[1], 0)
        m.add("bright_tin", wire([(0, base + length - 0.2, 0), (0, over, 0), (pitch, over, 0), (pitch, tail, 0)], lead, 0.9),
              p[0], p[1], 0, angle)  # fmt: skip
    else:
        height = r + SEAT
        to_body = ALONG_X
        offset = [(pitch - length) / 2, height, 0]
        for a, b in ((0, offset[0] + 0.2), (pitch, offset[0] + length - 0.2)):
            m.add("bright_tin", wire([(a, tail, 0), (a, height, 0), (b, height, 0)], lead, 0.8), p[0], p[1], 0, angle)

    def put(finish, shape):
        m.add(finish, turned(shape, to_body, offset), p[0], p[1], 0, angle)

    def band(finish, a, b, profile, gap=0.018):
        u, w = [y for _, y in profile], [x for x, _ in profile]
        rows = [(float(np.interp(y, u, w)) + gap, y) for y in np.linspace(a, b, 5)]
        put(finish, lathe([(rows[0][0] - gap, a), *rows, (rows[-1][0] - gap, b)]))

    prefix = name[:3]
    if prefix == "cp_" or "elec" in name:
        # Aluminium can in a printed sleeve, a crimp near the positive end, bare metal at both.
        crimp = length * 0.12
        t = min(0.35, r * 0.15)
        put("aluminium", lathe([(0, 0), (r - t, 0), (r - 0.06, t), (r - 0.06, length - t), (r - t, length), (0, length)]))
        put(_paint("sleeve", "1b3f94"),
            lathe([(r - t, 0.12), (r, 0.12 + t), (r, crimp - 0.5), (r - t, crimp), (r, crimp + 0.5), (r, length - 0.12 - t),
                   (r - t, length - 0.12)], 40))  # fmt: skip
        for side in (0, math.pi):  # the negative stripe, on both faces
            put(_paint("ink", "cfd6e4"), lathe([(r + 0.012, length * 0.3), (r + 0.012, length - 0.5)], 6, side - 0.22 - math.pi / 2, 0.44))
        return True
    if prefix[:2] == "c_":
        put(_paint("lacquer", "c9a227"), lathe(_rounded(r, 0, length, min(0.5, r * 0.3)), 40))
        return True
    if prefix[:2] == "d_" or "diode" in name:
        if re.search(r"do[-_]?3[45]|sod[-_]?(?:27|68)", name):
            # A glass bead over two dumet studs with the die between them; the band is the cathode's (pad 1).
            stud = r * 0.62
            shell = _rounded(r, 0, length, r * 0.55)
            put(_paint("glass", "f0a860"), lathe(shell))
            put("copper", lathe([(0, length * 0.1), (stud, length * 0.1), (stud, length * 0.47), (0, length * 0.47)], 20))
            put("copper", lathe([(0, length * 0.53), (stud, length * 0.53), (stud, length * 0.9), (0, length * 0.9)], 20))
            put("steel", lathe([(0, length * 0.47), (stud * 0.6, length * 0.47), (stud * 0.6, length * 0.53), (0, length * 0.53)], 12))
            band("ink", length * 0.16, length * 0.31, [(x, y) for x, y in shell[1:-1]])
        else:
            shell = [(0, 0), (r * 0.9, 0), (r, r * 0.1), (r, length - r * 0.1), (r * 0.9, length), (0, length)]
            put("black_resin", lathe(shell, 36))
            band(_paint("ink", "b9bcc0"), length * 0.1, length * 0.26, shell[1:-1])
        return True
    # Resistors and moulded chokes: dipped, thicker over the two end caps.
    bands, fine = resistor_bands(value) if prefix[:2] != "l_" else ([], False)
    cap = min(length * 0.2, r * 1.1)
    neck = r * 0.86
    t = np.linspace(0, math.pi / 2, 5)
    end = [(r * (0.35 + 0.65 * math.sin(a)), cap * 0.5 * (1 - math.cos(a))) for a in t]
    half = [(0, 0), *end, (r, cap * 0.85), (neck + (r - neck) * 0.4, cap * 1.15), (neck, cap * 1.45)]
    shell = half + [(x, length - y) for x, y in reversed(half)]
    coat = "2f7f4a" if prefix[:2] == "l_" else "5b86a8" if fine else "c9a878"
    put(_paint("lacquer", coat), lathe(shell, 36))
    profile = shell[1:-1]
    if len(bands) == 1:
        band(_paint("lacquer", bands[0]), length * 0.46, length * 0.54, profile)
    elif bands:
        width = length * 0.075
        places = [cap * 0.75, *np.linspace(length * 0.33, length * 0.62, len(bands) - 2), length - cap * 0.75]
        for colour, at in zip(bands, places):
            band(_paint("lacquer", colour), at - width / 2, at + width / 2, profile)
    return True


def _legs(m, pads, top, thickness, size=None):
    for p in pads:
        if p.drill:
            r = min(size or 0.3, p.drill * 0.42)
            m.add("bright_tin", wire([(0, -thickness - 1.2, 0), (0, top, 0)], r), p.x, p.z, 0)


def _radial_can(m, name, body, pads, thickness):
    x, z, w, d = body
    r = (_number(r"_d(\d+(?:\.\d+)?)mm", name) or min(w, d)) / 2
    # packages3D stands every one as high as it is wide, under it the smaller real cans; a
    # catalogue 5 mm can is 11 mm high (Nichicon UVR, Panasonic FC), 8 mm 11.5, 10 mm 12.5.
    height = max(2 * r, min(11.0, 4.4 * r)) if r < 4 else max(2 * r, 11.5 if r < 4.6 else 12.5)
    edge = min(0.6, r * 0.16)
    t = np.linspace(0, math.pi / 2, 5)
    crimp = min(2.2, height * 0.2)
    curl = [(r - edge + edge * math.cos(a), height - edge + edge * math.sin(a)) for a in t]
    foot = [(r - edge * (1 - math.sin(a)), 0.25 + edge * (1 - math.cos(a))) for a in t]
    m.add(_paint("sleeve", "16181d"),
          lathe([(r * 0.86, 0.25), *foot, (r, crimp - 0.45), (r * 0.94, crimp), (r, crimp + 0.45), *curl, (r * 0.86, height)], 48), x, z, 0)  # fmt: skip
    m.add("rubber", lathe([(0, 0.32), (r * 0.87, 0.32), (r * 0.87, 0.6), (0, 0.6)], 32), x, z, 0)
    m.add("aluminium", lathe([(r * 0.88, height - 0.4), (r * 0.88, height - 0.08), (0, height - 0.08)], 40), x, z, 0)
    if r >= 3:  # the pressure vent: a scored cross
        for angle in (0.4, 0.4 + math.pi / 2):
            m.box("ink", x, z, r * 1.25, r * 0.045, height - 0.1, height - 0.068, 0.004, angle)
    minus = pads[1]
    a = math.atan2(minus.z - z, minus.x - x)
    m.add(_paint("ink", "b9bdc4"), lathe([(r + 0.012, crimp + 0.6), (r + 0.012, height - edge)], 10, a - 0.38, 0.76), x, z, 0)
    step = max(2.2, r * 0.7)
    for y in np.arange(crimp + 1.4, height - edge - 0.9, step):
        m.add("ink", lathe([(r + 0.022, y), (r + 0.022, y + step * 0.42)], 4, a - 0.07, 0.14), x, z, 0)
    _legs(m, pads, 0.6, thickness)
    return True


def _disc(m, name, body, pads, thickness):
    x, z, w, d = body
    flat = w >= d
    r, t = max(w, d) / 2, min(w, d) / 2
    lift = 0.1 + r * 0.12  # the lacquer runs down the leads
    a = np.linspace(-math.pi / 2, math.pi / 2, 13)
    rim = min(t, r * 0.45)
    profile = [(max(0, r - rim + rim * math.cos(v)), t * math.sin(v)) for v in a]
    shape = lathe([(0, -t), *profile[1:-1], (0, t)], 44)
    m.add(_paint("lacquer", "1f58a8" if name.startswith("rv") else "c8742a"), turned(shape, ALONG_Z if flat else ALONG_X), x, z, r + lift)
    for p in pads:
        if not p.drill:
            continue
        u = p.x - x if flat else p.z - z
        inner = math.copysign(min(abs(u), r * 0.72), u)
        rise = r + lift - math.sqrt(max(0, r * r - inner * inner)) * 0.8
        path = [(u, -thickness - 1.2, 0), (u, min(0.5, rise * 0.4), 0), (inner, rise, 0), (inner, r + lift, 0)]
        if not flat:
            path = [(0, y, v) for v, y, _ in path]
        m.add("bright_tin", wire(path, min(0.3, p.drill * 0.4), 0.4), x if flat else p.x, p.z if flat else z, 0)
    return True


def _film_box(m, name, body, pads, thickness):
    x, z, w, d = body
    long, short = max(w, d), min(w, d)
    # WIMA MKS2 and MKS4 catalogue boxes: 7.2 x 2.5 is 6.5 high, 7.2 x 7.2 13; 13 x 4 is 9; 18 x 7 is 14.
    height = min(max(3.4 + 1.33 * short, 0.45 * long), 1.6 * long)
    m.box(_paint("pbt", "a81a16"), x, z, w, d, 0.1, height, 0.18)
    _legs(m, pads, 0.3, thickness, 0.35)
    return True


def _rows(pads):
    """Two parallel rows of pins: (axis across them, the two offsets), else None."""
    pins = [p for p in pads if p.drill and p.number]
    if len(pins) < 4 or len(pins) % 2:
        return None
    for axis in ("x", "z"):
        values = sorted({round(getattr(p, axis), 2) for p in pins})
        if len(values) == 2 and (len(pins) > 4 or values[1] - values[0] > 5):
            return axis, values, pins
    return None


def _dip(m, body, pads, thickness):
    found = _rows(pads)
    if not found:
        return False
    axis, (a, b), pins = found
    middle = (a + b) / 2
    along = [getattr(p, "z" if axis == "x" else "x") for p in pins]
    x, z, w, d = body
    across, length = (w, d) if axis == "x" else (d, w)
    across = min(across, b - a - 0.7)  # MS-001: a 7.62 mm row carries a 6.35 mm body
    centre = z if axis == "x" else x
    first = next((p for p in pins if p.number == "1"), pins[0])
    end = -1 if (first.z if axis == "x" else first.x) < centre else 1

    def place(points):  # (across, along) to (x, z)
        return [(middle + u, centre + v) if axis == "x" else (centre + v, middle + u) for u, v in points]

    lo, top = 0.45, 3.68  # packages3D DIP-14_W7.62mm; MS-001 allows 0.38 to 5.33
    split = lo + (top - lo) * 0.52
    hu, hv = across / 2, length / 2
    box = [(-hu, -hv), (hu, -hv), (hu, hv), (-hu, hv)]
    m.add("epoxy", prism(place(box), [(lo, 0.28), (split, 0), (split + 0.12, 0), (top - 0.9, 0.12)]), 0, 0, 0)
    bite = min(1.0, across * 0.16)
    arc = [(bite * math.cos(t), end * (hv - bite * math.sin(t))) for t in np.linspace(0, math.pi, 13)]
    ring = [(hu, end * hv), *arc, (-hu, end * hv), (-hu, -end * hv), (hu, -end * hv)]
    m.add("epoxy", prism(place(ring), [(top - 0.9, 0.12), (top - 0.06, 0.24), (top, 0.3)]), 0, 0, 0)
    pitch = min((abs(u - v) for u in along for v in along if u != v), default=2.54)
    wide, narrow = min(1.52, pitch * 0.62), 0.46
    for p in pins:
        side = -1 if getattr(p, axis) < middle else 1
        reach = abs(getattr(p, axis) - middle)
        path = bent([(hu - 0.1, split + 0.06, 0), (reach, split + 0.06, 0), (reach, 0.6, 0), (reach, 0.25, 0), (reach, -thickness - 1.0, 0)], 0.3)
        widths = np.interp(path[:, 1], [0.35, 0.75], [narrow, wide])
        shape = strap(path[:, :2], widths, 0.25)
        angle = {("x", 1): 0, ("x", -1): math.pi, ("z", 1): math.pi / 2, ("z", -1): -math.pi / 2}[axis, side]
        m.add("bright_tin", shape, middle if axis == "x" else p.x, p.z if axis == "x" else middle, 0, angle)
    return True


def _socket(m, body, pads, thickness, height, frame):
    """A row, or rows, of square entries with a contact in each. `frame` leaves the middle open (DIP)."""
    x, z, w, d = body
    pins = [p for p in pads if p.drill]
    if not pins:
        return False
    across = "x" if len({round(p.x, 2) for p in pins}) <= len({round(p.z, 2) for p in pins}) else "z"
    along = "z" if across == "x" else "x"
    lines = sorted({round(getattr(p, across), 2) for p in pins})
    steps = sorted({round(getattr(p, along), 2) for p in pins})
    pitch = min((b - a for a, b in zip(steps, steps[1:])), default=2.54)
    c_across, c_along = (x, z) if across == "x" else (z, x)
    size_across, size_along = (w, d) if across == "x" else (d, w)
    hole = pitch * 0.36
    lip = height * 0.62

    def block(u0, u1, v0, v1, lo, hi, key="pbt_black"):
        cu, cv, du, dv = (u0 + u1) / 2, (v0 + v1) / 2, u1 - u0, v1 - v0
        m.box(key, *((cu, cv, du, dv) if across == "x" else (cv, cu, dv, du)), lo, hi, 0.04)

    lo_u, hi_u = c_across - size_across / 2, c_across + size_across / 2
    lo_v, hi_v = c_along - size_along / 2, c_along + size_along / 2
    if frame and len(lines) == 2:
        rail = min(pitch, (lines[1] - lines[0]) * 0.4)
        rails = [(lo_u, lines[0] + rail / 2), (lines[1] - rail / 2, hi_u)]
        for v0, v1 in ((lo_v, lo_v + 1.3), (hi_v - 1.3, hi_v), (c_along - 0.8, c_along + 0.8)):
            block(rails[0][1] - 0.05, rails[1][0] + 0.05, v0, v1, 0.6, height * 0.72)
    else:
        rails = [(lo_u, hi_u)]
    for u0, u1 in rails:
        mine = [u for u in lines if u0 < u < u1]
        block(u0, u1, lo_v, hi_v, 0.35, lip)
        edges = [u0, *(e for u in mine for e in (u - hole / 2, u + hole / 2)), u1]
        for a, b in zip(edges[::2], edges[1::2]):  # the walls that run along the row
            block(a, b, lo_v, hi_v, lip - 0.05, height)
        walls = [lo_v, *(e for v in steps for e in (v - hole / 2, v + hole / 2)), hi_v]
        for a, b in zip(walls[::2], walls[1::2]):  # and the ones between entries
            block(u0 + 0.02, u1 - 0.02, a, b, lip - 0.05, height - 0.01)
        for u in mine:
            for v in steps:
                block(u - hole * 0.42, u - hole * 0.22, v - hole * 0.35, v + hole * 0.35, lip - 0.1, height - 0.35, "hard_gold")
                block(u + hole * 0.22, u + hole * 0.42, v - hole * 0.35, v + hole * 0.35, lip - 0.1, height - 0.35, "hard_gold")
    _legs(m, pins, 0.5, thickness, 0.25)
    return True


def _to92(m, name, body, pads, thickness):
    pins = [p for p in pads if p.drill]
    x, z, w, d = body
    # Fab draws the round back and the flat face. The leads are nearer the face.
    cx, cz = np.mean([p.x for p in pins]), np.mean([p.z for p in pins])
    if w >= d:
        out, r = (0, 1 if z + d / 2 - pins[0].z < pins[0].z - (z - d / 2) else -1), w / 2
        cx, cz = x, pins[0].z
    else:
        out, r = (1 if x + w / 2 - pins[0].x < pins[0].x - (x - w / 2) else -1, 0), d / 2
        cx, cz = pins[0].x, z
    lo = 1.9 if "mini" not in name else 1.2
    top = 10.5 if "92l" in name else 7.3 if "mini" not in name else 4.4  # packages3D TO-92L, TO-92, TO-92Mini
    face = min(w, d) - r  # how far in front of the leads the flat is
    start = math.asin(max(-0.95, min(0.95, face / r)))
    arc = np.linspace(start, -math.pi - start, 25)
    ring = [(r * math.cos(t), r * math.sin(t)) for t in arc]
    turn = {(0, 1): 0, (0, -1): math.pi, (1, 0): -math.pi / 2, (-1, 0): math.pi / 2}[out]
    c, s = math.cos(turn), math.sin(turn)
    ring = [(cx + u * c - v * s, cz + u * s + v * c) for u, v in ring]
    m.add("epoxy", prism(ring, [(lo, 0.1), (lo + 0.12, 0), (top - 0.12, 0.05), (top, 0.17)]), 0, 0, 0)
    axis = (out[1], -out[0]) if out[1] else (0, 1)
    order = sorted(pins, key=lambda p: (p.x - cx) * abs(axis[0]) + (p.z - cz) * abs(axis[1]))
    for i, p in enumerate(order):
        u = (i - (len(order) - 1) / 2) * (1.27 if len(order) > 2 else 2.54)
        tx, tz = (cx + u, cz) if axis[0] else (cx, cz + u)
        path = [(0, -thickness - 1.2, 0), (0, 0.35, 0), (tx - p.x, lo - 0.5, tz - p.z), (tx - p.x, lo + 0.3, tz - p.z)]
        if math.hypot(tx - p.x, tz - p.z) < 0.05:
            path = [path[0], path[-1]]
        m.add("bright_tin", wire(path, 0.23, 0.3, 8), p.x, p.z, 0)
    return True


# body width, body height, thickness, tab height above the body, tab thickness, hole diameter, lead width, stand-off.
# JEDEC TO-220AB, TO-247AC, TO-218, TO-126 (SOT-32), TO-251 (IPAK) and TO-262 (I2PAK) nominals.
_POWER = {
    "220f": (10.16, 15.9, 4.7, 0.0, 0.0, 3.2, 0.75, 3.2),
    "220": (10.16, 9.0, 4.45, 6.4, 1.27, 3.7, 0.78, 3.2),
    "247": (15.9, 20.8, 5.0, 0.0, 2.0, 3.6, 1.2, 4.3),
    "218": (15.2, 12.6, 4.8, 7.8, 1.4, 4.1, 1.2, 2.0),
    "264": (20.0, 26.0, 5.0, 0.0, 2.0, 3.3, 1.3, 2.4),
    "126": (8.0, 11.0, 3.25, 0.0, 0.0, 3.1, 0.75, 3.0),
    "251": (6.58, 6.1, 2.3, 1.0, 0.5, 0.0, 0.76, 1.8),
    "262": (10.0, 8.6, 4.5, 1.2, 1.27, 0.0, 0.8, 3.5),
}


def _power(m, name, value, body, pads, thickness, points):
    case = next((k for k in _POWER if re.search(r"to[-_]?" + k + r"(?![\dl])", name)), None)
    pins = sorted((p for p in pads if p.drill), key=lambda p: (p.x, p.z))
    if case is None or not points or len({round(p.z, 2) for p in pins}) > 1 and "stagger" not in name:
        return False
    width, high, deep, tab, plate, bore, lead, stand = _POWER[case]
    cx = body.x
    row = pins[0].z
    lo_z, hi_z = min(z for _, z in points), max(z for _, z in points)
    away = -1 if row - lo_z > hi_z - row else 1  # the side of the leads the package lies, or its tab stands
    flat = "horizontal" in name
    # Package frame: u across, v up from where the leads leave, w out of the back plate.
    if flat:
        end = lo_z if away < 0 else hi_z
        root = abs(end - row) - high - tab
        if root < 0.5:
            return False
        up = "tabup" in name
        level = deep + 0.1 if up else 0.05
        to = [(1, 0, 0), (0, 0, away), (0, -1 if up else 1, 0)]
        origin = [cx, level, row + away * root]
        lead_w = 2.6 if case in ("220", "262") else deep * 0.52
    else:
        lead_w = 2.6 if case in ("220", "262") else deep * 0.52
        # KiCad stands them all with pin 1 on the left seen from the front, so the tab is towards -y.
        away, back = -1, lo_z
        to = [(1, 0, 0), (0, 1, 0), (0, 0, 1)]
        origin = [cx, stand, back]

    matrix = np.array(to, float)
    mirror = np.linalg.det(matrix) < 0  # a symmetric package: mirror u instead
    if mirror:
        matrix[0] *= -1

    def put(key, shape):
        m.add(key, turned(shape, matrix, origin), 0, 0, 0)

    def slab(key, u0, u1, v0, v1, w0, w1, inset=0.12):
        # prism stacks along its y, which is w here
        shape = prism([(u0, v0), (u1, v0), (u1, v1), (u0, v1)], [(w0, 0), (w1 - inset, 0), (w1, inset)])
        put(key, turned(shape, [(1, 0, 0), (0, 0, 1), (0, 1, 0)]))

    def holed(key, u0, u1, v0, v1, hole, w0, w1):
        put(key, turned(holed_plate(u0, u1, v0, v1, hole, w0, w1), [(1, 0, 0), (0, 0, 1), (0, 1, 0)]))

    h = width / 2
    if plate and tab:
        if bore:
            holed("matte_tin", -h + 0.1, h - 0.1, high - 0.3, high + tab, (0, high + tab - 2.8, bore / 2), 0, plate)
            slab("matte_tin", -h + 0.5, h - 0.5, 0.6, high, 0, plate, 0.02)
        else:
            slab("matte_tin", -h * 0.8, h * 0.8, 0.3, high + tab, 0, plate, 0.02)
        slab("epoxy", -h, h, 0, high, 0.35, deep, 0.35)
    elif bore:
        centre = high - (5.6 if high > 18 else 3.8)
        holed("epoxy", -h, h, centre - 2.6, high, (0, centre, bore / 2), 0.02, deep)
        slab("epoxy", -h, h, 0, centre - 2.6, 0.02, deep, 0.3)
        if plate:
            slab("matte_tin", -h * 0.86, h * 0.86, 0.9, centre - 3.0, -0.02, 0.4, 0.02)
    tail = -thickness - 1.4
    for p in pins:
        if flat:
            y = level + (lead_w if not up else -lead_w)
            path = bent([(0, tail, 0), (0, y, 0), (0, y, away * (root + 0.3))], 0.9)
            shape = strap(np.column_stack((path[:, 2] * away, path[:, 1])), np.interp(abs(path[:, 2]), [root * 0.45, root * 0.6], [lead, lead * 1.6]), 0.5)
            m.add("bright_tin", shape, p.x, p.z, 0, away * math.pi / 2)
        else:
            z = back - away * lead_w
            path = bent([(0, tail, 0), (0, stand * 0.35, 0), (0, stand * 0.75, z - p.z), (0, stand + 0.3, z - p.z)], 0.4)
            if abs(z - p.z) < 0.15:
                path = np.array([(0, tail, 0), (0, stand * 0.4, 0), (0, stand * 0.6, 0), (0, stand + 0.3, 0)], float)
            shape = strap(path[:, [2, 1]], np.interp(path[:, 1], [stand * 0.4, stand * 0.6], [lead, lead * 1.6]), 0.5)
            m.add("bright_tin", shape, p.x, p.z, 0, math.pi / 2)
    return True


def _lamp(m, name, value, body, pads, thickness):
    size = _number(r"_d(\d+(?:\.\d+)?)mm", name)
    if not size or "horizontal" in name or len(pads) < 2:
        return False
    x, z, _, _ = body
    r = size / 2
    x = float(np.mean([p.x for p in pads])) if abs(x - pads[0].x) < abs(pads[-1].x - pads[0].x) * 2 else x
    lo = 3.0 if size < 6 else 4.0  # packages3D: LED_D5.0mm stands 11.6 to the tip, LED_D3.0mm 8.3
    tip = {3.0: 8.3, 4.0: 10.0, 5.0: 11.6, 8.0: 14.0}.get(size, lo + size * 1.72)
    # A colour the board does not state is drawn red, the commonest; a clear case with no colour is clear.
    colour = led_colour(value, name) or "e01708"
    rim = r + size * 0.08
    t = np.linspace(0, math.pi / 2, 11)
    dome = [(r * math.cos(a), tip - r + r * math.sin(a)) for a in t[:-1]]
    clear = "clear" in name or colour == "eef1f3"
    m.add(_paint("glass" if clear else "lens", colour),
          lathe([(0, lo), (rim, lo), (rim, lo + size * 0.2), (r, lo + size * 0.2 + 0.05), *dome, (0, tip)], 48), x, z, 0)  # fmt: skip
    deck = lo + (tip - lo) * 0.42
    first = pads[0]
    for p in pads:
        ux, uz = p.x - x, p.z - z
        near = 0.42 / max(1e-6, math.hypot(ux, uz)) * size * 0.2
        m.box("bright_tin", p.x, p.z, 0.5, 0.5, -thickness - 1.2, lo + size * 0.15, 0.03)
        big = p is first  # the cathode carries the cup and the die
        m.box("steel", x + ux * near * (1.0 if big else 1.6), z + uz * near * (1.0 if big else 1.6),
              size * (0.3 if big else 0.14), size * 0.12, lo + size * 0.1, deck, 0.03)  # fmt: skip
    ux = first.x - x
    m.box(_paint("ink", "f2d36b"), x + ux * 0.42 / max(1e-6, abs(ux)) * size * 0.2, z, size * 0.09, size * 0.09, deck, deck + size * 0.04, 0.01)
    return True


def _choke(m, name, body, pads, thickness):
    x, z, w, d = body
    r = min(w, d) / 2
    height = {7.8: 7.6, 8.7: 10.05, 7.5: 12.55}.get(round(2 * r, 1), 2 * r * 1.25)  # packages3D, Fastron 07
    m.add(_paint("sleeve", "14161a"), lathe(_rounded(r, 0.25, height, min(0.7, r * 0.2)), 44), x, z, 0)
    m.add("ferrite", lathe([(0, height - 0.02), (r * 0.62, height - 0.02), (r * 0.62, height + 0.03), (0, height + 0.03)], 32), x, z, 0)
    _legs(m, pads, 0.5, thickness, 0.35)
    return True


def _crystal(m, name, body, pads, thickness):
    x, z, w, d = body
    if "vertical" not in name:
        return False
    long, short = max(w, d), min(w, d)
    height = 4.1 if "4h" in name or "us" in name else 13.1  # packages3D HC49-4H and HC49-U
    r = short / 2 * 0.92
    half = long / 2 * 0.96

    def oval(r, half):
        t = np.linspace(-math.pi / 2, math.pi / 2, 13)
        ring = [(half - r + r * math.cos(a), r * math.sin(a)) for a in t]
        ring += [(-u, -v) for u, v in ring]
        return [(x + u, z + v) if w >= d else (x - v, z + u) for u, v in ring]

    m.add("steel", prism(oval(short / 2, long / 2), [(0.25, 0), (0.75, 0)]), 0, 0, 0)
    m.add("steel", prism(oval(r, half), [(0.7, 0), (height - 0.5, 0), (height - 0.15, 0.12), (height, 0.45)]), 0, 0, 0)
    _legs(m, pads, 0.4, thickness, 0.22)
    return True


def _terminal(m, name, body, pads, thickness):
    x, z, w, d = body
    pins = [p for p in pads if p.drill]
    if len({round(p.z, 1) for p in pins}) > 1 or not pins:
        return False
    front = 1  # KiCad draws every one with its wire entries towards +y
    height = 12.6 if "45" in name else min(13.8, max(8.5, d * 1.35))  # packages3D: AK300 12.6, MKDS-1,5 13.8
    shade = _paint("pbt", "1f6fae" if "altech" in name else "2a8a3e")
    lo_x, hi_x = x - w / 2, x + w / 2
    edge, back = z + front * d / 2, z - front * d / 2
    steps = sorted(p.x for p in pins)
    pitch = min((b - a for a, b in zip(steps, steps[1:])), default=5.0)
    mouth, wall = pitch * 0.62, d * 0.34
    floor, roof = height * 0.2, height * 0.56

    def block(x0, x1, z0, z1, lo, hi, key=shade, bevel=0.15):
        m.box(key, (x0 + x1) / 2, (z0 + z1) / 2, x1 - x0, abs(z1 - z0), lo, hi, bevel)

    face = edge - front * wall  # behind the wire entries
    block(lo_x, hi_x, face, back, 0.05, height * 0.8)
    block(lo_x, hi_x, edge, face + front * 0.02, 0.05, floor)
    block(lo_x, hi_x, edge, face + front * 0.02, roof, height * 0.72)
    ends = [lo_x, *(e for s in steps for e in (s - mouth / 2, s + mouth / 2)), hi_x]
    for a, b in zip(ends[::2], ends[1::2]):
        block(a, b, edge, face, floor - 0.05, roof + 0.05)
    # The head above the block, with a well over each screw.
    middle, r = (face + back) / 2, min(pitch * 0.36, abs(face - back) * 0.4)
    for i, s in enumerate(steps):
        x0 = lo_x if i == 0 else s - pitch / 2
        x1 = hi_x if i == len(steps) - 1 else s + pitch / 2
        z0, z1 = sorted((face, back))
        m.add(shade, holed_plate(x0, x1, z0, z1, (s, middle, r), height * 0.78, height), 0, 0, 0)
        m.add("steel", lathe([(0, height * 0.78), (r * 0.86, height * 0.78), (r * 0.86, height * 0.93), (r * 0.7, height * 0.95), (0, height * 0.95)], 28), s, middle, 0)
        m.box("ink", s, middle, r * 1.45, r * 0.24, height * 0.945, height * 0.956, 0.003, 0.5 + i)
        block(s - mouth * 0.42, s + mouth * 0.42, face + front * 0.25, face, floor + 0.2, roof - 0.2, "steel", 0.05)
    _legs(m, pins, 0.4, thickness, 0.5)
    return True


def _dsub(m, name, body, pads, thickness, points):
    pins = [p for p in pads if p.drill and p.number.isdigit()]
    if "horizontal" not in name or not points or len(pins) < 9:
        return False
    x, z, w, d = body
    row = float(np.mean([p.z for p in pins]))
    front = 1 if z + d / 2 - row > row - (z - d / 2) else -1
    edge = z + front * d / 2
    male = "male" in name.replace("female", "") or "pins" in name
    # MIL-DTL-24308: a 12.55 mm flange 0.8 thick, a shell 8.4 high at 10 degrees standing 5.9 off it.
    span = {9: 16.9, 15: 25.2, 25: 38.9, 37: 55.4}.get(len(pins), w * 0.55)
    axis_y, tall = 6.3, 8.4
    flange = edge - front * 6.0
    m.box("steel", x, flange, w, 0.8, 0.1, 12.55, 0.08)
    lean = tall / 2 * math.tan(math.radians(10))
    corners = [(span / 2 + lean, 1), (-span / 2 - lean, 1), (-span / 2 + lean, -1), (span / 2 - lean, -1)]
    ring = _soft_corners([(u, side * tall / 2) for u, side in corners], 2.6)
    # y of a turned solid goes out of the board's edge, and the outline's second axis goes up.
    stand = np.array([(1, 0, 0), (0, 0, front), (0, 1, 0)], float)
    if front > 0:
        stand[0] *= -1  # still a rotation; the shell is the same from both ends

    def out(key, scale, lo, hi):
        m.add(key, turned(prism([(u * scale[0], v * scale[1]) for u, v in ring], [(lo, 0), (hi - 0.2, 0), (hi, 0.2)]), stand), x, flange, axis_y)

    out("steel", (1, 1), 0.3, 5.9 if not male else 0.9)
    out("pbt_black", (0.95, 0.9), 0.4, 6.0 if not male else 1.2)
    upper = (len(pins) + 1) // 2
    for count, y in ((upper, 1.42), (len(pins) - upper, -1.42)):
        for i in range(count):
            u = (i - (count - 1) / 2) * 2.77
            tip = 6.02 if not male else 5.4
            shape = lathe([(0, 0), (0.55, 0), (0.55, tip), (0, tip)], 14)
            m.add("hard_gold" if male else "ink", turned(shape, stand), x + u, flange, axis_y + y)
    # The moulded block behind the flange, over the pins, and the two jack posts.
    rear = row - front * 2.2
    m.box("pbt_black", x, (rear + flange) / 2, w * 0.62 if len(pins) < 16 else w * 0.76, abs(flange - rear), 0.1, 11.2, 0.2)
    for s in (-1, 1):
        u = s * (w / 2 - 3.0)
        m.add("nickel", turned(lathe([(0, 0), (2.7, 0), (2.7, 4.6), (2.3, 5.0), (0, 5.0)], 6), stand), x + u, flange, axis_y)
        m.add("ink", turned(lathe([(0, 4.9), (1.35, 4.9), (1.35, 5.02), (0, 5.02)], 18), stand), x + u, flange, axis_y)
        m.box("steel", x + u, (row + flange) / 2, 4.5, abs(flange - row), 0.05, 0.85, 0.05)
    _legs(m, [p for p in pads if p.drill], 0.5, thickness, 0.35)
    return True


# KiCad's own models of these are one paint for every part, whatever its value: a resistor without bands,
# a red lamp for a green one. The same package drawn here says the value.
SAYS_VALUE = re.compile(
    r"\$\{KI(?:CAD\d*_3DMODEL_DIR|SYS3DMOD)\}/(?:Resistor_THT\.3dshapes/R_Axial_|LED_THT\.3dshapes/LED_D[\d.]+mm(?:_Clear)?\."
    r"|Diode_THT\.3dshapes/D_DO-3[45]_)"
)


def model(m, name, value, body, pads, fp, top, thickness):
    """Draw the package into `m`. False when it is not one of these: the plain shapes take it."""
    holes = [p for p in pads if p.drill]
    if len(holes) < 2:
        return False
    points = _fab_points(fp, top)
    two = len(pads) == 2 and len(holes) == 2
    if two and (re.search(r"^(?:r|c|cp|l)_axial", name) or re.search(r"^d_(?:do|t[-_]1|a[-_]405|p600|5w|sod)", name)):
        return _axial(m, name, value, pads, points, thickness)
    if two and re.search(r"^cp?_radial", name) and "tantal" not in name:
        return _radial_can(m, name, body, pads, thickness)
    if re.search(r"^c_disc|^cp_radial_tantal|varistor|^rv_disc", name):
        return _disc(m, name, body, holes, thickness)
    if re.search(r"^c_rect", name):
        return _film_box(m, name, body, holes, thickness)
    if re.search(r"^(?:cer)?dip[-_]?\d", name):
        if "socket" in name:
            return _socket(m, body, holes, thickness, 4.01, True)  # packages3D DIP-14_W7.62mm_Socket
        return _dip(m, body, holes, thickness)
    if re.search(r"^pinsocket_.*vertical", name):
        return _socket(m, body, holes, thickness, 8.5 if "2.54mm" in name else 4.4, False)
    if re.search(r"^to[-_]92", name) and "horizontal" not in name:
        return _to92(m, name, body, holes, thickness)
    if re.search(r"^to[-_]\d", name):
        return _power(m, name, value, body, holes, thickness, points)
    if re.search(r"^led_d\d", name):
        return _lamp(m, name, value, body, holes, thickness)
    if two and re.search(r"^l_radial", name):
        return _choke(m, name, body, pads, thickness)
    if re.search(r"^crystal_hc", name):
        return _crystal(m, name, body, holes, thickness)
    if re.search(r"terminalblock|^altech|^phoenix_mkds", name):
        return _terminal(m, name, body, holes, thickness)
    if re.search(r"^d-?sub", name):
        return _dsub(m, name, body, pads, thickness, points)
    return False
