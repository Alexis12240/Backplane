// Raw WebGL2 3D viewer for Backplane boards (+ streaming parts) and Mech STEP models.
// Ports native/gpui/src/viewers/solid.wgsl & raster.rs:
//   - Linear RGB colors (0xTTRRGGBB, TT = transparency 0..255), sRGB transfer once on output
//   - PBR color-estimate material model (estimate, GGX lit, analytic studio env, fresnel, glossy soldermask coat)
//   - Two-pass rendering: opaque pass (depthMask true) -> translucent pass (TT > 0, depthMask false) -> fading parts
//   - Vertical linear-light Backdrop gradient (DARK #4d535e->#353a43, LIGHT #f5f6f8->#e1e4e9)
//   - Smooth vertex normals decoded off-thread by mesh-worker.ts; zero idle repaint loops

import { fnv1a64Hex, type CborValue } from "./cbor";
import { assetUrl } from "../asset-url";
import { solidViewAngles, type SolidViewName } from "./viewer-tools";
import type { HandView, MarkHand } from "./mark-hand";
import { rayHit, type MarkView, type Pt, type Vec3 } from "./design-marks";

import { between, cells, partRow, type HeatFilm } from "./heat-data";
import { LAMP_COUNT, LAMPS, putRig, rig, STUDIO_GLSL, type Rig } from "./studio-light";
import { lightFor, TONE_GLSL } from "./tone";
import { SURFACE_GLSL } from "./surface";
import { LAMP_LIGHT_GLSL, Moving, SHADOW_GLSL, type MovingView } from "./moving";
import { smokeAt, type Box, type Smoke } from "./smoke";
import type { Tracer } from "./trace3d";
import type { TraceBatch, TracePack } from "./trace-bvh";
import { packRelief, reliefOf, stand, type Relief } from "./relief";

export type SolidWireMode = "off" | "overlay" | "only";
export type SolidShadeMode = "studio" | "clay" | "normals";

export interface Solid3DCallbacks {
  onStatus?: (msg: string, streaming?: boolean) => void;
  onUserMove?: () => void;
  /** How far the traced picture is, 0 to 1 (0: the moving view is on show). */
  onTraced?: (way: number) => void;
  /** On a phone: the modes, and marks that stay where they are put on the model. Given from outside: this chunk is loaded alone. */
  hand?: ((view: HandView) => MarkHand) | null;
}

const FOV = (35 * Math.PI) / 180;

interface GpuSubBatch {
  vao: WebGLVertexArrayObject;
  posBuf: WebGLBuffer;
  nrmBuf: WebGLBuffer;
  colBuf: WebGLBuffer;
  lookBuf: WebGLBuffer | null;
  vertCount: number;
}

interface GpuBatch {
  opaque: GpuSubBatch | null;
  translucent: GpuSubBatch | null;
  fadeStartMs: number; // 0 = board (always 1.0), >0 = streaming part fading in over 300ms
  kept: TraceBatch; // its triangles, for the traced picture
  refs?: string[]; // a part's instances, one after the other in the buffers
}

const BG_VERT_SRC = `#version 300 es
precision highp float;
out vec2 vUv;
void main() {
  float x = (gl_VertexID & 1) == 0 ? -1.0 : 1.0;
  float y = (gl_VertexID & 2) == 0 ? -1.0 : 1.0;
  vUv = vec2(x * 0.5 + 0.5, 1.0 - (y * 0.5 + 0.5));
  gl_Position = vec4(x, y, 0.0, 1.0);
}
`;

const BG_FRAG_SRC = `#version 300 es
precision highp float;
in vec2 vUv;
uniform vec3 uBgTop;
uniform vec3 uBgBot;
out vec4 outColor;

vec3 linearToSrgb(vec3 c) {
  vec3 lo = c * 12.92;
  vec3 hi = 1.055 * pow(max(c, vec3(0.0)), vec3(1.0 / 2.4)) - 0.055;
  return mix(lo, hi, step(vec3(0.0031308), c));
}

void main() {
  vec3 lin = mix(uBgTop, uBgBot, clamp(vUv.y, 0.0, 1.0));
  outColor = vec4(linearToSrgb(clamp(lin, 0.0, 1.0)), 1.0);
}
`;

const VERT_SRC = `#version 300 es
precision highp float;
layout(location = 0) in vec3 aPos;
layout(location = 1) in vec3 aNrm;
layout(location = 2) in vec4 aCol;
layout(location = 3) in uint aLook;

uniform mat4 uMvp;
uniform ivec2 uPart; // the batch's first instance there, and the vertices of one (0: the board)

flat out uint vLook; // what the surface is made of (mesh-worker.ts decodeLooks), 0: not said
flat out int vPart; // the instance's row of uPartHeat; under 0 for the board
out vec3 vPos;
out vec3 vNrm;
out vec4 vCol;
out vec3 vBary;

void main() {
  vPart = uPart.y > 0 ? uPart.x + gl_VertexID / uPart.y : -1;
  vPos = aPos;
  vNrm = aNrm;
  vCol = aCol;
  vLook = aLook;
  int vid = gl_VertexID % 3;
  vBary = vid == 0 ? vec3(1.0, 0.0, 0.0) : (vid == 1 ? vec3(0.0, 1.0, 0.0) : vec3(0.0, 0.0, 1.0));
  gl_Position = uMvp * vec4(aPos, 1.0);
}
`;

const FRAG_SRC = `#version 300 es
precision highp float;
in vec3 vPos;
in vec3 vNrm;
in vec4 vCol;
in vec3 vBary;

uniform vec3 uEye;
uniform vec3 uRight;
uniform vec3 uUp;
uniform vec3 uFwd;
uniform float uFade;
uniform int uWireMode;
uniform int uShadeMode;
flat in int vPart;
flat in uint vLook;
uniform float uPixel; // how much a pixel covers a millimetre away, mm
uniform bool uHeatOn;
uniform highp sampler2D uPartHeat; // an instance's row: how high it is over its face, mm (under 0: on the back), then its layers' rises from the board up, K (under 0: not known)
uniform bool uReliefOn;
uniform sampler2D uRelief; // relief.ts packRelief
uniform vec4 uReliefAt; // left, bottom, a cell's side; how far the faces are from the height between them, mm
uniform sampler2D uHeat; // the front's and the back's rise at two instants, K
uniform sampler2D uShades;
uniform vec4 uHeatAt; // the board's corner and size, mm
uniform vec3 uHeatMix; // from the first instant to the second, the scale's length in K, the height between the faces

uniform bool uDirect; // straight to the screen: a drawing of the shape, or a machine without the frames in between
layout(location = 0) out vec4 outColor;
layout(location = 1) out vec4 outFace; // which way it faces, and how well it mirrors

const float PI = 3.14159265;
${STUDIO_GLSL}
${LAMP_LIGHT_GLSL}
${SHADOW_GLSL}
${SURFACE_GLSL}
${TONE_GLSL}
vec3 linearToSrgb(vec3 c) { return mix(c * 12.92, 1.055 * pow(max(c, vec3(0.0)), vec3(1.0 / 2.4)) - 0.055, step(vec3(0.0031308), c)); }
vec4 reliefAt(vec2 p) { return texture(uRelief, (p - uReliefAt.xy) / (uReliefAt.z * vec2(textureSize(uRelief, 0)))); }
// how much light gets to a point among the parts (relief.rs standing): a wall reads the ground beside its foot, and more light the higher it is
float standing(vec3 p, vec3 N) {
  float side = p.z > uHeatMix.z ? 1.0 : -1.0;
  float z = side * (p.z - uHeatMix.z) - uReliefAt.w;
  float cell = uReliefAt.z;
  vec4 o = reliefAt(p.xy + N.xy * cell * 1.5), i = reliefAt(p.xy - N.xy * cell * 1.5);
  vec2 there = side > 0.0 ? o.xy : o.zw;
  float inside = side > 0.0 ? i.x : i.z;
  float up = clamp(z / max(inside, 0.5), 0.0, 1.0);
  // a part's own top: the grid is too coarse for the pins that stand on it, so they shade it less than they do the board
  float own = clamp((z - 0.3) / 1.2, 0.0, 1.0) * abs(N.z);
  float under = clamp((there.x - z - cell) / (cell * 3.0 + 1.0), 0.0, 1.0) * (1.0 - 0.8 * own);
  float light = mix(there.y, 1.0, 0.65 * own);
  return mix(light, mix(light, 1.0, up) * mix(0.8, 1.0, up), 1.0 - abs(N.z)) * (1.0 - 0.55 * under);
}
// a part's rise at a height, evenly from layer to layer
float layered(int part, float z) {
  float high = texelFetch(uPartHeat, ivec2(0, part), 0).r;
  float q = clamp((sign(high) * (z - uHeatMix.z) - uReliefAt.w) / max(abs(high), 0.01), 0.0, 1.0) * 6.0 - 0.5;
  q = clamp(q, 0.0, 5.0);
  int k = min(int(q), 4);
  return mix(texelFetch(uPartHeat, ivec2(1 + k, part), 0).r, texelFetch(uPartHeat, ivec2(2 + k, part), 0).r, q - float(k));
}

void main() {
  float alpha = vCol.a;
  vec3 V = normalize(uEye - vPos);
  vec3 N = dot(vNrm, vNrm) > 1e-8 ? normalize(vNrm) : V; // (a triangle with no area faces nowhere)
  if (dot(N, V) < 0.0) N = -N;
  Skin s = skinOf(vCol, vLook);
  float size = dot(vPos - uEye, uFwd) * uPixel;
  if (uShadeMode == 0) wear(s, N, vPos, 1.0 - smoothstep(0.02, 0.07, size));

  vec3 keyDir = normalize(-uRight * 0.55 + uUp * 0.75 - uFwd * 0.65);
  vec3 fillDir = normalize(uRight * 0.85 + uUp * 0.25 - uFwd * 0.35);
  vec3 rimDir = normalize(-uRight * 0.35 - uUp * 0.45 + uFwd * 0.82);
  float lamps = uReliefOn && uShadeMode != 2 ? standing(vPos, N) : 1.0;
  vec3 shine = vec3(0.0); // what a mask gives back from its top, whatever is under it
  float gloss = 0.0;

  vec3 rgb;
  if (uShadeMode == 2) {
    // Diagnostic world-normal shading
    rgb = N * 0.5 + vec3(0.5);
  } else if (uShadeMode == 1) {
    // Matte CAD clay shading for geometry & curvature inspection
    vec3 clay = vec3(0.62, 0.65, 0.70);
    float keyN = max(dot(N, keyDir), 0.0);
    float fillN = max(dot(N, fillDir), 0.0);
    float rimN = max(dot(N, rimDir), 0.0);
    rgb = clay * (0.24 + 0.68 * keyN + 0.32 * fillN + 0.18 * rimN);
  } else {
    float nv = clamp(dot(N, V), 0.02, 1.0), turn = hashAt(gl_FragCoord.xy) * 6.2831853;
    vec3 R = reflect(-V, N), f0 = mix(vec3(s.f0), s.base, s.metal);
    // the mirror's share, by how rough it is and how flat it is seen (Karis' fit)
    vec4 k = s.rough * vec4(-1.0, -0.0275, -0.572, 0.022) + vec4(1.0, 0.0425, 1.04, -0.04);
    float e = min(k.x * k.x, exp2(-9.28 * nv)) * k.x + k.y;
    vec3 back = f0 * (-1.04 * e + k.z) + (1.04 * e + k.w);
    float coat = s.coat * (0.0426 + 0.9574 * pow(1.0 - nv, 5.0)), roughC = s.mask > 0.0 ? s.rough : 0.12 + 0.3 * s.rough * s.rough;
    vec3 under = room(N) * 0.75 + room(vec3(N.xy, -N.z)) * 0.1, spec = mix(room(R), room(N), s.rough * s.rough), top = room(R);
    vec3 lit = vec3(0.0);
    for (int i = 0; i < ${LAMP_COUNT}; i++) {
      float nl = dot(N, uLampAt[i]), wide = uLampWide[i], in_ = 1.0;
      float falls = max(0.0, (nl + 0.3 * wide) / (1.0 + 0.3 * wide));
      if (!uDirect && i < 3) in_ = seen(i, vPos + N * 0.05, wide, turn, 8);
      lit += uFalls[i] * falls * in_;
      float hid = mix(1.0, in_, 0.65);
      spec += uLampLight[i] * mirrored(i, R, s.rough) * hid;
      top += uLampLight[i] * mirrored(i, R, roughC) * hid;
    }
    vec3 inner = s.base * (1.0 - s.metal) * (1.0 - s.f0) * (under * lamps + lit / PI);
    // light that goes a little way in comes round an edge, and through a lens
    inner += s.base * s.soft * 0.35 * (1.0 - nv) * under;
    if (s.through > 0.0) inner = inner * 0.55 + sqrt(max(s.base, vec3(0.0))) * s.through * (0.10 + 0.30 * (1.0 - nv) * (1.0 - nv)) * (under + uFalls[0] * 0.3 * max(0.0, -dot(N, uLampAt[0])));
    rgb = (inner + (s.mask > 0.0 ? vec3(0.0) : spec * back * mix(0.35, 1.0, lamps))) * (1.0 - coat); // (a mask has the one gloss, its top's)
    shine = top * coat * mix(0.35, 1.0, lamps);
    if (s.mask == 0.0) rgb += shine;
    gloss = s.metal > 0.5 ? 0.0 : clamp(s.coat, 0.0, 1.0) * (1.0 - smoothstep(0.2, 0.5, roughC));
  }

  float outAlpha = alpha * uFade;
  if (uWireMode > 0) {
    vec3 d = fwidth(vBary);
    vec3 a3 = smoothstep(vec3(0.0), d * 1.35, vBary);
    float edge = 1.0 - min(min(a3.x, a3.y), a3.z);
    vec3 wireCol = uShadeMode == 1 ? vec3(0.10, 0.14, 0.20) : vec3(0.18, 0.68, 0.98);
    if (uWireMode == 2) {
      if (edge < 0.08) discard;
      rgb = wireCol;
      outAlpha = edge * uFade;
    } else {
      rgb = mix(rgb, wireCol, edge * 0.72);
    }
  }
  float warm = 0.0;
  if (uHeatOn) {
    float rise = 0.0;
    if (vPart >= 0) rise = layered(vPart, vPos.z);
    else {
      vec4 h = texture(uHeat, vec2(vPos.x - uHeatAt.x, -vPos.y - uHeatAt.y) / uHeatAt.zw);
      vec2 faces = mix(h.xy, h.zw, uHeatMix.x);
      rise = vPos.z > uHeatMix.z ? faces.x : faces.y;
    }
    float way = clamp(rise / uHeatMix.y, 0.0, 1.0);
    float n = float(textureSize(uShades, 0).x);
    vec3 hot = texture(uShades, vec2((way * (n - 1.0) + 0.5) / n, 0.5)).rgb;
    float shade = (0.42 + 0.45 * max(dot(N, keyDir), 0.0) + 0.18 * max(dot(N, fillDir), 0.0)) * lamps;
    // what is hot shines, what has not warmed looks as it is, and a surface's own marks and gloss show through
    hot *= mix(0.35 + 0.72 * shade, 1.0, smoothstep(0.55, 1.0, way) * 0.7) * (0.9 + 0.3 * dot(toned(rgb), vec3(0.3, 0.59, 0.11)));
    warm = smoothstep(0.6, 9.0, rise) * 0.93;
    rgb = mix(rgb, untoned(hot), warm);
    gloss *= 1.0 - 0.6 * warm;
  }
  // a mask's own colour is as thick as it is, its gloss is whole
  vec4 light = s.mask > 0.0 && uShadeMode == 0 ? vec4(rgb * outAlpha + shine * uFade * (1.0 - warm), outAlpha) : vec4(rgb * outAlpha, outAlpha);
  if (uDirect) { vec3 c = light.rgb / max(outAlpha, 1e-3); light = vec4((uShadeMode == 0 ? toned(c) : linearToSrgb(clamp(c, 0.0, 1.0))) * outAlpha, outAlpha); }
  outColor = light;
  outFace = vec4(N * 0.5 + 0.5, gloss * uFade);
  outFace.rgb *= vCol.a > 0.999 && uFade > 0.999 ? 1.0 : outFace.a;
}
`;

function srgbToLinearByte(c: number): number {
  const v = c / 255;
  return v <= 0.04045 ? v / 12.92 : Math.pow((v + 0.055) / 1.055, 2.4);
}

// Backdrop::DARK (#4d535e -> #353a43) and Backdrop::LIGHT (#f5f6f8 -> #e1e4e9) in linear light
const BG_DARK_TOP: [number, number, number] = [
  srgbToLinearByte(0x4d),
  srgbToLinearByte(0x53),
  srgbToLinearByte(0x5e),
];
const BG_DARK_BOT: [number, number, number] = [
  srgbToLinearByte(0x35),
  srgbToLinearByte(0x3a),
  srgbToLinearByte(0x43),
];
const BG_LIGHT_TOP: [number, number, number] = [
  srgbToLinearByte(0xf5),
  srgbToLinearByte(0xf6),
  srgbToLinearByte(0xf8),
];
const BG_LIGHT_BOT: [number, number, number] = [
  srgbToLinearByte(0xe1),
  srgbToLinearByte(0xe4),
  srgbToLinearByte(0xe9),
];

function compileShader(gl: WebGL2RenderingContext, type: number, src: string): WebGLShader {
  const s = gl.createShader(type);
  if (!s) throw new Error("createShader failed");
  gl.shaderSource(s, src);
  gl.compileShader(s);
  if (!gl.getShaderParameter(s, gl.COMPILE_STATUS)) {
    const log = gl.getShaderInfoLog(s) || "shader compile error";
    gl.deleteShader(s);
    throw new Error(log);
  }
  return s;
}

function linkProgram(gl: WebGL2RenderingContext, vertSrc: string, fragSrc: string): WebGLProgram {
  const vs = compileShader(gl, gl.VERTEX_SHADER, vertSrc);
  const fs = compileShader(gl, gl.FRAGMENT_SHADER, fragSrc);
  const prog = gl.createProgram();
  if (!prog) throw new Error("createProgram failed");
  gl.attachShader(prog, vs);
  gl.attachShader(prog, fs);
  gl.linkProgram(prog);
  gl.deleteShader(vs);
  gl.deleteShader(fs);
  if (!gl.getProgramParameter(prog, gl.LINK_STATUS)) {
    const log = gl.getProgramInfoLog(prog) || "program link error";
    gl.deleteProgram(prog);
    throw new Error(log);
  }
  return prog;
}

// Column-major 4x4 matrix helpers
function mul4(a: Float32Array, b: Float32Array): Float32Array {
  const o = new Float32Array(16);
  for (let c = 0; c < 4; c++) {
    for (let r = 0; r < 4; r++) {
      o[c * 4 + r] =
        a[0 * 4 + r] * b[c * 4 + 0] +
        a[1 * 4 + r] * b[c * 4 + 1] +
        a[2 * 4 + r] * b[c * 4 + 2] +
        a[3 * 4 + r] * b[c * 4 + 3];
    }
  }
  return o;
}

function perspective(fovRad: number, aspect: number, near: number, far: number): Float32Array {
  const f = 1 / Math.tan(fovRad * 0.5);
  const nf = 1 / (near - far);
  const m = new Float32Array(16);
  m[0] = f / aspect;
  m[5] = f;
  m[10] = (far + near) * nf;
  m[11] = -1;
  m[14] = 2 * far * near * nf;
  return m;
}

function normalize3(v: [number, number, number]): [number, number, number] {
  const l = Math.hypot(v[0], v[1], v[2]) || 1;
  return [v[0] / l, v[1] / l, v[2] / l];
}

function cross3(a: [number, number, number], b: [number, number, number]): [number, number, number] {
  return [
    a[1] * b[2] - a[2] * b[1],
    a[2] * b[0] - a[0] * b[2],
    a[0] * b[1] - a[1] * b[0],
  ];
}

function dot3(a: [number, number, number], b: [number, number, number]): number {
  return a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
}

/** Half the view's height, a unit away: 35 degrees in all. */
const TAN = Math.tan((17.5 * Math.PI) / 180);

export class Solid3DViewer {
  private canvas: HTMLCanvasElement;
  private gl: WebGL2RenderingContext | null = null;
  private bgProg: WebGLProgram | null = null;
  private bgVao: WebGLVertexArrayObject | null = null;
  private uBgTop: WebGLUniformLocation | null = null;
  private uBgBot: WebGLUniformLocation | null = null;
  private prog: WebGLProgram | null = null;
  private uMvp: WebGLUniformLocation | null = null;
  private uEye: WebGLUniformLocation | null = null;
  private uRight: WebGLUniformLocation | null = null;
  private uUp: WebGLUniformLocation | null = null;
  private uFwd: WebGLUniformLocation | null = null;
  private uFade: WebGLUniformLocation | null = null;
  private uWireMode: WebGLUniformLocation | null = null;
  private uShadeMode: WebGLUniformLocation | null = null;
  private uPixel: WebGLUniformLocation | null = null;
  private worker: Worker | null = null;
  private film: { of: HeatFilm; cells: Uint16Array; at: number; instant: number } | null = null;
  private heatTex: { faces: WebGLTexture; shades: WebGLTexture; parts: WebGLTexture } | null = null;
  private relief: { of: Relief; tex: WebGLTexture | null; stale: boolean; any: boolean } | null = null;

  private boardBatch: GpuBatch | null = null;
  private partBatches: GpuBatch[] = [];
  private activeKey = "";
  private lastMeshId = "";
  private nextJobId = 1;
  private partsTotal = 0;
  private partsDone = 0;

  // Orbit camera state
  private center: [number, number, number] = [0, 0, 0];
  private target: [number, number, number] = [0, 0, 0];
  /** The board whose view the person moved: a save of it leaves the camera where it is, until a named view or Fit. */
  private moved = "";
  private radius = 50;
  private dist = 120;
  private yaw = 0.6;
  private pitch = 0.7;
  private lightTheme = false;
  private wireMode: SolidWireMode = "off";
  private shadeMode: SolidShadeMode = "studio";

  private dirty = false;
  private rafId = 0;
  private pointers = new Map<number, { x: number; y: number; button: number; shift: boolean }>();
  private pinchDist = 0;
  private resizeObs: ResizeObserver;
  private cbs: Solid3DCallbacks;
  hand?: MarkHand;
  /** The corners of what is on show, for the place under a finger (kept only where there are marks). */
  private corners: Float32Array[] = [];
  private tapAt: { id: number; x: number; y: number } | null = null;

  /** The camera: what a model point (mm) is multiplied with, its eye and its axes. */
  private pose(w: number, h: number) {
    const cp = Math.cos(this.pitch), sp = Math.sin(this.pitch), cy = Math.cos(this.yaw), sy = Math.sin(this.yaw), g = this.target;
    const eye: Vec3 = [g[0] + this.dist * cp * sy, g[1] - this.dist * cp * cy, g[2] + this.dist * sp];
    const fwd = normalize3([g[0] - eye[0], g[1] - eye[1], g[2] - eye[2]]);
    const worldUp: Vec3 = Math.abs(fwd[2]) > 0.99 ? [0, 1, 0] : [0, 0, 1];
    const right = normalize3(cross3(fwd, worldUp)), up = cross3(right, fwd);
    const view = new Float32Array([
      right[0], up[0], -fwd[0], 0,
      right[1], up[1], -fwd[1], 0,
      right[2], up[2], -fwd[2], 0,
      -dot3(right, eye), -dot3(up, eye), dot3(fwd, eye), 1,
    ]);
    const near = Math.max(0.01, this.dist * 0.01), far = Math.max(this.dist * 12, this.radius * 24);
    return { eye, fwd, right, up, mvp: mul4(perspective(FOV, w / h, near, far), view) };
  }
  /** The plane through a mark's place that faces the reader, as a flat view in mm. */
  private lens(anchor?: Vec3): MarkView | null {
    const w = this.canvas.clientWidth, h = this.canvas.clientHeight;
    if (!anchor || !w || !h) return null;
    const { eye, fwd, right, up } = this.pose(w, h), d: Vec3 = [anchor[0] - eye[0], anchor[1] - eye[1], anchor[2] - eye[2]], depth = dot3(d, fwd);
    if (depth <= this.dist * 0.01) return null;
    const scale = h / 2 / Math.tan(FOV / 2) / depth;
    return { w, h, x: w / 2 + dot3(d, right) * scale, y: h / 2 - dot3(d, up) * scale, scale };
  }
  /** The place on the model under a finger; beside it, in the plane the camera turns about. */
  private place(p: Pt): Vec3 | undefined {
    const w = this.canvas.clientWidth, h = this.canvas.clientHeight;
    if (!w || !h) return undefined;
    const { eye, fwd, right, up } = this.pose(w, h), k = Math.tan(FOV / 2) / (h / 2), x = (p[0] - w / 2) * k, y = (h / 2 - p[1]) * k;
    const d = [0, 1, 2].map((i) => fwd[i] + right[i] * x + up[i] * y) as Vec3;
    let t = Infinity;
    for (const c of this.corners) { const hit = rayHit(c, eye, d); if (hit !== null && hit < t) t = hit; }
    if (t === Infinity) t = this.dist;
    return [eye[0] + d[0] * t, eye[1] + d[1] * t, eye[2] + d[2] * t];
  }
  /** The pose viewer.mech_select takes: for the hub's own points (µm, y down), depth 0 to 1. */
  hubPose(): number[] {
    const m = Array.from(this.pose(this.canvas.clientWidth || 1, this.canvas.clientHeight || 1).mvp);
    for (let c = 0; c < 4; c++) m[c * 4 + 2] = (m[c * 4 + 2] + m[c * 4 + 3]) / 2;
    return m.map((v, i) => (i < 12 ? (v / 1000) * (i >= 4 && i < 8 ? -1 : 1) : v));
  }
  size(): [number, number] { return [this.canvas.clientWidth, this.canvas.clientHeight]; }

  constructor(container: HTMLElement, cbs: Solid3DCallbacks = {}) {
    this.cbs = cbs;
    this.canvas = document.createElement("canvas");
    this.canvas.className = "bp-viewer-canvas";
    this.canvas.style.width = "100%";
    this.canvas.style.height = "100%";
    this.canvas.style.display = "block";
    this.canvas.style.touchAction = "none";
    container.appendChild(this.canvas);

    const gl = this.canvas.getContext("webgl2", {
      antialias: true,
      alpha: false,
      preserveDrawingBuffer: true, // allows headless screenshot inspection
    });
    if (gl) {
      this.gl = gl;
      this.bgProg = linkProgram(gl, BG_VERT_SRC, BG_FRAG_SRC);
      this.bgVao = gl.createVertexArray();
      this.uBgTop = gl.getUniformLocation(this.bgProg, "uBgTop");
      this.uBgBot = gl.getUniformLocation(this.bgProg, "uBgBot");

      this.prog = linkProgram(gl, VERT_SRC, FRAG_SRC);
      this.uMvp = gl.getUniformLocation(this.prog, "uMvp");
      this.uEye = gl.getUniformLocation(this.prog, "uEye");
      this.uRight = gl.getUniformLocation(this.prog, "uRight");
      this.uUp = gl.getUniformLocation(this.prog, "uUp");
      this.uFwd = gl.getUniformLocation(this.prog, "uFwd");
      this.uFade = gl.getUniformLocation(this.prog, "uFade");
      this.uWireMode = gl.getUniformLocation(this.prog, "uWireMode");
      this.uShadeMode = gl.getUniformLocation(this.prog, "uShadeMode");
      this.uPixel = gl.getUniformLocation(this.prog, "uPixel");
      gl.enable(gl.DEPTH_TEST);
      gl.blendFunc(gl.ONE, gl.ONE_MINUS_SRC_ALPHA);
    } else {
      this.cbs.onStatus?.("WebGL2 is unavailable in this browser");
    }

    try {
      this.worker = new Worker(assetUrl("mesh-worker.js"), { type: "module" });
      this.worker.onmessage = (ev) => this.onWorkerMessage(ev.data);
    } catch {
      this.cbs.onStatus?.("3D worker unavailable");
    }

    this.resizeObs = new ResizeObserver(() => this.scheduleDraw());
    this.resizeObs.observe(this.canvas);

    if (cbs.hand) this.hand = cbs.hand({ canvas: this.canvas, draw: () => { this.draw(performance.now()); }, view: (a) => this.lens(a), place: (p) => this.place(p), panBy: (dx, dy) => { this.slide(dx, dy); this.scheduleDraw(); }, keep: () => { const was = [...this.target]; return () => { was.forEach((v, i) => { this.target[i] = v; }); this.scheduleDraw(); }; } });
    this.canvas.addEventListener("pointerdown", this.onPointerDown);
    this.canvas.addEventListener("pointermove", this.onPointerMove);
    this.canvas.addEventListener("pointerup", this.onPointerUp);
    this.canvas.addEventListener("pointercancel", this.onPointerUp);
    this.canvas.addEventListener("wheel", this.onWheel, { passive: false });
    this.canvas.addEventListener("dblclick", this.onDblClick);
    this.canvas.addEventListener("contextmenu", this.onContextMenu);
  }

  private texture(gl: WebGL2RenderingContext, unit: number, filter: number): WebGLTexture {
    const t = gl.createTexture()!;
    gl.activeTexture(gl.TEXTURE0 + unit);
    gl.bindTexture(gl.TEXTURE_2D, t);
    for (const k of [gl.TEXTURE_MIN_FILTER, gl.TEXTURE_MAG_FILTER]) gl.texParameteri(gl.TEXTURE_2D, k, filter);
    for (const k of [gl.TEXTURE_WRAP_S, gl.TEXTURE_WRAP_T]) gl.texParameteri(gl.TEXTURE_2D, k, gl.CLAMP_TO_EDGE);
    return t;
  }
  /** The parts' shadows for this draw, worked out again when a part came. */
  private putRelief(gl: WebGL2RenderingContext, prog: WebGLProgram): void {
    const u = (n: string) => gl.getUniformLocation(prog, n), r = this.relief;
    gl.uniform1i(u("uReliefOn"), r?.any ? 1 : 0);
    gl.uniform1i(u("uRelief"), 3);
    gl.uniform3f(u("uHeatMix"), 0, 1, r?.of.mid ?? this.center[2]);
    if (!r) return;
    const { nx, ny, x0, y0, cell, half } = r.of;
    gl.uniform4f(u("uReliefAt"), x0, y0, cell, half);
    if (!r.any || !r.stale) return;
    r.stale = false;
    r.tex ??= this.texture(gl, 3, gl.LINEAR);
    gl.activeTexture(gl.TEXTURE3);
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA16F, nx, ny, 0, gl.RGBA, gl.FLOAT, packRelief(r.of, !this.moving));
  }
  /** Turns the board about its upright, radians: the film's own slow sway. */
  sway(by: number): void { if (!this.pointers.size) { this.yaw += by; this.scheduleDraw(); } }

  /** The board coloured by how it warms (heat-film.ts), or null for the board as it is. */
  setHeat(film: HeatFilm | null): void {
    const gl = this.gl;
    if (!gl) return;
    if (!film) { this.film = null; this.scheduleDraw(); return; }
    const tex = (unit: number, filter: number): WebGLTexture => this.texture(gl, unit, filter);
    this.heatTex ??= { faces: tex(0, gl.LINEAR), shades: tex(1, gl.LINEAR), parts: tex(2, gl.NEAREST) };
    const rgba = new Uint8Array(film.colors.flatMap((c) => [1, 3, 5].map((i) => parseInt(c.slice(i, i + 2), 16)).concat(255)));
    gl.activeTexture(gl.TEXTURE1);
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA8, film.colors.length, 1, 0, gl.RGBA, gl.UNSIGNED_BYTE, rgba);
    this.film = { of: film, cells: cells(film.faces), at: 0, instant: -1 };
    this.scheduleDraw();
  }
  /** The instant of the film shown, s. */
  setHeatTime(at: number): void {
    if (this.film) { this.film.at = at; this.scheduleDraw(); }
  }
  /** Whether the parts past a limit smoke (smoke.ts). */
  setSmoke(on: boolean): void { if (this.smokes !== on) { this.smokes = on; this.scheduleDraw(); } }
  private smokes = true;
  private smoke(side: 1 | -1): Smoke | null {
    const f = this.film;
    return f && this.smokes ? smokeAt(f.of, f.at, side, (this.boardMid ?? this.center[2]), (ref) => this.boxOf(ref)) : null;
  }
  private get boardMid(): number | undefined { return this.relief?.of.mid; }
  private boxes = new Map<string, Box>();
  /** Where a part is, once it has come. */
  private boxOf(ref: string): Box | null {
    const had = this.boxes.get(ref);
    if (had) return had;
    for (const b of this.partBatches) {
      const k = b.refs?.indexOf(ref) ?? -1;
      if (k < 0) continue;
      const each = b.kept.positions.length / b.refs!.length, low = [Infinity, Infinity, Infinity], high = [-Infinity, -Infinity, -Infinity];
      for (let i = k * each; i < (k + 1) * each; i++) { const v = b.kept.positions[i], a = i % 3; if (v < low[a]) low[a] = v; if (v > high[a]) high[a] = v; }
      const box = { low, high }; this.boxes.set(ref, box);
      return box;
    }
    return null;
  }
  /** The film's textures and uniforms for this draw. The faces are sent when the two instants change; between them the shader blends. */
  private putHeat(gl: WebGL2RenderingContext, prog: WebGLProgram, there = false): void {
    const u = (n: string) => gl.getUniformLocation(prog, n);
    const f = this.film, tex = this.heatTex;
    gl.uniform1i(u("uHeatOn"), f && tex ? 1 : 0);
    gl.uniform1i(u("uHeat"), 0); gl.uniform1i(u("uShades"), 1); gl.uniform1i(u("uPartHeat"), 2);
    if (!there) this.uPart = u("uPart");
    if (!f || !tex) return;
    const { nx, ny, pitch, x0, y0, scale, at } = f.of, [i, j, way] = between(at, f.at), n = nx * ny;
    // (another program took the units: the textures are put back on them)
    [tex.faces, tex.shades, tex.parts].forEach((t, k) => { gl.activeTexture(gl.TEXTURE0 + k); gl.bindTexture(gl.TEXTURE_2D, t); });
    if (f.instant !== i) {
      f.instant = i;
      const d = new Float32Array(n * 4);
      for (let c = 0; c < n; c++) [i * 2, i * 2 + 1, j * 2, j * 2 + 1].forEach((face, k) => { d[c * 4 + k] = f.cells[face * n + c] * scale; });
      gl.activeTexture(gl.TEXTURE0);
      gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA16F, nx, ny, 0, gl.RGBA, gl.FLOAT, d);
    }
    if (!there) {
    const rows = this.partBatches.flatMap((b) => (b.refs ?? []).map((r) => partRow(f.of, r, f.at)));
    gl.activeTexture(gl.TEXTURE2);
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.R32F, 7, Math.max(1, rows.length), 0, gl.RED, gl.FLOAT, new Float32Array(rows.length ? rows.flat() : Array<number>(7).fill(-1)));
    }
    gl.uniform4f(u("uHeatAt"), x0, y0, nx * pitch, ny * pitch);
    gl.uniform3f(u("uHeatMix"), way, f.of.high - f.of.ambient_c, this.relief?.of.mid ?? this.center[2]);
  }
  private uPart: WebGLUniformLocation | null = null;

  /** Cached mesh key+id for `viewer.watch {kept}` to skip re-sending unchanged boards. */
  keptToken(): string {
    return this.activeKey && this.lastMeshId ? `${this.activeKey}\t${this.lastMeshId}` : "";
  }

  setTheme(light: boolean): void {
    if (this.lightTheme !== light) {
      this.lightTheme = light;
      this.scheduleDraw();
    }
  }

  getWireframe(): SolidWireMode {
    return this.wireMode;
  }

  setWireframe(mode: SolidWireMode): void {
    if (this.wireMode !== mode) {
      this.wireMode = mode;
      this.scheduleDraw();
    }
  }

  cycleWireframe(): SolidWireMode {
    const next: SolidWireMode =
      this.wireMode === "off" ? "overlay" : this.wireMode === "overlay" ? "only" : "off";
    this.setWireframe(next);
    return next;
  }

  getShading(): SolidShadeMode {
    return this.shadeMode;
  }

  setShading(mode: SolidShadeMode): void {
    if (this.shadeMode !== mode) {
      this.shadeMode = mode;
      this.scheduleDraw();
    }
  }

  cycleShading(): SolidShadeMode {
    const next: SolidShadeMode =
      this.shadeMode === "studio" ? "clay" : this.shadeMode === "clay" ? "normals" : "studio";
    this.setShading(next);
    return next;
  }

  /** Directly upload pre-tessellated triangles (e.g. from browser OCCT WASM / GLB / STL) without a hub. */
  loadRawMesh(
    key: string,
    positions: Float32Array,
    normals: Float32Array,
    colors: Float32Array,
    center: [number, number, number],
    radius: number
  ): void {
    if (!this.gl) return;
    this.activeKey = key;
    this.clearParts();
    this.deleteBatch(this.boardBatch);
    const triCount = Math.floor(positions.length / 9);
    const triColors = new Uint32Array(triCount);
    for (let t = 0; t < triCount; t++) {
      const base = t * 12;
      const r = Math.max(0, Math.min(255, Math.round((colors[base] ?? 0.7) * 255)));
      const g = Math.max(0, Math.min(255, Math.round((colors[base + 1] ?? 0.7) * 255)));
      const b = Math.max(0, Math.min(255, Math.round((colors[base + 2] ?? 0.7) * 255)));
      const a = colors[base + 3] ?? 1.0;
      const tr = Math.max(0, Math.min(255, Math.round((1.0 - a) * 255)));
      triColors[t] = ((tr << 24) | (r << 16) | (g << 8) | b) >>> 0;
    }
    this.boardBatch = this.uploadBatch(positions, normals, triColors, 0);
    this.changed(); this.changed(positions);
    this.center = [center[0], center[1], center[2]];
    this.target = [center[0], center[1], center[2]];
    this.radius = Math.max(radius, 0.001);
    this.fit();
    this.cbs.onStatus?.("");
    this.scheduleDraw();
  }

  /** Handle a decoded binary CBOR solid/parts/part frame. */
  handleFrame(map: Record<string, CborValue>): void {
    const key = typeof map.key === "string" ? map.key : "";
    if (!key) return;

    // 1. Bare/full solid mesh frame
    if (map.mesh instanceof Uint8Array && typeof map.n === "number" && !map.part) {
      this.activeKey = key;
      const same = map.same instanceof Uint8Array ? new Uint8Array(map.same) : undefined; // its equal parts, written once
      this.lastMeshId = same && typeof map.id === "string" ? map.id : fnv1a64Hex(map.mesh);
      this.clearParts();
      this.cbs.onStatus?.("Building 3D model…");
      const meshCopy = new Uint8Array(map.mesh);
      const facesCopy = map.faces instanceof Uint8Array ? new Uint8Array(map.faces) : undefined;
      const transfers: Transferable[] = [meshCopy.buffer];
      if (facesCopy) transfers.push(facesCopy.buffer);
      if (same) transfers.push(same.buffer);
      this.worker?.postMessage(
        { id: this.nextJobId++, kind: "solid", key, n: map.n, mesh: meshCopy, faces: facesCopy, same },
        transfers
      );
      return;
    }

    // 2. Parts reset frame: `{parts: {of, rev}}`
    if (map.parts && typeof map.parts === "object" && !Array.isArray(map.parts) && !(map.parts instanceof Uint8Array)) {
      if (this.activeKey && key !== this.activeKey) return;
      this.activeKey = key;
      this.clearParts();
      this.partsTotal = typeof map.parts.of === "number" ? map.parts.of : 0;
      this.partsDone = 0;
      if (this.partsTotal > 0) {
        this.cbs.onStatus?.(`Loading parts 0/${this.partsTotal}…`);
      }
      this.scheduleDraw();
      return;
    }

    // 3. Streaming part frame: `{part, n, mesh, at, refs, done}`
    if (typeof map.part === "string" && map.mesh instanceof Uint8Array && map.at instanceof Uint8Array && typeof map.n === "number") {
      if (this.activeKey && key !== this.activeKey) return;
      const meshCopy = new Uint8Array(map.mesh);
      const atCopy = new Uint8Array(map.at);
      const facesCopy = map.faces instanceof Uint8Array ? new Uint8Array(map.faces) : undefined;
      const transfers: Transferable[] = [meshCopy.buffer, atCopy.buffer];
      if (facesCopy) transfers.push(facesCopy.buffer);
      this.worker?.postMessage(
        {
          id: this.nextJobId++,
          kind: "part",
          key,
          partId: map.part,
          n: map.n,
          mesh: meshCopy,
          at: atCopy,
          faces: facesCopy,
          looks: map.looks instanceof Uint8Array ? new Uint8Array(map.looks) : undefined,
          refs: Array.isArray(map.refs) ? map.refs : [],
          done: typeof map.done === "number" ? map.done : 0,
        },
        transfers
      );
    }
  }

  private onWorkerMessage(msg: any): void {
    if (msg.error) {
      this.cbs.onStatus?.(msg.error);
      return;
    }
    if (msg.key !== this.activeKey || !this.gl) return;
    if (msg.kind === "trace") { if (this.packed === "asked" && msg.id === this.packJob) { this.packed = "yes"; this.gotPack(msg.pack); } return; }

    if (msg.kind === "solid") {
      this.deleteBatch(this.boardBatch);
      this.boardBatch = this.uploadBatch(msg.positions, msg.normals, msg.colors, 0);
      this.changed(); this.changed(msg.positions);
      if (this.hand) this.corners = [msg.positions];
      this.center = [msg.center[0], msg.center[1], msg.center[2]];
      this.relief = { of: reliefOf(msg.positions), tex: this.relief?.tex ?? null, stale: true, any: false };
      this.radius = msg.radius;
      if (!this.moved || this.moved !== msg.key) this.fit();
      this.cbs.onStatus?.("");
      this.scheduleDraw();
    } else if (msg.kind === "part") {
      const batch = this.uploadBatch(msg.positions, msg.normals, msg.colors, performance.now(), msg.looks);
      if (batch) { this.partBatches.push({ ...batch, refs: msg.refs }); this.changed(msg.positions); }
      const r = this.relief;
      if (batch && r && this.boardBatch) { stand(r.of, msg.positions); r.any = r.stale = true; }
      if (this.hand) this.corners.push(msg.positions);
      this.partsDone = msg.done || this.partsDone + 1;
      if (this.partsTotal > 0 && this.partsDone < this.partsTotal) {
        this.cbs.onStatus?.(`Loading parts ${this.partsDone}/${this.partsTotal}…`, true);
      } else {
        this.cbs.onStatus?.("", true);
      }
      this.scheduleDraw();
    }
  }

  private createSubBatch(
    positions: Float32Array,
    normals: Float32Array,
    colBytes: Uint8Array,
    vertCount: number,
    looks: Uint16Array | null
  ): GpuSubBatch | null {
    const gl = this.gl;
    if (!gl || vertCount === 0) return null;
    const vao = gl.createVertexArray();
    const posBuf = gl.createBuffer();
    const nrmBuf = gl.createBuffer();
    const colBuf = gl.createBuffer();
    if (!vao || !posBuf || !nrmBuf || !colBuf) return null;

    gl.bindVertexArray(vao);
    gl.bindBuffer(gl.ARRAY_BUFFER, posBuf);
    gl.bufferData(gl.ARRAY_BUFFER, positions, gl.STATIC_DRAW);
    gl.enableVertexAttribArray(0);
    gl.vertexAttribPointer(0, 3, gl.FLOAT, false, 0, 0);

    gl.bindBuffer(gl.ARRAY_BUFFER, nrmBuf);
    gl.bufferData(gl.ARRAY_BUFFER, normals, gl.STATIC_DRAW);
    gl.enableVertexAttribArray(1);
    gl.vertexAttribPointer(1, 3, gl.FLOAT, false, 0, 0);

    gl.bindBuffer(gl.ARRAY_BUFFER, colBuf);
    gl.bufferData(gl.ARRAY_BUFFER, colBytes, gl.STATIC_DRAW);
    gl.enableVertexAttribArray(2);
    gl.vertexAttribPointer(2, 4, gl.UNSIGNED_BYTE, true, 0, 0);

    // without one every vertex reads the attribute's own value, 0
    const lookBuf = looks ? gl.createBuffer() : null;
    if (looks && lookBuf) {
      gl.bindBuffer(gl.ARRAY_BUFFER, lookBuf);
      gl.bufferData(gl.ARRAY_BUFFER, looks, gl.STATIC_DRAW);
      gl.enableVertexAttribArray(3);
      gl.vertexAttribIPointer(3, 1, gl.UNSIGNED_SHORT, 0, 0);
    } else gl.vertexAttribI4ui(3, 0, 0, 0, 0);

    gl.bindVertexArray(null);
    return { vao, posBuf, nrmBuf, colBuf, lookBuf, vertCount };
  }

  /** Split triangles into opaque (TT == 0) and translucent (TT > 0) sub-batches for two-pass rendering. */
  private uploadBatch(
    positions: Float32Array,
    normals: Float32Array,
    triColors: Uint32Array,
    fadeStartMs: number,
    triLooks?: Uint16Array
  ): GpuBatch | null {
    if (!this.gl) return null;
    const triCount = triColors.length;
    const kept: TraceBatch = { positions, normals, colors: triColors, looks: triLooks, first: -1, each: 0 };
    const looksOf = (clear: boolean | null): Uint16Array | null =>
      triLooks ? Uint16Array.from(Array.from(triLooks).filter((_, t) => clear === null || triColors[t] >>> 24 > 0 === clear).flatMap((l) => [l, l, l])) : null;
    let opqTris = 0;
    let trnTris = 0;
    for (let t = 0; t < triCount; t++) {
      if ((triColors[t] >>> 24) === 0) opqTris++;
      else trnTris++;
    }

    // Zero-copy fast path when every triangle in the batch shares the same pass (typical for 3D parts & STEP models)
    if (trnTris === 0 || opqTris === 0) {
      const colBytes = new Uint8Array(triCount * 12);
      for (let t = 0; t < triCount; t++) {
        const c = triColors[t];
        const a = 255 - ((c >>> 24) & 0xff);
        const r = (c >>> 16) & 0xff;
        const g = (c >>> 8) & 0xff;
        const b = c & 0xff;
        const d = t * 12;
        colBytes[d] = r; colBytes[d + 1] = g; colBytes[d + 2] = b; colBytes[d + 3] = a;
        colBytes[d + 4] = r; colBytes[d + 5] = g; colBytes[d + 6] = b; colBytes[d + 7] = a;
        colBytes[d + 8] = r; colBytes[d + 9] = g; colBytes[d + 10] = b; colBytes[d + 11] = a;
      }
      const sub = this.createSubBatch(positions, normals, colBytes, triCount * 3, looksOf(null));
      if (!sub) return null;
      return trnTris === 0
        ? { opaque: sub, translucent: null, fadeStartMs, kept }
        : { opaque: null, translucent: sub, fadeStartMs, kept };
    }

    const opqPos = new Float32Array(opqTris * 9);
    const opqNrm = new Float32Array(opqTris * 9);
    const opqCol = new Uint8Array(opqTris * 12);

    const trnPos = new Float32Array(trnTris * 9);
    const trnNrm = new Float32Array(trnTris * 9);
    const trnCol = new Uint8Array(trnTris * 12);

    let oi = 0;
    let ti = 0;
    for (let t = 0; t < triCount; t++) {
      const c = triColors[t];
      const clear = (c >>> 24) & 0xff;
      const a = 255 - clear;
      const r = (c >>> 16) & 0xff;
      const g = (c >>> 8) & 0xff;
      const b = c & 0xff;
      const src9 = t * 9;

      if (clear === 0) {
        const dst9 = oi * 9;
        for (let j = 0; j < 9; j++) {
          opqPos[dst9 + j] = positions[src9 + j];
          opqNrm[dst9 + j] = normals[src9 + j];
        }
        const d = oi * 12;
        opqCol[d] = r; opqCol[d + 1] = g; opqCol[d + 2] = b; opqCol[d + 3] = 255;
        opqCol[d + 4] = r; opqCol[d + 5] = g; opqCol[d + 6] = b; opqCol[d + 7] = 255;
        opqCol[d + 8] = r; opqCol[d + 9] = g; opqCol[d + 10] = b; opqCol[d + 11] = 255;
        oi++;
      } else {
        const dst9 = ti * 9;
        for (let j = 0; j < 9; j++) {
          trnPos[dst9 + j] = positions[src9 + j];
          trnNrm[dst9 + j] = normals[src9 + j];
        }
        const d = ti * 12;
        trnCol[d] = r; trnCol[d + 1] = g; trnCol[d + 2] = b; trnCol[d + 3] = a;
        trnCol[d + 4] = r; trnCol[d + 5] = g; trnCol[d + 6] = b; trnCol[d + 7] = a;
        trnCol[d + 8] = r; trnCol[d + 9] = g; trnCol[d + 10] = b; trnCol[d + 11] = a;
        ti++;
      }
    }

    const opaque = this.createSubBatch(opqPos, opqNrm, opqCol, opqTris * 3, looksOf(false));
    const translucent = this.createSubBatch(trnPos, trnNrm, trnCol, trnTris * 3, looksOf(true));
    if (!opaque && !translucent) return null;
    return { opaque, translucent, fadeStartMs, kept };
  }

  private deleteSubBatch(sb: GpuSubBatch | null): void {
    const gl = this.gl;
    if (!gl || !sb) return;
    gl.deleteVertexArray(sb.vao);
    gl.deleteBuffer(sb.posBuf);
    gl.deleteBuffer(sb.nrmBuf);
    gl.deleteBuffer(sb.colBuf);
    gl.deleteBuffer(sb.lookBuf);
  }

  private deleteBatch(b: GpuBatch | null): void {
    if (!b) return;
    this.deleteSubBatch(b.opaque);
    this.deleteSubBatch(b.translucent);
  }

  private clearParts(): void {
    for (const b of this.partBatches) this.deleteBatch(b);
    this.partBatches = [];
    this.packed = "no"; if (this.moving) this.moving.stale = true;
    if (this.relief?.any) { for (const h of this.relief.of.high) h.fill(0); this.relief.any = false; }
    this.corners = this.corners.slice(0, 1);
  }

  fit(): void {
    this.setView("fit");
  }

  /** Named camera view preset matching native/gpui/src/viewers/solid.rs Camera::named. */
  setView(view: SolidViewName): void {
    this.moved = "";
    const fov = (35 * Math.PI) / 180;
    const rect = this.canvas.getBoundingClientRect();
    const aspect = rect.width > 1 && rect.height > 1 ? rect.width / rect.height : 1;
    const halfFov = aspect < 1 ? Math.atan(Math.tan(fov * 0.5) * aspect) : fov * 0.5;
    this.dist = (this.radius / Math.sin(halfFov)) * 1.18;
    this.target = [this.center[0], this.center[1], this.center[2]];
    const { yaw, pitch } = solidViewAngles(view);
    this.yaw = yaw;
    this.pitch = pitch;
    this.scheduleDraw();
  }

  /** The camera close to a part (mm, y up), from the way it looks now, or from its side of the board when that hides it. */
  lookAt(part: { at: [number, number]; half: number; back: boolean }): void {
    this.target = [part.at[0], part.at[1], this.center[2]];
    this.dist = Math.min(this.radius * 4, Math.max(part.half, 1) * 9);
    if (part.back ? this.pitch > -0.3 : this.pitch < 0.3) this.pitch = part.back ? -0.8 : 0.8;
    this.moved = this.activeKey;
    this.cbs.onUserMove?.();
    this.scheduleDraw();
  }

  /** Capture the current rendered canvas as a PNG blob (Snap view). */
  snapPng(): Promise<Blob | null> {
    if (!this.shownAt) this.draw(performance.now());
    return new Promise((resolve) => {
      this.canvas.toBlob((blob) => resolve(blob), "image/png");
    });
  }

  private scheduleDraw(): void {
    if (this.dirty) return;
    this.dirty = true;
    this.rafId = requestAnimationFrame((now) => {
      this.dirty = false;
      this.rafId = 0;
      const animating = this.draw(now);
      this.settle(animating);
      this.hand?.paint();
      // Only keep rAF alive while a streaming part fade-in is in flight (zero idle repaint loop!)
      if (animating) this.scheduleDraw();
    });
  }

  // ---- the traced picture: begun when the view has been still for a moment, dropped at the first move
  private tracer: Tracer | null = null;
  private packed: "no" | "asked" | "yes" = "no"; // whether the tracer has the triangles that are on show
  private packJob = 0;
  private stillAt = 0;
  private traceRaf = 0;
  private shownAt = 0;
  private traceMode: "auto" | "on" | "off" = "auto";
  private cam: { eye: number[]; right: number[]; up: number[]; fwd: number[] } | null = null;
  /** Whether the view turns into the traced picture by itself when it is left still ("auto": where the machine is quick enough), always or never. */
  setTracing(mode: "auto" | "on" | "off"): void { this.traceMode = mode; this.stopTrace(); this.scheduleDraw(); }
  /** Whether it will be traced when it is left still, as far as is known. */
  tracingNow(): boolean { return this.traceMode === "on" || this.traceMode === "auto" && !this.slow && !this.noTracer && !this.tracer?.broken; }
  /** How far the traced picture is, 0 to 1: 0 when the moving view is on show. */
  traced(): number { return this.shownAt && this.tracer ? this.tracer.count / this.tracer.samples : 0; }
  private stopTrace(): void {
    if (this.traceRaf) { cancelAnimationFrame(this.traceRaf); this.traceRaf = 0; }
    if (this.shownAt) this.cbs.onTraced?.(0);
    this.shownAt = 0; this.stillAt = 0; this.tracing = false; this.drawnCount = -1;
  }
  private settle(animating: boolean): void {
    this.stopTrace();
    if (!this.gl || animating || this.traceMode === "off" || this.wireMode !== "off" || this.shadeMode !== "studio" || !this.boardBatch) return;
    if (this.smoke(this.seenFrom(this.cam?.eye[2] ?? 1))?.many) return; // (the traced picture has no smoke in it)
    if (this.slow && this.traceMode === "auto" || this.noTracer || !this.gl.getExtension("EXT_color_buffer_float")) return;
    this.stillAt = performance.now();
    this.traceRaf = requestAnimationFrame(this.traceStep);
  }
  private gotPack(pack: TracePack): void { this.tracer?.setScene(pack); }
  private slow = false;
  private noTracer = false;
  private gone = false;
  private traceStep = (now: number): void => {
    this.traceRaf = 0;
    const gl = this.gl, c = this.cam;
    if (!gl || !c || this.pointers.size && this.stillAt + 200 > now) { this.traceRaf = requestAnimationFrame(this.traceStep); return; }
    if (now - this.stillAt < 180) { this.traceRaf = requestAnimationFrame(this.traceStep); return; }
    const t = this.tracer;
    if (!t) { // its code comes the first time a board is left still
      const load = import(/* @vite-ignore */ assetUrl("trace3d.js")) as Promise<typeof import("./trace3d")>;
      load.then((m) => { if (!this.gone && !this.tracer) this.tracer = new m.Tracer(gl); this.traceRaf ||= requestAnimationFrame(this.traceStep); }, () => { this.noTracer = true; this.cbs.onTraced?.(0); });
      return;
    }
    if (t.broken) return;
    if (this.packed === "no") {
      let first = 0;
      const batches = [this.boardBatch!, ...this.partBatches].map((b) => { const many = b.refs?.length ?? 0, k = { ...b.kept, first: b === this.boardBatch ? -1 : first, each: many ? b.kept.colors.length / many : 0 }; first += many; return k; });
      this.packed = "asked"; t.setScene(null);
      this.packJob = this.nextJobId++;
      this.worker?.postMessage({ id: this.packJob, kind: "trace", key: this.activeKey, batches });
    }
    if (this.packed === "yes" && t.ready) {
      if (!this.tracing) {
        const side = this.seenFrom(c.eye[2]), [low, high] = this.reach;
        t.look({ ...c, tan: TAN, width: this.canvas.width, height: this.canvas.height, table: side > 0 ? low[2] - 0.05 : high[2] + 0.05, side, rig: this.rigs[side > 0 ? 0 : 1], ...this.backdrop(), lens: this.dist * 0.0022, focus: this.dist,
          heat: this.film ? (prog) => { this.putHeat(gl, prog, true); gl.uniform1f(gl.getUniformLocation(prog, "uHeatHalf"), this.relief?.of.half ?? 0); } : undefined });
        this.tracing = true;
      }
      if (t.step(now)) {
        // a machine this slow stays with the moving view, unless it was told to
        if (this.traceMode === "auto" && t.count >= 2 && t.pace > 600) { this.slow = true; this.cbs.onTraced?.(0); return; }
        const n = t.count;
        if (n >= 4 && (n <= 16 || n % 8 === 0)) { this.shownAt ||= now; }
      }
      if (this.shownAt) {
        const fade = Math.min(1, (now - this.shownAt) / 350);
        if (fade < 1 || t.count !== this.drawnCount) { if (fade < 1) this.draw(now); t.show(fade); this.drawnCount = fade < 1 ? -1 : t.count; this.cbs.onTraced?.(this.traced()); }
        if (t.count >= t.samples && fade >= 1) return;
      }
    }
    this.traceRaf = requestAnimationFrame(this.traceStep);
  };
  private drawnCount = -1;
  private tracing = false;

  private drawSubBatch(sb: GpuSubBatch | null): void {
    if (!sb || !this.gl) return;
    if (this.film) {
      let first = 0;
      const part = this.partBatches.find((b) => b.opaque === sb || b.translucent === sb || (first += b.refs?.length ?? 0, false));
      const many = part?.refs?.length ?? 0;
      this.gl.uniform2i(this.uPart, first, many ? sb.vertCount / many : 0);
    }
    this.gl.bindVertexArray(sb.vao);
    this.gl.drawArrays(this.gl.TRIANGLES, 0, sb.vertCount);
  }

  private draw(now: number): boolean {
    const gl = this.gl;
    if (!gl || !this.prog) return false;

    const rect = this.canvas.getBoundingClientRect();
    const w = Math.max(1, Math.round(rect.width));
    const h = Math.max(1, Math.round(rect.height));
    const dpr = Math.min(window.devicePixelRatio || 1, 2);
    const pw = Math.round(w * dpr);
    const ph = Math.round(h * dpr);
    if (this.canvas.width !== pw || this.canvas.height !== ph) {
      this.canvas.width = pw;
      this.canvas.height = ph;
    }

    if (!this.boardBatch && this.partBatches.length === 0) {
      gl.viewport(0, 0, pw, ph);
      return false;
    }

    const { eye, fwd, right, up, mvp } = this.pose(pw, ph);
    this.cam = { eye, right, up, fwd };
    const near = Math.max(0.01, this.dist * 0.01), far = Math.max(this.dist * 12, this.radius * 24);

    let stillFading = false;
    const settledParts: GpuBatch[] = [];
    const fadingParts: Array<{ batch: GpuBatch; fade: number }> = [];
    for (const batch of this.partBatches) {
      const elapsed = now - batch.fadeStartMs;
      const fade = batch.fadeStartMs === 0 ? 1 : Math.min(1, Math.max(0, elapsed / 300));
      if (fade < 1) {
        stillFading = true;
        if (fade > 0) fadingParts.push({ batch, fade });
      } else {
        settledParts.push(batch);
      }
    }

    this.keepUp(now);
    const prog = this.prog, moving = this.wireMode === "off" && this.shadeMode === "studio" ? this.moves() : null;
    const [low, high] = this.reach, side = this.seenFrom(eye[2]);
    const mv: MovingView = { mvp, eye, right, up, fwd, tan: TAN, near, far, width: pw, height: ph, low, high, side, table: side > 0 ? low[2] - 0.05 : high[2] + 0.05, rig: this.rigs[side > 0 ? 0 : 1], ...this.backdrop(), smoke: this.smoke(side) };
    const scene = (at: Float32Array, mirrored: boolean): void => {
      gl.useProgram(prog);
      const u = (n: string) => gl.getUniformLocation(prog, n);
      gl.uniformMatrix4fv(this.uMvp, false, at);
      // in the table's mirror the board is seen from under it
      gl.uniform3f(this.uEye, eye[0], eye[1], mirrored ? 2 * mv.table - eye[2] : eye[2]);
      gl.uniform3f(this.uRight, right[0], right[1], right[2]);
      gl.uniform3f(this.uUp, up[0], up[1], up[2]);
      gl.uniform3f(this.uFwd, fwd[0], fwd[1], mirrored ? -fwd[2] : fwd[2]);
      gl.uniform1i(this.uWireMode, this.wireMode === "only" ? 2 : this.wireMode === "overlay" ? 1 : 0);
      gl.uniform1f(this.uPixel, (2 * TAN) / ph);
      gl.uniform1i(this.uShadeMode, this.shadeMode === "normals" ? 2 : this.shadeMode === "clay" ? 1 : 0);
      gl.uniform1i(u("uDirect"), moving ? 0 : 1);
      putRig(gl, prog, mv.rig, side);
      gl.uniform3fv(u("uFalls"), mv.rig.falls); gl.uniform1fv(u("uLampWide"), LAMPS.map((l) => (l.half[0] + l.half[1]) / 2));
      gl.uniform1i(u("uShadow"), 4); gl.uniform1i(u("uShadowFar"), 5);
      moving?.putShadows(prog);
      this.putRelief(gl, prog);
      this.putHeat(gl, prog);
      // Pass 1: Opaque geometry (depth write ON, blending OFF)
      gl.enable(gl.DEPTH_TEST);
      gl.depthMask(true);
      gl.disable(gl.BLEND);
      gl.uniform1f(this.uFade, 1.0);
      if (this.boardBatch) this.drawSubBatch(this.boardBatch.opaque);
      for (const b of settledParts) this.drawSubBatch(b.opaque);

      // Pass 2: Translucent geometry (TT > 0, e.g. soldermask) — nearest-layer depth prepass + EQUAL alpha blend
      // matching native/gpui/src/viewers/solid_gpu.rs so top & bottom mask never double-blend through each other.
      gl.colorMask(false, false, false, false);
      gl.depthMask(true);
      gl.depthFunc(gl.LESS);
      gl.disable(gl.BLEND);
      gl.uniform1f(this.uFade, 1.0);
      if (this.boardBatch) this.drawSubBatch(this.boardBatch.translucent);
      for (const b of settledParts) this.drawSubBatch(b.translucent);

      gl.colorMask(true, true, true, true);
      gl.depthMask(false);
      gl.depthFunc(gl.LEQUAL);
      gl.enable(gl.BLEND);
      if (this.boardBatch) this.drawSubBatch(this.boardBatch.translucent);
      for (const b of settledParts) this.drawSubBatch(b.translucent);
      gl.depthFunc(gl.LESS);

      // Pass 3: Streaming parts currently fading in over 300 ms
      for (const { batch, fade } of fadingParts) {
        gl.uniform1f(this.uFade, fade);
        this.drawSubBatch(batch.opaque);
        this.drawSubBatch(batch.translucent);
      }

      gl.depthMask(true);
      gl.bindVertexArray(null);
    };
    if (moving) {
      moving.shadows(mv, { opaque: () => { for (const b of [this.boardBatch, ...this.partBatches]) this.drawPlain(b?.opaque); } });
      moving.frame(mv, scene);
      return stillFading;
    }
    gl.viewport(0, 0, pw, ph);
    gl.depthMask(true);
    gl.clear(gl.DEPTH_BUFFER_BIT);
    // Pass 0: vertical linear-light Backdrop gradient matching native/gpui/src/viewers/raster.rs.
    // Drawn only once mesh geometry is present and via TRIANGLE_STRIP so GL_TRIANGLES draw
    // counters and pre-mesh pixel checks never mistake the backdrop for geometry.
    if (this.bgProg && this.bgVao) {
      gl.disable(gl.DEPTH_TEST);
      gl.disable(gl.BLEND);
      gl.depthMask(false);
      gl.useProgram(this.bgProg);
      const top = this.lightTheme ? BG_LIGHT_TOP : BG_DARK_TOP;
      const bot = this.lightTheme ? BG_LIGHT_BOT : BG_DARK_BOT;
      gl.uniform3f(this.uBgTop, top[0], top[1], top[2]);
      gl.uniform3f(this.uBgBot, bot[0], bot[1], bot[2]);
      gl.bindVertexArray(this.bgVao);
      gl.drawArrays(gl.TRIANGLE_STRIP, 0, 4);
      gl.bindVertexArray(null);
    }

    scene(mvp, false);
    return stillFading;
  }

  /** While a hand turns the board every frame counts: when they come too slowly the dark of corners and the mirrors go, then the frames in between. */
  private keepUp(now: number): void {
    const took = now - this.lastDraw; this.lastDraw = now;
    if (!this.pointers.size || took > 1000 || !this.moving) { this.late = 0; return; }
    this.late = took > 45 ? this.late + 1 : Math.max(0, this.late - 1);
    if (this.late < 10) return;
    this.late = 0;
    if (this.moving.rich) this.moving.rich = false; else { this.moving.destroy(); this.moving = null; if (this.relief) this.relief.stale = true; }
  }
  private lastDraw = 0;
  private late = 0;
  private rigs: [Rig, Rig] = [rig(1), rig(-1)];
  private reach: [number[], number[]] = [[0, 0, 0], [0, 0, 0]];
  /** Which side of the board the eye is on. */
  private seenFrom(z: number): 1 | -1 { return z < (this.reach[0][2] + this.reach[1][2]) / 2 ? -1 : 1; }
  private backdrop(): { top: number[]; bottom: number[] } {
    const of = (hex: number) => lightFor([hex >> 16 & 255, hex >> 8 & 255, hex & 255].map((v) => v / 255));
    return this.lightTheme ? { top: of(0xf5f6f8), bottom: of(0xe1e4e9) } : { top: of(0x4d535e), bottom: of(0x353a43) };
  }
  private moving: Moving | null | undefined;
  private moves(): Moving | null {
    if (this.moving === undefined) {
      try { this.moving = this.gl && Moving.able(this.gl) ? new Moving(this.gl) : null; } catch (e) { console.warn("3D view: plain light only", e); this.moving = null; }
    }
    return this.moving;
  }
  /** What is on show changed: its shadows, its span and the traced picture's triangles are worked out again. */
  private changed(from?: Float32Array): void {
    this.packed = "no"; this.boxes.clear();
    if (this.moving) this.moving.stale = true;
    if (!from) { this.reach = [[Infinity, Infinity, Infinity], [-Infinity, -Infinity, -Infinity]]; return; }
    const [lo, hi] = this.reach;
    for (let i = 0; i < from.length; i++) { const k = i % 3, v = from[i]; if (v < lo[k]) lo[k] = v; if (v > hi[k]) hi[k] = v; }
  }
  private drawPlain(sb: GpuSubBatch | null | undefined): void {
    if (!sb || !this.gl) return;
    this.gl.bindVertexArray(sb.vao); this.gl.drawArrays(this.gl.TRIANGLES, 0, sb.vertCount);
  }

  private onPointerDown = (ev: PointerEvent): void => {
    this.canvas.setPointerCapture(ev.pointerId);
    this.pointers.set(ev.pointerId, {
      x: ev.clientX,
      y: ev.clientY,
      button: ev.button,
      shift: ev.shiftKey,
    });
    this.tapAt = this.pointers.size === 1 && ev.button === 0 ? { id: ev.pointerId, x: ev.clientX, y: ev.clientY } : null;
    if (this.hand?.down(ev, this.pointers.size)) return;
    if (this.pointers.size === 2) {
      const [a, b] = Array.from(this.pointers.values());
      this.pinchDist = Math.hypot(b.x - a.x, b.y - a.y) || 1;
      this.pinchMid = [(a.x + b.x) / 2, (a.y + b.y) / 2];
    }
  };

  private onPointerMove = (ev: PointerEvent): void => {
    const prev = this.pointers.get(ev.pointerId);
    if (!prev) return;
    const dx = ev.clientX - prev.x;
    const dy = ev.clientY - prev.y;
    prev.x = ev.clientX;
    prev.y = ev.clientY;
    if (this.hand?.move(ev)) return;
    if (this.tapAt && Math.hypot(ev.clientX - this.tapAt.x, ev.clientY - this.tapAt.y) > 6) this.tapAt = null;

    if (this.pointers.size === 2) {
      const [a, b] = Array.from(this.pointers.values());
      const dist = Math.hypot(b.x - a.x, b.y - a.y) || 1;
      if (this.pinchDist > 0) {
        this.dist = Math.max(Math.min(this.radius * 0.015, 0.5), Math.min(this.radius * 20, this.dist * (this.pinchDist / dist)));
      }
      this.pinchDist = dist;
      // on a phone two fingers also move the view: the hint says so, and one finger only turns it
      const mid: [number, number] = [(a.x + b.x) / 2, (a.y + b.y) / 2];
      if (this.hand) this.slide(mid[0] - this.pinchMid[0], mid[1] - this.pinchMid[1]);
      this.pinchMid = mid;
      this.moved = this.activeKey;
      this.cbs.onUserMove?.();
      this.scheduleDraw();
      return;
    }

    if (prev.button === 2 || prev.button === 1 || prev.shift) {
      // Pan
      const panScale = this.dist * 0.0014;
      const cy = Math.cos(this.yaw);
      const sy = Math.sin(this.yaw);
      this.target[0] -= dx * cy * panScale;
      this.target[1] -= dx * sy * panScale;
      this.target[2] += dy * panScale;
    } else {
      // Orbit
      this.yaw += dx * 0.008;
      this.pitch = Math.max(-Math.PI * 0.49, Math.min(Math.PI * 0.49, this.pitch + dy * 0.008));
    }
    this.moved = this.activeKey;
    this.cbs.onUserMove?.();
    this.scheduleDraw();
  };

  private pinchMid: [number, number] = [0, 0];
  /** The view moved by px. */
  private slide(dx: number, dy: number): void {
    const h = this.canvas.clientHeight || 1, { right, up } = this.pose(this.canvas.clientWidth || 1, h), k = (2 * this.dist * Math.tan(FOV / 2)) / h;
    for (const i of [0, 1, 2] as const) this.target[i] += (up[i] * dy - right[i] * dx) * k;
  }

  private onPointerUp = (ev: PointerEvent): void => {
    const own = this.hand?.up(ev);
    this.pointers.delete(ev.pointerId);
    if (!own && this.hand && ev.type === "pointerup" && this.tapAt?.id === ev.pointerId) { const r = this.canvas.getBoundingClientRect(); this.hand.tapped([ev.clientX - r.left, ev.clientY - r.top]); }
    this.tapAt = null;
    if (this.pointers.size < 2) this.pinchDist = 0;
  };

  private onWheel = (ev: WheelEvent): void => {
    ev.preventDefault();
    const factor = ev.deltaY < 0 ? 1 / 1.16 : 1.16;
    this.dist = Math.max(Math.min(this.radius * 0.015, 0.5), Math.min(this.radius * 20, this.dist * factor));
    this.moved = this.activeKey;
    this.cbs.onUserMove?.();
    this.scheduleDraw();
  };

  private onDblClick = (): void => {
    if (this.hand && this.hand.mode !== "move") return;
    this.fit();
  };

  private onContextMenu = (ev: MouseEvent): void => {
    ev.preventDefault();
  };

  destroy(): void {
    this.hand?.destroy();
    if (this.rafId) cancelAnimationFrame(this.rafId);
    this.gone = true; this.stopTrace(); this.tracer?.destroy(); this.moving?.destroy();
    this.resizeObs.disconnect();
    this.canvas.removeEventListener("pointerdown", this.onPointerDown);
    this.canvas.removeEventListener("pointermove", this.onPointerMove);
    this.canvas.removeEventListener("pointerup", this.onPointerUp);
    this.canvas.removeEventListener("pointercancel", this.onPointerUp);
    this.canvas.removeEventListener("wheel", this.onWheel);
    this.canvas.removeEventListener("dblclick", this.onDblClick);
    this.canvas.removeEventListener("contextmenu", this.onContextMenu);
    this.deleteBatch(this.boardBatch);
    this.clearParts();
    if (this.gl) {
      if (this.bgVao) this.gl.deleteVertexArray(this.bgVao);
      if (this.bgProg) this.gl.deleteProgram(this.bgProg);
      if (this.prog) this.gl.deleteProgram(this.prog);
      this.gl.getExtension("WEBGL_lose_context")?.loseContext();
      this.gl = null;
    }
    this.worker?.terminate();
    this.canvas.width = 0;
    this.canvas.height = 0;
    this.canvas.remove();
  }
}
