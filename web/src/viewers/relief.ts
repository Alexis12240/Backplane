/** The shadows of a board's parts: how high the parts stand over each place of its two faces, and how much light gets there, worked out once
 * when a part arrives and read by the shader (solid3d.ts `standing`). The desktop's relief.rs is the same. */
export interface Relief {
  nx: number; ny: number; /** left and bottom, mm */ x0: number; y0: number; /** a cell's side, mm */ cell: number;
  /** the height between the two faces, and from it to each */ mid: number; half: number;
  /** front, then back: mm over the face */ high: [Float32Array, Float32Array];
}
const LONG = 256, MARGIN = 2;
/** The board's own, with no part on it yet. */
export function reliefOf(board: Float32Array): Relief {
  const lo = [Infinity, Infinity, Infinity], hi = [-Infinity, -Infinity, -Infinity];
  for (let i = 0; i + 2 < board.length; i += 3) for (let a = 0; a < 3; a++) { const v = board[i + a]; if (v < lo[a]) lo[a] = v; if (v > hi[a]) hi[a] = v; }
  if (!(hi[0] > lo[0])) return reliefOf(new Float32Array([0, 0, 0, 1, 1, 1]));
  const cell = Math.max(0.05, (Math.max(hi[0] - lo[0], hi[1] - lo[1]) + 2 * MARGIN) / LONG);
  const nx = Math.ceil((hi[0] - lo[0] + 2 * MARGIN) / cell), ny = Math.ceil((hi[1] - lo[1] + 2 * MARGIN) / cell);
  return { nx, ny, x0: lo[0] - MARGIN, y0: lo[1] - MARGIN, cell, mid: (lo[2] + hi[2]) / 2, half: (hi[2] - lo[2]) / 2, high: [new Float32Array(nx * ny), new Float32Array(nx * ny)] };
}
/** A part's triangles on it: each cell keeps the highest there is. */
export function stand(r: Relief, tris: Float32Array): void {
  const { nx, ny, x0, y0, cell } = r, u = [0, 0, 0], v = [0, 0, 0], z = [0, 0, 0];
  for (let t = 0; t + 8 < tris.length; t += 9) {
    for (let k = 0; k < 3; k++) { u[k] = (tris[t + k * 3] - x0) / cell - 0.5; v[k] = (tris[t + k * 3 + 1] - y0) / cell - 0.5; z[k] = tris[t + k * 3 + 2] - r.mid; }
    const area = (u[1] - u[0]) * (v[2] - v[0]) - (u[2] - u[0]) * (v[1] - v[0]);
    for (const side of [0, 1]) {
      const over = z.map((h) => (side ? -h : h) - r.half), map = r.high[side];
      if (Math.max(...over) <= 0) continue;
      const put = (i: number, j: number, h: number): void => { if (i >= 0 && j >= 0 && i < nx && j < ny && h > map[j * nx + i]) map[j * nx + i] = h; };
      for (let k = 0; k < 3; k++) put(Math.round(u[k]), Math.round(v[k]), over[k]);
      if (Math.abs(area) < 1e-6) continue;
      for (let j = Math.max(0, Math.ceil(Math.min(...v))); j <= Math.min(ny - 1, Math.max(...v)); j++) for (let i = Math.max(0, Math.ceil(Math.min(...u))); i <= Math.min(nx - 1, Math.max(...u)); i++) {
        const a = ((u[1] - i) * (v[2] - j) - (u[2] - i) * (v[1] - j)) / area, b = ((u[2] - i) * (v[0] - j) - (u[0] - i) * (v[2] - j)) / area, c = 1 - a - b;
        if (a >= -1e-4 && b >= -1e-4 && c >= -1e-4) put(i, j, a * over[0] + b * over[1] + c * over[2]);
      }
    }
  }
}
const REACH = [0.8, 2, 4.5, 9], LAMP = [-0.42, 0.34, 0.84], STEPS = 9;
/** How much light gets to the top of whatever stands at each cell, 0 to 1: less beside what is higher, and less behind it from the lamp (`lamp`: unless the lamps throw shadows of their own). */
export function lightOn(r: Relief, side: 0 | 1, lamp = true): Float32Array {
  const { nx, ny, cell } = r, map = r.high[side], out = new Float32Array(nx * ny).fill(1);
  if (!map.some((h) => h > 0)) return out;
  const at = (i: number, j: number): number => map[Math.min(ny - 1, Math.max(0, Math.round(j))) * nx + Math.min(nx - 1, Math.max(0, Math.round(i)))];
  const ways = Array.from({ length: 8 }, (_, k) => [Math.cos(k * Math.PI / 4), Math.sin(k * Math.PI / 4)]);
  for (let j = 0; j < ny; j++) for (let i = 0; i < nx; i++) {
    const z = map[j * nx + i] + cell * 0.5;
    let shut = 0;
    for (const [x, y] of ways) {
      let most = 0;
      for (const d of REACH) { const up = at(i + x * d / cell, j + y * d / cell) - z; if (up > 0) most = Math.max(most, up * up / (up * up + d * d)); }
      shut += most / 8;
    }
    let dark = 0;
    if (lamp) for (let k = 0, d = 0.4; k < STEPS; k++, d *= 1.6) dark = Math.max(dark, Math.min(1, (at(i + LAMP[0] * d / cell, j + LAMP[1] * d / cell) - z - LAMP[2] * d) / (0.2 + 0.25 * d)));
    out[j * nx + i] = (1 - 0.85 * shut) * (1 - 0.6 * dark);
  }
  return out;
}
/** What the shader reads, four numbers a cell: the front's height and light, and the back's. */
export function packRelief(r: Relief, lamp = true): Float32Array {
  const d = new Float32Array(r.nx * r.ny * 4), light = [lightOn(r, 0, lamp), lightOn(r, 1, lamp)];
  for (let c = 0; c < r.nx * r.ny; c++) for (const s of [0, 1]) { d[c * 4 + s * 2] = r.high[s][c]; d[c * 4 + s * 2 + 1] = light[s][c]; }
  return d;
}
