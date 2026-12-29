// The 3D page's studio, on a GPU with room for it: the web view's moving picture (web/src/viewers/moving.ts, solid3d.ts) and its traced one (trace3d.ts), with the
// same lamps (studio-light.ts), surfaces (surface.ts, whose head says which numbers are measured and which supposed) and tone (tone.ts). solid.wgsl stays the
// picture of a slower machine, and raster.rs of one without a GPU. docs/viewer-materials.md.
const LAMPS: u32 = 5u;
const SHADES: u32 = 4u; // the lamps that throw a shadow, and straight down for what stands close over the table
const THROW: u32 = 3u;
const PI: f32 = 3.14159265;

struct Room {
  eye: vec4<f32>, right: vec4<f32>, up: vec4<f32>, fwd: vec4<f32>,
  lens: vec4<f32>,  // tan of half the view's height, its width over its height, the near plane, the side of the board that is seen (1 over, -1 under)
  size: vec4<f32>,  // the picture's width and height, the table's height, how far the board reaches
  top: vec4<f32>, bottom: vec4<f32>, open: vec4<f32>, // the backdrop as light; what a white card on the table gives back
  blur: vec4<f32>,  // the lens' radius and what it is sharp at; 1: corners and mirrors; 1: the tracer's heat
  lamp_at: array<vec4<f32>, 5>, lamp_right: array<vec4<f32>, 5>, lamp_up: array<vec4<f32>, 5>, lamp_light: array<vec4<f32>, 5>, falls: array<vec4<f32>, 5>,
  shade_at: array<mat4x4<f32>, 4>, shade_span: array<vec4<f32>, 4>, // what a map is across and deep, mm
  smoke: array<vec4<f32>, 6>, burned: array<vec4<f32>, 6>, // where a plume begins and how wide it is there; how long it has burned (0: none), and the clock
}
// what: 0 the view, 1 the table's mirror, 2 a shadow map (which one in `n`); only: 0 what is at rest, 1 what is fading in
struct Leg { what: u32, only: u32, n: u32, wide: u32, corner: vec2<u32>, count: u32, spare: u32 }
var<storage, read> room: Room;
var<uniform> leg: Leg;

var<storage, read> heat: array<f32>;

// ---- the studio
fn soften(q: vec2<f32>) -> f32 { let r = max(0.0, 1.0 - dot(q, q) * 0.5); return 0.45 + 0.75 * r * r; }
fn room_at(d: vec3<f32>) -> vec3<f32> {
  let z = d.z * room.lens.w; let side = vec3<f32>(0.16, 0.175, 0.20);
  if (z > 0.0) { return mix(side, vec3<f32>(0.36, 0.39, 0.44), z); }
  return mix(side, vec3<f32>(0.10, 0.10, 0.105), min(1.0, -z * 2.0));
}
// a lamp's light in a direction, and in w how likely the lamp's own sampling was to choose it, a steradian
fn lamp_in(i: u32, d: vec3<f32>) -> vec4<f32> {
  let c = dot(d, room.lamp_at[i].xyz);
  if (c <= 0.05) { return vec4<f32>(0.0); }
  let h = vec2<f32>(room.lamp_right[i].w, room.lamp_up[i].w);
  let q = vec2<f32>(dot(d, room.lamp_right[i].xyz), dot(d, room.lamp_up[i].xyz)) / h / c;
  if (max(abs(q.x), abs(q.y)) > 1.0) { return vec4<f32>(0.0); }
  return vec4<f32>(room.lamp_light[i].xyz * soften(q), 1.0 / (4.0 * h.x * h.y * c * c * c));
}
// a lamp mirrored in a surface that is not quite smooth: its shape with soft edges, and dimmer the wider it is spread
fn mirrored(i: u32, R: vec3<f32>, rough: f32) -> f32 {
  let c = dot(R, room.lamp_at[i].xyz);
  if (c <= 0.02) { return 0.0; }
  let h = vec2<f32>(room.lamp_right[i].w, room.lamp_up[i].w); let w = vec2<f32>(0.03 + 1.1 * rough * rough);
  let q = abs(vec2<f32>(dot(R, room.lamp_right[i].xyz), dot(R, room.lamp_up[i].xyz)) / c);
  let lies = 1.0 - smoothstep(max(h - w, vec2<f32>(0.0)), h + w, q); let dim = min(vec2<f32>(1.0), h / (h + w * 0.5));
  return lies.x * lies.y * dim.x * dim.y * soften(min(q / h, vec2<f32>(1.0)) * 0.8);
}
fn hash_at(p: vec2<f32>) -> f32 { return fract(52.9829189 * fract(dot(p, vec2<f32>(0.06711056, 0.00583715)))); }

// ---- what a surface is to light
struct Skin {
  base: vec3<f32>,  // what a body gives back from inside itself, or a metal's own mirror
  metal: f32, rough: f32, coat: f32, grain: f32, through: f32, f0: f32,
  mask: f32,        // solder mask: how much of what is under it it hides (0: not mask)
  soft: f32,        // how far light goes in a body before it comes out, mm
}
fn n31(c: vec3<i32>) -> f32 {
  var h = (u32(c.x) * 73856093u) ^ (u32(c.y) * 19349663u) ^ (u32(c.z) * 83492791u);
  h = (h ^ (h >> 13u)) * 1274126177u;
  return f32((h ^ (h >> 16u)) & 65535u) / 65535.0;
}
// procedural noise, and its slope in yzw
fn noise(p: vec3<f32>) -> vec4<f32> {
  let i = vec3<i32>(floor(p)); let f = p - floor(p); let u = f * f * (3.0 - 2.0 * f); let du = 6.0 * f * (1.0 - f);
  let a = n31(i); let b = n31(i + vec3<i32>(1, 0, 0)); let c = n31(i + vec3<i32>(0, 1, 0)); let d = n31(i + vec3<i32>(1, 1, 0));
  let e = n31(i + vec3<i32>(0, 0, 1)); let g = n31(i + vec3<i32>(1, 0, 1)); let h = n31(i + vec3<i32>(0, 1, 1)); let k = n31(i + vec3<i32>(1, 1, 1));
  let k1 = b - a; let k2 = c - a; let k3 = e - a; let k4 = a - b - c + d; let k5 = a - c - e + h; let k6 = a - b - e + g; let k7 = -a + b + c - d + e - g - h + k;
  return vec4<f32>(a + k1 * u.x + k2 * u.y + k3 * u.z + k4 * u.x * u.y + k5 * u.y * u.z + k6 * u.z * u.x + k7 * u.x * u.y * u.z,
    du * vec3<f32>(k1 + k4 * u.y + k6 * u.z + k7 * u.y * u.z, k2 + k5 * u.z + k4 * u.x + k7 * u.z * u.x, k3 + k6 * u.x + k5 * u.y + k7 * u.x * u.y));
}
const GOLD = vec3<f32>(1.0, 0.737, 0.363);
const COPPER = vec3<f32>(0.857, 0.479, 0.322); // (its own mirror, browned by the air)
const TIN = vec3<f32>(0.828, 0.828, 0.828);
fn mirror_of(c: vec3<f32>, rough: f32) -> vec3<f32> {
  let hi = max(c.r, max(c.g, c.b)); let lo = min(c.r, min(c.g, c.b));
  if (hi - lo > hi * 0.18) { if (c.g > c.r * 0.55) { return GOLD; } return COPPER; }
  if (rough > 0.40) { return vec3<f32>(0.531, 0.514, 0.494); }
  if (rough > 0.33) { return vec3<f32>(0.907, 0.916, 0.922); }
  return TIN;
}
// c: the model's colour, hides: how much it hides; look: the hub's word, 0 when it said none
fn skin_of(c: vec3<f32>, hides: f32, look: u32) -> Skin {
  var s = Skin(c, 0.0, 0.55, 0.0, 0.0, 0.0, 0.0426, 0.0, 0.0);
  let hi = max(c.r, max(c.g, c.b)); let lo = min(c.r, min(c.g, c.b));
  if (look != 0u) {
    s.rough = f32(look >> 11u) / 31.0;
    s.metal = select(0.0, 1.0, ((look >> 8u) & 7u) > 3u);
    s.coat = f32((look >> 5u) & 7u) / 7.0; s.grain = f32((look >> 3u) & 3u) / 3.0; s.through = f32(look & 7u) / 7.0;
    if (s.metal > 0.5) { s.base = mirror_of(c, s.rough); }
    else if (s.through == 0.0) {
      let ceramic = s.grain < 0.5 && s.coat > 0.2 && s.coat < 0.4;
      s.f0 = select(0.0512, 0.0773, ceramic);
      // a pale plastic or a ceramic lets light a little way in; a black compound does not
      if (s.grain < 0.9) { s.soft = select(0.22, 0.10, ceramic) * smoothstep(0.03, 0.30, hi); }
    }
    return s;
  }
  if (hides < 0.999 && lo < 0.85) { s.mask = hides; s.rough = 0.24; s.coat = 1.0; return s; }
  if (lo > 0.80) { s.rough = 0.62; return s; } // ink
  let gold = c.r > 0.18 && c.g > c.r * 0.50 && c.g < c.r * 1.02 && c.b < c.g * 0.50;
  let copper = c.r > 0.22 && c.g > c.r * 0.22 && c.g <= c.r * 0.50 && c.b < c.g * 0.50;
  let grey = hi - lo < hi * 0.16 && lo > 0.18;
  if (gold || copper || grey) { s.metal = 1.0; s.rough = select(0.26, 0.20, gold); s.base = select(select(TIN, COPPER, copper), GOLD, gold); return s; }
  if (hi < 0.12 && hi - lo < max(0.015, hi * 0.45)) { s.rough = 0.60; s.grain = 1.0; } else { s.rough = 0.66; s.grain = 0.5; }
  return s;
}
struct Worn { s: Skin, N: vec3<f32> }
// what no surface is without: the grain of a mould, the ripple of a mask that ran before it set, the drag of a tool on a metal, a hand's touch.
// near: 1 close by, 0 where it would be under a pixel
fn worn(was: Skin, n: vec3<f32>, p: vec3<f32>, near: f32) -> Worn {
  var s = was; var N = n;
  let slow = noise(p * 0.55); let mid = noise(p * 2.3 + 7.0); let hand = (slow.x - 0.5) * 0.7 + (mid.x - 0.5) * 0.5;
  if (s.metal > 0.5) {
    s.rough = clamp(s.rough * (1.0 + 0.5 * hand), 0.05, 1.0);
    N = normalize(N + noise(p * vec3<f32>(3.1, 3.1, 1.2)).yzw * 0.030 + noise(p * vec3<f32>(26.0, 5.0, 26.0)).yzw * 0.018 * near);
    s.base *= 0.97 + 0.05 * mid.x;
  } else if (s.mask > 0.0) {
    s.rough = clamp(s.rough * (1.0 + 0.3 * hand), 0.05, 1.0);
    N = normalize(N + noise(p * 0.8).yzw * 0.004 + noise(p * 7.0).yzw * 0.008 * near);
  } else {
    s.rough = clamp(s.rough * (1.0 + 0.35 * hand), 0.08, 1.0);
    if (s.grain > 0.0) {
      let g = noise(p / 0.045); let h = noise(p / 0.11 + 3.0);
      N = normalize(N + (g.yzw * 0.13 + h.yzw * 0.10) * s.grain * near);
      s.base *= 1.0 + (g.x - 0.5) * 0.28 * s.grain * near;
    }
    s.base *= 0.95 + 0.10 * slow.x;
  }
  return Worn(s, N);
}

// ---- from light to the screen: Khronos' PBR Neutral and a little contrast
fn as_srgb(c: vec3<f32>) -> vec3<f32> { return select(1.055 * pow(max(c, vec3<f32>(1e-6)), vec3<f32>(1.0 / 2.4)) - 0.055, 12.92 * c, c <= vec3<f32>(0.0031308)); }
fn as_linear(c: vec3<f32>) -> vec3<f32> { return select(pow((max(c, vec3<f32>(0.0)) + 0.055) / 1.055, vec3<f32>(2.4)), c / 12.92, c <= vec3<f32>(0.04045)); }
fn toned(light: vec3<f32>) -> vec3<f32> {
  var c = max(light, vec3<f32>(0.0));
  let x = min(c.r, min(c.g, c.b)); c -= select(0.04, x - 6.25 * x * x, x < 0.08);
  let peak = max(c.r, max(c.g, c.b));
  if (peak >= 0.76) {
    let to = 1.0 - 0.0576 / (peak + 0.24 - 0.76);
    c = mix(c * to / peak, vec3<f32>(to), 1.0 - 1.0 / (0.15 * (peak - to) + 1.0));
  }
  let s = as_srgb(c);
  return mix(s, s * s * (3.0 - 2.0 * s), 0.22);
}
// the light that comes out as a colour of the screen, for a scale's colours to be what its key says
fn untoned(shown: vec3<f32>) -> vec3<f32> {
  let s = clamp(shown, vec3<f32>(0.0), vec3<f32>(0.98)); var c = s;
  for (var i = 0; i < 3; i++) { c -= (mix(c, c * c * (3.0 - 2.0 * c), 0.22) - s) / (0.78 + 1.32 * c * (1.0 - c)); }
  c = as_linear(c);
  let peak = max(c.r, max(c.g, c.b));
  if (peak > 0.76) { c *= (0.0576 / (1.0 - min(peak, 0.995)) + 0.52) / peak; }
  let x = min(c.r, min(c.g, c.b));
  return c + select(0.04, sqrt(max(x, 0.0) / 6.25) - x, x < 0.04);
}

// ---- the board's heat, as solid.wgsl reads it
fn face(i: u32, j: u32, at: u32) -> f32 { return heat[at + j * u32(heat[0]) + i]; }
fn board_rise(p: vec3<f32>) -> f32 {
  let last = vec2<f32>(heat[0] - 1.0, heat[1] - 1.0);
  let q = clamp(vec2<f32>(p.x - heat[2], -p.y - heat[3]) / heat[4] - 0.5, vec2<f32>(0.0), last);
  let a = vec2<u32>(q); let b = min(a + 1u, vec2<u32>(last)); let f = q - vec2<f32>(a);
  var at = 8u + u32(heat[7]) * 3u;
  if (p.z <= heat[5]) { at += u32(heat[0]) * u32(heat[1]); }
  return mix(mix(face(a.x, a.y, at), face(b.x, a.y, at), f.x), mix(face(a.x, b.y, at), face(b.x, b.y, at), f.x), f.y);
}
fn layered(at: u32, z: f32) -> f32 {
  let q = clamp(clamp((z - heat[at]) / heat[at + 1u], 0.0, 1.0) * 6.0 - 0.5, 0.0, 5.0);
  let k = min(u32(q), 4u);
  return mix(heat[at + 2u + k], heat[at + 3u + k], q - f32(k));
}
fn row_of(group: u32) -> u32 { // where a part's numbers are in `heat`; 0: the board
  let part = group >> 16u;
  if (heat[0] <= 0.0 || part == 0u) { return 0u; }
  return u32(heat[8u + u32(heat[7]) * 3u + u32(heat[0]) * u32(heat[1]) * 2u + (group & 0xffffu)]) + (part - 1u) * 8u;
}
fn rise_of(p: vec3<f32>, row: u32) -> f32 { if (row == 0u) { return board_rise(p); } return layered(row, p.z); }
fn shade(k: u32) -> vec3<f32> { return vec3<f32>(heat[8u + k * 3u], heat[9u + k * 3u], heat[10u + k * 3u]); }
fn scale_at(rise: f32) -> vec3<f32> {
  let q = clamp(rise / heat[6], 0.0, 1.0) * (heat[7] - 1.0); let k = min(u32(q), u32(heat[7]) - 2u);
  return mix(shade(k), shade(k + 1u), q - f32(k));
}
