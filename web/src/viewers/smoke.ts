/** Smoke over a part that has passed its limit in the heat film (solid3d.ts `setHeat`): a sign that says which one and from when, as a volume the light goes
 * through, with sparks. It is a drawing, not a calculation: a part over its limit need not smoke, and nothing here says how it would. The film's bar says so.
 * The desktop's is native/gpui/src/viewers/raystudio_moving.wgsl `smoke`. */
import type { HeatFilm } from "./heat-data";
import { PLAYS } from "./heat-data";

export const PLUMES = 6;
/** What the shader is told: where each plume begins and how wide it is there, how long it has burned, and the clock. */
export interface Smoke { at: Float32Array; age: Float32Array; many: number; clock: number }
export interface Box { low: ArrayLike<number>; high: ArrayLike<number> }

/** The film's own clock, s of its playing: most of the simulated time is late, so it goes with the root of it (heat-film.ts `secondsAt`). It stands still with the bar. */
export const clockAt = (film: HeatFilm, s: number): number => PLAYS * Math.sqrt(Math.max(0, s) / Math.max(film.at[film.at.length - 1] ?? 1, 1e-6));

/** The plumes at an instant: the parts past a limit by then, first the first, that stand on the side that is seen. `box`: where a part is, or nothing yet. */
export function smokeAt(film: HeatFilm, s: number, side: 1 | -1, mid: number, box: (ref: string) => Box | null): Smoke {
  const out: Smoke = { at: new Float32Array(PLUMES * 4), age: new Float32Array(PLUMES), many: 0, clock: clockAt(film, s) }, seen = new Set<string>();
  for (const e of film.events) {
    if (e.kind !== "limit" || e.at > s || seen.has(e.ref) || out.many >= PLUMES) continue;
    seen.add(e.ref);
    const b = box(e.ref);
    if (!b) continue;
    // (the box alone would take a part with long pins for one on the other side)
    const back = film.bodies?.[e.ref]?.back ?? b.high[2] - mid < mid - b.low[2];
    if (back === side > 0) continue;
    const age = out.clock - clockAt(film, e.at);
    if (age <= 0) continue;
    const wide = Math.min(b.high[0] - b.low[0], b.high[1] - b.low[1]);
    out.at.set([(b.low[0] + b.high[0]) / 2, (b.low[1] + b.high[1]) / 2, side > 0 ? b.high[2] : b.low[2], Math.min(5, Math.max(0.5, wide * 0.4))], out.many * 4);
    out.age[out.many++] = age;
  }
  return out;
}

// uSide, uReach, uOpen, uLampAt, hashAt, onScreen and uLens are moving.ts's
export const SMOKE_GLSL = `
uniform vec4 uSmoke[${PLUMES}];
uniform float uSmokeAge[${PLUMES}], uClock;
uniform int uSmokes;
float cell3(vec3 p) { p = fract(p * vec3(0.1031, 0.1030, 0.0973)); p += dot(p, p.yxz + 33.33); return fract((p.x + p.y) * p.z); }
float puff(vec3 p) {
  vec3 i = floor(p), f = p - i; f = f * f * (3.0 - 2.0 * f);
  return mix(mix(mix(cell3(i), cell3(i + vec3(1, 0, 0)), f.x), mix(cell3(i + vec3(0, 1, 0)), cell3(i + vec3(1, 1, 0)), f.x), f.y),
    mix(mix(cell3(i + vec3(0, 0, 1)), cell3(i + vec3(1, 0, 1)), f.x), mix(cell3(i + vec3(0, 1, 1)), cell3(i + vec3(1, 1, 1)), f.x), f.y), f.z);
}
float tall(int i) { return uReach * 0.42 * (1.0 - exp(-uSmokeAge[i] * 0.55)) + 0.01; }
float wideAt(int i, float h) { return uSmoke[i].w * 0.7 + h * 0.19; }
vec2 drift(int i, float h) { float l = uReach * 0.12, s = float(i) * 17.0; return (vec2(puff(vec3(h / l - uClock * 0.5, s, 1.5)), puff(vec3(h / l - uClock * 0.5, s, 8.5))) - 0.5) * h * 0.95; }
// how much of the light a millimetre of it takes
float thick(vec3 p, int i, bool fine) {
  vec3 d = p - uSmoke[i].xyz; float h = d.z * uSide, top = tall(i);
  if (h < 0.0 || h > top) return 0.0;
  float r = wideAt(i, h); vec2 o = d.xy - drift(i, h); float q = dot(o, o) / (r * r);
  if (q > 2.5) return 0.0;
  vec3 at = vec3(o, h - uClock * uReach * 0.075) / (uSmoke[i].w * 0.55 + h * 0.13 + uReach * 0.012) + float(i) * 7.0;
  // (its curls grow with it, slowly enough that they are not seen to stretch)
  float n = puff(at) * 0.6 + puff(at * 2.1 + 5.0) * (fine ? 0.28 : 0.4); if (fine) n += puff(at * 4.3 + 11.0) * 0.12;
  float body = smoothstep(0.26 + 0.22 * h / top, 1.0, exp(-q * 1.2) * (0.10 + 1.55 * n));
  return body * 2.7 / r * (1.0 - smoothstep(0.25, 1.0, h / top)) * min(1.0, uSmokeAge[i] * 0.8);
}
// what is seen at \`far\` along the way, through the smoke before it
vec3 smoked(vec3 c, vec3 way, float far, float dither) {
  for (int i = 0; i < uSmokes; i++) {
    vec3 base = uSmoke[i].xyz; float top = tall(i), R = wideAt(i, top) * 1.6 + top * 0.48;
    vec2 o = uEye.xy - base.xy; float a = max(dot(way.xy, way.xy), 1e-6), b = dot(o, way.xy), k = b * b - a * (dot(o, o) - R * R);
    if (k > 0.0) {
      float t0 = (-b - sqrt(k)) / a, t1 = (-b + sqrt(k)) / a, z0 = (base.z - uEye.z) / way.z, z1 = (base.z + uSide * top - uEye.z) / way.z;
      t0 = max(max(t0, min(z0, z1)), 0.0); t1 = min(min(t1, max(z0, z1)), far);
      if (t1 > t0) {
        float dt = (t1 - t0) / 42.0, mm = dt * length(way), left = 1.0; vec3 sum = vec3(0.0);
        for (int s = 0; s < 42; s++) {
          vec3 p = uEye + way * (t0 + (float(s) + dither) * dt); float x = thick(p, i, true);
          if (x < 1e-4) continue;
          float r = wideAt(i, (p.z - base.z) * uSide), lit = exp(-(thick(p + uLampAt[0] * r * 0.45, i, false) + thick(p + uLampAt[0] * r * 1.1, i, false)) * r * 0.9), stops = 1.0 - exp(-x * mm);
          sum += left * stops * uOpen * vec3(0.62, 0.63, 0.66) * (0.26 + 0.74 * lit); left *= 1.0 - stops;
          if (left < 0.02) break;
        }
        c = c * left + sum;
      }
    }
    for (int s = 0; s < 9; s++) { // sparks: each a while on its way up, then again from another place
      vec2 seed = vec2(float(s) * 3.7 + float(i) * 11.0, 5.3); float w = uClock * (0.45 + 0.5 * hashAt(seed)) + hashAt(seed + 2.0), life = fract(w), n = floor(w);
      if (life * 1.6 > uSmokeAge[i]) continue;
      float h = top * 0.75 * life, turn = 6.2831853 * hashAt(seed + n * 1.7);
      vec3 p = base + vec3(drift(i, h) + vec2(cos(turn + life * 5.0), sin(turn + life * 5.0)) * wideAt(i, h) * 0.8, h * uSide); float z; vec2 at = onScreen(p, z);
      if (z <= 0.0 || z > far) continue;
      vec2 off = (vUv - at) * vec2(uLens.y, 1.0) * 2.0 * uLens.x * z; float size = uReach * 0.0011 * (1.3 - life);
      c += vec3(9.0, 2.6, 0.5) * exp(-dot(off, off) / (size * size)) * (1.0 - life) * (1.0 - life);
    }
  }
  return c;
}
`;
