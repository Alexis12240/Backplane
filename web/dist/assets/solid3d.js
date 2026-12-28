function I(t){let e=0xcbf29ce484222325n,r=0x100000001b3n,i=0xffffffffffffffffn;for(let n=0;n<t.length;n++)e=(e^BigInt(t[n]))*r&i;return e.toString(16).padStart(16,"0")}var K=[[48,0,5791108,"b.fab"],[46,1,2550271,"b.crtyd","b.courtyard"],[34,2,49858,"b.paste"],[36,3,15250087,"b.silks","b.silkscreen"],[38,4,196590,"b.mask"],[31,5,5078980,"b.cu"],[6,6,8361568,"in6.cu"],[5,7,14181631,"in5.cu"],[4,8,5887065,"in4.cu"],[3,9,49858,"in3.cu"],[2,10,12714178,"in2.cu"],[1,11,12763648,"in1.cu"],[0,12,13120564,"f.cu"],[-1,13,14198848,"*.cu"],[39,14,14181631,"f.mask"],[35,15,11837594,"f.paste"],[37,16,15920545,"f.silks","f.silkscreen"],[47,17,16721634,"f.crtyd","f.courtyard"],[49,18,11513775,"f.fab"],[40,19,12763842,"dwgs.user","user.drawings"],[41,20,4882372,"cmts.user","user.comments"],[45,21,16721634,"margin"],[44,22,13685453,"edge.cuts"],[1001,23,14737632,"via"],[1000,24,1118481,"hole"],[42,25,5096554,"eco1.user","user.eco1"],[43,26,12890189,"eco2.user","user.eco2"],[32,27,5791108,"b.adhes","b.adhesive"],[33,28,11513775,"f.adhes","f.adhesive"]],U=new Map;for(let[t,e,r,...i]of K){if(t>=0)U.set(t,[e,r]);for(let n of i)U.set(n,[e,r])}function C(t){switch(t){case"top":return{yaw:0,pitch:Math.PI*0.499};case"bottom":return{yaw:0,pitch:-Math.PI*0.499};case"front":return{yaw:0,pitch:0};case"right":return{yaw:Math.PI*0.5,pitch:0};case"back":return{yaw:Math.PI,pitch:0};case"left":return{yaw:-Math.PI*0.5,pitch:0};case"iso":case"fit":default:return{yaw:0.6,pitch:0.7}}}var X=[],L={};for(let[t,e]of Object.entries({en:[],es:[],ja:[]})){let r={};e.forEach((i,n)=>{if(i!==null)r[X[n]]=i}),L[t]=r}var Y=J();var _=new Map;for(let[t,e]of Object.entries(L.en||{}))if(typeof e==="string"&&!_.has(e))_.set(e,t);function J(){let t=typeof navigator<"u"&&navigator.language?navigator.language.toLowerCase():"en";if(t.startsWith("ja"))return"ja";if(t.startsWith("es"))return"es";return"en"}function Z(){if(typeof document<"u"&&document.documentElement)document.documentElement.lang=Y}Z();function E(t,e){if(t.length<2)return[0,0,0];let r=0;while(r<t.length-2&&t[r+1]<=e)r++;return[r,r+1,Math.min(1,Math.max(0,(e-t[r])/(t[r+1]-t[r])))]}var Q=(t,e,r)=>{let[i,n,o]=E(t,r);return e[i]+(e[n]-e[i])*o};function N(t,e,r){let i=t.bodies?.[e],[n,o,s]=E(t.at,r);if(i)return[i.back?-i.high:i.high,...i.t[n].map((u,h)=>u+(i.t[o][h]-u)*s-t.ambient_c)];let l=t.parts[e];return[1,...Array(6).fill(l?Q(t.at,l,r)-t.ambient_c:-1)]}function G(t){let e=Uint8Array.from(atob(t),(n)=>n.charCodeAt(0)),r=new DataView(e.buffer),i=new Uint16Array(e.length/2);for(let n=0;n<i.length;n++)i[n]=r.getUint16(n*2,!0);return i}function F(t){let e=[1/0,1/0,1/0],r=[-1/0,-1/0,-1/0];for(let s=0;s+2<t.length;s+=3)for(let l=0;l<3;l++){let u=t[s+l];if(u<e[l])e[l]=u;if(u>r[l])r[l]=u}if(!(r[0]>e[0]))return F(new Float32Array([0,0,0,1,1,1]));let i=Math.max(0.05,(Math.max(r[0]-e[0],r[1]-e[1])+4)/256),n=Math.ceil((r[0]-e[0]+4)/i),o=Math.ceil((r[1]-e[1]+4)/i);return{nx:n,ny:o,x0:e[0]-2,y0:e[1]-2,cell:i,mid:(e[2]+r[2])/2,half:(r[2]-e[2])/2,high:[new Float32Array(n*o),new Float32Array(n*o)]}}function V(t,e){let{nx:r,ny:i,x0:n,y0:o,cell:s}=t,l=[0,0,0],u=[0,0,0],h=[0,0,0];for(let g=0;g+8<e.length;g+=9){for(let c=0;c<3;c++)l[c]=(e[g+c*3]-n)/s-0.5,u[c]=(e[g+c*3+1]-o)/s-0.5,h[c]=e[g+c*3+2]-t.mid;let w=(l[1]-l[0])*(u[2]-u[0])-(l[2]-l[0])*(u[1]-u[0]);for(let c of[0,1]){let p=h.map((f)=>(c?-f:f)-t.half),x=t.high[c];if(Math.max(...p)<=0)continue;let v=(f,a,b)=>{if(f>=0&&a>=0&&f<r&&a<i&&b>x[a*r+f])x[a*r+f]=b};for(let f=0;f<3;f++)v(Math.round(l[f]),Math.round(u[f]),p[f]);if(Math.abs(w)<0.000001)continue;for(let f=Math.max(0,Math.ceil(Math.min(...u)));f<=Math.min(i-1,Math.max(...u));f++)for(let a=Math.max(0,Math.ceil(Math.min(...l)));a<=Math.min(r-1,Math.max(...l));a++){let b=((l[1]-a)*(u[2]-f)-(l[2]-a)*(u[1]-f))/w,M=((l[2]-a)*(u[0]-f)-(l[0]-a)*(u[2]-f))/w,A=1-b-M;if(b>=-0.0001&&M>=-0.0001&&A>=-0.0001)v(a,f,b*p[0]+M*p[1]+A*p[2])}}}}var tt=[0.8,2,4.5,9],T=[-0.42,0.34,0.84],et=9;function W(t,e){let{nx:r,ny:i,cell:n}=t,o=t.high[e],s=new Float32Array(r*i).fill(1);if(!o.some((h)=>h>0))return s;let l=(h,g)=>o[Math.min(i-1,Math.max(0,Math.round(g)))*r+Math.min(r-1,Math.max(0,Math.round(h)))],u=Array.from({length:8},(h,g)=>[Math.cos(g*Math.PI/4),Math.sin(g*Math.PI/4)]);for(let h=0;h<i;h++)for(let g=0;g<r;g++){let w=o[h*r+g]+n*0.5,c=0;for(let[x,v]of u){let f=0;for(let a of tt){let b=l(g+x*a/n,h+v*a/n)-w;if(b>0)f=Math.max(f,b*b/(b*b+a*a))}c+=f/8}let p=0;for(let x=0,v=0.4;x<et;x++,v*=1.6)p=Math.max(p,Math.min(1,(l(g+T[0]*v/n,h+T[1]*v/n)-w-T[2]*v)/(0.2+0.25*v)));s[h*r+g]=(1-0.85*c)*(1-0.6*p)}return s}function H(t){let e=new Float32Array(t.nx*t.ny*4),r=[W(t,0),W(t,1)];for(let i=0;i<t.nx*t.ny;i++)for(let n of[0,1])e[i*4+n*2]=t.high[n][i],e[i*4+n*2+1]=r[n][i];return e}var rt=`#version 300 es
precision highp float;
out vec2 vUv;
void main() {
  float x = (gl_VertexID & 1) == 0 ? -1.0 : 1.0;
  float y = (gl_VertexID & 2) == 0 ? -1.0 : 1.0;
  vUv = vec2(x * 0.5 + 0.5, 1.0 - (y * 0.5 + 0.5));
  gl_Position = vec4(x, y, 0.0, 1.0);
}
`,nt=`#version 300 es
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
`,it=`#version 300 es
precision highp float;
layout(location = 0) in vec3 aPos;
layout(location = 1) in vec3 aNrm;
layout(location = 2) in vec4 aCol;

uniform mat4 uMvp;
uniform ivec2 uPart; // the batch's first instance there, and the vertices of one (0: the board)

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
  int vid = gl_VertexID % 3;
  vBary = vid == 0 ? vec3(1.0, 0.0, 0.0) : (vid == 1 ? vec3(0.0, 1.0, 0.0) : vec3(0.0, 0.0, 1.0));
  gl_Position = uMvp * vec4(aPos, 1.0);
}
`,ot=`#version 300 es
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
uniform bool uHeatOn;
uniform highp sampler2D uPartHeat; // an instance's row: how high it is over its face, mm (under 0: on the back), then its layers' rises from the board up, K (under 0: not known)
uniform bool uReliefOn;
uniform sampler2D uRelief; // relief.ts packRelief
uniform vec4 uReliefAt; // left, bottom, a cell's side; how far the faces are from the height between them, mm
uniform sampler2D uHeat; // the front's and the back's rise at two instants, K
uniform sampler2D uShades;
uniform vec4 uHeatAt; // the board's corner and size, mm
uniform vec3 uHeatMix; // from the first instant to the second, the scale's length in K, the height between the faces

out vec4 outColor;

const float PI = 3.14159265;

vec3 linearToSrgb(vec3 c) {
  vec3 lo = c * 12.92;
  vec3 hi = 1.055 * pow(max(c, vec3(0.0)), vec3(1.0 / 2.4)) - 0.055;
  return mix(lo, hi, step(vec3(0.0031308), c));
}

vec3 estimate(vec3 c) {
  float hi = max(c.r, max(c.g, c.b));
  float lo = min(c.r, min(c.g, c.b));
  if (hi < 0.12 && hi - lo < max(0.015, hi * 0.45)) return vec3(0.52, 0.0, 0.18);
  if (lo > 0.85) return vec3(0.72, 0.0, 0.06);
  if (c.r > 0.18 && c.g > c.r * 0.50 && c.g < c.r * 1.02 && c.b < c.g * 0.50) return vec3(0.16, 0.96, 0.0);
  if (c.r > 0.22 && c.g > c.r * 0.22 && c.g <= c.r * 0.50 && c.b < c.g * 0.50) return vec3(0.20, 0.94, 0.0);
  if (hi - lo < hi * 0.16 && lo > 0.18 && hi < 0.9) return vec3(0.22, 0.90, 0.0);
  if (c.r > c.b * 1.25 && c.g > c.b * 1.12 && c.r > 0.06) return vec3(0.76, 0.0, 0.0);
  if (hi - lo > max(0.015, hi * 0.28)) return vec3(0.32, 0.0, 0.45);
  return vec3(0.55, 0.0, 0.0);
}

vec3 fresnel(vec3 f0, float h) {
  return f0 + (vec3(1.0) - f0) * pow(1.0 - h, 5.0);
}

vec3 lit(vec3 N, vec3 V, vec3 L, vec3 base, vec3 f0, float rough, float metal) {
  vec3 H = normalize(V + L);
  float nl = max(dot(N, L), 0.0);
  float nv = max(dot(N, V), 0.001);
  float nh = max(dot(N, H), 0.0);
  float a = rough * rough;
  float a2 = a * a;
  float d = nh * nh * (a2 - 1.0) + 1.0;
  float D = a2 / max(PI * d * d, 0.0001);
  float k = (rough + 1.0) * (rough + 1.0) / 8.0;
  float G = (nl / (nl * (1.0 - k) + k)) * (nv / (nv * (1.0 - k) + k));
  vec3 F = fresnel(f0, max(dot(V, H), 0.0));
  return (base * (1.0 - metal) * (vec3(1.0) - F) / PI + F * D * G / max(4.0 * nl * nv, 0.001)) * nl;
}

vec3 studio(vec3 R, float rough, float metal) {
  vec3 q = vec3(dot(R, uRight), dot(R, uUp), -dot(R, uFwd));
  float power = mix(180.0, 4.0, rough * rough);
  float strip = smoothstep(0.08, 0.36 + rough * 0.25, q.y) * smoothstep(0.92, 0.58 - rough * 0.18, q.y) * smoothstep(-0.75, -0.15, q.x) * smoothstep(0.85, 0.25, q.x);
  float key = pow(max(dot(q, normalize(vec3(-0.42, 0.68, 0.60))), 0.0), power);
  float fill = pow(max(dot(q, normalize(vec3(0.82, 0.28, 0.50))), 0.0), power * 0.55);
  float lower = pow(max(dot(q, normalize(vec3(0.0, -0.78, 0.62))), 0.0), mix(18.0, 2.5, rough)) * 0.42;
  float face = pow(max(q.z, 0.0), mix(12.0, 2.0, rough)) * 0.52;
  float baffle = 0.08 + 0.14 * smoothstep(-0.55, 0.10, q.y) + 0.52 * strip + 0.45 * smoothstep(0.65, 0.92, q.y);
  return vec3(baffle * mix(0.22, 1.0, metal)) + vec3(1.75, 1.68, 1.56) * key + vec3(0.72, 0.82, 0.96) * fill + vec3(0.55, 0.58, 0.62) * lower + vec3(0.86, 0.83, 0.78) * face * mix(0.16, 1.0, metal);
}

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
  float under = clamp((there.x - z - cell) / (cell * 3.0 + 1.0), 0.0, 1.0);
  return mix(there.y, mix(there.y, 1.0, up) * mix(0.8, 1.0, up), 1.0 - abs(N.z)) * (1.0 - 0.55 * under);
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
  vec3 base = vCol.rgb;
  float alpha = vCol.a;
  vec3 m = estimate(base);
  // Translucent non-silk/FR4 layer (soldermask): glossy LPI epoxy coat matching solid.wgsl / raster.rs
  if (alpha < 0.999 && m.x < 0.74) {
    m = vec3(0.26, 0.0, 1.0);
  }
  float rough = m.x;
  float metal = m.y;
  float coat = m.z;

  vec3 V = normalize(uEye - vPos);
  vec3 N = normalize(vNrm);
  if (dot(N, V) < 0.0) N = -N;
  float nv = max(dot(N, V), 0.0);

  vec3 keyDir = normalize(-uRight * 0.55 + uUp * 0.75 - uFwd * 0.65);
  vec3 fillDir = normalize(uRight * 0.85 + uUp * 0.25 - uFwd * 0.35);
  vec3 rimDir = normalize(-uRight * 0.35 - uUp * 0.45 + uFwd * 0.82);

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
    vec3 f0 = mix(vec3(0.04), base, metal);
    rgb = base * (1.0 - metal) * (mix(0.30, 0.72, step(0.70, rough)) + 0.12 * max(dot(N, uUp), 0.0) + 0.06 * max(dot(N, -uUp), 0.0));
    rgb += lit(N, V, keyDir, base, f0, rough, metal) * 1.55;
    rgb += lit(N, V, fillDir, base, f0, rough, metal) * 0.85;
    rgb += lit(N, V, rimDir, base, f0, rough, metal) * 0.38;

    vec3 R = reflect(-V, N);
    rgb += studio(R, rough, metal) * fresnel(f0, nv) * (1.0 - rough * 0.35);
    if (coat > 0.0) {
      rgb += studio(R, 0.12, 0.0) * fresnel(vec3(0.048), nv) * coat * 0.95;
    }
    // Soft highlight shoulder
    rgb = rgb / (vec3(1.0) + max(rgb - vec3(0.8), vec3(0.0)) * 0.28);
  }

  float lamps = uReliefOn && uShadeMode != 2 ? standing(vPos, N) : 1.0;
  rgb *= lamps;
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
  vec3 shown = linearToSrgb(clamp(rgb, 0.0, 1.0));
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
    float light = (0.42 + 0.45 * max(dot(N, keyDir), 0.0) + 0.18 * max(dot(N, fillDir), 0.0)) * lamps;
    // what is hot shines, what has not warmed looks as it is, and a surface's own marks and gloss show through
    hot *= mix(0.35 + 0.72 * light, 1.0, smoothstep(0.55, 1.0, way) * 0.7) * (0.9 + 0.3 * dot(shown, vec3(0.3, 0.59, 0.11)));
    shown = mix(shown, hot, smoothstep(0.6, 9.0, rise) * 0.93);
  }
  outColor = vec4(shown, outAlpha);
}
`;function B(t){let e=t/255;return e<=0.04045?e/12.92:Math.pow((e+0.055)/1.055,2.4)}var st=[B(77),B(83),B(94)],at=[B(53),B(58),B(67)],lt=[B(245),B(246),B(248)],ct=[B(225),B(228),B(233)];function z(t,e,r){let i=t.createShader(e);if(!i)throw Error("createShader failed");if(t.shaderSource(i,r),t.compileShader(i),!t.getShaderParameter(i,t.COMPILE_STATUS)){let n=t.getShaderInfoLog(i)||"shader compile error";throw t.deleteShader(i),Error(n)}return i}function O(t,e,r){let i=z(t,t.VERTEX_SHADER,e),n=z(t,t.FRAGMENT_SHADER,r),o=t.createProgram();if(!o)throw Error("createProgram failed");if(t.attachShader(o,i),t.attachShader(o,n),t.linkProgram(o),t.deleteShader(i),t.deleteShader(n),!t.getProgramParameter(o,t.LINK_STATUS)){let s=t.getProgramInfoLog(o)||"program link error";throw t.deleteProgram(o),Error(s)}return o}function ut(t,e){let r=new Float32Array(16);for(let i=0;i<4;i++)for(let n=0;n<4;n++)r[i*4+n]=t[0+n]*e[i*4+0]+t[4+n]*e[i*4+1]+t[8+n]*e[i*4+2]+t[12+n]*e[i*4+3];return r}function ht(t,e,r,i){let n=1/Math.tan(t*0.5),o=1/(r-i),s=new Float32Array(16);return s[0]=n/e,s[5]=n,s[10]=(i+r)*o,s[11]=-1,s[14]=2*i*r*o,s}function q(t){let e=Math.hypot(t[0],t[1],t[2])||1;return[t[0]/e,t[1]/e,t[2]/e]}function j(t,e){return[t[1]*e[2]-t[2]*e[1],t[2]*e[0]-t[0]*e[2],t[0]*e[1]-t[1]*e[0]]}function D(t,e){return t[0]*e[0]+t[1]*e[1]+t[2]*e[2]}class ft{canvas;gl=null;bgProg=null;bgVao=null;uBgTop=null;uBgBot=null;prog=null;uMvp=null;uEye=null;uRight=null;uUp=null;uFwd=null;uFade=null;uWireMode=null;uShadeMode=null;worker=null;film=null;heatTex=null;relief=null;boardBatch=null;partBatches=[];activeKey="";lastMeshId="";nextJobId=1;partsTotal=0;partsDone=0;center=[0,0,0];target=[0,0,0];radius=50;dist=120;yaw=0.6;pitch=0.7;lightTheme=!1;wireMode="off";shadeMode="studio";dirty=!1;rafId=0;pointers=new Map;pinchDist=0;resizeObs;cbs;constructor(t,e={}){this.cbs=e,this.canvas=document.createElement("canvas"),this.canvas.className="bp-viewer-canvas",this.canvas.style.width="100%",this.canvas.style.height="100%",this.canvas.style.display="block",this.canvas.style.touchAction="none",t.appendChild(this.canvas);let r=this.canvas.getContext("webgl2",{antialias:!0,alpha:!1,preserveDrawingBuffer:!0});if(r)this.gl=r,this.bgProg=O(r,rt,nt),this.bgVao=r.createVertexArray(),this.uBgTop=r.getUniformLocation(this.bgProg,"uBgTop"),this.uBgBot=r.getUniformLocation(this.bgProg,"uBgBot"),this.prog=O(r,it,ot),this.uMvp=r.getUniformLocation(this.prog,"uMvp"),this.uEye=r.getUniformLocation(this.prog,"uEye"),this.uRight=r.getUniformLocation(this.prog,"uRight"),this.uUp=r.getUniformLocation(this.prog,"uUp"),this.uFwd=r.getUniformLocation(this.prog,"uFwd"),this.uFade=r.getUniformLocation(this.prog,"uFade"),this.uWireMode=r.getUniformLocation(this.prog,"uWireMode"),this.uShadeMode=r.getUniformLocation(this.prog,"uShadeMode"),r.enable(r.DEPTH_TEST),r.blendFunc(r.SRC_ALPHA,r.ONE_MINUS_SRC_ALPHA);else this.cbs.onStatus?.("WebGL2 is unavailable in this browser");try{this.worker=new Worker("/assets/mesh-worker.js",{type:"module"}),this.worker.onmessage=(i)=>this.onWorkerMessage(i.data)}catch{this.cbs.onStatus?.("3D worker unavailable")}this.resizeObs=new ResizeObserver(()=>this.scheduleDraw()),this.resizeObs.observe(this.canvas),this.canvas.addEventListener("pointerdown",this.onPointerDown),this.canvas.addEventListener("pointermove",this.onPointerMove),this.canvas.addEventListener("pointerup",this.onPointerUp),this.canvas.addEventListener("pointercancel",this.onPointerUp),this.canvas.addEventListener("wheel",this.onWheel,{passive:!1}),this.canvas.addEventListener("dblclick",this.onDblClick),this.canvas.addEventListener("contextmenu",this.onContextMenu)}texture(t,e,r){let i=t.createTexture();t.activeTexture(t.TEXTURE0+e),t.bindTexture(t.TEXTURE_2D,i);for(let n of[t.TEXTURE_MIN_FILTER,t.TEXTURE_MAG_FILTER])t.texParameteri(t.TEXTURE_2D,n,r);for(let n of[t.TEXTURE_WRAP_S,t.TEXTURE_WRAP_T])t.texParameteri(t.TEXTURE_2D,n,t.CLAMP_TO_EDGE);return i}putRelief(t,e){let r=(g)=>t.getUniformLocation(e,g),i=this.relief;if(t.uniform1i(r("uReliefOn"),i?.any?1:0),t.uniform1i(r("uRelief"),3),t.uniform3f(r("uHeatMix"),0,1,i?.of.mid??this.center[2]),!i)return;let{nx:n,ny:o,x0:s,y0:l,cell:u,half:h}=i.of;if(t.uniform4f(r("uReliefAt"),s,l,u,h),!i.any||!i.stale)return;i.stale=!1,i.tex??=this.texture(t,3,t.LINEAR),t.activeTexture(t.TEXTURE3),t.texImage2D(t.TEXTURE_2D,0,t.RGBA16F,n,o,0,t.RGBA,t.FLOAT,H(i.of))}sway(t){if(!this.pointers.size)this.yaw+=t,this.scheduleDraw()}setHeat(t){let e=this.gl;if(!e)return;if(!t){this.film=null,this.scheduleDraw();return}let r=(n,o)=>this.texture(e,n,o);this.heatTex??={faces:r(0,e.LINEAR),shades:r(1,e.LINEAR),parts:r(2,e.NEAREST)};let i=new Uint8Array(t.colors.flatMap((n)=>[1,3,5].map((o)=>parseInt(n.slice(o,o+2),16)).concat(255)));e.activeTexture(e.TEXTURE1),e.texImage2D(e.TEXTURE_2D,0,e.RGBA8,t.colors.length,1,0,e.RGBA,e.UNSIGNED_BYTE,i),this.film={of:t,cells:G(t.faces),at:0,instant:-1},this.scheduleDraw()}setHeatTime(t){if(this.film)this.film.at=t,this.scheduleDraw()}putHeat(t,e){let r=(a)=>t.getUniformLocation(e,a),i=this.film,n=this.heatTex;if(t.uniform1i(r("uHeatOn"),i&&n?1:0),t.uniform1i(r("uHeat"),0),t.uniform1i(r("uShades"),1),t.uniform1i(r("uPartHeat"),2),this.uPart=r("uPart"),!i||!n)return;let{nx:o,ny:s,pitch:l,x0:u,y0:h,scale:g,at:w}=i.of,[c,p,x]=E(w,i.at),v=o*s;if(i.instant!==c){i.instant=c;let a=new Float32Array(v*4);for(let b=0;b<v;b++)[c*2,c*2+1,p*2,p*2+1].forEach((M,A)=>{a[b*4+A]=i.cells[M*v+b]*g});t.activeTexture(t.TEXTURE0),t.texImage2D(t.TEXTURE_2D,0,t.RGBA16F,o,s,0,t.RGBA,t.FLOAT,a)}let f=this.partBatches.flatMap((a)=>(a.refs??[]).map((b)=>N(i.of,b,i.at)));t.activeTexture(t.TEXTURE2),t.texImage2D(t.TEXTURE_2D,0,t.R32F,7,Math.max(1,f.length),0,t.RED,t.FLOAT,new Float32Array(f.length?f.flat():Array(7).fill(-1))),t.uniform4f(r("uHeatAt"),u,h,o*l,s*l),t.uniform3f(r("uHeatMix"),x,i.of.high-i.of.ambient_c,this.relief?.of.mid??this.center[2])}uPart=null;keptToken(){return this.activeKey&&this.lastMeshId?`${this.activeKey}	${this.lastMeshId}`:""}setTheme(t){if(this.lightTheme!==t)this.lightTheme=t,this.scheduleDraw()}getWireframe(){return this.wireMode}setWireframe(t){if(this.wireMode!==t)this.wireMode=t,this.scheduleDraw()}cycleWireframe(){let t=this.wireMode==="off"?"overlay":this.wireMode==="overlay"?"only":"off";return this.setWireframe(t),t}getShading(){return this.shadeMode}setShading(t){if(this.shadeMode!==t)this.shadeMode=t,this.scheduleDraw()}cycleShading(){let t=this.shadeMode==="studio"?"clay":this.shadeMode==="clay"?"normals":"studio";return this.setShading(t),t}loadRawMesh(t,e,r,i,n,o){if(!this.gl)return;this.activeKey=t,this.clearParts(),this.deleteBatch(this.boardBatch);let s=Math.floor(e.length/9),l=new Uint32Array(s);for(let u=0;u<s;u++){let h=u*12,g=Math.max(0,Math.min(255,Math.round((i[h]??0.7)*255))),w=Math.max(0,Math.min(255,Math.round((i[h+1]??0.7)*255))),c=Math.max(0,Math.min(255,Math.round((i[h+2]??0.7)*255))),p=i[h+3]??1,x=Math.max(0,Math.min(255,Math.round((1-p)*255)));l[u]=(x<<24|g<<16|w<<8|c)>>>0}this.boardBatch=this.uploadBatch(e,r,l,0),this.center=[n[0],n[1],n[2]],this.target=[n[0],n[1],n[2]],this.radius=Math.max(o,0.001),this.fit(),this.cbs.onStatus?.(""),this.scheduleDraw()}handleFrame(t){let e=typeof t.key==="string"?t.key:"";if(!e)return;if(t.mesh instanceof Uint8Array&&typeof t.n==="number"&&!t.part){this.activeKey=e;let r=t.same instanceof Uint8Array?new Uint8Array(t.same):void 0;this.lastMeshId=r&&typeof t.id==="string"?t.id:I(t.mesh),this.clearParts(),this.cbs.onStatus?.("Building 3D model…");let i=new Uint8Array(t.mesh),n=t.faces instanceof Uint8Array?new Uint8Array(t.faces):void 0,o=[i.buffer];if(n)o.push(n.buffer);if(r)o.push(r.buffer);this.worker?.postMessage({id:this.nextJobId++,kind:"solid",key:e,n:t.n,mesh:i,faces:n,same:r},o);return}if(t.parts&&typeof t.parts==="object"&&!Array.isArray(t.parts)&&!(t.parts instanceof Uint8Array)){if(this.activeKey&&e!==this.activeKey)return;if(this.activeKey=e,this.clearParts(),this.partsTotal=typeof t.parts.of==="number"?t.parts.of:0,this.partsDone=0,this.partsTotal>0)this.cbs.onStatus?.(`Loading parts 0/${this.partsTotal}…`);this.scheduleDraw();return}if(typeof t.part==="string"&&t.mesh instanceof Uint8Array&&t.at instanceof Uint8Array&&typeof t.n==="number"){if(this.activeKey&&e!==this.activeKey)return;let r=new Uint8Array(t.mesh),i=new Uint8Array(t.at),n=t.faces instanceof Uint8Array?new Uint8Array(t.faces):void 0,o=[r.buffer,i.buffer];if(n)o.push(n.buffer);this.worker?.postMessage({id:this.nextJobId++,kind:"part",key:e,partId:t.part,n:t.n,mesh:r,at:i,faces:n,refs:Array.isArray(t.refs)?t.refs:[],done:typeof t.done==="number"?t.done:0},o)}}onWorkerMessage(t){if(t.error){this.cbs.onStatus?.(t.error);return}if(t.key!==this.activeKey||!this.gl)return;if(t.kind==="solid")this.deleteBatch(this.boardBatch),this.boardBatch=this.uploadBatch(t.positions,t.normals,t.colors,0),this.center=[t.center[0],t.center[1],t.center[2]],this.relief={of:F(t.positions),tex:this.relief?.tex??null,stale:!0,any:!1},this.target=[t.center[0],t.center[1],t.center[2]],this.radius=t.radius,this.fit(),this.cbs.onStatus?.(""),this.scheduleDraw();else if(t.kind==="part"){let e=this.uploadBatch(t.positions,t.normals,t.colors,performance.now());if(e)this.partBatches.push({...e,refs:t.refs});let r=this.relief;if(e&&r&&this.boardBatch)V(r.of,t.positions),r.any=r.stale=!0;if(this.partsDone=t.done||this.partsDone+1,this.partsTotal>0&&this.partsDone<this.partsTotal)this.cbs.onStatus?.(`Loading parts ${this.partsDone}/${this.partsTotal}…`,!0);else this.cbs.onStatus?.("",!0);this.scheduleDraw()}}createSubBatch(t,e,r,i){let n=this.gl;if(!n||i===0)return null;let o=n.createVertexArray(),s=n.createBuffer(),l=n.createBuffer(),u=n.createBuffer();if(!o||!s||!l||!u)return null;return n.bindVertexArray(o),n.bindBuffer(n.ARRAY_BUFFER,s),n.bufferData(n.ARRAY_BUFFER,t,n.STATIC_DRAW),n.enableVertexAttribArray(0),n.vertexAttribPointer(0,3,n.FLOAT,!1,0,0),n.bindBuffer(n.ARRAY_BUFFER,l),n.bufferData(n.ARRAY_BUFFER,e,n.STATIC_DRAW),n.enableVertexAttribArray(1),n.vertexAttribPointer(1,3,n.FLOAT,!1,0,0),n.bindBuffer(n.ARRAY_BUFFER,u),n.bufferData(n.ARRAY_BUFFER,r,n.STATIC_DRAW),n.enableVertexAttribArray(2),n.vertexAttribPointer(2,4,n.UNSIGNED_BYTE,!0,0,0),n.bindVertexArray(null),{vao:o,posBuf:s,nrmBuf:l,colBuf:u,vertCount:i}}uploadBatch(t,e,r,i){if(!this.gl)return null;let n=r.length,o=0,s=0;for(let a=0;a<n;a++)if(r[a]>>>24===0)o++;else s++;if(s===0||o===0){let a=new Uint8Array(n*12);for(let M=0;M<n;M++){let A=r[M],P=255-(A>>>24&255),k=A>>>16&255,S=A>>>8&255,R=A&255,m=M*12;a[m]=k,a[m+1]=S,a[m+2]=R,a[m+3]=P,a[m+4]=k,a[m+5]=S,a[m+6]=R,a[m+7]=P,a[m+8]=k,a[m+9]=S,a[m+10]=R,a[m+11]=P}let b=this.createSubBatch(t,e,a,n*3);if(!b)return null;return s===0?{opaque:b,translucent:null,fadeStartMs:i}:{opaque:null,translucent:b,fadeStartMs:i}}let l=new Float32Array(o*9),u=new Float32Array(o*9),h=new Uint8Array(o*12),g=new Float32Array(s*9),w=new Float32Array(s*9),c=new Uint8Array(s*12),p=0,x=0;for(let a=0;a<n;a++){let b=r[a],M=b>>>24&255,A=255-M,P=b>>>16&255,k=b>>>8&255,S=b&255,R=a*9;if(M===0){let m=p*9;for(let y=0;y<9;y++)l[m+y]=t[R+y],u[m+y]=e[R+y];let d=p*12;h[d]=P,h[d+1]=k,h[d+2]=S,h[d+3]=255,h[d+4]=P,h[d+5]=k,h[d+6]=S,h[d+7]=255,h[d+8]=P,h[d+9]=k,h[d+10]=S,h[d+11]=255,p++}else{let m=x*9;for(let y=0;y<9;y++)g[m+y]=t[R+y],w[m+y]=e[R+y];let d=x*12;c[d]=P,c[d+1]=k,c[d+2]=S,c[d+3]=A,c[d+4]=P,c[d+5]=k,c[d+6]=S,c[d+7]=A,c[d+8]=P,c[d+9]=k,c[d+10]=S,c[d+11]=A,x++}}let v=this.createSubBatch(l,u,h,o*3),f=this.createSubBatch(g,w,c,s*3);if(!v&&!f)return null;return{opaque:v,translucent:f,fadeStartMs:i}}deleteSubBatch(t){let e=this.gl;if(!e||!t)return;e.deleteVertexArray(t.vao),e.deleteBuffer(t.posBuf),e.deleteBuffer(t.nrmBuf),e.deleteBuffer(t.colBuf)}deleteBatch(t){if(!t)return;this.deleteSubBatch(t.opaque),this.deleteSubBatch(t.translucent)}clearParts(){for(let t of this.partBatches)this.deleteBatch(t);if(this.partBatches=[],this.relief?.any){for(let t of this.relief.of.high)t.fill(0);this.relief.any=!1}}fit(){this.setView("fit")}setView(t){let e=35*Math.PI/180,r=this.canvas.getBoundingClientRect(),i=r.width>1&&r.height>1?r.width/r.height:1,n=i<1?Math.atan(Math.tan(e*0.5)*i):e*0.5;this.dist=this.radius/Math.sin(n)*1.18,this.target=[this.center[0],this.center[1],this.center[2]];let{yaw:o,pitch:s}=C(t);this.yaw=o,this.pitch=s,this.scheduleDraw()}snapPng(){return this.draw(performance.now()),new Promise((t)=>{this.canvas.toBlob((e)=>t(e),"image/png")})}scheduleDraw(){if(this.dirty)return;this.dirty=!0,this.rafId=requestAnimationFrame((t)=>{if(this.dirty=!1,this.rafId=0,this.draw(t))this.scheduleDraw()})}drawSubBatch(t){if(!t||!this.gl)return;if(this.film){let e=0,i=this.partBatches.find((n)=>n.opaque===t||n.translucent===t||(e+=n.refs?.length??0,!1))?.refs?.length??0;this.gl.uniform2i(this.uPart,e,i?t.vertCount/i:0)}this.gl.bindVertexArray(t.vao),this.gl.drawArrays(this.gl.TRIANGLES,0,t.vertCount)}draw(t){let e=this.gl;if(!e||!this.prog)return!1;let r=this.canvas.getBoundingClientRect(),i=Math.max(1,Math.round(r.width)),n=Math.max(1,Math.round(r.height)),o=Math.min(window.devicePixelRatio||1,2),s=Math.round(i*o),l=Math.round(n*o);if(this.canvas.width!==s||this.canvas.height!==l)this.canvas.width=s,this.canvas.height=l;if(e.viewport(0,0,s,l),!this.boardBatch&&this.partBatches.length===0)return!1;if(e.depthMask(!0),e.clear(e.DEPTH_BUFFER_BIT),this.bgProg&&this.bgVao){e.disable(e.DEPTH_TEST),e.disable(e.BLEND),e.depthMask(!1),e.useProgram(this.bgProg);let m=this.lightTheme?lt:st,d=this.lightTheme?ct:at;e.uniform3f(this.uBgTop,m[0],m[1],m[2]),e.uniform3f(this.uBgBot,d[0],d[1],d[2]),e.bindVertexArray(this.bgVao),e.drawArrays(e.TRIANGLE_STRIP,0,4),e.bindVertexArray(null)}let u=Math.cos(this.pitch),h=Math.sin(this.pitch),g=Math.cos(this.yaw),w=Math.sin(this.yaw),c=[this.target[0]+this.dist*u*w,this.target[1]-this.dist*u*g,this.target[2]+this.dist*h],p=q([this.target[0]-c[0],this.target[1]-c[1],this.target[2]-c[2]]),x=Math.abs(p[2])>0.99?[0,1,0]:[0,0,1],v=q(j(p,x)),f=j(v,p),a=new Float32Array([v[0],f[0],-p[0],0,v[1],f[1],-p[1],0,v[2],f[2],-p[2],0,-D(v,c),-D(f,c),D(p,c),1]),b=Math.max(0.01,this.dist*0.01),M=Math.max(this.dist*12,this.radius*24),A=ht(35*Math.PI/180,s/l,b,M),P=ut(A,a);e.useProgram(this.prog),e.uniformMatrix4fv(this.uMvp,!1,P),e.uniform3f(this.uEye,c[0],c[1],c[2]),e.uniform3f(this.uRight,v[0],v[1],v[2]),e.uniform3f(this.uUp,f[0],f[1],f[2]),e.uniform3f(this.uFwd,p[0],p[1],p[2]),e.uniform1i(this.uWireMode,this.wireMode==="only"?2:this.wireMode==="overlay"?1:0),e.uniform1i(this.uShadeMode,this.shadeMode==="normals"?2:this.shadeMode==="clay"?1:0),this.putRelief(e,this.prog),this.putHeat(e,this.prog);let k=!1,S=[],R=[];for(let m of this.partBatches){let d=t-m.fadeStartMs,y=m.fadeStartMs===0?1:Math.min(1,Math.max(0,d/300));if(y<1){if(k=!0,y>0)R.push({batch:m,fade:y})}else S.push(m)}if(e.enable(e.DEPTH_TEST),e.depthMask(!0),e.disable(e.BLEND),e.uniform1f(this.uFade,1),this.boardBatch)this.drawSubBatch(this.boardBatch.opaque);for(let m of S)this.drawSubBatch(m.opaque);if(e.colorMask(!1,!1,!1,!1),e.depthMask(!0),e.depthFunc(e.LESS),e.disable(e.BLEND),e.uniform1f(this.uFade,1),this.boardBatch)this.drawSubBatch(this.boardBatch.translucent);for(let m of S)this.drawSubBatch(m.translucent);if(e.colorMask(!0,!0,!0,!0),e.depthMask(!1),e.depthFunc(e.LEQUAL),e.enable(e.BLEND),this.boardBatch)this.drawSubBatch(this.boardBatch.translucent);for(let m of S)this.drawSubBatch(m.translucent);e.depthFunc(e.LESS);for(let{batch:m,fade:d}of R)e.uniform1f(this.uFade,d),this.drawSubBatch(m.opaque),this.drawSubBatch(m.translucent);return e.depthMask(!0),e.bindVertexArray(null),k}onPointerDown=(t)=>{if(this.canvas.setPointerCapture(t.pointerId),this.pointers.set(t.pointerId,{x:t.clientX,y:t.clientY,button:t.button,shift:t.shiftKey}),this.pointers.size===2){let[e,r]=Array.from(this.pointers.values());this.pinchDist=Math.hypot(r.x-e.x,r.y-e.y)||1}};onPointerMove=(t)=>{let e=this.pointers.get(t.pointerId);if(!e)return;let r=t.clientX-e.x,i=t.clientY-e.y;if(e.x=t.clientX,e.y=t.clientY,this.pointers.size===2){let[n,o]=Array.from(this.pointers.values()),s=Math.hypot(o.x-n.x,o.y-n.y)||1;if(this.pinchDist>0)this.dist=Math.max(Math.min(this.radius*0.015,0.5),Math.min(this.radius*20,this.dist*(this.pinchDist/s)));this.pinchDist=s,this.cbs.onUserMove?.(),this.scheduleDraw();return}if(e.button===2||e.button===1||e.shift){let n=this.dist*0.0014,o=Math.cos(this.yaw),s=Math.sin(this.yaw);this.target[0]-=r*o*n,this.target[1]-=r*s*n,this.target[2]+=i*n}else this.yaw+=r*0.008,this.pitch=Math.max(-Math.PI*0.49,Math.min(Math.PI*0.49,this.pitch+i*0.008));this.cbs.onUserMove?.(),this.scheduleDraw()};onPointerUp=(t)=>{if(this.pointers.delete(t.pointerId),this.pointers.size<2)this.pinchDist=0};onWheel=(t)=>{t.preventDefault();let e=t.deltaY<0?0.8620689655172414:1.16;this.dist=Math.max(Math.min(this.radius*0.015,0.5),Math.min(this.radius*20,this.dist*e)),this.cbs.onUserMove?.(),this.scheduleDraw()};onDblClick=()=>{this.fit()};onContextMenu=(t)=>{t.preventDefault()};destroy(){if(this.rafId)cancelAnimationFrame(this.rafId);if(this.resizeObs.disconnect(),this.canvas.removeEventListener("pointerdown",this.onPointerDown),this.canvas.removeEventListener("pointermove",this.onPointerMove),this.canvas.removeEventListener("pointerup",this.onPointerUp),this.canvas.removeEventListener("pointercancel",this.onPointerUp),this.canvas.removeEventListener("wheel",this.onWheel),this.canvas.removeEventListener("dblclick",this.onDblClick),this.canvas.removeEventListener("contextmenu",this.onContextMenu),this.deleteBatch(this.boardBatch),this.clearParts(),this.gl){if(this.bgVao)this.gl.deleteVertexArray(this.bgVao);if(this.bgProg)this.gl.deleteProgram(this.bgProg);if(this.prog)this.gl.deleteProgram(this.prog)}this.worker?.terminate(),this.canvas.remove()}}export{ft as Solid3DViewer};
