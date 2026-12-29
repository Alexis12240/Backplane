/** What a surface is to light, for the traced picture (trace3d.ts) and the moving view (solid3d.ts) alike: read from the look the hub gave it
 * (mesh-worker.ts decodeLooks), or from its colour alone.
 *
 * Measured, from refractiveindex.info (public domain), as linear sRGB under an equal-energy light, docs/viewer-materials.md "Where the numbers are from":
 *   gold and copper: Johnson and Christy 1972; aluminium: Rakic 1995; iron: Johnson and Christy 1974; tin: Golovashkin and Motulevich 1964, whose
 *   nearest figure to what is seen is at 730 nm. A plain plastic is polycarbonate, n 1.585 (Sultanova 2009); glass N-BK7, n 1.517 (SCHOTT);
 *   ceramic alumina, n 1.77 (Malitson and Dodge 1972).
 * Supposed: the lens, the coats and the solder mask at n 1.52, and every roughness, grain and depth light goes to. */
export const METALS = { gold: [1.0, 0.737, 0.363], copper: [0.952, 0.63, 0.519], aluminium: [0.907, 0.916, 0.922], steel: [0.531, 0.514, 0.494], tin: [0.828, 0.828, 0.828] } as const;
/** Light given back head on by a clear body of that index in air. */
export const back = (n: number): number => ((n - 1) / (n + 1)) ** 2;
const v3 = (c: readonly number[]): string => `vec3(${c.map((x) => x.toFixed(3)).join(", ")})`;

/** Supposed: what air has done to bare copper, on its way from its own mirror to brown. */
const AIRED = [0.90, 0.76, 0.62];
export const SURFACE_GLSL = `
struct Skin {
  vec3 base;     // what a body gives back from inside itself, or a metal's own mirror
  float metal, rough, coat, grain, through, f0;
  float mask;    // solder mask: how much of what is under it it hides (0: not mask)
  float soft;    // how far light goes in a body before it comes out, mm
};
float n31(ivec3 c) {
  uint h = uint(c.x) * 73856093u ^ uint(c.y) * 19349663u ^ uint(c.z) * 83492791u;
  h = (h ^ (h >> 13)) * 1274126177u;
  return float((h ^ (h >> 16)) & 65535u) / 65535.0;
}
// procedural noise, and its slope in yzw
vec4 noise(vec3 p) {
  ivec3 i = ivec3(floor(p));
  vec3 f = p - floor(p), u = f * f * (3.0 - 2.0 * f), du = 6.0 * f * (1.0 - f);
  float a = n31(i), b = n31(i + ivec3(1, 0, 0)), c = n31(i + ivec3(0, 1, 0)), d = n31(i + ivec3(1, 1, 0));
  float e = n31(i + ivec3(0, 0, 1)), g = n31(i + ivec3(1, 0, 1)), h = n31(i + ivec3(0, 1, 1)), k = n31(i + ivec3(1, 1, 1));
  float k1 = b - a, k2 = c - a, k3 = e - a, k4 = a - b - c + d, k5 = a - c - e + h, k6 = a - b - e + g, k7 = -a + b + c - d + e - g - h + k;
  return vec4(a + k1 * u.x + k2 * u.y + k3 * u.z + k4 * u.x * u.y + k5 * u.y * u.z + k6 * u.z * u.x + k7 * u.x * u.y * u.z,
    du * vec3(k1 + k4 * u.y + k6 * u.z + k7 * u.y * u.z, k2 + k5 * u.z + k4 * u.x + k7 * u.z * u.x, k3 + k6 * u.x + k5 * u.y + k7 * u.x * u.y));
}
vec3 mirrorOf(vec3 c, float rough) {
  float hi = max(c.r, max(c.g, c.b)), lo = min(c.r, min(c.g, c.b));
  if (hi - lo > hi * 0.18) return c.g > c.r * 0.55 ? ${v3(METALS.gold)} : ${v3(METALS.copper.map((x, i) => x * AIRED[i]))};
  return rough > 0.40 ? ${v3(METALS.steel)} : rough > 0.33 ? ${v3(METALS.aluminium)} : ${v3(METALS.tin)};
}
// col: the model's colour, linear, and how much it hides; look: the hub's word, 0 when it said none
Skin skinOf(vec4 col, uint look) {
  Skin s;
  vec3 c = col.rgb;
  s.base = c; s.metal = 0.0; s.rough = 0.55; s.coat = 0.0; s.grain = 0.0; s.through = 0.0; s.f0 = ${back(1.52).toFixed(4)}; s.mask = 0.0; s.soft = 0.0;
  float hi = max(c.r, max(c.g, c.b)), lo = min(c.r, min(c.g, c.b));
  if (look != 0u) {
    s.rough = float(look >> 11) / 31.0;
    s.metal = float((look >> 8) & 7u) > 3.0 ? 1.0 : 0.0;
    s.coat = float((look >> 5) & 7u) / 7.0;
    s.grain = float((look >> 3) & 3u) / 3.0;
    s.through = float(look & 7u) / 7.0;
    if (s.metal > 0.5) s.base = mirrorOf(c, s.rough);
    else if (s.through == 0.0) {
      bool ceramic = s.grain < 0.5 && s.coat > 0.2 && s.coat < 0.4;
      s.f0 = ceramic ? ${back(1.77).toFixed(4)} : ${back(1.585).toFixed(4)};
      // a pale plastic or a ceramic lets light a little way in; a black compound does not
      s.soft = s.grain < 0.9 ? (ceramic ? 0.10 : 0.22) * smoothstep(0.03, 0.30, hi) : 0.0;
    }
    return s;
  }
  if (col.a < 0.999 && lo < 0.85) { s.mask = col.a; s.rough = 0.24; s.coat = 1.0; return s; }
  if (lo > 0.80) { s.rough = 0.62; return s; } // ink
  bool gold = c.r > 0.18 && c.g > c.r * 0.50 && c.g < c.r * 1.02 && c.b < c.g * 0.50;
  bool copper = c.r > 0.22 && c.g > c.r * 0.22 && c.g <= c.r * 0.50 && c.b < c.g * 0.50;
  bool grey = hi - lo < hi * 0.16 && lo > 0.18;
  if (gold || copper || grey) { s.metal = 1.0; s.rough = gold ? 0.20 : 0.26; s.base = gold ? ${v3(METALS.gold)} : copper ? ${v3(METALS.copper.map((x, i) => x * AIRED[i]))} : ${v3(METALS.tin)}; return s; }
  if (hi < 0.12 && hi - lo < max(0.015, hi * 0.45)) { s.rough = 0.60; s.grain = 1.0; }
  else { s.rough = 0.66; s.grain = 0.5; }
  return s;
}
// what no surface is without: the grain of a mould, the ripple of a mask that ran before it set, the drag of a tool on a metal, a hand's touch.
// near: 1 close by, 0 where it would be under a pixel
void wear(inout Skin s, inout vec3 N, vec3 p, float near) {
  vec4 slow = noise(p * 0.55), mid = noise(p * 2.3 + 7.0);
  float touch = (slow.x - 0.5) * 0.7 + (mid.x - 0.5) * 0.5;
  if (s.metal > 0.5) {
    s.rough = clamp(s.rough * (1.0 + 0.5 * touch), 0.05, 1.0);
    N = normalize(N + (noise(p * vec3(3.1, 3.1, 1.2)).yzw * 0.030 + noise(p * vec3(26.0, 5.0, 26.0)).yzw * 0.018 * near));
    s.base *= 0.97 + 0.05 * mid.x;
  } else if (s.mask > 0.0) {
    s.rough = clamp(s.rough * (1.0 + 0.3 * touch), 0.05, 1.0);
    N = normalize(N + noise(p * 0.8).yzw * 0.004 + noise(p * 7.0).yzw * 0.008 * near);
  } else {
    s.rough = clamp(s.rough * (1.0 + 0.35 * touch), 0.08, 1.0);
    if (s.grain > 0.0) {
      vec4 g = noise(p / 0.045), h = noise(p / 0.11 + 3.0);
      N = normalize(N + (g.yzw * 0.13 + h.yzw * 0.10) * s.grain * near);
      s.base *= 1.0 + (g.x - 0.5) * 0.28 * s.grain * near;
    }
    s.base *= 0.95 + 0.10 * slow.x;
  }
}
`;
