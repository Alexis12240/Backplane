/** The tree of boxes the traced picture (trace3d.ts) finds its triangles by, packed as textures. Built in mesh-worker.ts, off the page's thread. */
export interface TraceBatch { positions: Float32Array; normals: Float32Array; colors: Uint32Array; looks?: Uint16Array; /** the row of the batch's first instance, and an instance's triangles; under 0: the board */ first: number; each: number }
export interface TracePack {
  tris: number; /** texels a row */ wide: number;
  /** two texels a node: its box, and in w where its two children start (count 0) or its first triangle and how many */ nodes: Float32Array; nodeRows: number;
  /** three texels a triangle: a corner and its two edges, in w its look, its instance's row and 0 */ tri: Float32Array; triRows: number;
  /** a texel a triangle: its corners' normals, and its colour */ attr: Uint32Array; attrRows: number;
  low: [number, number, number]; high: [number, number, number];
}
export const WIDE = 3072;
const BINS = 16, LEAF = 3;
const oct = (x: number, y: number, z: number): number => {
  const s = Math.abs(x) + Math.abs(y) + Math.abs(z) || 1;
  let u = x / s, v = y / s;
  if (z < 0) { const a = (1 - Math.abs(v)) * (u >= 0 ? 1 : -1); v = (1 - Math.abs(u)) * (v >= 0 ? 1 : -1); u = a; }
  const q = (t: number) => Math.max(0, Math.min(65535, Math.round((t * 0.5 + 0.5) * 65535)));
  return ((q(v) << 16) | q(u)) >>> 0;
};
export function packTrace(batches: TraceBatch[]): TracePack {
  const n = batches.reduce((s, b) => s + b.colors.length, 0);
  const box = new Float32Array(n * 6), mid = new Float32Array(n * 3), of = new Uint32Array(n), at = new Uint32Array(n);
  let i = 0;
  batches.forEach((b, k) => {
    for (let t = 0; t < b.colors.length; t++, i++) {
      of[i] = k; at[i] = t;
      for (let a = 0; a < 3; a++) {
        const p = b.positions[t * 9 + a], q = b.positions[t * 9 + 3 + a], r = b.positions[t * 9 + 6 + a], lo = Math.min(p, q, r), hi = Math.max(p, q, r);
        box[i * 6 + a] = lo; box[i * 6 + 3 + a] = hi; mid[i * 3 + a] = (lo + hi) / 2;
      }
    }
  });
  const order = Uint32Array.from({ length: n }, (_, k) => k);
  const nodes = new Float32Array(Math.max(2, 2 * n) * 8);
  let used = 1;
  const bound = (from: number, to: number): number[] => {
    const b = [Infinity, Infinity, Infinity, -Infinity, -Infinity, -Infinity];
    for (let k = from; k < to; k++) { const o = order[k] * 6; for (let a = 0; a < 3; a++) { if (box[o + a] < b[a]) b[a] = box[o + a]; if (box[o + 3 + a] > b[3 + a]) b[3 + a] = box[o + 3 + a]; } }
    return b;
  };
  const half = (b: ArrayLike<number>, o = 0): number => { const x = b[o + 3] - b[o], y = b[o + 4] - b[o + 1], z = b[o + 5] - b[o + 2]; return x < 0 ? 0 : x * y + y * z + z * x; };
  const work: [number, number, number, number][] = [[0, 0, n, 0]];
  const bb = new Float32Array(BINS * 6), bn = new Uint32Array(BINS), rightCost = new Float32Array(BINS);
  while (work.length) {
    const [node, from, to, deep] = work.pop()!, b = n ? bound(from, to) : [0, 0, 0, 0, 0, 0], o = node * 8;
    nodes.set([b[0], b[1], b[2], from, b[3], b[4], b[5], to - from], o);
    if (to - from <= LEAF) continue;
    const lo = [Infinity, Infinity, Infinity], hi = [-Infinity, -Infinity, -Infinity];
    for (let k = from; k < to; k++) for (let a = 0; a < 3; a++) { const m = mid[order[k] * 3 + a]; if (m < lo[a]) lo[a] = m; if (m > hi[a]) hi[a] = m; }
    let best = half(b) * (to - from), axis = -1, cut = 0;
    // past this depth the shader's stack ends, so what is left is halved evenly
    if (deep < 40) for (let a = 0; a < 3; a++) {
      const span = hi[a] - lo[a];
      if (!(span > 1e-6)) continue;
      bn.fill(0); for (let k = 0; k < BINS; k++) { bb.fill(Infinity, k * 6, k * 6 + 3); bb.fill(-Infinity, k * 6 + 3, k * 6 + 6); }
      const s = BINS / span * 0.9999;
      for (let k = from; k < to; k++) {
        const t = order[k], c = ((mid[t * 3 + a] - lo[a]) * s) | 0; bn[c]++;
        for (let x = 0; x < 3; x++) { if (box[t * 6 + x] < bb[c * 6 + x]) bb[c * 6 + x] = box[t * 6 + x]; if (box[t * 6 + 3 + x] > bb[c * 6 + 3 + x]) bb[c * 6 + 3 + x] = box[t * 6 + 3 + x]; }
      }
      const grow = (g: number[], c: number): void => { for (let x = 0; x < 3; x++) { g[x] = Math.min(g[x], bb[c * 6 + x]); g[3 + x] = Math.max(g[3 + x], bb[c * 6 + 3 + x]); } };
      const r = [Infinity, Infinity, Infinity, -Infinity, -Infinity, -Infinity], l = [...r];
      for (let c = BINS - 1, m = 0; c > 0; c--) { grow(r, c); m += bn[c]; rightCost[c] = m ? half(r) * m : 0; }
      for (let c = 0, m = 0; c < BINS - 1; c++) { grow(l, c); m += bn[c]; const cost = half(l) * m + rightCost[c + 1] + half(b) * 0.5; if (m && m < to - from && cost < best) { best = cost; axis = a; cut = lo[a] + (c + 1) / s; } }
    }
    let m = from;
    if (axis >= 0) {
      const s = BINS / (hi[axis] - lo[axis]) * 0.9999, edge = Math.round((cut - lo[axis]) * s);
      for (let k = from, e = to; k < e;) { if ((((mid[order[k] * 3 + axis] - lo[axis]) * s) | 0) < edge) { k++; m = k; } else { const t = order[k]; order[k] = order[--e]; order[e] = t; } }
    } else if (to - from <= 8) continue;
    if (m <= from || m >= to) m = (from + to) >> 1;
    nodes[o + 3] = used; nodes[o + 7] = 0;
    work.push([used, from, m, deep + 1], [used + 1, m, to, deep + 1]);
    used += 2;
  }
  const rows = (texels: number) => Math.max(1, Math.ceil(texels / WIDE));
  const nodeRows = rows(used * 2), triRows = rows(n * 3), attrRows = rows(n);
  const node = new Float32Array(nodeRows * WIDE * 4), tri = new Float32Array(triRows * WIDE * 4), attr = new Uint32Array(attrRows * WIDE * 4);
  node.set(nodes.subarray(0, used * 8));
  for (let k = 0; k < n; k++) {
    const b = batches[of[order[k]]], t = at[order[k]], p = t * 9, P = b.positions, N = b.normals, o = k * 12;
    for (let a = 0; a < 3; a++) { tri[o + a] = P[p + a]; tri[o + 4 + a] = P[p + 3 + a] - P[p + a]; tri[o + 8 + a] = P[p + 6 + a] - P[p + a]; }
    tri[o + 3] = b.looks?.[t] ?? 0; tri[o + 7] = b.first < 0 ? -1 : b.first + (b.each ? (t / b.each) | 0 : 0);
    attr.set([oct(N[p], N[p + 1], N[p + 2]), oct(N[p + 3], N[p + 4], N[p + 5]), oct(N[p + 6], N[p + 7], N[p + 8]), b.colors[t]], k * 4);
  }
  return { tris: n, wide: WIDE, nodes: node, nodeRows, tri, triRows, attr, attrRows, low: [nodes[0], nodes[1], nodes[2]], high: [nodes[4], nodes[5], nodes[6]] };
}
