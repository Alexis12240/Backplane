// The traced picture's tree, its light and its tone, without a GPU.
import { expect, test } from "bun:test";
import { rig } from "../src/viewers/studio-light";
import { lightFor } from "../src/viewers/tone";
import { packTrace, WIDE } from "../src/viewers/trace-bvh";

function soup(n: number) {
  let s = 7; const r = () => (s = (s * 16807) % 2147483647) / 2147483647;
  const positions = new Float32Array(n * 9), normals = new Float32Array(n * 9).fill(0).map((_, i) => (i % 3 === 2 ? 1 : 0));
  for (let t = 0; t < n; t++) { const c = [r() * 50, r() * 30, r() * 4]; for (let i = 0; i < 9; i++) positions[t * 9 + i] = c[i % 3] + r() * 2 - 1; }
  return { positions, normals, colors: new Uint32Array(n).map((_, i) => i), first: -1, each: 0 };
}
test("every triangle is in one leaf, inside every box over it, and its texels are its own", () => {
  const b = soup(3000), p = packTrace([b, { ...soup(500), first: 4, each: 100, looks: new Uint16Array(500).fill(9) }]);
  expect(p.tris).toBe(3500);
  const seen = new Uint8Array(p.tris);
  let deepest = 0;
  const go = (node: number, deep: number): void => {
    deepest = Math.max(deepest, deep);
    const at = (k: number) => p.nodes[node * 8 + k], first = at(3), count = at(7);
    if (!count) {
      for (const c of [first, first + 1]) for (let a = 0; a < 3; a++) { expect(p.nodes[c * 8 + a]).toBeGreaterThanOrEqual(at(a)); expect(p.nodes[c * 8 + 4 + a]).toBeLessThanOrEqual(at(4 + a)); go2(c, a, deep); }
      return;
    }
    for (let t = first; t < first + count; t++) {
      seen[t]++;
      for (let a = 0; a < 3; a++) for (const e of [0, 4, 8]) { const v = p.tri[t * 12 + a] + (e ? p.tri[t * 12 + e + a] : 0); expect(v).toBeGreaterThan(at(a) - 1e-3); expect(v).toBeLessThan(at(4 + a) + 1e-3); }
    }
  };
  const go2 = (c: number, a: number, deep: number): void => { if (a === 0) go(c, deep + 1); };
  go(0, 0);
  expect(seen.every((n) => n === 1)).toBe(true);
  expect(deepest).toBeLessThan(60); // the shader's stack
  const rows = new Set(Array.from({ length: p.tris }, (_, t) => p.tri[t * 12 + 7]));
  expect([...rows].sort((x, y) => x - y)).toEqual([-1, 4, 5, 6, 7, 8]);
  expect(p.nodes.length).toBe(p.nodeRows * WIDE * 4);
});
test("triangles all in one place still end the tree", () => {
  const b = soup(200); b.positions.fill(1);
  expect(packTrace([b]).tris).toBe(200);
  expect(packTrace([]).tris).toBe(0);
});
test("the lamps are over the side that is looked at, and give both the same", () => {
  const a = rig(1), b = rig(-1);
  expect(a.at[2]).toBeGreaterThan(0); expect(b.at[2]).toBeCloseTo(-a.at[2]);
  for (let k = 0; k < 3; k++) { expect(a.open[k]).toBeGreaterThan(0.1); expect(b.open[k]).toBeCloseTo(a.open[k], 5); }
});
test("the backdrop comes out of the tone as the colour it is", () => {
  const toned = (c: number[]): number[] => { // tone.ts TONE_GLSL
    const x = Math.min(...c), off = x < 0.08 ? x - 6.25 * x * x : 0.04; c = c.map((v) => v - off);
    const peak = Math.max(...c);
    if (peak >= 0.76) { const to = 1 - 0.0576 / (peak + 0.24 - 0.76), g = 1 - 1 / (0.15 * (peak - to) + 1); c = c.map((v) => { const w = v * to / peak; return w + (to - w) * g; }); }
    return c.map((v) => { const s = v <= 0.0031308 ? 12.92 * v : 1.055 * v ** (1 / 2.4) - 0.055; return s + (s * s * (3 - 2 * s) - s) * 0.22; });
  };
  for (const hex of [[0x4d, 0x53, 0x5e], [0x35, 0x3a, 0x43], [0xf5, 0xf6, 0xf8], [0xe1, 0xe4, 0xe9]]) {
    const back = toned(lightFor(hex.map((v) => v / 255)));
    hex.forEach((v, k) => expect(Math.abs(back[k] * 255 - v)).toBeLessThan(1.5));
  }
});
