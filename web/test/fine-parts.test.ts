import { expect, test } from "bun:test";
import { decodePart } from "../src/viewers/mesh-worker";

// a part's mesh is in 0.1 um integers, its placement takes them to the board's 10 um (native/host/src/kicad/pcb3d/stream.rs)
function frame(tris: number[][], k: number) {
  const out: number[] = [], p = [0, 0, 0];
  const num = (z: number) => { while (z >= 128) { out.push((z & 127) | 128); z >>>= 7; } out.push(z); };
  let c = 0;
  for (const t of tris) {
    num(0x808080 ^ c); c = 0x808080;
    t.forEach((v, i) => { const d = v - p[i % 3]; p[i % 3] = v; num(((d << 1) ^ (d >> 31)) >>> 0); });
  }
  const at = new Float32Array(12 * k);
  for (let i = 0; i < k; i++) at.set([0.01, 0, 0, 1000 + i * 500, 0, 0.01, 0, 2000, 0, 0, 0.01, 160], i * 12);
  const mesh = new Uint8Array(Math.max(out.length, tris.length * 10)); mesh.set(out);
  return { mesh: mesh.subarray(0, out.length), at: new Uint8Array(at.buffer) };
}

test("a part's flat lid stays flat beside a fillet a few micrometres wide", () => {
  // a lid's long triangles, then the fillet that falls from its edge; faces: lid, fillet
  const lid = [[0, 0, 3500, 5000, 0, 3500, 5000, 5000, 3500], [0, 0, 3500, 5000, 5000, 3500, 0, 5000, 3500]];
  const fillet = [[5000, 0, 3500, 5030, 0, 3470, 5000, 5000, 3500], [5030, 0, 3470, 5030, 5000, 3470, 5000, 5000, 3500]];
  for (const k of [1, 3]) {
    const f = frame([...lid, ...fillet], k);
    const r = decodePart(4, f.mesh, f.at, Uint8Array.from([2, 2]));
    expect(r.triCount).toBe(4 * k);
    for (let i = 0; i < k; i++) {
      const o = i * 36;
      for (let v = 0; v < 6; v++) expect(Math.abs(r.normals[o + v * 3 + 2])).toBeCloseTo(1, 5);
      for (let v = 6; v < 12; v++) expect(Math.abs(r.normals[o + v * 3 + 2])).toBeCloseTo(Math.SQRT1_2, 4);
      expect(r.positions[o + 3]).toBeCloseTo(10 + i * 5 + 0.5, 5);
      expect(r.positions[o + 18 + 3]).toBeCloseTo(10 + i * 5 + 0.503, 5);
    }
  }
});
