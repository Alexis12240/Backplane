/** The studio the 3D view stands in: lamps far enough away to be directions, over a dim room. The traced picture (trace3d.ts) and the moving view
 * (solid3d.ts) are lit by the same one. Its shape and its strengths are a photographer's choice, not a measurement. The board is seen from over it
 * or from under it, and the lamps are on the side that is looked at. */
export interface Lamp { /** where its middle is, z up */ at: [number, number, number]; /** half its width and height, a unit away */ half: [number, number]; light: [number, number, number] }
export const LAMPS: Lamp[] = [
  { at: [-0.86, -0.02, 0.62], half: [0.36, 0.30], light: [12.4, 11.7, 10.7] }, // the key: a warm softbox at the board's left
  { at: [0.86, 0.30, 0.40], half: [0.12, 0.52], light: [4.6, 5.4, 6.4] }, // a cool strip at its right, the long line in what is round
  { at: [-0.25, 0.95, 0.20], half: [0.80, 0.09], light: [3.4, 3.6, 4.0] }, // a low one behind, that draws the edges
  { at: [-0.30, 0.66, 0.60], half: [0.42, 0.24], light: [0.8, 0.86, 0.95] }, // a wide dim card behind and over, whose sheen shows a board is glossy
  { at: [0.10, -0.55, 0.90], half: [0.34, 0.16], light: [2.2, 2.2, 2.2] }, // a small fill from over the front
];
export const ROOM = { over: [0.36, 0.39, 0.44], side: [0.16, 0.175, 0.20], under: [0.10, 0.10, 0.105] } as const;
export const LAMP_COUNT = LAMPS.length;

type V3 = [number, number, number];
const unit = (v: readonly number[]): V3 => { const l = Math.hypot(v[0], v[1], v[2]) || 1; return [v[0] / l, v[1] / l, v[2] / l]; };
const cross = (a: V3, b: V3): V3 => [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
export interface Rig { at: Float32Array; right: Float32Array; up: Float32Array; light: Float32Array; /** what each lamp gives a card that faces it */ falls: Float32Array; /** what a white card lying on the table gives back, over its light when nothing stands in the way */ open: V3 }
/** The lamps as the shaders read them. `side`: 1 over the board, -1 under it. */
export function rig(side: 1 | -1): Rig {
  const n = LAMPS.length, r: Rig = { at: new Float32Array(n * 3), right: new Float32Array(n * 4), up: new Float32Array(n * 4), light: new Float32Array(n * 3), falls: new Float32Array(n * 3), open: [0, 0, 0] };
  LAMPS.forEach((l, i) => {
    const d = unit([l.at[0], l.at[1], l.at[2] * side]), x = unit(cross([0, 0, 1], d)), y = cross(d, x);
    r.at.set(d, i * 3); r.right.set([...x, l.half[0]], i * 4); r.up.set([...y, l.half[1]], i * 4); r.light.set(l.light, i * 3);
    // the lamp's share: its light times the cosine over its solid angle
    const S = 24;
    for (let a = 0; a < S; a++) for (let b = 0; b < S; b++) {
      const u = ((a + 0.5) / S * 2 - 1) * l.half[0], v = ((b + 0.5) / S * 2 - 1) * l.half[1], q = [0, 1, 2].map((k) => d[k] + x[k] * u + y[k] * v), len = Math.hypot(...q);
      const w = (4 * l.half[0] * l.half[1] / (S * S)) / len ** 3 * soften(u / l.half[0], v / l.half[1]), up = Math.max(0, side * q[2] / len);
      for (let k = 0; k < 3; k++) { r.open[k] += l.light[k] * w * up / Math.PI; r.falls[i * 3 + k] += l.light[k] * w / len; }
    }
  });
  // the room's: over and side go into each other evenly with the height
  for (let k = 0; k < 3; k++) { let s = 0; for (let i = 0; i < 64; i++) { const z = (i + 0.5) / 64; s += (ROOM.side[k] + (ROOM.over[k] - ROOM.side[k]) * z) * 2 * z / 64; } r.open[k] += s; }
  return r;
}
/** A softbox is brighter in the middle than at its rim. The same in the shader. */
const soften = (u: number, v: number): number => 0.45 + 0.75 * Math.max(0, 1 - (u * u + v * v) / 2) ** 2;

/** The studio in a shader: `room` without the lamps, `lampsAt` theirs, and one of them picked for a sample. */
export const STUDIO_GLSL = `
uniform vec3 uLampAt[${LAMP_COUNT}];
uniform vec4 uLampRight[${LAMP_COUNT}];
uniform vec4 uLampUp[${LAMP_COUNT}];
uniform vec3 uLampLight[${LAMP_COUNT}];
uniform float uSide; // 1: the lamps are over the board, -1: under it
float soften(vec2 q) { float r = max(0.0, 1.0 - dot(q, q) * 0.5); return 0.45 + 0.75 * r * r; }
vec3 room(vec3 d) {
  float z = d.z * uSide;
  vec3 side = vec3(${ROOM.side.join(", ")});
  return z > 0.0 ? mix(side, vec3(${ROOM.over.join(", ")}), z) : mix(side, vec3(${ROOM.under.join(", ")}), min(1.0, -z * 2.0));
}
// a lamp's light in a direction, and in w how likely the lamp's own sampling was to choose it, a steradian
vec4 lampAt(int i, vec3 d) {
  float c = dot(d, uLampAt[i]);
  if (c <= 0.05) return vec4(0.0);
  vec2 q = vec2(dot(d, uLampRight[i].xyz) / uLampRight[i].w, dot(d, uLampUp[i].xyz) / uLampUp[i].w) / c;
  if (max(abs(q.x), abs(q.y)) > 1.0) return vec4(0.0);
  return vec4(uLampLight[i] * soften(q), 1.0 / (4.0 * uLampRight[i].w * uLampUp[i].w * c * c * c));
}
`;
/** Sets the studio's uniforms on the program in use. */
export function putRig(gl: WebGL2RenderingContext, prog: WebGLProgram, r: Rig, side: number): void {
  const u = (n: string) => gl.getUniformLocation(prog, n);
  gl.uniform3fv(u("uLampAt"), r.at); gl.uniform4fv(u("uLampRight"), r.right); gl.uniform4fv(u("uLampUp"), r.up); gl.uniform3fv(u("uLampLight"), r.light);
  gl.uniform1f(u("uSide"), side);
}
