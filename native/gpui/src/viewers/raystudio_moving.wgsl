// The studio's moving view: shadow maps, the parts, the table's mirror, and the picture put together. After raystudio.wgsl, whose names it uses.
struct Vert { px: f32, py: f32, pz: f32, nxy: u32, nz: u32, color: u32, group: u32 } // solid.wgsl
var<storage, read> verts: array<Vert>;
var<storage, read> fades: array<f32>;
var<storage, read> relief: array<f32>;
var shadow: texture_depth_2d_array;
var shadow_cmp: sampler_comparison;

// ---- the parts' shadows, as solid.wgsl reads them
fn relief_cell(i: u32, j: u32) -> vec4<f32> { let c = 8u + (j * u32(relief[0]) + i) * 4u; return vec4<f32>(relief[c], relief[c + 1u], relief[c + 2u], relief[c + 3u]); }
fn relief_at(p: vec2<f32>) -> vec4<f32> {
  let last = vec2<f32>(relief[0] - 1.0, relief[1] - 1.0);
  let q = clamp((p - vec2<f32>(relief[2], relief[3])) / relief[4] - 0.5, vec2<f32>(0.0), last);
  let a = vec2<u32>(q); let b = min(a + 1u, vec2<u32>(last)); let f = q - vec2<f32>(a);
  return mix(mix(relief_cell(a.x, a.y), relief_cell(b.x, a.y), f.x), mix(relief_cell(a.x, b.y), relief_cell(b.x, b.y), f.x), f.y);
}
fn standing(p: vec3<f32>, N: vec3<f32>) -> f32 {
  if (relief[0] <= 0.0) { return 1.0; }
  let front = p.z > relief[5]; let cell = relief[4];
  let z = select(-1.0, 1.0, front) * (p.z - relief[5]) - relief[6];
  let o = relief_at(p.xy + N.xy * cell * 1.5); let i = relief_at(p.xy - N.xy * cell * 1.5);
  let there = select(o.zw, o.xy, front); let inside = select(i.z, i.x, front);
  let up = clamp(z / max(inside, 0.5), 0.0, 1.0);
  let own = clamp((z - 0.3) / 1.2, 0.0, 1.0) * abs(N.z);
  let under = clamp((there.x - z - cell) / (cell * 3.0 + 1.0), 0.0, 1.0) * (1.0 - 0.8 * own);
  let light = mix(there.y, 1.0, 0.65 * own);
  return mix(light, mix(light, 1.0, up) * mix(0.8, 1.0, up), 1.0 - abs(N.z)) * (1.0 - 0.55 * under);
}

// ---- a lamp's shadow: how much of it a point sees; the farther the thing in the way, the wider the edge. half_: the lamp's own half width, a unit away
fn seen(i: u32, p: vec3<f32>, half_: f32, turn: f32, taps: u32) -> f32 {
  let c = (room.shade_at[i] * vec4<f32>(p, 1.0)).xyz; let q = vec3<f32>(c.x * 0.5 + 0.5, 0.5 - c.y * 0.5, c.z);
  if (any(q < vec3<f32>(0.0)) || any(q > vec3<f32>(1.0))) { return 1.0; }
  let span = room.shade_span[i]; let side = vec2<f32>(textureDimensions(shadow).xy); let last = vec2<i32>(side) - 1;
  let bias = 0.03 / span.y; let wide = 6.0 * half_ / span.x; var sum = 0.0; var n = 0.0;
  for (var k = 0u; k < 8u; k++) {
    let r = sqrt((f32(k) + 0.5) / 8.0) * wide * 3.0; let a = f32(k) * 2.4 + turn;
    let z = textureLoad(shadow, clamp(vec2<i32>((q.xy + r * vec2<f32>(cos(a), sin(a))) * side), vec2<i32>(0), last), i32(i), 0);
    if (z < q.z - bias) { sum += z; n += 1.0; }
  }
  if (n == 0.0) { return 1.0; }
  let r1 = clamp((q.z - sum / n) * span.y * half_ * 1.2, 0.05, 30.0) / span.x; var lit = 0.0;
  for (var k = 0u; k < taps; k++) {
    let r = sqrt((f32(k) + 0.5) / f32(taps)) * r1; let a = f32(k) * 2.4 + turn;
    lit += textureSampleCompareLevel(shadow, shadow_cmp, q.xy + r * vec2<f32>(cos(a), sin(a)), i32(i), q.z - bias - r * 0.4 * span.x / span.y);
  }
  return lit / f32(taps);
}

// ---- the moving view
struct Out {
  @invariant @builtin(position) clip: vec4<f32>,
  @location(0) p: vec3<f32>, @location(1) n: vec3<f32>,
  @location(2) @interpolate(flat) color: u32, @location(3) @interpolate(flat) fade: f32, @location(4) @interpolate(flat) row: u32, @location(5) @interpolate(flat) look: u32,
}
@vertex fn vs_part(@builtin(vertex_index) i: u32) -> Out {
  let v = verts[i]; let p = vec3<f32>(v.px, v.py, v.pz);
  var o: Out;
  o.p = p; o.n = vec3<f32>(unpack2x16snorm(v.nxy), unpack2x16snorm(v.nz).x); o.color = v.color; o.look = v.nz >> 16u;
  o.fade = fades[v.group & 0xffffu]; o.row = row_of(v.group);
  if (leg.what == 2u) { o.clip = room.shade_at[leg.n] * vec4<f32>(p, 1.0); return o; }
  var at = p; if (leg.what == 1u) { at.z = 2.0 * room.size.z - p.z; }
  let d = at - room.eye.xyz; let f = 1.0 / room.lens.x;
  // reversed z, far at infinity (solid.wgsl)
  o.clip = vec4<f32>(dot(d, room.right.xyz) * f / room.lens.y, dot(d, room.up.xyz) * f, room.lens.z, dot(d, room.fwd.xyz));
  return o;
}
// a shadow map: only what stops light is in it
@fragment fn fs_deep(i: Out) { if ((i.color >> 24u) != 0u || (i.look & 7u) != 0u || i.fade < 1.0) { discard; } }

struct Lit { @location(0) light: vec4<f32>, @location(1) face: vec4<f32> }
@fragment fn fs_part(i: Out) -> Lit {
  if ((leg.only == 1u) != (i.fade < 1.0) || i.fade <= 0.0) { discard; }
  let col = vec3<f32>(f32((i.color >> 16u) & 255u), f32((i.color >> 8u) & 255u), f32(i.color & 255u)) / 255.0;
  let hides = 1.0 - f32(i.color >> 24u) / 255.0;
  var eye = room.eye.xyz; if (leg.what == 1u) { eye.z = 2.0 * room.size.z - eye.z; } // (what a mirror shows is seen from behind it)
  let V = normalize(eye - i.p);
  var N = V; if (dot(i.n, i.n) > 1e-8) { N = normalize(i.n); } // (a triangle with no area faces nowhere)
  if (dot(N, V) < 0.0) { N = -N; }
  let far = length(eye - i.p); let size = far * room.lens.x * 2.0 / room.size.y;
  let w = worn(skin_of(col, hides, i.look), N, i.p, 1.0 - smoothstep(0.02, 0.07, size));
  let s = w.s; N = w.N;
  let lamps = standing(i.p, N); let turn = hash_at(i.clip.xy) * 6.2831853;
  let nv = clamp(dot(N, V), 0.02, 1.0); let R = reflect(-V, N); let f0 = mix(vec3<f32>(s.f0), s.base, s.metal);
  // the mirror's share, by how rough it is and how flat it is seen (Karis' fit)
  let k = s.rough * vec4<f32>(-1.0, -0.0275, -0.572, 0.022) + vec4<f32>(1.0, 0.0425, 1.04, -0.04);
  let e = min(k.x * k.x, exp2(-9.28 * nv)) * k.x + k.y;
  let back = f0 * (-1.04 * e + k.z) + (1.04 * e + k.w);
  let coat = s.coat * (0.0426 + 0.9574 * pow(1.0 - nv, 5.0)); let rough_c = select(0.12 + 0.3 * s.rough * s.rough, s.rough, s.mask > 0.0);
  let under = room_at(N) * 0.75 + room_at(vec3<f32>(N.xy, -N.z)) * 0.1;
  var spec = mix(room_at(R), room_at(N), s.rough * s.rough); var top = room_at(R); var lit = vec3<f32>(0.0);
  for (var j = 0u; j < LAMPS; j++) {
    let wide = room.lamp_at[j].w; var in_ = 1.0;
    let falls = max(0.0, (dot(N, room.lamp_at[j].xyz) + 0.3 * wide) / (1.0 + 0.3 * wide));
    if (j < THROW) { in_ = seen(j, i.p + N * 0.05, wide, turn, 8u); }
    lit += room.falls[j].xyz * falls * in_;
    let hid = mix(1.0, in_, 0.65);
    spec += room.lamp_light[j].xyz * mirrored(j, R, s.rough) * hid;
    top += room.lamp_light[j].xyz * mirrored(j, R, rough_c) * hid;
  }
  var inner = s.base * (1.0 - s.metal) * (1.0 - s.f0) * (under * lamps + lit / PI);
  // light that goes a little way in comes round an edge, and through a lens
  inner += s.base * s.soft * 0.35 * (1.0 - nv) * under;
  if (s.through > 0.0) { inner = inner * 0.55 + sqrt(max(s.base, vec3<f32>(0.0))) * s.through * (0.10 + 0.30 * (1.0 - nv) * (1.0 - nv)) * (under + room.falls[0].xyz * 0.3 * max(0.0, -dot(N, room.lamp_at[0].xyz))); }
  let held = mix(0.35, 1.0, lamps);
  var rgb = inner; if (s.mask == 0.0) { rgb += spec * back * held; } // (a mask has the one gloss, its top's)
  let shine = top * coat * held;
  rgb *= 1.0 - coat; if (s.mask == 0.0) { rgb += shine; }
  var gloss = select(clamp(s.coat, 0.0, 1.0) * (1.0 - smoothstep(0.2, 0.5, rough_c)), 0.0, s.metal > 0.5);
  var warm = 0.0;
  if (heat[0] > 0.0) {
    let rise = rise_of(i.p, i.row); let way = clamp(rise / heat[6], 0.0, 1.0);
    let key = normalize(-room.right.xyz * 0.55 + room.up.xyz * 0.75 - room.fwd.xyz * 0.65); let fill = normalize(room.right.xyz * 0.85 + room.up.xyz * 0.25 - room.fwd.xyz * 0.35);
    let shade3 = (0.42 + 0.45 * max(dot(N, key), 0.0) + 0.18 * max(dot(N, fill), 0.0)) * lamps;
    // what is hot shines, what has not warmed looks as it is, and a surface's own marks and gloss show through
    let hot = scale_at(rise) * mix(0.35 + 0.72 * shade3, 1.0, smoothstep(0.55, 1.0, way) * 0.7) * (0.9 + 0.3 * dot(toned(rgb), vec3<f32>(0.3, 0.59, 0.11)));
    warm = smoothstep(0.6, 9.0, rise) * 0.93;
    rgb = mix(rgb, untoned(hot), warm); gloss *= 1.0 - 0.6 * warm;
  }
  let a = hides * i.fade; var o: Lit;
  // a mask's own colour is as thick as it is, its gloss is whole
  o.light = vec4<f32>(clamp(rgb * a + select(vec3<f32>(0.0), shine * i.fade * (1.0 - warm), s.mask > 0.0), vec3<f32>(0.0), vec3<f32>(40.0)), a);
  // a see-through thing leaves the way what is under it faces, but gives it its gloss
  let solid = hides > 0.999 && i.fade > 0.999;
  o.face = vec4<f32>((N * 0.5 + 0.5) * select(gloss * i.fade, 1.0, solid), gloss * i.fade);
  return o;
}

// ---- the picture put together
var light_tex: texture_2d<f32>;
var face_tex: texture_2d<f32>;
var depth_tex: texture_depth_multisampled_2d;
var mirror_tex: texture_2d<f32>;
var smooth_: sampler;
@vertex fn vs_all(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> { return vec4<f32>(f32(i & 1u) * 4.0 - 1.0, f32(i >> 1u) * 4.0 - 1.0, 0.0, 1.0); }
fn px_of(uv: vec2<f32>) -> vec2<i32> { return clamp(vec2<i32>(uv * room.size.xy), vec2<i32>(0), vec2<i32>(room.size.xy) - 1); }
fn far_of(uv: vec2<f32>) -> f32 { return room.lens.z / max(textureLoad(depth_tex, px_of(uv), 0), 1e-7); }
fn way_of(uv: vec2<f32>) -> vec3<f32> { return room.fwd.xyz + room.right.xyz * (uv.x * 2.0 - 1.0) * room.lens.x * room.lens.y + room.up.xyz * (1.0 - uv.y * 2.0) * room.lens.x; }
// where a point is on the screen, and how far in z
fn on_screen(p: vec3<f32>) -> vec3<f32> { let d = p - room.eye.xyz; let z = dot(d, room.fwd.xyz); return vec3<f32>(dot(d, room.right.xyz) / (z * room.lens.x * room.lens.y) * 0.5 + 0.5, 0.5 - dot(d, room.up.xyz) / (z * room.lens.x) * 0.5, z); }
// ---- smoke over a part past its limit in the heat film: a drawing that says which one and from when, not a calculation (the web's smoke.ts, whose head says more)
fn cell3(a: vec3<f32>) -> f32 { var p = fract(a * vec3<f32>(0.1031, 0.1030, 0.0973)); p += dot(p, p.yxz + 33.33); return fract((p.x + p.y) * p.z); }
fn puff(p: vec3<f32>) -> f32 {
  let i = floor(p); var f = p - i; f = f * f * (3.0 - 2.0 * f); let o = vec2<f32>(0.0, 1.0);
  return mix(mix(mix(cell3(i), cell3(i + o.yxx), f.x), mix(cell3(i + o.xyx), cell3(i + o.yyx), f.x), f.y), mix(mix(cell3(i + o.xxy), cell3(i + o.yxy), f.x), mix(cell3(i + o.xyy), cell3(i + o.yyy), f.x), f.y), f.z);
}
fn tall(i: u32) -> f32 { return room.size.w * 0.42 * (1.0 - exp(-room.burned[i].x * 0.55)) + 0.01; }
fn wide_at(i: u32, h: f32) -> f32 { return room.smoke[i].w * 0.7 + h * 0.19; }
fn drift(i: u32, h: f32) -> vec2<f32> { let l = room.size.w * 0.12; let s = f32(i) * 17.0; let at = h / l - room.burned[i].y * 0.5; return (vec2<f32>(puff(vec3<f32>(at, s, 1.5)), puff(vec3<f32>(at, s, 8.5))) - 0.5) * h * 0.95; }
// how much of the light a millimetre of it takes
fn thick(p: vec3<f32>, i: u32, fine: bool) -> f32 {
  let d = p - room.smoke[i].xyz; let h = d.z * room.lens.w; let top = tall(i);
  if (h < 0.0 || h > top) { return 0.0; }
  let r = wide_at(i, h); let o = d.xy - drift(i, h); let q = dot(o, o) / (r * r);
  if (q > 2.5) { return 0.0; }
  let at = vec3<f32>(o, h - room.burned[i].y * room.size.w * 0.075) / (room.smoke[i].w * 0.55 + h * 0.13 + room.size.w * 0.012) + f32(i) * 7.0;
  var n = puff(at) * 0.6 + puff(at * 2.1 + 5.0) * select(0.4, 0.28, fine); if (fine) { n += puff(at * 4.3 + 11.0) * 0.12; }
  let body = smoothstep(0.26 + 0.22 * h / top, 1.0, exp(-q * 1.2) * (0.10 + 1.55 * n));
  return body * 2.7 / r * (1.0 - smoothstep(0.25, 1.0, h / top)) * min(1.0, room.burned[i].x * 0.8);
}
// what is seen at `far` along the way, through the smoke before it
fn smoked(was: vec3<f32>, uv: vec2<f32>, way: vec3<f32>, far: f32, dither: f32) -> vec3<f32> {
  var c = was; let eye = room.eye.xyz; let side = room.lens.w; let clock = room.burned[0].y;
  for (var i = 0u; i < 6u; i++) {
    if (room.burned[i].x <= 0.0) { break; }
    let base = room.smoke[i].xyz; let top = tall(i); let R = wide_at(i, top) * 1.6 + top * 0.48;
    let o = eye.xy - base.xy; let a = max(dot(way.xy, way.xy), 1e-6); let b = dot(o, way.xy); let k = b * b - a * (dot(o, o) - R * R);
    if (k > 0.0) {
      let z0 = (base.z - eye.z) / way.z; let z1 = (base.z + side * top - eye.z) / way.z;
      let t0 = max(max((-b - sqrt(k)) / a, min(z0, z1)), 0.0); let t1 = min(min((-b + sqrt(k)) / a, max(z0, z1)), far);
      if (t1 > t0) {
        let dt = (t1 - t0) / 42.0; let mm = dt * length(way); let lamp = room.lamp_at[0].xyz; var left = 1.0; var sum = vec3<f32>(0.0);
        for (var s = 0; s < 42; s++) {
          let p = eye + way * (t0 + (f32(s) + dither) * dt); let x = thick(p, i, true);
          if (x < 1e-4) { continue; }
          let r = wide_at(i, (p.z - base.z) * side); let lit = exp(-(thick(p + lamp * r * 0.45, i, false) + thick(p + lamp * r * 1.1, i, false)) * r * 0.9); let stops = 1.0 - exp(-x * mm);
          sum += left * stops * room.open.xyz * vec3<f32>(0.62, 0.63, 0.66) * (0.26 + 0.74 * lit); left *= 1.0 - stops;
          if (left < 0.02) { break; }
        }
        c = c * left + sum;
      }
    }
    for (var s = 0; s < 9; s++) { // sparks: each a while on its way up, then again from another place
      let seed = vec2<f32>(f32(s) * 3.7 + f32(i) * 11.0, 5.3); let w = clock * (0.45 + 0.5 * hash_at(seed)) + hash_at(seed + 2.0); let life = fract(w);
      if (life * 1.6 > room.burned[i].x) { continue; }
      let h = top * 0.75 * life; let turn = 6.2831853 * hash_at(seed + floor(w) * 1.7) + life * 5.0;
      let at = on_screen(base + vec3<f32>(drift(i, h) + vec2<f32>(cos(turn), sin(turn)) * wide_at(i, h) * 0.8, h * side));
      if (at.z <= 0.0 || at.z > far) { continue; }
      let off = (uv - at.xy) * vec2<f32>(room.lens.y, 1.0) * 2.0 * room.lens.x * at.z; let size = room.size.w * 0.0011 * (1.3 - life);
      c += vec3<f32>(9.0, 2.6, 0.5) * exp(-dot(off, off) / (size * size)) * (1.0 - life) * (1.0 - life);
    }
  }
  return c;
}
@fragment fn fs_last(@builtin(position) at: vec4<f32>) -> @location(0) vec4<f32> {
  let uv = at.xy / room.size.xy; let light = textureLoad(light_tex, vec2<i32>(at.xy), 0); let way = way_of(uv); let V = -normalize(way);
  let turn = hash_at(at.xy) * 6.2831853; let rich = room.blur.z > 0.5;
  var c = light.rgb;
  if (rich && light.a > 0.5) {
    let g = textureLoad(face_tex, vec2<i32>(at.xy), 0); let far = far_of(uv); let p = room.eye.xyz + way * far; let N = normalize(g.xyz * 2.0 - 1.0 + 1e-4);
    // the dark of corners: how much of what is about the point stands over it
    var shut = 0.0; let reach = clamp(0.03 * far, 0.4, 5.0);
    for (var i = 0; i < 12; i++) {
      let r = reach * (f32(i) + 0.5) / 12.0; let a = f32(i) * 2.4 + turn;
      let q = uv + r * vec2<f32>(cos(a) / room.lens.y, sin(a)) / (2.0 * room.lens.x * far);
      let d = room.eye.xyz + way_of(q) * far_of(q) - p; let l = dot(d, d);
      shut += max(dot(N, d) - 0.02 * reach, 0.0) / sqrt(l + 1e-6) * max(0.0, 1.0 - l / (reach * reach * 2.0));
    }
    c *= max(0.25, 1.0 - 1.5 * shut / 12.0);
    // what a glossy surface mirrors of the picture
    let R = reflect(-V, N);
    if (g.w > 0.05 && dot(R, N) > 0.02) {
      let len = min(room.size.w * 0.35, far * 0.3); let f = 0.04 + 0.96 * pow(1.0 - clamp(dot(N, V), 0.0, 1.0), 5.0); let from_ = p + N * 0.03; var was = 0.0;
      for (var i = 0; i < 20; i++) {
        let t = len * pow((f32(i) + 0.3 + 0.7 * hash_at(at.yx + 3.7)) / 20.0, 1.6) + 0.02;
        var s = on_screen(from_ + R * t);
        if (s.z <= 0.0 || any(s.xy < vec2<f32>(0.0)) || any(s.xy > vec2<f32>(1.0))) { break; }
        if (s.z > far_of(s.xy)) {
          // where it went under, between this step and the one before
          var lo = was; var hi = t;
          for (var j = 0; j < 5; j++) { let m = (lo + hi) * 0.5; s = on_screen(from_ + R * m); if (s.z > far_of(s.xy)) { hi = m; } else { lo = m; } }
          s = on_screen(from_ + R * hi);
          let z = far_of(s.xy); let to = room.eye.xyz + way_of(s.xy) * z - p; let there = textureLoad(light_tex, px_of(s.xy), 0);
          // it has to be there, and stand over the surface it is mirrored in: not be that surface again
          if (s.z - z < 0.15 + 0.03 * hi && dot(to, N) > 0.08 + 0.02 * hi && there.a > 0.5) {
            let e = min(s.xy, 1.0 - s.xy);
            c += (there.rgb - (room_at(R) + 0.12)) * f * g.w * smoothstep(0.0, 0.06, min(e.x, e.y)) * (1.0 - hi / len);
            break;
          }
        }
        was = t;
      }
    }
    c = clamp(c, vec3<f32>(0.0), vec3<f32>(40.0));
  }
  if (light.a < 0.999) {
    var back = mix(room.top.xyz, room.bottom.xyz, uv.y);
    let table = room.size.z; let t = (table - room.eye.z) / way.z;
    if (t > 0.0 && (room.eye.z - table) * room.lens.w > 0.0) {
      let p = room.eye.xyz + way * t; var on = vec3<f32>(1.0); var lamps = vec3<f32>(0.0);
      for (var i = 0u; i < THROW; i++) {
        let share = room.falls[i].xyz * max(0.0, room.lamp_at[i].z * room.lens.w) / PI / room.open.xyz;
        on -= share * (1.0 - seen(i, p, room.lamp_at[i].w, turn, 16u)); lamps += share;
      }
      on -= (1.0 - lamps) * 0.75 * (1.0 - seen(THROW, p, 1.1, turn, 16u));
      back *= max(on, vec3<f32>(0.04));
      if (rich) {
        var m = vec4<f32>(0.0);
        for (var j = 0; j < 9; j++) { let r = sqrt((f32(j) + 0.5) / 9.0) * 3.0; let a = f32(j) * 2.4 + turn; m += textureSampleLevel(mirror_tex, smooth_, uv + r * vec2<f32>(cos(a), sin(a)) / room.size.xy, 0.0) / 9.0; }
        back = mix(back, m.rgb, 0.55 * (0.04 + 0.96 * pow(1.0 - min(abs(V.z), 1.0), 5.0)) * m.a);
      }
    }
    c += back * (1.0 - light.a);
  }
  if (room.burned[0].x > 0.0) {
    let down = (room.size.z - room.eye.z) / way.z; let far = select(1e9, far_of(uv), light.a > 0.5);
    c = smoked(c, uv, way, select(far, min(far, down), down > 0.0), hash_at(at.xy + 5.0));
  }
  return vec4<f32>(as_linear(clamp(toned(c) + (hash_at(at.xy + 11.0) - 0.5) / 255.0, vec3<f32>(0.0), vec3<f32>(1.0))), 1.0);
}
