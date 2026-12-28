import { expect, test } from "bun:test";
import { packRelief, reliefOf, stand } from "../src/viewers/relief";

const slab = (x0: number, y0: number, x1: number, y1: number, z0: number, z1: number): Float32Array =>
  new Float32Array([z0, z1].flatMap((z) => [x0, y0, z, x1, y0, z, x1, y1, z, x0, y0, z, x1, y1, z, x0, y1, z]));
test("a part darkens the board beside it, most behind it from the lamp, and not far from it nor on the other face", () => {
  const r = reliefOf(slab(0, 0, 60, 40, 0, 1.6));
  stand(r, slab(25, 15, 35, 25, 1.6, 9.6));
  const d = packRelief(r);
  const at = (x: number, y: number, k: number): number => d[(Math.floor((y - r.y0) / r.cell) * r.nx + Math.floor((x - r.x0) / r.cell)) * 4 + k];
  expect(at(30, 20, 0)).toBeCloseTo(8, 3); expect(at(5, 35, 0)).toBe(0);
  expect(at(30, 26, 1)).toBeLessThan(0.85); expect(at(30, 14, 1)).toBeLessThan(at(30, 26, 1));
  expect(at(5, 35, 1)).toBeGreaterThan(0.99); expect(at(30, 20, 1)).toBeGreaterThan(0.99);
  expect(at(30, 14, 2)).toBe(0); expect(at(30, 14, 3)).toBe(1);
});
