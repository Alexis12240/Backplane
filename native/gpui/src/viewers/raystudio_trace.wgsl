// The studio's finished picture: a path tracer in a compute shader, the web's (web/src/viewers/trace3d.ts) told in WGSL. A sample a pixel a round, a tile at a
// time, and a filter that takes out the grain that is left. After raystudio.wgsl, whose names it uses.
// two a node: its box, and where its two children start (count 0) or its first triangle and how many
struct Node { lo: vec3<f32>, first: u32, hi: vec3<f32>, count: u32 }
// a corner and its two edges; what it is made of; its group and part (Vert); its corners' normals (two halves of a unit octahedron); its colour
struct Tri { p: vec3<f32>, look: u32, e: vec3<f32>, group: u32, f: vec3<f32>, color: u32, n0: u32, n1: u32, n2: u32, spare: u32 }
// the light so far, evenly weighed, and its square for the filter; the colour of what is seen and how much of the pixel is not backdrop; which way it faces and how far
struct Sum { light: vec4<f32>, base: vec2<u32>, face: vec2<u32> }
var<storage, read> nodes: array<Node>;
var<storage, read> tris: array<Tri>;
var<storage, read_write> sums: array<Sum>;

fn pack4(v: vec4<f32>) -> vec2<u32> { return vec2<u32>(pack2x16float(v.xy), pack2x16float(v.zw)); }
fn unpack4(v: vec2<u32>) -> vec4<f32> { return vec4<f32>(unpack2x16float(v.x), unpack2x16float(v.y)); }
fn back_at(y: f32) -> vec3<f32> { return mix(room.top.xyz, room.bottom.xyz, clamp(y, 0.0, 1.0)); }

var<private> seed: vec2<u32>;
var<private> dims: i32;
var<private> stack: array<u32, 64>;
fn pcg(a: vec2<u32>) -> vec2<u32> {
  var v = a * 1664525u + 1013904223u;
  v.x += v.y * 1664525u; v.y += v.x * 1664525u;
  v ^= v >> vec2<u32>(16u);
  v.x += v.y * 1664525u; v.y += v.x * 1664525u;
  return v ^ (v >> vec2<u32>(16u));
}
// the first choices of a path go evenly over their range from sample to sample, the later ones by chance
fn rnd() -> vec2<f32> {
  let d = dims; dims++; let at = leg.count;
  if (d < 8) {
    var steps = array<vec2<f32>, 8>(vec2<f32>(0.7548776, 0.5698403), vec2<f32>(0.4142136, 0.7320508), vec2<f32>(0.2360680, 0.6457513), vec2<f32>(0.3166248, 0.6055513),
      vec2<f32>(0.1231056, 0.3588989), vec2<f32>(0.7958315, 0.3851648), vec2<f32>(0.5677644, 0.0827625), vec2<f32>(0.4031242, 0.5574385));
    let h = pcg(seed + vec2<u32>(u32(d) * 7919u, u32(d) * 104729u));
    return fract(vec2<f32>(h >> vec2<u32>(8u)) / 16777216.0 + f32(at) * steps[d]);
  }
  return vec2<f32>(pcg(seed + vec2<u32>(at * 65537u + u32(d), u32(d) * 7919u + at)) >> vec2<u32>(8u)) / 16777216.0;
}

struct Hit { t: f32, tri: i32, uv: vec2<f32> }
fn box_at(o: vec3<f32>, inv: vec3<f32>, lo: vec3<f32>, hi: vec3<f32>, far: f32) -> f32 {
  let a = (lo - o) * inv; let b = (hi - o) * inv; let n = min(a, b); let f = max(a, b);
  let t0 = max(max(n.x, n.y), max(n.z, 0.0)); let t1 = min(min(f.x, f.y), min(f.z, far));
  return select(1e30, t0, t1 >= t0);
}
var<private> comes: vec3<f32>; // how much light comes through all there is on the way, after a walk with `shaded`
// the nearest triangle, or how much light comes through
fn walk(o: vec3<f32>, d: vec3<f32>, far: f32, shaded: bool) -> Hit {
  var h = Hit(far, -1, vec2<f32>(0.0)); comes = vec3<f32>(1.0);
  let inv = 1.0 / select(d, vec3<f32>(1e-9), d == vec3<f32>(0.0));
  var sp = 0u; var node = 0u;
  for (var guard = 0; guard < 4096; guard++) {
    let first = nodes[node].first; let count = nodes[node].count; var down = false;
    if (count > 0u) {
      for (var i = first; i < first + count; i++) {
        let e = tris[i].e; let f = tris[i].f; let q = cross(d, f); let det = dot(e, q);
        if (abs(det) < 1e-12) { continue; }
        let s = o - tris[i].p; let u = dot(s, q) / det;
        if (u < 0.0 || u > 1.0) { continue; }
        let r = cross(s, e); let v = dot(d, r) / det;
        if (v < 0.0 || u + v > 1.0) { continue; }
        let t = dot(f, r) / det;
        if (t <= 0.0 || t >= h.t) { continue; }
        if (!shaded) { h = Hit(t, i32(i), vec2<f32>(u, v)); continue; }
        // a mask, a glass or a lens lets some through; anything else stops it
        let c = tris[i].color; let look = tris[i].look;
        if ((look & 7u) != 0u) { comes *= 0.8 * sqrt(max(vec3<f32>(f32((c >> 16u) & 255u), f32((c >> 8u) & 255u), f32(c & 255u)) / 255.0, vec3<f32>(0.02))); }
        else if ((c >> 24u) != 0u && look == 0u) { comes *= f32(c >> 24u) / 255.0; }
        else { comes = vec3<f32>(0.0); return h; }
      }
    } else {
      let l = box_at(o, inv, nodes[first].lo, nodes[first].hi, h.t); let r = box_at(o, inv, nodes[first + 1u].lo, nodes[first + 1u].hi, h.t);
      if (l < 1e29 || r < 1e29) {
        let left = l <= r;
        if (max(l, r) < 1e29) { stack[sp] = select(first, first + 1u, left); sp = min(sp + 1u, 63u); }
        node = select(first + 1u, first, left); down = true;
      }
    }
    if (down) { continue; }
    if (sp == 0u) { break; }
    sp--; node = stack[sp];
  }
  return h;
}
fn oct_of(p: u32) -> vec3<f32> {
  let e = vec2<f32>(f32(p & 65535u), f32(p >> 16u)) / 65535.0 * 2.0 - 1.0; var v = vec3<f32>(e, 1.0 - abs(e.x) - abs(e.y));
  if (v.z < 0.0) { let a = (1.0 - abs(v.yx)) * select(vec2<f32>(-1.0), vec2<f32>(1.0), v.xy >= vec2<f32>(0.0)); v = vec3<f32>(a, v.z); }
  return normalize(v);
}
fn flat_of(i: i32) -> vec3<f32> { return normalize(cross(tris[i].e, tris[i].f)); }
fn around(n: vec3<f32>) -> mat3x3<f32> {
  var t: vec3<f32>; if (abs(n.z) < 0.9) { t = normalize(cross(vec3<f32>(0.0, 0.0, 1.0), n)); } else { t = normalize(cross(vec3<f32>(1.0, 0.0, 0.0), n)); }
  return mat3x3<f32>(t, cross(n, t), n);
}
fn schlick(f0: f32, c: f32) -> f32 { return f0 + (1.0 - f0) * pow(clamp(1.0 - c, 0.0, 1.0), 5.0); }
fn schlick3(f0: vec3<f32>, c: f32) -> vec3<f32> { return f0 + (1.0 - f0) * pow(clamp(1.0 - c, 0.0, 1.0), 5.0); }
fn lum(c: vec3<f32>) -> f32 { return dot(c, vec3<f32>(0.2126, 0.7152, 0.0722)); }
// GGX: its value times the cosine without the mirror's colour, and in y how likely a sample of what is seen of it is
fn ggx(N: vec3<f32>, V: vec3<f32>, L: vec3<f32>, rough: f32) -> vec2<f32> {
  let a = max(rough * rough, 0.0016); let nl = dot(N, L); let nv = dot(N, V);
  if (nl <= 0.0 || nv <= 0.0) { return vec2<f32>(0.0); }
  let nh = max(dot(N, normalize(V + L)), 0.0); let a2 = a * a; let d = nh * nh * (a2 - 1.0) + 1.0; let D = a2 / (PI * d * d);
  let gv = 2.0 * nv / (nv + sqrt(a2 + (1.0 - a2) * nv * nv)); let gl = 2.0 * nl / (nl + sqrt(a2 + (1.0 - a2) * nl * nl));
  return vec2<f32>(D * gv * gl / (4.0 * nv), D * gv / (4.0 * nv));
}
fn facet(N: vec3<f32>, V: vec3<f32>, rough: f32, r: vec2<f32>) -> vec3<f32> {
  let a = max(rough * rough, 0.0016); let m = around(N); let v = V * m; let h = normalize(vec3<f32>(a * v.xy, max(v.z, 1e-4)));
  let l = dot(h.xy, h.xy); let R = sqrt(r.x); let p = 2.0 * PI * r.y;
  var x = vec3<f32>(1.0, 0.0, 0.0); if (l > 1e-7) { x = vec3<f32>(-h.y, h.x, 0.0) / sqrt(l); }
  let y = cross(h, x); let p1 = R * cos(p); let p2 = mix(sqrt(max(0.0, 1.0 - p1 * p1)), R * sin(p), 0.5 * (1.0 + h.z));
  let n = p1 * x + p2 * y + sqrt(max(0.0, 1.0 - p1 * p1 - p2 * p2)) * h;
  return m * normalize(vec3<f32>(a * n.xy, max(1e-4, n.z)));
}
fn bounced(N: vec3<f32>, r: vec2<f32>) -> vec3<f32> { let R = sqrt(r.x); let p = 2.0 * PI * r.y; return normalize(around(N) * vec3<f32>(R * cos(p), R * sin(p), sqrt(max(0.0, 1.0 - r.x)))); }
fn any_way(r: vec2<f32>) -> vec3<f32> { let z = r.x * 2.0 - 1.0; let s = sqrt(max(0.0, 1.0 - z * z)); let p = 2.0 * PI * r.y; return vec3<f32>(s * cos(p), s * sin(p), z); }
fn mis(a: f32, b: f32) -> f32 { return a * a / max(a * a + b * b, 1e-12); }
fn to_lamp(i: u32, r: vec2<f32>) -> vec3<f32> { let q = r * 2.0 - 1.0; return normalize(room.lamp_at[i].xyz + room.lamp_right[i].xyz * q.x * room.lamp_right[i].w + room.lamp_up[i].xyz * q.y * room.lamp_up[i].w); }

@compute @workgroup_size(8, 8) fn cs_trace(@builtin(global_invocation_id) id: vec3<u32>) {
  let px = leg.corner + id.xy; let wide = u32(room.size.x);
  if (px.x >= wide || px.y >= u32(room.size.y)) { return; }
  seed = pcg(px); dims = 0;
  let j = rnd(); let lens = rnd();
  // a pixel is a little wider than itself, as a lens has it
  let off = select(1.0 - sqrt(max(vec2<f32>(0.0), 2.0 - 2.0 * j)), sqrt(2.0 * j) - 1.0, j < vec2<f32>(0.5)) * 0.75;
  let at = (vec2<f32>(px) + 0.5 + off) / room.size.xy; let backdrop = back_at(at.y);
  let side = room.lens.w; let table_z = room.size.z; let tan_ = room.lens.x; let from_over = (room.eye.z - table_z) * side > 0.0;
  var o = room.eye.xyz;
  var d = room.fwd.xyz + room.right.xyz * (at.x * 2.0 - 1.0) * room.lens.y * tan_ + room.up.xyz * (1.0 - at.y * 2.0) * tan_;
  if (room.blur.x > 0.0) {
    let R = sqrt(lens.x) * room.blur.x; let p = 2.0 * PI * lens.y; let to = o + d * room.blur.y;
    o += (room.right.xyz * cos(p) + room.up.xyz * sin(p)) * R; d = to - o;
  }
  d = normalize(d);

  var way = vec3<f32>(1.0); var sum = vec3<f32>(0.0); var seen_base = vec3<f32>(0.0); var seen_face = vec3<f32>(0.0);
  var seen_far = 0.0; var solid = 0.0; var chance = 0.0; // chance: how likely this ray was, 0 when a lamp is to be taken whole
  var first = true; var spent = false; var off_table = false; var inside = false; var glint = false;
  var thick = vec3<f32>(0.0); var cloud = 0.0; var turns = 0;
  for (var step_ = 0; step_ < 26; step_++) {
    let h = walk(o, d, 1e6, false);
    var down = -1.0; if (d.z * side < -1e-5) { down = (table_z - o.z) / d.z; }
    let table = !inside && down > 0.0 && down < h.t && from_over;
    if (inside) {
      var free = 1e9; if (cloud > 0.0) { free = -log(max(1e-6, 1.0 - rnd().x)) / cloud; }
      if (h.tri < 0) { inside = false; if (free > 1e8) { continue; } break; }
      if (free < h.t) { // turned by what clouds it
        o += d * free; way *= exp(-thick * free);
        let i = min(u32(rnd().x * f32(LAMPS)), LAMPS - 1u); let L = to_lamp(i, rnd()); let lamp = lamp_in(i, L);
        if (lamp.w > 0.0) { walk(o, L, 1e6, true); sum += way * comes * lamp.rgb * f32(LAMPS) / (lamp.w * 4.0 * PI); }
        d = any_way(rnd()); spent = true;
        if (max(way.r, max(way.g, way.b)) < 0.02) { break; }
        continue;
      }
      way *= exp(-thick * h.t);
    }
    if (h.tri < 0 && !table) {
      if (first || off_table) { sum += way * backdrop; break; }
      var l = room_at(d);
      if (!spent) { for (var i = 0u; i < LAMPS; i++) { let lamp = lamp_in(i, d); if (lamp.w > 0.0) { l += lamp.rgb * select(1.0, mis(chance, lamp.w / f32(LAMPS)), chance > 0.0); } } }
      sum += way * select(l, min(l, vec3<f32>(4.0)), turns > 1);
      break;
    }
    var s: Skin; var p: vec3<f32>; var N: vec3<f32>; var G: vec3<f32>; var row = 0u;
    if (table) {
      p = o + d * down; G = vec3<f32>(0.0, 0.0, side); N = G;
      // a cloth as bright as the backdrop where nothing shades it, so it has no edge
      var cloth = 0.5 * (room.top.xyz + room.bottom.xyz); if (first) { cloth = backdrop; }
      s = Skin(min(cloth / room.open.xyz, vec3<f32>(select(0.8, 4.0, first))), 0.0, 0.16, 0.0, 0.0, 0.0, 0.04, 0.0, 0.0);
    } else {
      p = o + d * h.t; let c = tris[h.tri].color; row = row_of(tris[h.tri].group); G = flat_of(h.tri);
      N = normalize(oct_of(tris[h.tri].n0) * (1.0 - h.uv.x - h.uv.y) + oct_of(tris[h.tri].n1) * h.uv.x + oct_of(tris[h.tri].n2) * h.uv.y);
      if (dot(G, N) < 0.0) { G = -G; }
      s = skin_of(vec3<f32>(f32((c >> 16u) & 255u), f32((c >> 8u) & 255u), f32(c & 255u)) / 255.0, 1.0 - f32(c >> 24u) / 255.0, tris[h.tri].look);
    }
    let V = -d;
    if (dot(G, V) < 0.0) { G = -G; N = -N; }
    let eps = 2e-4 + 2e-6 * length(p);
    if (!table) {
      let size = select(0.0, h.t * tan_ * 2.0 / room.size.y, first);
      if (first && s.mask == 0.0 && s.through == 0.0) {
        // no real edge is a line: near one, the way it faces leans to the other side of it, and catches the light
        let round = max(0.045, size * 0.7); let a = 2.0 * PI * rnd().x; let m = around(G); let w = m[0] * cos(a) + m[1] * sin(a);
        let e = walk(p + w * round - G * round * 0.3, -w, round, false);
        if (e.tri >= 0) { var g = flat_of(e.tri); if (dot(g, w) < 0.0) { g = -g; } if (dot(g, w) > 0.3) { N = normalize(mix(N, g, 0.5 * e.t / round)); } }
      }
      let w = worn(s, N, p, select(0.0, 1.0 - smoothstep(0.02, 0.07, size), first)); s = w.s; N = w.N;
      if (heat[0] > 0.0 && (first || chance == 0.0 || glint)) {
        // how warm it is, on a surface that is seen, or seen in a mirror: its colour of the scale, with some light of its own
        let rise = rise_of(p, row); let hot = vec4<f32>(untoned(scale_at(rise)), smoothstep(0.6, 9.0, rise) * 0.93);
        sum += way * hot.rgb * hot.a * 0.62;
        s.base = mix(s.base, hot.rgb * 0.38 * PI / 3.2, hot.a); s.metal *= 1.0 - hot.a; s.through *= 1.0 - step(0.3, hot.a); s.mask = select(s.mask, 0.0, hot.a > 0.3); s.coat *= 1.0 - 0.92 * hot.a; s.soft *= 1.0 - hot.a;
        s.f0 = mix(s.f0, 0.012, hot.a); s.rough = mix(s.rough, max(s.rough, 0.4), hot.a); // the scale's colours are to be read, so little is laid over them
      }
    }
    if (dot(N, V) < 0.02) { N = normalize(N + V * (0.02 - dot(N, V))); }
    let nv = max(dot(N, V), 1e-3);
    if (first) {
      seen_face = N; seen_far = select(h.t, down, table); solid = 1.0;
      if (table) { seen_base = backdrop; } else if (s.metal > 0.5) { seen_base = vec3<f32>(0.7); } else { seen_base = clamp(s.base, vec3<f32>(0.03), vec3<f32>(1.0)); }
    }
    if (s.through > 0.0) { // a lens or a glass: some light comes back, the rest bends into it
      let n = select(1.0 / 1.52, 1.52, inside); let H = facet(N, V, s.rough, rnd()); let c = max(dot(V, H), 0.0); let sin2 = n * n * (1.0 - c * c);
      var F = 1.0; if (sin2 < 1.0) { F = schlick(0.0426, select(c, sqrt(1.0 - sin2), inside)); }
      let often = select(F, max(F, 0.35), first); // what is seen straight on is what its gloss is judged by
      if (rnd().x < often) {
        way *= F / often; d = reflect(d, H); if (dot(d, G) <= 0.0) { d = reflect(d, G); }
        o = p + G * eps; if (!inside) { chance = 0.0; spent = false; }
      } else {
        way *= (1.0 - F) / max(1.0 - often, 1e-3); d = normalize(refract(d, H, n)); o = p - G * eps; inside = !inside;
        if (inside) { let lensed = s.through > 0.6; thick = -log(clamp(s.base, vec3<f32>(0.004), vec3<f32>(0.96))) * select(0.30, 0.22, lensed); cloud = select(0.03, 0.35, lensed); }
      }
      if (first) { seen_base = vec3<f32>(0.8); }
      first = false;
      continue;
    }
    if (inside) { spent = false; }

    // one of the ways a surface sends light on, and what it is worth
    let mirror = mix(vec3<f32>(s.f0), s.base, s.metal); let Fc = s.coat * schlick(0.0426, nv); let Fs = lum(schlick3(mirror, nv));
    let pick = rnd().x; let pc = select(0.0, max(Fc, 0.12 * s.coat), s.coat > 0.0);
    var ps = (1.0 - pc) * select(clamp(Fs / (Fs + lum(s.base) * (1.0 - s.metal)), 0.12, 0.88), 1.0, s.metal > 0.5);
    if (s.mask > 0.0) { ps = 0.0; } if (table) { ps = Fs * 0.55; }
    let pd = 1.0 - pc - ps; let lobe = select(select(2, 1, pick < pc + ps), 0, pick < pc); let under = 1.0 - Fc;
    let rough = select(s.rough, 0.12 + 0.3 * s.rough * s.rough, lobe == 0 && s.mask == 0.0);
    if (lobe == 2) {
      way *= under / pd;
      if (table) { way *= 1.0 - 0.55 * Fs; } // (as the moving view has it: far from the board the table is the backdrop)
      else if (s.mask > 0.0) { if (rnd().x > s.mask) { o = p - G * eps; continue; } } // through the mask, to the copper
      else { way *= 1.0 - schlick(s.f0, nv); }
      way *= s.base;
      if (s.soft > 0.0 && turns == 0) { // it went in here and comes out beside
        let r = rnd(); let R = -s.soft * log(max(0.02, 1.0 - r.x)); let a = 2.0 * PI * r.y; let deep = 1.5 * R + 0.02; let m = around(G);
        let out2 = p + (m[0] * cos(a) + m[1] * sin(a)) * R + G * deep; let e = walk(out2, -G, 2.0 * deep, false);
        if (e.tri >= 0 && tris[e.tri].look == tris[h.tri].look) {
          var g = flat_of(e.tri); if (dot(g, G) < 0.0) { g = -g; }
          p = out2 - G * e.t; if (dot(g, N) <= 0.98) { N = g; } G = g;
        }
      }
    } else if (lobe == 1) { way *= select(under, 0.55, table) / ps; }
    else { way *= 1.0 / pc; }
    let from_ = p + G * eps;
    // a lamp looked for
    if (!(table && lobe == 1)) {
      let i = min(u32(rnd().x * f32(LAMPS)), LAMPS - 1u); let L = to_lamp(i, rnd()); let lamp = lamp_in(i, L); let nl = dot(N, L);
      if (lamp.w > 0.0 && nl > 0.0 && dot(G, L) > 0.0) {
        let pdf_l = lamp.w / f32(LAMPS); var pdf_b = nl / PI; var f = vec3<f32>(pdf_b);
        if (lobe != 2) { let g = ggx(N, V, L, rough); let vh = dot(V, normalize(V + L)); pdf_b = g.y; f = g.x * select(schlick3(mirror, vh), vec3<f32>(s.coat * schlick(0.0426, vh)), lobe == 0); }
        var c = way * f * lamp.rgb * mis(pdf_l, pdf_b) / pdf_l;
        if (max(c.r, max(c.g, c.b)) > 1e-4) { walk(from_, L, 1e6, true); c *= comes; sum += select(c, min(c, vec3<f32>(5.0)), turns > 0); }
      }
    }
    // and on
    off_table = table && lobe == 1 && first;
    if (lobe == 2) { d = bounced(N, rnd()); chance = max(dot(N, d), 1e-4) / PI; }
    else {
      let H = facet(N, V, rough, rnd()); d = reflect(-V, H); let g = ggx(N, V, d, rough);
      if (g.y <= 0.0) { break; }
      let vh = dot(V, H); way *= g.x / g.y * select(schlick3(mirror, vh), vec3<f32>(s.coat * schlick(0.0426, vh)), lobe == 0); chance = g.y;
    }
    glint = lobe != 2 && rough < 0.3;
    if (dot(d, G) <= 0.0) { break; }
    o = from_; first = false; spent = false; turns++;
    if (turns > 6) { break; }
    let keep = clamp(max(way.r, max(way.g, way.b)), 0.05, 1.0);
    if (turns > 2) { if (rnd().x > keep) { break; } way /= keep; }
  }
  if (!(dot(sum, vec3<f32>(1.0)) < 1e9)) { sum = vec3<f32>(0.0); } // (no number at all is not under it either)
  sum = clamp(sum, vec3<f32>(0.0), vec3<f32>(30.0));
  let l = lum(sum); let to = px.y * wide + px.x; let base = vec4<f32>(select(backdrop, seen_base, solid > 0.0), solid); let face_ = vec4<f32>(seen_face, seen_far);
  if (leg.count == 0u) { sums[to] = Sum(vec4<f32>(sum, l * l), pack4(base), pack4(face_)); return; }
  let k = 1.0 / f32(leg.count + 1u); let was = sums[to];
  sums[to] = Sum(mix(was.light, vec4<f32>(sum, l * l), k), pack4(mix(unpack4(was.base), base, k)), pack4(mix(unpack4(was.face), face_, k)));
}

// ---- the filter that takes the grain out: what is like a pixel lends it its light, the farther the pass (`n`, 0 to 4) the wider; where the light is already
// certain (by how much its samples differ and how many there are) it leaves it. A colour's detail stays, for it is taken off first.
var<storage, read_write> wash_a: array<vec2<u32>>;
var<storage, read_write> wash_b: array<vec2<u32>>;
var<storage, read_write> shown: array<u32>;
fn cell(p: vec2<i32>) -> u32 { let top = vec2<i32>(room.size.xy) - 1; let q = clamp(p, vec2<i32>(0), top); return u32(q.y * (top.x + 1) + q.x); }
fn washed(i: u32) -> vec4<f32> { if (leg.n % 2u == 1u) { return unpack4(wash_a[i]); } return unpack4(wash_b[i]); }
@compute @workgroup_size(8, 8) fn cs_clean(@builtin(global_invocation_id) id: vec3<u32>) {
  let size = vec2<i32>(room.size.xy); let p = vec2<i32>(id.xy);
  if (any(p >= size)) { return; }
  let here = cell(p); let start = leg.n == 0u; let b = unpack4(sums[here].base); let f = unpack4(sums[here].face); let base = b.rgb + 0.04; let apart = 1 << leg.n;
  var c: vec4<f32>;
  if (start) {
    // how uncertain it is: from its own samples, evened with its neighbours'; a lone bright one is held to them till there are enough to tell
    c = sums[here].light; var m = 0.0; var most = 0.0;
    for (var y = -1; y <= 1; y++) { for (var x = -1; x <= 1; x++) {
      let q = sums[cell(p + vec2<i32>(x, y))].light; let l = lum(q.rgb); m += max(q.a - l * l, 0.0) / 9.0; if (x != 0 || y != 0) { most = max(most, l); }
    } }
    if (leg.count < 200u) { c = vec4<f32>(c.rgb * min(1.0, max(most, 1e-3) / max(lum(c.rgb), 1e-3)), c.a); }
    let more = lum(c.rgb / base) / max(lum(c.rgb), 1e-4); c = vec4<f32>(c.rgb / base, m / f32(leg.count) * more * more);
  } else { c = washed(here); }
  let own = lum(c.rgb); let sigma = 2.2 * sqrt(max(c.a, 0.0)) + 1e-4; let facing = normalize(f.xyz + 1e-6);
  var sum = c; var w = 1.0; var tap = array<f32, 3>(0.375, 0.25, 0.0625);
  for (var y = -2; y <= 2; y++) { for (var x = -2; x <= 2; x++) {
    let q = p + vec2<i32>(x, y) * apart;
    if ((x == 0 && y == 0) || any(q < vec2<i32>(0)) || any(q >= size)) { continue; }
    let i = cell(q); let e = unpack4(sums[i].base); let g = unpack4(sums[i].face); var a: vec4<f32>;
    if (start) { a = vec4<f32>(sums[i].light.rgb / (e.rgb + 0.04), c.a); } else { a = washed(i); }
    var k = tap[abs(x)] * tap[abs(y)] / 0.140625;
    k *= pow(max(dot(facing, normalize(g.xyz + 1e-6)), 0.0), 48.0);
    k *= exp(-abs(f.w - g.w) / max(0.004 * f.w * f32(apart), 1e-4) - abs(lum(a.rgb) - own) / sigma);
    let db = abs(e.rgb - b.rgb); k *= exp(-(db.r + db.g + db.b) * 6.0 - abs(e.a - b.a) * 8.0);
    sum += vec4<f32>(a.rgb, a.a) * k; w += k;
  } }
  let clean = pack4(vec4<f32>(min(sum.rgb / w, vec3<f32>(6e4)), min(sum.a / (w * max(w * 0.5, 1.0)), 6e4)));
  if (leg.n % 2u == 0u) { wash_a[here] = clean; } else { wash_b[here] = clean; }
}
// the picture as bytes, blue first
@compute @workgroup_size(8, 8) fn cs_show(@builtin(global_invocation_id) id: vec3<u32>) {
  let size = vec2<i32>(room.size.xy); let p = vec2<i32>(id.xy);
  if (any(p >= size)) { return; }
  let i = cell(p); let c = unpack4(wash_a[i]).rgb * (unpack4(sums[i].base).rgb + 0.04);
  let v = vec3<u32>(clamp(toned(c) + (hash_at(vec2<f32>(p)) - 0.5) / 255.0, vec3<f32>(0.0), vec3<f32>(1.0)) * 255.0 + 0.5);
  shown[i] = v.b | (v.g << 8u) | (v.r << 16u) | 0xff000000u;
}
