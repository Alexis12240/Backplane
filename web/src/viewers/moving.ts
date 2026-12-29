/** What the 3D view does with a frame while it moves (solid3d.ts draws the triangles): the lamps' shadows, the table with what stands on it
 * mirrored, the dark of corners, what glossy surfaces mirror of the picture itself, and the tone. The traced picture (trace3d.ts) is lit by the same
 * studio, so one goes over into the other. */
import { LAMP_COUNT, LAMPS, putRig, STUDIO_GLSL, type Rig } from "./studio-light";
import { SMOKE_GLSL, type Smoke } from "./smoke";
import { TONE_GLSL } from "./tone";

/** The lamps that throw a shadow, the strongest first, and straight down for what stands close over a table. */
export const SHADES = 4;
const THROW = 3, SIDE = 2048;

export const SHADOW_GLSL = `
uniform highp sampler2DArrayShadow uShadow;
uniform highp sampler2DArray uShadowFar;
uniform mat4 uShadowAt[${SHADES}];
uniform vec2 uShadowSpan[${SHADES}]; // what a map is across and deep, mm
float hashAt(vec2 p) { return fract(52.9829189 * fract(dot(p, vec2(0.06711056, 0.00583715)))); }
// how much of a lamp a point sees: the farther the thing in the way, the wider the edge. half_: the lamp's own half width, a unit away
float seen(int i, vec3 p, float half_, float turn, int taps) {
  vec3 q = (uShadowAt[i] * vec4(p, 1.0)).xyz * 0.5 + 0.5;
  if (any(lessThan(q, vec3(0.0))) || any(greaterThan(q, vec3(1.0)))) return 1.0;
  float bias = 0.03 / uShadowSpan[i].y, wide = 6.0 * half_ / uShadowSpan[i].x, sum = 0.0, n = 0.0;
  for (int k = 0; k < 8; k++) {
    float r = sqrt((float(k) + 0.5) / 8.0) * wide * 3.0, a = float(k) * 2.4 + turn;
    float z = texture(uShadowFar, vec3(q.xy + r * vec2(cos(a), sin(a)), float(i))).r;
    if (z < q.z - bias) { sum += z; n += 1.0; }
  }
  if (n == 0.0) return 1.0;
  float r1 = clamp((q.z - sum / n) * uShadowSpan[i].y * half_ * 1.2, 0.05, 30.0) / uShadowSpan[i].x, lit = 0.0;
  for (int k = 0; k < taps; k++) {
    float r = sqrt((float(k) + 0.5) / float(taps)) * r1, a = float(k) * 2.4 + turn;
    lit += texture(uShadow, vec4(q.xy + r * vec2(cos(a), sin(a)), float(i), q.z - bias - r * 0.4 * uShadowSpan[i].x / uShadowSpan[i].y));
  }
  return lit / float(taps);
}
`;
const FULL = `#version 300 es
out vec2 vUv;
void main() { vec2 p = vec2(float((gl_VertexID & 1) * 4 - 1), float((gl_VertexID & 2) * 2 - 1)); vUv = p * 0.5 + 0.5; gl_Position = vec4(p, 0.0, 1.0); }
`;
const DEEP_VERT = `#version 300 es
precision highp float;
layout(location = 0) in vec3 aPos;
layout(location = 2) in vec4 aCol;
layout(location = 3) in uint aLook;
uniform mat4 uMvp;
flat out float vStop;
void main() { vStop = aCol.a > 0.999 && (aLook & 7u) == 0u ? 1.0 : 0.0; gl_Position = uMvp * vec4(aPos, 1.0); }
`;
const DEEP_FRAG = `#version 300 es
precision highp float;
flat in float vStop;
void main() { if (vStop < 0.5) discard; }
`;
const LAST_FRAG = `#version 300 es
precision highp float;
precision highp sampler2D;
in vec2 vUv;
uniform sampler2D uLight, uFaces, uDepth, uMirror;
uniform vec3 uEye, uRight, uUp, uFwd, uTop, uBottom, uOpen;
uniform vec4 uLens; // tan of half the view's height, its width over its height, near, far
uniform float uTable, uReach;
uniform vec3 uShare[${THROW}]; // each lamp's share of the light on the table
uniform float uHalf[${THROW}];
uniform bool uRich;
out vec4 outColor;
${STUDIO_GLSL}
${SHADOW_GLSL}
${TONE_GLSL}
float farOf(vec2 uv) { float z = texture(uDepth, uv).r * 2.0 - 1.0; return 2.0 * uLens.z * uLens.w / (uLens.w + uLens.z - z * (uLens.w - uLens.z)); }
vec3 wayOf(vec2 uv) { vec2 q = (uv * 2.0 - 1.0) * vec2(uLens.x * uLens.y, uLens.x); return uFwd + uRight * q.x + uUp * q.y; }
vec2 onScreen(vec3 p, out float far) { vec3 d = p - uEye; far = dot(d, uFwd); return vec2(dot(d, uRight) / (far * uLens.x * uLens.y), dot(d, uUp) / (far * uLens.x)) * 0.5 + 0.5; }
${SMOKE_GLSL}void main() {
  vec4 light = texture(uLight, vUv);
  vec3 way = wayOf(vUv), V = -normalize(way);
  float turn = hashAt(gl_FragCoord.xy) * 6.2831853;
  if (any(isnan(light))) light = vec4(0.0, 0.0, 0.0, 1.0);
  vec3 c = light.rgb;
  vec4 face = texture(uFaces, vUv);
  if (uRich && light.a > 0.5) {
    float far = farOf(vUv);
    vec3 p = uEye + way * far, N = normalize(face.xyz * 2.0 - 1.0 + 1e-4);
    // the dark of corners: how much of what is about the point stands over it
    float shut = 0.0, reach = clamp(0.03 * far, 0.4, 5.0);
    for (int i = 0; i < 12; i++) {
      float r = reach * (float(i) + 0.5) / 12.0, a = float(i) * 2.4 + turn;
      vec2 uv = vUv + r * vec2(cos(a) / uLens.y, sin(a)) / (2.0 * uLens.x * far);
      vec3 d = uEye + wayOf(uv) * farOf(uv) - p;
      float l = dot(d, d);
      shut += max(dot(N, d) - 0.02 * reach, 0.0) / sqrt(l + 1e-6) * max(0.0, 1.0 - l / (reach * reach * 2.0));
    }
    c *= max(0.25, 1.0 - 1.5 * shut / 12.0);
    // what a glossy surface mirrors of the picture
    if (face.w > 0.05) {
      vec3 R = reflect(-V, N);
      float len = min(uReach * 0.35, far * 0.3), f = 0.04 + 0.96 * pow(1.0 - clamp(dot(N, V), 0.0, 1.0), 5.0);
      float was = 0.0;
      if (dot(R, N) > 0.02) for (int i = 0; i < 20; i++) {
        float t = len * pow((float(i) + 0.3 + 0.7 * hashAt(gl_FragCoord.yx + 3.7)) / 20.0, 1.6) + 0.02, at;
        vec2 uv = onScreen(p + N * 0.03 + R * t, at);
        if (at <= 0.0 || any(lessThan(uv, vec2(0.0))) || any(greaterThan(uv, vec2(1.0)))) break;
        if (at > farOf(uv)) {
          // where it went under, between this step and the one before
          float lo = was, hi = t;
          for (int j = 0; j < 5; j++) { float m = (lo + hi) * 0.5; uv = onScreen(p + N * 0.03 + R * m, at); if (at > farOf(uv)) hi = m; else lo = m; }
          uv = onScreen(p + N * 0.03 + R * hi, at);
          vec3 to = uEye + wayOf(uv) * farOf(uv) - p;
          // it has to be there, and stand over the surface it is mirrored in: not be that surface again
          if (at - farOf(uv) < 0.15 + 0.03 * hi && dot(to, N) > 0.08 + 0.02 * hi && texture(uLight, uv).a > 0.5) {
            vec2 e = min(uv, 1.0 - uv);
            c += (texture(uLight, uv).rgb - (room(R) + 0.12)) * f * face.w * smoothstep(0.0, 0.06, min(e.x, e.y)) * (1.0 - hi / len);
            break;
          }
        }
        was = t;
      }
    }
    c = clamp(c, vec3(0.0), vec3(40.0));
  }
  if (light.a < 0.999) {
    vec3 back = mix(uBottom, uTop, vUv.y);
    float t = (uTable - uEye.z) / way.z;
    if (t > 0.0 && (uEye.z - uTable) * uSide > 0.0) {
      vec3 p = uEye + way * t;
      vec3 on = vec3(1.0);
      for (int i = 0; i < ${THROW}; i++) on -= uShare[i] * (1.0 - seen(i, p, uHalf[i], turn, 16));
      vec3 lamps = vec3(0.0);
      for (int i = 0; i < ${THROW}; i++) lamps += uShare[i];
      on -= (vec3(1.0) - lamps) * 0.75 * (1.0 - seen(${THROW}, p, 1.1, turn, 16));
      back *= max(on, vec3(0.04));
      if (uRich) { vec4 m = textureLod(uMirror, vUv, 1.6); float f = 0.55 * (0.04 + 0.96 * pow(1.0 - min(abs(V.z), 1.0), 5.0)); back = mix(back, m.rgb, f * m.a); }
    }
    c += back * (1.0 - light.a);
  }
  if (uSmokes > 0) {
    float far = light.a > 0.5 ? farOf(vUv) : 1e9, down = (uTable - uEye.z) / way.z;
    c = smoked(c, way, down > 0.0 ? min(far, down) : far, hashAt(gl_FragCoord.xy + 5.0));
  }
  outColor = vec4(toned(c) + (hashAt(gl_FragCoord.xy + 11.0) - 0.5) / 255.0, 1.0);
}
`;

export interface Draw { opaque(): void }
export interface MovingView {
  mvp: Float32Array; eye: ArrayLike<number>; right: ArrayLike<number>; up: ArrayLike<number>; fwd: ArrayLike<number>; tan: number; near: number; far: number; width: number; height: number;
  low: ArrayLike<number>; high: ArrayLike<number>; table: number; side: 1 | -1; rig: Rig; top: ArrayLike<number>; bottom: ArrayLike<number>;
  smoke?: Smoke | null;
}
function program(gl: WebGL2RenderingContext, vert: string, frag: string): WebGLProgram {
  const p = gl.createProgram()!;
  for (const [kind, src] of [[gl.VERTEX_SHADER, vert], [gl.FRAGMENT_SHADER, frag]] as const) { const s = gl.createShader(kind)!; gl.shaderSource(s, src); gl.compileShader(s); if (!gl.getShaderParameter(s, gl.COMPILE_STATUS)) throw new Error(gl.getShaderInfoLog(s) ?? "shader"); gl.attachShader(p, s); gl.deleteShader(s); }
  gl.linkProgram(p);
  if (!gl.getProgramParameter(p, gl.LINK_STATUS)) throw new Error(gl.getProgramInfoLog(p) ?? "program");
  return p;
}
export class Moving {
  /** Corners and mirrors: left out where the machine cannot keep up. */ rich = true;
  private deep: WebGLProgram; private last: WebGLProgram; private vao: WebGLVertexArrayObject;
  private maps: WebGLTexture; private mapFbo: WebGLFramebuffer; private samplers: [WebGLSampler, WebGLSampler];
  private at = new Float32Array(SHADES * 16); private span = new Float32Array(SHADES * 2);
  private size = ""; private made: { msaa: WebGLFramebuffer; bufs: WebGLRenderbuffer[]; flat: WebGLFramebuffer[]; tex: WebGLTexture[]; mirror: WebGLFramebuffer; mirrorDepth: WebGLRenderbuffer } | null = null;
  /** Whether the shadows are of what is on show now. */ stale = true;
  private forSide = 0;
  static able(gl: WebGL2RenderingContext): boolean { return !!gl.getExtension("EXT_color_buffer_float") && !!gl.getExtension("OES_texture_float_linear"); }
  constructor(private gl: WebGL2RenderingContext) {
    this.deep = program(gl, DEEP_VERT, DEEP_FRAG); this.last = program(gl, FULL, LAST_FRAG); this.vao = gl.createVertexArray()!;
    this.maps = gl.createTexture()!; gl.activeTexture(gl.TEXTURE4); gl.bindTexture(gl.TEXTURE_2D_ARRAY, this.maps);
    gl.texStorage3D(gl.TEXTURE_2D_ARRAY, 1, gl.DEPTH_COMPONENT24, SIDE, SIDE, SHADES);
    this.mapFbo = gl.createFramebuffer()!;
    this.samplers = [gl.createSampler()!, gl.createSampler()!];
    this.samplers.forEach((s, i) => {
      for (const k of [gl.TEXTURE_MIN_FILTER, gl.TEXTURE_MAG_FILTER]) gl.samplerParameteri(s, k, i ? gl.NEAREST : gl.LINEAR);
      for (const k of [gl.TEXTURE_WRAP_S, gl.TEXTURE_WRAP_T]) gl.samplerParameteri(s, k, gl.CLAMP_TO_EDGE);
      if (!i) { gl.samplerParameteri(s, gl.TEXTURE_COMPARE_MODE, gl.COMPARE_REF_TO_TEXTURE); gl.samplerParameteri(s, gl.TEXTURE_COMPARE_FUNC, gl.LEQUAL); }
    });
  }
  /** The shadow maps on units 4 and 5 and their uniforms, for the program in use. */
  putShadows(prog: WebGLProgram): void {
    const gl = this.gl, u = (n: string) => gl.getUniformLocation(prog, n);
    for (const i of [0, 1]) { gl.activeTexture(gl.TEXTURE4 + i); gl.bindTexture(gl.TEXTURE_2D_ARRAY, this.maps); gl.bindSampler(4 + i, this.samplers[i]); }
    gl.uniform1i(u("uShadow"), 4); gl.uniform1i(u("uShadowFar"), 5);
    gl.uniformMatrix4fv(u("uShadowAt"), false, this.at); gl.uniform2fv(u("uShadowSpan"), this.span);
  }
  /** Draws the shadow maps again if what is on show, or the side it is seen from, changed. */
  shadows(v: MovingView, draw: Draw): void {
    if (!this.stale && this.forSide === v.side) return;
    this.stale = false; this.forSide = v.side;
    const gl = this.gl, mid = [0, 1, 2].map((k) => (v.low[k] + v.high[k]) / 2), r = Math.hypot(...[0, 1, 2].map((k) => v.high[k] - v.low[k])) / 2 + 1;
    gl.bindFramebuffer(gl.FRAMEBUFFER, this.mapFbo); gl.viewport(0, 0, SIDE, SIDE);
    gl.drawBuffers([gl.NONE]); gl.readBuffer(gl.NONE);
    gl.useProgram(this.deep); gl.enable(gl.DEPTH_TEST); gl.depthMask(true); gl.depthFunc(gl.LESS); gl.disable(gl.BLEND);
    for (let i = 0; i < SHADES; i++) {
      const down = i === THROW, d = down ? [0, 0, v.side] : [...v.rig.at.subarray(i * 3, i * 3 + 3)], x = down ? [1, 0, 0] : [...v.rig.right.subarray(i * 4, i * 4 + 3)], y = down ? [0, v.side, 0] : [...v.rig.up.subarray(i * 4, i * 4 + 3)];
      const m = new Float32Array(16), dot = (a: number[]) => a[0] * mid[0] + a[1] * mid[1] + a[2] * mid[2];
      for (let k = 0; k < 3; k++) { m[k * 4] = x[k] / r; m[k * 4 + 1] = y[k] / r; m[k * 4 + 2] = -d[k] / (r * 2); }
      m[12] = -dot(x) / r; m[13] = -dot(y) / r; m[14] = dot(d) / (r * 2); m[15] = 1;
      this.at.set(m, i * 16); this.span.set([2 * r, 4 * r], i * 2);
      gl.framebufferTextureLayer(gl.FRAMEBUFFER, gl.DEPTH_ATTACHMENT, this.maps, 0, i);
      gl.clear(gl.DEPTH_BUFFER_BIT);
      gl.uniformMatrix4fv(gl.getUniformLocation(this.deep, "uMvp"), false, m);
      draw.opaque();
    }
    gl.bindFramebuffer(gl.FRAMEBUFFER, null);
  }
  private make(w: number, h: number): NonNullable<Moving["made"]> {
    const gl = this.gl, samples = this.rich ? Math.min(4, gl.getParameter(gl.MAX_SAMPLES)) : 0, size = `${w} ${h} ${samples}`;
    if (this.made && this.size === size) return this.made;
    this.free(); this.size = size;
    const tex = (f: number, format: number, type: number, tw = w, th = h, mips = false): WebGLTexture => {
      const t = gl.createTexture()!; gl.activeTexture(gl.TEXTURE6); gl.bindTexture(gl.TEXTURE_2D, t);
      gl.texImage2D(gl.TEXTURE_2D, 0, f, tw, th, 0, format, type, null);
      const near = f === gl.DEPTH_COMPONENT24;
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, near ? gl.NEAREST : mips ? gl.LINEAR_MIPMAP_LINEAR : gl.LINEAR); gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, near ? gl.NEAREST : gl.LINEAR);
      for (const k of [gl.TEXTURE_WRAP_S, gl.TEXTURE_WRAP_T]) gl.texParameteri(gl.TEXTURE_2D, k, gl.CLAMP_TO_EDGE);
      return t;
    };
    const buf = (f: number, bw = w, bh = h, s = samples): WebGLRenderbuffer => { const b = gl.createRenderbuffer()!; gl.bindRenderbuffer(gl.RENDERBUFFER, b); gl.renderbufferStorageMultisample(gl.RENDERBUFFER, s, f, bw, bh); return b; };
    const fbo = (): WebGLFramebuffer => { const f = gl.createFramebuffer()!; gl.bindFramebuffer(gl.FRAMEBUFFER, f); return f; };
    const bufs = [buf(gl.RGBA16F), buf(gl.RGBA8), buf(gl.DEPTH_COMPONENT24)], msaa = fbo();
    gl.framebufferRenderbuffer(gl.FRAMEBUFFER, gl.COLOR_ATTACHMENT0, gl.RENDERBUFFER, bufs[0]); gl.framebufferRenderbuffer(gl.FRAMEBUFFER, gl.COLOR_ATTACHMENT1, gl.RENDERBUFFER, bufs[1]);
    gl.framebufferRenderbuffer(gl.FRAMEBUFFER, gl.DEPTH_ATTACHMENT, gl.RENDERBUFFER, bufs[2]);
    gl.drawBuffers([gl.COLOR_ATTACHMENT0, gl.COLOR_ATTACHMENT1]);
    const mw = Math.max(1, w >> 1), mh = Math.max(1, h >> 1);
    const t = [tex(gl.RGBA16F, gl.RGBA, gl.HALF_FLOAT), tex(gl.RGBA8, gl.RGBA, gl.UNSIGNED_BYTE), tex(gl.DEPTH_COMPONENT24, gl.DEPTH_COMPONENT, gl.UNSIGNED_INT), tex(gl.RGBA16F, gl.RGBA, gl.HALF_FLOAT, mw, mh, true)];
    const flat = [fbo()]; gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.COLOR_ATTACHMENT0, gl.TEXTURE_2D, t[0], 0); gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.DEPTH_ATTACHMENT, gl.TEXTURE_2D, t[2], 0);
    flat.push(fbo()); gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.COLOR_ATTACHMENT0, gl.TEXTURE_2D, t[1], 0);
    const mirrorDepth = buf(gl.DEPTH_COMPONENT24, mw, mh, 0), mirror = fbo();
    gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.COLOR_ATTACHMENT0, gl.TEXTURE_2D, t[3], 0); gl.framebufferRenderbuffer(gl.FRAMEBUFFER, gl.DEPTH_ATTACHMENT, gl.RENDERBUFFER, mirrorDepth);
    return (this.made = { msaa, bufs, flat, tex: t, mirror, mirrorDepth });
  }
  /** One frame: `scene` draws the board and its parts with solid3d.ts's own program, for a camera. */
  frame(v: MovingView, scene: (mvp: Float32Array, mirrored: boolean) => void, screen: WebGLFramebuffer | null = null): void {
    const gl = this.gl, m = this.make(v.width, v.height), clear = (): void => { gl.disable(gl.SCISSOR_TEST); gl.colorMask(true, true, true, true); gl.depthMask(true); gl.clearBufferfv(gl.COLOR, 0, [0, 0, 0, 0]); gl.clearBufferfv(gl.DEPTH, 0, [1]); };
    const over = (v.eye[2] - v.table) * v.side > 0;
    if (this.rich && over) {
      gl.bindFramebuffer(gl.FRAMEBUFFER, m.mirror); gl.viewport(0, 0, Math.max(1, v.width >> 1), Math.max(1, v.height >> 1)); clear();
      // the table as a mirror: z goes over to its other side
      const f = new Float32Array(v.mvp);
      for (let k = 0; k < 4; k++) { f[12 + k] = v.mvp[12 + k] + v.mvp[8 + k] * 2 * v.table; f[8 + k] = -v.mvp[8 + k]; }
      scene(f, true);
      gl.activeTexture(gl.TEXTURE6); gl.bindTexture(gl.TEXTURE_2D, m.tex[3]); gl.generateMipmap(gl.TEXTURE_2D);
    }
    gl.bindFramebuffer(gl.FRAMEBUFFER, m.msaa); gl.viewport(0, 0, v.width, v.height); clear(); gl.clearBufferfv(gl.COLOR, 1, [0.5, 0.5, 1, 0]);
    scene(v.mvp, false);
    gl.bindFramebuffer(gl.READ_FRAMEBUFFER, m.msaa);
    m.flat.forEach((f, i) => { gl.bindFramebuffer(gl.DRAW_FRAMEBUFFER, f); gl.readBuffer(gl.COLOR_ATTACHMENT0 + i); gl.blitFramebuffer(0, 0, v.width, v.height, 0, 0, v.width, v.height, gl.COLOR_BUFFER_BIT, gl.NEAREST); });
    gl.bindFramebuffer(gl.DRAW_FRAMEBUFFER, m.flat[0]); gl.blitFramebuffer(0, 0, v.width, v.height, 0, 0, v.width, v.height, gl.DEPTH_BUFFER_BIT, gl.NEAREST);
    gl.bindFramebuffer(gl.FRAMEBUFFER, screen); gl.viewport(0, 0, v.width, v.height);
    const p = this.last, u = (n: string) => gl.getUniformLocation(p, n);
    gl.useProgram(p); gl.disable(gl.DEPTH_TEST); gl.disable(gl.BLEND);
    m.tex.forEach((t, i) => { gl.activeTexture(gl.TEXTURE8 + i); gl.bindTexture(gl.TEXTURE_2D, t); gl.uniform1i(u(["uLight", "uFaces", "uDepth", "uMirror"][i]), 8 + i); });
    for (const [n, x] of [["uEye", v.eye], ["uRight", v.right], ["uUp", v.up], ["uFwd", v.fwd], ["uTop", v.top], ["uBottom", v.bottom], ["uOpen", v.rig.open]] as const) gl.uniform3f(u(n), x[0], x[1], x[2]);
    gl.uniform4f(u("uLens"), v.tan, v.width / v.height, v.near, v.far);
    gl.uniform1f(u("uTable"), v.table); gl.uniform1f(u("uReach"), Math.hypot(v.high[0] - v.low[0], v.high[1] - v.low[1])); gl.uniform1i(u("uRich"), this.rich ? 1 : 0);
    const share = new Float32Array(THROW * 3); for (let i = 0; i < THROW; i++) for (let k = 0; k < 3; k++) share[i * 3 + k] = v.rig.falls[i * 3 + k] * Math.max(0, v.rig.at[i * 3 + 2] * v.side) / Math.PI / v.rig.open[k];
    gl.uniform3fv(u("uShare"), share); gl.uniform1fv(u("uHalf"), LAMPS.slice(0, THROW).map((l) => (l.half[0] + l.half[1]) / 2));
    gl.uniform1i(u("uSmokes"), v.smoke?.many ?? 0);
    if (v.smoke?.many) { gl.uniform4fv(u("uSmoke"), v.smoke.at); gl.uniform1fv(u("uSmokeAge"), v.smoke.age); gl.uniform1f(u("uClock"), v.smoke.clock); }
    putRig(gl, p, v.rig, v.side); this.putShadows(p);
    gl.bindVertexArray(this.vao); gl.drawArrays(gl.TRIANGLES, 0, 3); gl.bindVertexArray(null);
    gl.bindSampler(4, null); gl.bindSampler(5, null); gl.enable(gl.DEPTH_TEST);
  }
  private free(): void {
    const gl = this.gl, m = this.made;
    if (!m) return;
    for (const f of [m.msaa, m.mirror, ...m.flat]) gl.deleteFramebuffer(f);
    for (const b of [...m.bufs, m.mirrorDepth]) gl.deleteRenderbuffer(b);
    for (const t of m.tex) gl.deleteTexture(t);
    this.made = null;
  }
  destroy(): void {
    const gl = this.gl;
    this.free(); gl.deleteTexture(this.maps); gl.deleteFramebuffer(this.mapFbo); for (const s of this.samplers) gl.deleteSampler(s);
    gl.deleteProgram(this.deep); gl.deleteProgram(this.last); gl.deleteVertexArray(this.vao);
  }
}
export const LAMP_LIGHT_GLSL = `
uniform vec3 uFalls[${LAMP_COUNT}]; // what a lamp gives a card that faces it
uniform float uLampWide[${LAMP_COUNT}];
// a lamp mirrored in a surface that is not quite smooth: its shape with soft edges, and dimmer the wider it is spread
float mirrored(int i, vec3 R, float rough) {
  float c = dot(R, uLampAt[i]);
  if (c <= 0.02) return 0.0;
  vec2 h = vec2(uLampRight[i].w, uLampUp[i].w), w = vec2(0.03 + 1.1 * rough * rough), q = abs(vec2(dot(R, uLampRight[i].xyz), dot(R, uLampUp[i].xyz)) / c);
  vec2 in_ = 1.0 - smoothstep(max(h - w, vec2(0.0)), h + w, q), dim = min(vec2(1.0), h / (h + w * 0.5));
  return in_.x * in_.y * dim.x * dim.y * soften(min(q / h, vec2(1.0)) * 0.8);
}
`;
