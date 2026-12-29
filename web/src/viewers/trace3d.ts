/** The 3D view's finished picture: when the view is left alone its light is followed ray by ray (a path tracer in WebGL2), so parts mirror and
 * colour each other, shadows are soft, and light goes into plastic and through a lens. It adds one sample a pixel at a time, a tile a frame, shows
 * itself once it is better than the moving view, and stops for good at SAMPLES: nothing runs over a still picture. docs/viewer-materials.md. */
import { LAMP_COUNT, putRig, STUDIO_GLSL, type Rig } from "./studio-light";
import { back, SURFACE_GLSL } from "./surface";
import { WIDE, type TracePack } from "./trace-bvh";
import { TONE_GLSL } from "./tone";

const SAMPLES = 256;
export interface TraceView {
  eye: ArrayLike<number>; right: ArrayLike<number>; up: ArrayLike<number>; fwd: ArrayLike<number>; /** half the view's height a unit away */ tan: number; width: number; height: number;
  /** the table's height, mm, and the side of the board that is seen */ table: number; side: 1 | -1; rig: Rig;
  /** the backdrop as light, over and under */ top: ArrayLike<number>; bottom: ArrayLike<number>;
  /** how wide the lens is and what it is sharp at, mm */ lens: number; focus: number;
  /** puts the heat's textures and uniforms on the program, when the board is shown by its warmth */ heat?: (prog: WebGLProgram) => void;
}

const FULL_VERT = `#version 300 es
void main() { gl_Position = vec4(float((gl_VertexID & 1) * 4 - 1), float((gl_VertexID & 2) * 2 - 1), 0.0, 1.0); }
`;
const TRACE_FRAG = `#version 300 es
precision highp float;
precision highp int;
precision highp sampler2D;
precision highp usampler2D;
uniform sampler2D uNodes, uTri, uSum, uBase, uFace;
uniform usampler2D uAttr;
uniform vec3 uEye, uRight, uUp, uFwd, uTop, uBottom, uOpen;
uniform vec2 uSize;
uniform float uTan, uTable, uLens, uFocus;
uniform int uAt;
// how warm it is (solid3d.ts putHeat): on a surface that is seen, or seen in a mirror, its colour of the scale, with some light of its own
uniform bool uHeatOn;
uniform sampler2D uHeat, uShades, uPartHeat;
uniform vec4 uHeatAt;
uniform vec3 uHeatMix;
uniform float uHeatHalf;
layout(location = 0) out vec4 outSum;   // the light so far, evenly weighed, and its square for the filter
layout(location = 1) out vec4 outBase;  // the colour of what is seen, and how much of the pixel is not backdrop
layout(location = 2) out vec4 outFace;  // which way it faces, and how far it is
const float PI = 3.14159265;
${STUDIO_GLSL}
${SURFACE_GLSL}

uvec2 seed;
int dims = 0;
const vec2 STEP[8] = vec2[8](vec2(0.7548776, 0.5698403), vec2(0.4142136, 0.7320508), vec2(0.2360680, 0.6457513), vec2(0.3166248, 0.6055513),
  vec2(0.1231056, 0.3588989), vec2(0.7958315, 0.3851648), vec2(0.5677644, 0.0827625), vec2(0.4031242, 0.5574385));
uvec2 pcg(uvec2 v) {
  v = v * 1664525u + 1013904223u;
  v.x += v.y * 1664525u; v.y += v.x * 1664525u;
  v ^= v >> 16;
  v.x += v.y * 1664525u; v.y += v.x * 1664525u;
  return v ^ (v >> 16);
}
// the first choices of a path go evenly over their range from sample to sample, the later ones by chance
vec2 rnd() {
  int d = dims++;
  if (d < 8) { uvec2 h = pcg(seed + uvec2(d * 7919, d * 104729)); return fract(vec2(h >> 8) / 16777216.0 + float(uAt) * STEP[d]); }
  uvec2 h = pcg(seed + uvec2(uint(uAt) * 65537u + uint(d), uint(d) * 7919u + uint(uAt)));
  return vec2(h >> 8) / 16777216.0;
}

ivec2 texel(int i) { return ivec2(i % ${WIDE}, i / ${WIDE}); }
float boxAt(vec3 o, vec3 inv, vec3 lo, vec3 hi, float far) {
  vec3 a = (lo - o) * inv, b = (hi - o) * inv, n = min(a, b), f = max(a, b);
  float t0 = max(max(n.x, n.y), max(n.z, 0.0)), t1 = min(min(f.x, f.y), min(f.z, far));
  return t1 >= t0 ? t0 : 1e30;
}
struct Hit { float t; int tri; vec2 uv; };
int stack[64];
// the nearest triangle, or (shade) how much light comes through all there is on the way
Hit walk(vec3 o, vec3 d, float far, bool shade, inout vec3 light) {
  Hit h = Hit(far, -1, vec2(0.0));
  vec3 inv = 1.0 / (d + vec3(equal(d, vec3(0.0))) * 1e-9);
  int sp = 0, node = 0;
  for (int guard = 0; guard < 4096; guard++) {
    vec4 a = texelFetch(uNodes, texel(node * 2), 0), b = texelFetch(uNodes, texel(node * 2 + 1), 0);
    int first = int(a.w), count = int(b.w);
    if (count > 0) {
      for (int i = first; i < first + count; i++) {
        vec4 p = texelFetch(uTri, texel(i * 3), 0), e = texelFetch(uTri, texel(i * 3 + 1), 0), f = texelFetch(uTri, texel(i * 3 + 2), 0);
        vec3 q = cross(d, f.xyz);
        float det = dot(e.xyz, q);
        if (abs(det) < 1e-12) continue;
        vec3 s = o - p.xyz;
        float u = dot(s, q) / det;
        if (u < 0.0 || u > 1.0) continue;
        vec3 r = cross(s, e.xyz);
        float v = dot(d, r) / det;
        if (v < 0.0 || u + v > 1.0) continue;
        float t = dot(f.xyz, r) / det;
        if (t <= 0.0 || t >= h.t) continue;
        if (!shade) { h = Hit(t, i, vec2(u, v)); continue; }
        // a mask, a glass or a lens lets some through; anything else stops it
        uint c = texelFetch(uAttr, texel(i), 0).w, look = uint(p.w);
        vec3 col = vec3((c >> 16) & 255u, (c >> 8) & 255u, c & 255u) / 255.0;
        if ((look & 7u) != 0u) light *= 0.8 * sqrt(max(col, vec3(0.02)));
        else if ((c >> 24) != 0u && look == 0u) light *= float(c >> 24) / 255.0;
        else { light = vec3(0.0); return h; }
      }
    } else {
      vec4 la = texelFetch(uNodes, texel(first * 2), 0), lb = texelFetch(uNodes, texel(first * 2 + 1), 0);
      vec4 ra = texelFetch(uNodes, texel(first * 2 + 2), 0), rb = texelFetch(uNodes, texel(first * 2 + 3), 0);
      float l = boxAt(o, inv, la.xyz, lb.xyz, h.t), r = boxAt(o, inv, ra.xyz, rb.xyz, h.t);
      if (l < 1e29 || r < 1e29) {
        bool left = l <= r;
        node = left ? first : first + 1;
        if (max(l, r) < 1e29) stack[sp++] = left ? first + 1 : first;
        continue;
      }
    }
    if (sp == 0) break;
    node = stack[--sp];
  }
  return h;
}
vec3 octOf(uint p) {
  vec2 e = vec2(p & 65535u, p >> 16) / 65535.0 * 2.0 - 1.0;
  vec3 v = vec3(e, 1.0 - abs(e.x) - abs(e.y));
  if (v.z < 0.0) v.xy = (1.0 - abs(v.yx)) * vec2(v.x >= 0.0 ? 1.0 : -1.0, v.y >= 0.0 ? 1.0 : -1.0);
  return normalize(v);
}
mat3 around(vec3 n) {
  vec3 t = normalize(abs(n.z) < 0.9 ? cross(vec3(0.0, 0.0, 1.0), n) : cross(vec3(1.0, 0.0, 0.0), n));
  return mat3(t, cross(n, t), n);
}
float schlick(float f0, float c) { return f0 + (1.0 - f0) * pow(clamp(1.0 - c, 0.0, 1.0), 5.0); }
vec3 schlick3(vec3 f0, float c) { return f0 + (1.0 - f0) * pow(clamp(1.0 - c, 0.0, 1.0), 5.0); }
float lum(vec3 c) { return dot(c, vec3(0.2126, 0.7152, 0.0722)); }
// GGX: its value times the cosine without the mirror's colour, and in y how likely a sample of what is seen of it is
vec2 ggx(vec3 N, vec3 V, vec3 L, float rough) {
  float a = max(rough * rough, 0.0016), nl = dot(N, L), nv = dot(N, V);
  if (nl <= 0.0 || nv <= 0.0) return vec2(0.0);
  vec3 H = normalize(V + L);
  float nh = max(dot(N, H), 0.0), a2 = a * a, d = nh * nh * (a2 - 1.0) + 1.0, D = a2 / (PI * d * d);
  float gv = 2.0 * nv / (nv + sqrt(a2 + (1.0 - a2) * nv * nv)), gl = 2.0 * nl / (nl + sqrt(a2 + (1.0 - a2) * nl * nl));
  return vec2(D * gv * gl / (4.0 * nv), D * gv / (4.0 * nv));
}
vec3 facet(vec3 N, vec3 V, float rough, vec2 r) {
  float a = max(rough * rough, 0.0016);
  mat3 m = around(N);
  vec3 v = V * m, h = normalize(vec3(a * v.xy, max(v.z, 1e-4)));
  float l = dot(h.xy, h.xy), R = sqrt(r.x), p = 2.0 * PI * r.y;
  vec3 x = l > 1e-7 ? vec3(-h.y, h.x, 0.0) / sqrt(l) : vec3(1.0, 0.0, 0.0), y = cross(h, x);
  float p1 = R * cos(p), s = 0.5 * (1.0 + h.z), p2 = mix(sqrt(1.0 - p1 * p1), R * sin(p), s);
  vec3 n = p1 * x + p2 * y + sqrt(max(0.0, 1.0 - p1 * p1 - p2 * p2)) * h;
  return m * normalize(vec3(a * n.xy, max(1e-4, n.z)));
}
vec3 bounced(vec3 N, vec2 r) {
  float R = sqrt(r.x), p = 2.0 * PI * r.y;
  return normalize(around(N) * vec3(R * cos(p), R * sin(p), sqrt(max(0.0, 1.0 - r.x))));
}
vec3 anyWay(vec2 r) { float z = r.x * 2.0 - 1.0, s = sqrt(max(0.0, 1.0 - z * z)), p = 2.0 * PI * r.y; return vec3(s * cos(p), s * sin(p), z); }
float mis(float a, float b) { return a * a / max(a * a + b * b, 1e-12); }

${TONE_GLSL}
vec4 heatOf(vec3 p, int part) {
  float rise;
  if (part >= 0) {
    float high = texelFetch(uPartHeat, ivec2(0, part), 0).r, q = clamp(clamp((sign(high) * (p.z - uHeatMix.z) - uHeatHalf) / max(abs(high), 0.01), 0.0, 1.0) * 6.0 - 0.5, 0.0, 5.0);
    int k = min(int(q), 4);
    rise = mix(texelFetch(uPartHeat, ivec2(1 + k, part), 0).r, texelFetch(uPartHeat, ivec2(2 + k, part), 0).r, q - float(k));
  } else { vec4 h = texture(uHeat, vec2(p.x - uHeatAt.x, -p.y - uHeatAt.y) / uHeatAt.zw); vec2 f = mix(h.xy, h.zw, uHeatMix.x); rise = p.z > uHeatMix.z ? f.x : f.y; }
  float n = float(textureSize(uShades, 0).x), at = clamp(rise / uHeatMix.y, 0.0, 1.0);
  return vec4(untoned(texture(uShades, vec2((at * (n - 1.0) + 0.5) / n, 0.5)).rgb), smoothstep(0.6, 9.0, rise) * 0.93);
}
void main() {
  ivec2 px = ivec2(gl_FragCoord.xy);
  seed = pcg(uvec2(px));
  vec2 j = rnd(), lens = rnd();
  // a pixel is a little wider than itself, as a lens has it
  vec2 off = vec2(j.x < 0.5 ? sqrt(2.0 * j.x) - 1.0 : 1.0 - sqrt(2.0 - 2.0 * j.x), j.y < 0.5 ? sqrt(2.0 * j.y) - 1.0 : 1.0 - sqrt(2.0 - 2.0 * j.y)) * 0.75;
  vec2 at = (gl_FragCoord.xy + off) / uSize;
  vec3 backdrop = mix(uBottom, uTop, clamp(at.y, 0.0, 1.0));
  vec2 s2 = (at * 2.0 - 1.0) * vec2(uSize.x / uSize.y, 1.0) * uTan;
  vec3 d = uFwd + uRight * s2.x + uUp * s2.y, o = uEye;
  if (uLens > 0.0) {
    float R = sqrt(lens.x) * uLens, p = 2.0 * PI * lens.y;
    vec3 to = o + d * uFocus;
    o += (uRight * cos(p) + uUp * sin(p)) * R;
    d = to - o;
  }
  d = normalize(d);

  vec3 way = vec3(1.0), sum = vec3(0.0), seenBase = vec3(0.0), seenFace = vec3(0.0);
  float seenFar = 0.0, solid = 0.0, chance = 0.0; // chance: how likely this ray was, 0 when a lamp is to be taken whole
  bool first = true, spent = false, offTable = false, inside = false, glint = false;
  vec3 thick = vec3(0.0); float cloud = 0.0;
  int turns = 0;
  for (int leg = 0; leg < 26; leg++) {
    vec3 none = vec3(1.0);
    Hit h = walk(o, d, 1e6, false, none);
    float down = d.z * uSide < -1e-5 ? (uTable - o.z) / d.z : -1.0;
    bool table = !inside && down > 0.0 && down < h.t && (uEye.z - uTable) * uSide > 0.0;

    if (inside) {
      float free = cloud > 0.0 ? -log(max(1e-6, 1.0 - rnd().x)) / cloud : 1e9;
      if (h.tri < 0) { inside = false; if (free > 1e8) continue; break; }
      if (free < h.t) { // turned by what clouds it
        o += d * free; way *= exp(-thick * free);
        vec2 r = rnd(); int i = min(int(r.x * float(${LAMP_COUNT})), ${LAMP_COUNT - 1}); vec2 q = rnd() * 2.0 - 1.0;
        vec3 L = normalize(uLampAt[i] + uLampRight[i].xyz * q.x * uLampRight[i].w + uLampUp[i].xyz * q.y * uLampUp[i].w);
        vec4 lamp = lampAt(i, L);
        if (lamp.w > 0.0) { vec3 clear = vec3(1.0); walk(o, L, 1e6, true, clear); sum += way * clear * lamp.rgb * float(${LAMP_COUNT}) / (lamp.w * 4.0 * PI); }
        d = anyWay(rnd()); spent = true;
        if (max(way.r, max(way.g, way.b)) < 0.02) break;
        continue;
      }
      way *= exp(-thick * h.t);
    }
    if (h.tri < 0 && !table) {
      if (first || offTable) { sum += way * backdrop; break; }
      vec3 l = room(d);
      for (int i = 0; i < ${LAMP_COUNT}; i++) { vec4 lamp = lampAt(i, d); if (lamp.w > 0.0 && !spent) l += lamp.rgb * (chance > 0.0 ? mis(chance, lamp.w / float(${LAMP_COUNT})) : 1.0); }
      sum += way * (turns > 1 ? min(l, vec3(4.0)) : l);
      break;
    }
    Skin s; vec3 p, N, G;
    int row = -1; bool part = false;
    if (table) {
      p = o + d * down; N = G = vec3(0.0, 0.0, uSide);
      // a cloth as bright as the backdrop where nothing shades it, so it has no edge
      s.base = min((first ? backdrop : 0.5 * (uTop + uBottom)) / uOpen, first ? vec3(4.0) : vec3(0.8));
      s.metal = 0.0; s.rough = 0.16; s.coat = 0.0; s.grain = 0.0; s.through = 0.0; s.f0 = 0.04; s.mask = 0.0; s.soft = 0.0;
    } else {
      p = o + d * h.t;
      uvec4 a = texelFetch(uAttr, texel(h.tri), 0);
      vec4 t0 = texelFetch(uTri, texel(h.tri * 3), 0), t1 = texelFetch(uTri, texel(h.tri * 3 + 1), 0), t2 = texelFetch(uTri, texel(h.tri * 3 + 2), 0);
      row = int(t1.w); part = row >= 0;
      G = normalize(cross(t1.xyz, t2.xyz));
      N = normalize(octOf(a.x) * (1.0 - h.uv.x - h.uv.y) + octOf(a.y) * h.uv.x + octOf(a.z) * h.uv.y);
      if (dot(G, N) < 0.0) G = -G;
      s = skinOf(vec4(vec3((a.w >> 16) & 255u, (a.w >> 8) & 255u, a.w & 255u) / 255.0, 1.0 - float(a.w >> 24) / 255.0), uint(t0.w));
    }
    vec3 V = -d;
    bool behind = dot(G, V) < 0.0;
    if (behind) { G = -G; N = -N; }
    float eps = 2e-4 + 2e-6 * length(p);
    float size = first ? h.t * uTan * 2.0 / uSize.y : 0.0;
    if (!table) {
      float near = 1.0 - smoothstep(0.02, 0.07, size);
      if (first && s.mask == 0.0 && s.through == 0.0) {
        // no real edge is a line: near one, the way it faces leans to the other side of it, and catches the light
        float round = max(0.045, size * 0.7), a = 2.0 * PI * rnd().x;
        mat3 m = around(G);
        vec3 w = m[0] * cos(a) + m[1] * sin(a), none2 = vec3(1.0);
        Hit e = walk(p + w * round - G * round * 0.3, -w, round, false, none2);
        if (e.tri >= 0) {
          vec3 g = normalize(cross(texelFetch(uTri, texel(e.tri * 3 + 1), 0).xyz, texelFetch(uTri, texel(e.tri * 3 + 2), 0).xyz));
          if (dot(g, w) < 0.0) g = -g;
          float lean = 0.5 * e.t / round;
          if (dot(g, w) > 0.3) N = normalize(mix(N, g, lean));
        }
      }
      wear(s, N, p, first ? near : 0.0);
    }
    if (uHeatOn && !table && (first || chance == 0.0 || glint)) {
      vec4 hot = heatOf(p, row);
      sum += way * hot.rgb * hot.a * 0.62;
      s.base = mix(s.base, hot.rgb * 0.38 * 3.14159265 / 3.2, hot.a); s.metal *= 1.0 - hot.a; s.through *= 1.0 - step(0.3, hot.a); s.mask = hot.a > 0.3 ? 0.0 : s.mask; s.coat *= 1.0 - 0.92 * hot.a; s.soft *= 1.0 - hot.a;
      s.f0 = mix(s.f0, 0.012, hot.a); s.rough = mix(s.rough, max(s.rough, 0.4), hot.a); // the scale's colours are to be read, so little is laid over them
    }
    if (dot(N, V) < 0.02) N = normalize(N + V * (0.02 - dot(N, V)));
    float nv = max(dot(N, V), 1e-3);
    if (first) {
      seenFace = N; seenFar = h.tri >= 0 && !table ? h.t : down; solid = 1.0;
      seenBase = table ? backdrop : s.metal > 0.5 ? vec3(0.7) : clamp(s.base, vec3(0.03), vec3(1.0));
    }

    if (s.through > 0.0) { // a lens or a glass: some light comes back, the rest bends into it
      float n = inside ? 1.52 : 1.0 / 1.52;
      vec3 H = facet(N, V, s.rough, rnd());
      float c = max(dot(V, H), 0.0), sin2 = n * n * (1.0 - c * c);
      float F = sin2 >= 1.0 ? 1.0 : schlick(${back(1.52).toFixed(4)}, inside ? sqrt(1.0 - sin2) : c);
      float often = first ? max(F, 0.35) : F; // what is seen straight on is what its gloss is judged by
      if (rnd().x < often) {
        way *= F / often;
        d = reflect(d, H);
        if (dot(d, G) <= 0.0) d = reflect(d, G);
        o = p + G * eps;
        if (!inside) { chance = 0.0; spent = false; }
      } else {
        way *= (1.0 - F) / max(1.0 - often, 1e-3);
        d = normalize(refract(d, H, n)); o = p - G * eps;
        inside = !inside;
        if (inside) {
          bool lensed = s.through > 0.6;
          vec3 c2 = clamp(s.base, vec3(0.004), vec3(0.96));
          thick = -log(c2) * (lensed ? 0.22 : 0.30);
          cloud = lensed ? 0.35 : 0.03;
        }
      }
      if (first) seenBase = vec3(0.8);
      first = false;
      continue;
    }
    if (inside) { spent = false; }

    // one of the ways a surface sends light on, and what it is worth
    vec3 mirror = mix(vec3(s.f0), s.base, s.metal);
    float Fc = s.coat * schlick(${back(1.52).toFixed(4)}, nv);
    float Fs = lum(schlick3(mirror, nv));
    float pick = rnd().x, pc = s.coat > 0.0 ? max(Fc, 0.12 * s.coat) : 0.0, ps = (1.0 - pc) * (s.metal > 0.5 ? 1.0 : clamp(Fs / (Fs + lum(s.base) * (1.0 - s.metal)), 0.12, 0.88)), pd = 1.0 - pc - ps;
    if (s.mask > 0.0) { ps = 0.0; pd = 1.0 - pc; }
    if (table) { ps = Fs * 0.55; pd = 1.0 - ps; }
    int lobe = pick < pc ? 0 : pick < pc + ps ? 1 : 2;
    float rough = lobe == 0 ? (s.mask > 0.0 ? s.rough : 0.12 + 0.3 * s.rough * s.rough) : s.rough;
    float under = 1.0 - Fc;
    if (lobe == 2) {
      way *= under / pd;
      if (table) way *= 1.0 - 0.55 * Fs; // (as the moving view has it: far from the board the table is the backdrop)
      else if (s.mask > 0.0) {
        if (rnd().x > s.mask) { o = p - G * eps; continue; } // through the mask, to the copper
      } else way *= 1.0 - schlick(s.f0, nv);
      way *= s.base;
      if (s.soft > 0.0 && turns == 0) { // it went in here and comes out beside
        vec2 r = rnd(); float R = -s.soft * log(max(0.02, 1.0 - r.x)), a = 2.0 * PI * r.y, deep = 1.5 * R + 0.02;
        mat3 m = around(G); vec3 out2 = p + (m[0] * cos(a) + m[1] * sin(a)) * R + G * deep, none3 = vec3(1.0);
        Hit e = walk(out2, -G, 2.0 * deep, false, none3);
        if (e.tri >= 0 && texelFetch(uTri, texel(e.tri * 3), 0).w == texelFetch(uTri, texel(h.tri * 3), 0).w) {
          vec3 g = normalize(cross(texelFetch(uTri, texel(e.tri * 3 + 1), 0).xyz, texelFetch(uTri, texel(e.tri * 3 + 2), 0).xyz));
          if (dot(g, G) < 0.0) g = -g;
          p = out2 - G * e.t; N = normalize(mix(N, g, step(dot(g, N), 0.98))); G = g;
        }
      }
    } else if (lobe == 1) way *= (table ? 0.55 : under) / ps;
    else way *= 1.0 / pc;
    vec3 from = p + G * eps;
    // a lamp looked for
    if (!(table && lobe == 1)) {
      vec2 r = rnd(); int i = min(int(r.x * float(${LAMP_COUNT})), ${LAMP_COUNT - 1}); vec2 q = rnd() * 2.0 - 1.0;
      vec3 L = normalize(uLampAt[i] + uLampRight[i].xyz * q.x * uLampRight[i].w + uLampUp[i].xyz * q.y * uLampUp[i].w);
      vec4 lamp = lampAt(i, L);
      float nl = dot(N, L);
      if (lamp.w > 0.0 && nl > 0.0 && dot(G, L) > 0.0) {
        float pdfL = lamp.w / float(${LAMP_COUNT}), pdfB; vec3 f;
        if (lobe == 2) { pdfB = nl / PI; f = vec3(pdfB); }
        else { vec2 g = ggx(N, V, L, rough); pdfB = g.y; float vh = dot(V, normalize(V + L)); f = g.x * (lobe == 0 ? vec3(s.coat * schlick(${back(1.52).toFixed(4)}, vh)) : schlick3(mirror, vh)); }
        vec3 c = way * f * lamp.rgb * mis(pdfL, pdfB) / pdfL;
        if (max(c.r, max(c.g, c.b)) > 1e-4) {
          vec3 clear = vec3(1.0); walk(from, L, 1e6, true, clear);
          c *= clear;
          sum += turns > 0 ? min(c, vec3(5.0)) : c;
        }
      }
    }
    // and on
    offTable = table && lobe == 1 && first;
    if (lobe == 2) { d = bounced(N, rnd()); chance = max(dot(N, d), 1e-4) / PI; }
    else {
      vec3 H = facet(N, V, rough, rnd());
      d = reflect(-V, H);
      vec2 g = ggx(N, V, d, rough);
      if (g.y <= 0.0) break;
      way *= g.x / g.y * (lobe == 0 ? vec3(s.coat * schlick(${back(1.52).toFixed(4)}, dot(V, H))) : schlick3(mirror, dot(V, H)));
      chance = g.y;
    }
    glint = lobe != 2 && rough < 0.3;
    if (dot(d, G) <= 0.0) break;
    o = from; first = false; spent = false;
    if (++turns > 6) break;
    float keep = clamp(max(way.r, max(way.g, way.b)), 0.05, 1.0);
    if (turns > 2) { if (rnd().x > keep) break; way /= keep; }
  }
  if (any(isnan(sum)) || any(isinf(sum))) sum = vec3(0.0);
  sum = min(sum, vec3(30.0));
  float k = 1.0 / float(uAt + 1), l = lum(sum);
  outSum = mix(texelFetch(uSum, px, 0), vec4(sum, l * l), k);
  outBase = mix(texelFetch(uBase, px, 0), vec4(solid > 0.0 ? seenBase : backdrop, solid), k);
  outFace = mix(texelFetch(uFace, px, 0), vec4(seenFace, seenFar), k);
}
`;
/** One pass of the filter that takes the grain out: what is like a pixel lends it its light, the farther the pass the wider; where the light is
 * already certain (by how much its samples differ and how many there are) it leaves it. A colour's detail stays, for it is taken off first. */
const CLEAN_FRAG = `#version 300 es
precision highp float;
uniform sampler2D uSum, uBase, uFace;
uniform int uWide;
uniform float uCount;
out vec4 outColor;
float lum(vec3 c) { return dot(c, vec3(0.2126, 0.7152, 0.0722)); }
void main() {
  ivec2 p = ivec2(gl_FragCoord.xy), top = textureSize(uSum, 0) - 1;
  vec4 c = texelFetch(uSum, p, 0), b = texelFetch(uBase, p, 0), f = texelFetch(uFace, p, 0);
  bool start = uWide == 1;
  vec3 base = b.rgb + 0.04;
  float m = 0.0, m2 = 0.0;
  if (start) {
    // how uncertain it is: from its own samples, evened with its neighbours'
    for (int y = -1; y <= 1; y++) for (int x = -1; x <= 1; x++) { vec4 q = texelFetch(uSum, clamp(p + ivec2(x, y), ivec2(0), top), 0); float l = lum(q.rgb); m += max(q.a - l * l, 0.0) / 9.0; }
    // a lone bright sample, brighter than all about it, is held to them till there are enough to tell
    float most = 0.0;
    for (int y = -1; y <= 1; y++) for (int x = -1; x <= 1; x++) if (x != 0 || y != 0) most = max(most, lum(texelFetch(uSum, clamp(p + ivec2(x, y), ivec2(0), top), 0).rgb));
    if (uCount < 200.0) c.rgb *= min(1.0, max(most, 1e-3) / max(lum(c.rgb), 1e-3));
    float more = lum(c.rgb / base) / max(lum(c.rgb), 1e-4);
    c = vec4(c.rgb / base, m / uCount * more * more);
  }
  float own = lum(c.rgb), sigma = 2.2 * sqrt(max(c.a, 0.0)) + 1e-4;
  vec4 sum = vec4(c.rgb, c.a); float w = 1.0;
  for (int y = -2; y <= 2; y++) for (int x = -2; x <= 2; x++) {
    if (x == 0 && y == 0) continue;
    ivec2 q = p + ivec2(x, y) * uWide;
    if (any(lessThan(q, ivec2(0))) || any(greaterThan(q, top))) continue;
    vec4 a = texelFetch(uSum, q, 0), g = texelFetch(uFace, q, 0), e = texelFetch(uBase, q, 0);
    if (start) a = vec4(a.rgb / (e.rgb + 0.04), c.a);
    float k = (x == 0 ? 0.375 : abs(x) == 1 ? 0.25 : 0.0625) * (y == 0 ? 0.375 : abs(y) == 1 ? 0.25 : 0.0625) / 0.140625;
    k *= pow(max(dot(normalize(f.xyz + 1e-6), normalize(g.xyz + 1e-6)), 0.0), 48.0);
    k *= exp(-abs(f.w - g.w) / max(0.004 * f.w * float(uWide), 1e-4) - abs(lum(a.rgb) - own) / sigma);
    vec3 db = abs(e.rgb - b.rgb);
    k *= exp(-(db.r + db.g + db.b) * 6.0 - abs(e.a - b.a) * 8.0);
    sum += vec4(a.rgb, a.a * k) * vec4(vec3(k), 1.0); w += k;
  }
  outColor = vec4(sum.rgb / w, sum.a / (w * max(w * 0.5, 1.0)));
}
`;
const SHOW_FRAG = `#version 300 es
precision highp float;
uniform sampler2D uSum, uBase;
uniform float uIn;
out vec4 outColor;
${TONE_GLSL}
void main() {
  ivec2 p = ivec2(gl_FragCoord.xy);
  vec3 c = texelFetch(uSum, p, 0).rgb * (texelFetch(uBase, p, 0).rgb + 0.04);
  float d = fract(52.9829189 * fract(dot(vec2(p), vec2(0.06711056, 0.00583715)))) - 0.5;
  outColor = vec4(toned(c) + d / 255.0, uIn);
}
`;

interface Frame { fbo: WebGLFramebuffer; tex: WebGLTexture[] }
export class Tracer {
  /** samples a pixel has, and will have */ count = 0;
  readonly samples = SAMPLES;
  private prog: Record<"trace" | "clean" | "show", WebGLProgram>;
  private vao: WebGLVertexArrayObject;
  private scene: { nodes: WebGLTexture; tri: WebGLTexture; attr: WebGLTexture } | null = null;
  private sums: [Frame, Frame] | null = null;
  private wash: [Frame, Frame] | null = null;
  private size: [number, number] = [0, 0];
  private view: TraceView | null = null;
  private tile = 0;
  private side = 128;
  private wait: { sync: WebGLSync; since: number } | null = null;
  /** how long a whole sample took, ms */ pace = 0;
  private begun = 0;
  constructor(private gl: WebGL2RenderingContext) {
    gl.getExtension("KHR_parallel_shader_compile");
    this.vao = gl.createVertexArray()!;
    this.prog = { trace: this.start(TRACE_FRAG), clean: this.start(CLEAN_FRAG), show: this.start(SHOW_FRAG) };
  }
  private start(frag: string): WebGLProgram {
    const gl = this.gl, p = gl.createProgram()!;
    for (const [kind, src] of [[gl.VERTEX_SHADER, FULL_VERT], [gl.FRAGMENT_SHADER, frag]] as const) { const s = gl.createShader(kind)!; gl.shaderSource(s, src); gl.compileShader(s); gl.attachShader(p, s); gl.deleteShader(s); }
    gl.linkProgram(p);
    return p;
  }
  private state: "making" | "good" | "bad" = "making";
  /** Whether its shaders are made; asked without waiting where the browser can say. */
  get ready(): boolean {
    if (this.state === "making") {
      const gl = this.gl, ext = gl.getExtension("KHR_parallel_shader_compile"), all = Object.values(this.prog);
      if (ext && !all.every((p) => gl.getProgramParameter(p, ext.COMPLETION_STATUS_KHR))) return false;
      const bad = all.find((p) => !gl.getProgramParameter(p, gl.LINK_STATUS));
      this.state = bad ? "bad" : "good";
      if (bad) console.warn("3D view: the traced picture is not available here", gl.getProgramInfoLog(bad), ...(gl.getAttachedShaders(bad) ?? []).map((s) => gl.getShaderInfoLog(s)));
    }
    return this.state === "good";
  }
  get broken(): boolean { return this.state === "bad"; }
  private tex(w: number, h: number, inner: number, format: number, type: number, data: ArrayBufferView | null): WebGLTexture {
    const gl = this.gl, t = gl.createTexture()!;
    gl.activeTexture(gl.TEXTURE8); gl.bindTexture(gl.TEXTURE_2D, t);
    for (const k of [gl.TEXTURE_MIN_FILTER, gl.TEXTURE_MAG_FILTER]) gl.texParameteri(gl.TEXTURE_2D, k, gl.NEAREST);
    for (const k of [gl.TEXTURE_WRAP_S, gl.TEXTURE_WRAP_T]) gl.texParameteri(gl.TEXTURE_2D, k, gl.CLAMP_TO_EDGE);
    gl.texImage2D(gl.TEXTURE_2D, 0, inner, w, h, 0, format, type, data);
    return t;
  }
  setScene(p: TracePack | null): void {
    const gl = this.gl;
    if (this.scene) for (const t of Object.values(this.scene)) gl.deleteTexture(t);
    this.scene = p && Math.max(p.nodeRows, p.triRows, p.attrRows) <= gl.getParameter(gl.MAX_TEXTURE_SIZE) ? {
      nodes: this.tex(p.wide, p.nodeRows, gl.RGBA32F, gl.RGBA, gl.FLOAT, p.nodes), tri: this.tex(p.wide, p.triRows, gl.RGBA32F, gl.RGBA, gl.FLOAT, p.tri),
      attr: this.tex(p.wide, p.attrRows, gl.RGBA32UI, gl.RGBA_INTEGER, gl.UNSIGNED_INT, p.attr),
    } : null;
    this.restart();
  }
  get hasScene(): boolean { return !!this.scene; }
  private frame(w: number, h: number, kinds: number[]): Frame {
    const gl = this.gl, tex = kinds.map((k) => this.tex(w, h, k, gl.RGBA, gl.FLOAT, null)), fbo = gl.createFramebuffer()!;
    gl.bindFramebuffer(gl.FRAMEBUFFER, fbo);
    tex.forEach((t, i) => gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.COLOR_ATTACHMENT0 + i, gl.TEXTURE_2D, t, 0));
    gl.drawBuffers(kinds.map((_, i) => gl.COLOR_ATTACHMENT0 + i));
    gl.bindFramebuffer(gl.FRAMEBUFFER, null);
    return { fbo, tex };
  }
  private free(): void {
    for (const f of [...(this.sums ?? []), ...(this.wash ?? [])]) { this.gl.deleteFramebuffer(f.fbo); for (const t of f.tex) this.gl.deleteTexture(t); }
    this.sums = this.wash = null;
  }
  /** Starts again: something moved. */
  restart(): void { this.count = 0; this.tile = 0; this.begun = 0; }
  look(v: TraceView): void { this.view = v; this.restart(); }
  private put(prog: WebGLProgram, unit: number, name: string, t: WebGLTexture): void {
    const gl = this.gl;
    gl.activeTexture(gl.TEXTURE0 + unit); gl.bindTexture(gl.TEXTURE_2D, t); gl.uniform1i(gl.getUniformLocation(prog, name), unit);
  }
  private quad(): void { const gl = this.gl; gl.bindVertexArray(this.vao); gl.drawArrays(gl.TRIANGLES, 0, 3); gl.bindVertexArray(null); }
  /** Traces the next tile, unless the last is still being worked on. True when a sample was finished by it. */
  step(now: number): boolean {
    const gl = this.gl, v = this.view, sc = this.scene;
    if (!v || !sc || !this.ready || this.count >= SAMPLES) return false;
    if (this.wait) {
      const s = gl.clientWaitSync(this.wait.sync, 0, 0);
      if (s === gl.TIMEOUT_EXPIRED) return false;
      gl.deleteSync(this.wait.sync);
      // a tile is to take less than a frame, so the page stays quick
      const took = now - this.wait.since;
      this.wait = null;
      if (this.tile === 0) this.side = Math.max(64, Math.min(4096, Math.round(this.side * (took < 20 ? 1.5 : took > 45 ? 0.7 : 1))));
    }
    if (!this.sums || this.size[0] !== v.width || this.size[1] !== v.height) {
      this.free(); this.size = [v.width, v.height];
      const kinds = [gl.RGBA32F, gl.RGBA16F, gl.RGBA16F];
      this.sums = [this.frame(v.width, v.height, kinds), this.frame(v.width, v.height, kinds)];
      this.wash = [this.frame(v.width, v.height, [gl.RGBA16F]), this.frame(v.width, v.height, [gl.RGBA16F])];
    }
    if (this.tile === 0) { this.begun = now; this.cols = Math.ceil(v.width / this.side); this.rows = Math.ceil(v.height / this.side); }
    const from = this.sums[this.count % 2], to = this.sums[(this.count + 1) % 2], p = this.prog.trace, u = (n: string) => gl.getUniformLocation(p, n);
    gl.useProgram(p);
    gl.disable(gl.BLEND); gl.disable(gl.DEPTH_TEST); gl.colorMask(true, true, true, true);
    gl.bindFramebuffer(gl.FRAMEBUFFER, to.fbo);
    gl.viewport(0, 0, v.width, v.height);
    this.put(p, 8, "uNodes", sc.nodes); this.put(p, 9, "uTri", sc.tri); this.put(p, 10, "uAttr", sc.attr);
    this.put(p, 11, "uSum", from.tex[0]); this.put(p, 12, "uBase", from.tex[1]); this.put(p, 13, "uFace", from.tex[2]);
    for (const [n, x] of [["uEye", v.eye], ["uRight", v.right], ["uUp", v.up], ["uFwd", v.fwd], ["uTop", v.top], ["uBottom", v.bottom], ["uOpen", v.rig.open]] as const) gl.uniform3f(u(n), x[0], x[1], x[2]);
    gl.uniform2f(u("uSize"), v.width, v.height);
    gl.uniform1f(u("uTan"), v.tan); gl.uniform1f(u("uTable"), v.table); gl.uniform1f(u("uLens"), v.lens); gl.uniform1f(u("uFocus"), v.focus);
    gl.uniform1i(u("uAt"), this.count);
    putRig(gl, p, v.rig, v.side);
    gl.uniform1i(u("uHeatOn"), 0); v.heat?.(p);
    const w = Math.ceil(v.width / this.cols), h = Math.ceil(v.height / this.rows), x = this.tile % this.cols, y = this.rows - 1 - ((this.tile / this.cols) | 0);
    gl.enable(gl.SCISSOR_TEST); gl.scissor(x * w, y * h, w, h);
    this.quad();
    gl.disable(gl.SCISSOR_TEST);
    gl.bindFramebuffer(gl.FRAMEBUFFER, null);
    const sync = gl.fenceSync(gl.SYNC_GPU_COMMANDS_COMPLETE, 0);
    if (sync) this.wait = { sync, since: now };
    gl.flush();
    if (++this.tile < this.cols * this.rows) return false;
    this.tile = 0; this.count++; this.pace = now - this.begun;
    return true;
  }
  private cols = 1; private rows = 1;
  /** The picture so far on the canvas, over what is there by `fade`. */
  show(fade: number): void {
    const gl = this.gl, s = this.sums?.[this.count % 2], wash = this.wash;
    if (!s || !wash || !this.count) return;
    gl.disable(gl.BLEND); gl.disable(gl.DEPTH_TEST);
    gl.viewport(0, 0, this.size[0], this.size[1]);
    const p = this.prog.clean;
    gl.useProgram(p);
    this.put(p, 12, "uBase", s.tex[1]); this.put(p, 13, "uFace", s.tex[2]);
    gl.uniform1f(gl.getUniformLocation(p, "uCount"), this.count);
    let from = s.tex[0];
    for (let i = 0; i < 5; i++) {
      gl.bindFramebuffer(gl.FRAMEBUFFER, wash[i % 2].fbo);
      this.put(p, 11, "uSum", from); gl.uniform1i(gl.getUniformLocation(p, "uWide"), 1 << i);
      this.quad(); from = wash[i % 2].tex[0];
    }
    gl.bindFramebuffer(gl.FRAMEBUFFER, null);
    const q = this.prog.show;
    gl.useProgram(q);
    this.put(q, 11, "uSum", from); this.put(q, 12, "uBase", s.tex[1]);
    gl.uniform1f(gl.getUniformLocation(q, "uIn"), fade);
    if (fade < 1) gl.enable(gl.BLEND);
    this.quad();
    gl.disable(gl.BLEND); gl.enable(gl.DEPTH_TEST);
  }
  destroy(): void {
    this.setScene(null); this.free();
    if (this.wait) this.gl.deleteSync(this.wait.sync);
    for (const p of Object.values(this.prog)) this.gl.deleteProgram(p);
    this.gl.deleteVertexArray(this.vao);
  }
}
