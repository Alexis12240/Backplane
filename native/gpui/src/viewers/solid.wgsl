// The 3D page's GPU shader. Colours are linear light, as the wire's are: the target is sRGB, so the one transfer is the hardware's, once, after blending and the MSAA resolve.
// The material model is the phones' and the old web viewer's (solid-materials.js, PlotShaders.swift): the wire has colours only, so roughness, metalness and coat are estimated
// from the colour. raster.rs is the same model in Rust; the test `gpu_and_cpu_agree` holds them together.
struct Params { eye: vec4<f32>, right: vec4<f32>, up: vec4<f32>, fwd: vec4<f32>, proj: vec4<f32>, bg: vec4<f32>, bg2: vec4<f32> }
var<uniform> params: Params;
// group: the fade group, and over it, in the high half, the part's place in its frame from 1 (0: none)
// nz: the normal's z and, over it, in the high half, what the surface is made of (solid.rs `Mesh::looks`; 0: not said)
struct Vert { px: f32, py: f32, pz: f32, nxy: u32, nz: u32, color: u32, group: u32 }
var<storage, read> verts: array<Vert>;
// each group's fade (a part model arriving fades in, 0 to 1); group 0 is the board, always 1
var<storage, read> fades: array<f32>;
// the board's heat (heatfilm.rs `pack`): columns (0: none), rows, left, top (mm, y down), a cell's size, the height between the faces, the scale's
// length (K), how many shades; the shades (sRGB); the front's rises and the back's; where each group's parts begin; the parts, eight numbers each
// (heatfilm.rs `Row`)
var<storage, read> heat: array<f32>;
// how high the parts stand over the board and the light between them (relief.rs `pack`); its first number is 0 when there is none
var<storage, read> relief: array<f32>;

struct Out {
  @invariant @builtin(position) clip: vec4<f32>,
  @location(0) p: vec3<f32>,
  @location(1) n: vec3<f32>,
  @location(2) @interpolate(flat) color: u32,
  @location(3) @interpolate(flat) fade: f32,
  @location(4) @interpolate(flat) at: u32, // where the part's numbers are in `heat`; 0: the board
  @location(5) @interpolate(flat) part: u32,
  @location(6) @interpolate(flat) look: u32,
}

@vertex fn vs_model(@builtin(vertex_index) i: u32) -> Out {
  let v = verts[i];
  let p = vec3<f32>(v.px, v.py, v.pz);
  let d = p - params.eye.xyz;
  // reversed z, far at infinity: 1 at the near plane, towards 0 far away, so the 40 micrometres between a board's layers stay apart at any zoom
  let z = dot(d, params.fwd.xyz);
  var o: Out;
  o.clip = vec4<f32>(dot(d, params.right.xyz) * params.proj.x, dot(d, params.up.xyz) * params.proj.y, params.proj.z, z);
  o.p = p;
  o.n = vec3<f32>(unpack2x16snorm(v.nxy), unpack2x16snorm(v.nz).x);
  o.color = v.color;
  o.look = v.nz >> 16u;
  o.fade = fades[v.group & 0xffffu];
  o.part = v.group >> 16u;
  o.at = 0u;
  if (heat[0] > 0.0 && o.part > 0u) {
    let groups = 8u + u32(heat[7]) * 3u + u32(heat[0]) * u32(heat[1]) * 2u;
    o.at = u32(heat[groups + (v.group & 0xffffu)]) + (o.part - 1u) * 8u;
  }
  return o;
}

@vertex fn vs_bg(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
  return vec4<f32>(f32(i & 1u) * 4.0 - 1.0, f32(i >> 1u) * 4.0 - 1.0, 0.0, 1.0);
}
// the background: a vertical gradient (top bg, bottom bg2.xyz) mixed in linear light over the target's height (bg2.w)
@fragment fn fs_bg(@builtin(position) at: vec4<f32>) -> @location(0) vec4<f32> { return vec4<f32>(mix(params.bg.xyz, params.bg2.xyz, clamp(at.y / params.bg2.w, 0.0, 1.0)), 1.0); }

const PI = 3.14159265;
fn estimate(c: vec3<f32>) -> vec3<f32> {
  let hi = max(c.r, max(c.g, c.b)); let lo = min(c.r, min(c.g, c.b));
  // Dark IC epoxy / molded black polymer
  if (hi < 0.12 && hi - lo < max(0.015, hi * 0.45)) { return vec3<f32>(0.52, 0.0, 0.18); }
  // White / cream silkscreen ink (crisp satin-matte)
  if (lo > 0.85) { return vec3<f32>(0.72, 0.0, 0.06); }
  // ENIG gold / brass (warm gleaming metal)
  if (c.r > 0.18 && c.g > c.r * 0.50 && c.g < c.r * 1.02 && c.b < c.g * 0.50) { return vec3<f32>(0.16, 0.96, 0.0); }
  // Bare / plated copper (reddish-orange metal)
  if (c.r > 0.22 && c.g > c.r * 0.22 && c.g <= c.r * 0.50 && c.b < c.g * 0.50) { return vec3<f32>(0.20, 0.94, 0.0); }
  // HASL tin / immersion silver / nickel shields / solder leads
  if (hi - lo < hi * 0.16 && lo > 0.18 && hi < 0.9) { return vec3<f32>(0.22, 0.90, 0.0); }
  // FR4 fiberglass substrate / ceramic capacitor body
  if (c.r > c.b * 1.25 && c.g > c.b * 1.12 && c.r > 0.06) { return vec3<f32>(0.76, 0.0, 0.0); }
  // Colored dielectric / solder mask fallback
  if (hi - lo > max(0.015, hi * 0.28)) { return vec3<f32>(0.32, 0.0, 0.45); }
  return vec3<f32>(0.55, 0.0, 0.0);
}
fn fresnel(f0: vec3<f32>, h: f32) -> vec3<f32> { return f0 + (vec3<f32>(1.0) - f0) * pow(1.0 - h, 5.0); }
fn lit(N: vec3<f32>, V: vec3<f32>, L: vec3<f32>, base: vec3<f32>, f0: vec3<f32>, rough: f32, metal: f32) -> vec3<f32> {
  let H = normalize(V + L);
  let nl = max(dot(N, L), 0.0); let nv = max(dot(N, V), 0.001); let nh = max(dot(N, H), 0.0);
  let a = rough * rough; let a2 = a * a; let d = nh * nh * (a2 - 1.0) + 1.0;
  let D = a2 / max(PI * d * d, 0.0001); let k = (rough + 1.0) * (rough + 1.0) / 8.0;
  let G = (nl / (nl * (1.0 - k) + k)) * (nv / (nv * (1.0 - k) + k));
  let F = fresnel(f0, max(dot(V, H), 0.0));
  return (base * (1.0 - metal) * (vec3<f32>(1.0) - F) / PI + F * D * G / max(4.0 * nl * nv, 0.001)) * nl;
}
fn studio(R: vec3<f32>, rough: f32, metal: f32) -> vec3<f32> {
  let q = vec3<f32>(dot(R, params.right.xyz), dot(R, params.up.xyz), -dot(R, params.fwd.xyz));
  let power = mix(180.0, 4.0, rough * rough);
  let strip = smoothstep(0.08, 0.36 + rough * 0.25, q.y) * smoothstep(0.92, 0.58 - rough * 0.18, q.y) * smoothstep(-0.75, -0.15, q.x) * smoothstep(0.85, 0.25, q.x);
  let key = pow(max(dot(q, normalize(vec3<f32>(-0.42, 0.68, 0.60))), 0.0), power);
  let fill = pow(max(dot(q, normalize(vec3<f32>(0.82, 0.28, 0.50))), 0.0), power * 0.55);
  let lower = pow(max(dot(q, normalize(vec3<f32>(0.0, -0.78, 0.62))), 0.0), mix(18.0, 2.5, rough)) * 0.42;
  let face = pow(max(q.z, 0.0), mix(12.0, 2.0, rough)) * 0.52;
  let baffle = 0.08 + 0.14 * smoothstep(-0.55, 0.10, q.y) + 0.52 * strip + 0.45 * smoothstep(0.65, 0.92, q.y);
  return vec3<f32>(baffle * mix(0.22, 1.0, metal)) + vec3<f32>(1.75, 1.68, 1.56) * key + vec3<f32>(0.72, 0.82, 0.96) * fill + vec3<f32>(0.55, 0.58, 0.62) * lower + vec3<f32>(0.86, 0.83, 0.78) * face * mix(0.16, 1.0, metal);
}

// a moulded surface's fine texture: noise on a grid of the model's own, the same bits in solid3d.ts and raster.rs
fn bump(c: vec3<i32>) -> vec3<f32> {
  var h = (u32(c.x) * 73856093u) ^ (u32(c.y) * 19349663u) ^ (u32(c.z) * 83492791u);
  h = (h ^ (h >> 13u)) * 1274126177u;
  h = h ^ (h >> 16u);
  return vec3<f32>(f32(h & 1023u), f32((h >> 10u) & 1023u), f32((h >> 20u) & 1023u)) / 1023.0 - 0.5;
}
fn grained(p: vec3<f32>) -> vec3<f32> {
  let q = p / 0.07; let a = vec3<i32>(floor(q)); var f = q - floor(q); f = f * f * (3.0 - 2.0 * f);
  let lo = mix(mix(bump(a), bump(a + vec3<i32>(1, 0, 0)), f.x), mix(bump(a + vec3<i32>(0, 1, 0)), bump(a + vec3<i32>(1, 1, 0)), f.x), f.y);
  let hi = mix(mix(bump(a + vec3<i32>(0, 0, 1)), bump(a + vec3<i32>(1, 0, 1)), f.x), mix(bump(a + vec3<i32>(0, 1, 1)), bump(a + vec3<i32>(1, 1, 1)), f.x), f.y);
  return mix(lo, hi, f.z);
}

fn face(i: u32, j: u32, at: u32) -> f32 { return heat[at + j * u32(heat[0]) + i]; }
fn board_rise(p: vec3<f32>) -> f32 {
  let last = vec2<f32>(heat[0] - 1.0, heat[1] - 1.0);
  let q = clamp(vec2<f32>(p.x - heat[2], -p.y - heat[3]) / heat[4] - 0.5, vec2<f32>(0.0), last);
  let a = vec2<u32>(q); let b = min(a + 1u, vec2<u32>(last)); let f = q - vec2<f32>(a);
  var at = 8u + u32(heat[7]) * 3u;
  if (p.z <= heat[5]) { at += u32(heat[0]) * u32(heat[1]); }
  return mix(mix(face(a.x, a.y, at), face(b.x, a.y, at), f.x), mix(face(a.x, b.y, at), face(b.x, b.y, at), f.x), f.y);
}
// heatfilm.rs `layered`: a part's rise at a height, evenly from layer to layer
fn layered(at: u32, z: f32) -> f32 {
  let q = clamp(clamp((z - heat[at]) / heat[at + 1u], 0.0, 1.0) * 6.0 - 0.5, 0.0, 5.0);
  let k = min(u32(q), 4u);
  return mix(heat[at + 2u + k], heat[at + 3u + k], q - f32(k));
}
fn relief_cell(i: u32, j: u32) -> vec4<f32> { let c = 8u + (j * u32(relief[0]) + i) * 4u; return vec4<f32>(relief[c], relief[c + 1u], relief[c + 2u], relief[c + 3u]); }
fn relief_at(p: vec2<f32>) -> vec4<f32> {
  let last = vec2<f32>(relief[0] - 1.0, relief[1] - 1.0);
  let q = clamp((p - vec2<f32>(relief[2], relief[3])) / relief[4] - 0.5, vec2<f32>(0.0), last);
  let a = vec2<u32>(q); let b = min(a + 1u, vec2<u32>(last)); let f = q - vec2<f32>(a);
  return mix(mix(relief_cell(a.x, a.y), relief_cell(b.x, a.y), f.x), mix(relief_cell(a.x, b.y), relief_cell(b.x, b.y), f.x), f.y);
}
// relief.rs `standing`: how much light gets to a point among the parts
fn standing(p: vec3<f32>, N: vec3<f32>) -> f32 {
  if (relief[0] <= 0.0) { return 1.0; }
  let front = p.z > relief[5]; let cell = relief[4];
  let z = select(-1.0, 1.0, front) * (p.z - relief[5]) - relief[6];
  let o = relief_at(p.xy + N.xy * cell * 1.5); let i = relief_at(p.xy - N.xy * cell * 1.5);
  let there = select(o.zw, o.xy, front); let inside = select(i.z, i.x, front);
  let up = clamp(z / max(inside, 0.5), 0.0, 1.0);
  // a part's own top: the grid is too coarse for the pins that stand on it, so they shade it less than they do the board
  let own = clamp((z - 0.3) / 1.2, 0.0, 1.0) * abs(N.z);
  let under = clamp((there.x - z - cell) / (cell * 3.0 + 1.0), 0.0, 1.0) * (1.0 - 0.8 * own);
  let light = mix(there.y, 1.0, 0.65 * own);
  return mix(light, mix(light, 1.0, up) * mix(0.8, 1.0, up), 1.0 - abs(N.z)) * (1.0 - 0.55 * under);
}
fn as_srgb(c: vec3<f32>) -> vec3<f32> { return select(1.055 * pow(max(c, vec3<f32>(1e-6)), vec3<f32>(1.0 / 2.4)) - 0.055, 12.92 * c, c <= vec3<f32>(0.0031308)); }
fn as_linear(c: vec3<f32>) -> vec3<f32> { return select(pow((max(c, vec3<f32>(0.0)) + 0.055) / 1.055, vec3<f32>(2.4)), c / 12.92, c <= vec3<f32>(0.04045)); }
fn shade(k: u32) -> vec3<f32> { return vec3<f32>(heat[8u + k * 3u], heat[9u + k * 3u], heat[10u + k * 3u]); }
// heatfilm.rs `over`: what is hot shines, what has not warmed looks as it is, and a surface's own marks and gloss show through
fn heated(rgb: vec3<f32>, rise: f32, light: f32) -> vec3<f32> {
  let way = clamp(rise / heat[6], 0.0, 1.0);
  let q = way * (heat[7] - 1.0); let k = min(u32(q), u32(heat[7]) - 2u);
  let was = as_srgb(clamp(rgb, vec3<f32>(0.0), vec3<f32>(1.0)));
  let hot = mix(shade(k), shade(k + 1u), q - f32(k)) * mix(0.35 + 0.72 * light, 1.0, smoothstep(0.55, 1.0, way) * 0.7) * (0.9 + 0.3 * dot(was, vec3<f32>(0.3, 0.59, 0.11)));
  return as_linear(clamp(mix(was, hot, smoothstep(0.6, 9.0, rise) * 0.93), vec3<f32>(0.0), vec3<f32>(1.0)));
}

@fragment fn fs_model(i: Out) -> @location(0) vec4<f32> {
  // params.proj.w is the pass: 0 the model at rest (a fading part is not in it), 1 the fading parts only (over all the rest)
  if ((params.proj.w > 0.5) != (i.fade < 1.0) || i.fade <= 0.0) { discard; }
  let right = params.right.xyz; let up = params.up.xyz; let fwd = params.fwd.xyz;
  let base = vec3<f32>(f32((i.color >> 16u) & 255u), f32((i.color >> 8u) & 255u), f32(i.color & 255u)) / 255.0;
  let clear = i.color >> 24u; // the wire's transparency: 0 opaque, 255 clear
  var m = estimate(base);
  if (clear != 0u && m.x < 0.74) { m = vec3<f32>(0.26, 0.0, 1.0); } // a translucent coat that is not silk/FR4 is the soldermask: glossy LPI epoxy
  let told = i.look != 0u;
  if (told) { m = vec3<f32>(f32(i.look >> 11u) / 31.0, f32((i.look >> 8u) & 7u) / 7.0, f32((i.look >> 5u) & 7u) / 7.0); }
  let through = f32(i.look & 7u) / 7.0;
  let rough = m.x; let metal = m.y; let coat = m.z;
  let V = normalize(params.eye.xyz - i.p);
  var N = normalize(i.n);
  if (dot(N, V) < 0.0) { N = -N; } // CAD faces are double-sided: light whichever side shows
  let texture3 = f32((i.look >> 3u) & 3u) / 3.0 * (1.0 - smoothstep(0.015, 0.05, dot(i.p - params.eye.xyz, fwd) * 2.0 / (params.proj.y * params.bg2.w)));
  if (texture3 > 0.0) { N = normalize(N + grained(i.p) * texture3 * 0.24); }
  let nv = max(dot(N, V), 0.0);
  let f0 = mix(vec3<f32>(0.04), base, metal);
  let key = normalize(-right * 0.55 + up * 0.75 - fwd * 0.65);
  let fill = normalize(right * 0.85 + up * 0.25 - fwd * 0.35);
  let rim = normalize(-right * 0.35 - up * 0.45 + fwd * 0.82);
  // the board's side that is seen has the room over it and the board under it: a surface turned down gets and mirrors less
  let side = clamp(V.z * 4.0, -1.0, 1.0);
  let R = reflect(-V, N);
  let room = select(1.0, mix(0.30, 1.0, smoothstep(-0.45, 0.25, R.z * side)), told);
  let around = select(mix(0.30, 0.72, step(0.70, rough)), 0.34 + 0.16 * N.z * side, told);
  var rgb = base * (1.0 - metal) * (around + 0.12 * max(dot(N, up), 0.0) + 0.06 * max(dot(N, -up), 0.0));
  rgb += lit(N, V, key, base, f0, rough, metal) * 1.55;
  rgb += lit(N, V, fill, base, f0, rough, metal) * 0.85;
  rgb += lit(N, V, rim, base, f0, rough, metal) * 0.38;
  rgb += studio(R, rough, metal) * fresnel(f0, nv) * (1.0 - rough * 0.35) * room;
  rgb += studio(R, 0.12, 0.0) * fresnel(vec3<f32>(0.048), nv) * coat * 0.95 * room;
  // what a metal mirrors of the room at large, beside the lamps
  if (told) { rgb += base * metal * (0.20 + 0.10 * N.z * side) * room; }
  // a lens or a glass glows with what goes through it: at its edges, and against the lamp
  rgb += base * through * (0.32 + 0.50 * (1.0 - nv) * (1.0 - nv) + 0.30 * max(-dot(N, key), 0.0));
  rgb = rgb / (vec3<f32>(1.0) + max(rgb - vec3<f32>(0.8), vec3<f32>(0.0)) * 0.28); // a soft shoulder for highlights
  let lamps = standing(i.p, N);
  rgb *= lamps;
  if (heat[0] > 0.0) {
    var rise = 0.0;
    if (i.part == 0u) { rise = board_rise(i.p); } else { rise = layered(i.at, i.p.z); }
    rgb = heated(rgb, rise, (0.42 + 0.45 * max(dot(N, key), 0.0) + 0.18 * max(dot(N, fill), 0.0)) * lamps);
  }
  return vec4<f32>(rgb, (1.0 - f32(clear) / 255.0) * i.fade);
}
