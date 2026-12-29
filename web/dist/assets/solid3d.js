function N(e){let t=0xcbf29ce484222325n,r=0x100000001b3n,n=0xffffffffffffffffn;for(let o=0;o<e.length;o++)t=(t^BigInt(e[o]))*r&n;return t.toString(16).padStart(16,"0")}var X=[[48,0,5791108,"b.fab"],[46,1,2550271,"b.crtyd","b.courtyard"],[34,2,49858,"b.paste"],[36,3,15250087,"b.silks","b.silkscreen"],[38,4,196590,"b.mask"],[31,5,5078980,"b.cu"],[6,6,8361568,"in6.cu"],[5,7,14181631,"in5.cu"],[4,8,5887065,"in4.cu"],[3,9,49858,"in3.cu"],[2,10,12714178,"in2.cu"],[1,11,12763648,"in1.cu"],[0,12,13120564,"f.cu"],[-1,13,14198848,"*.cu"],[39,14,14181631,"f.mask"],[35,15,11837594,"f.paste"],[37,16,15920545,"f.silks","f.silkscreen"],[47,17,16721634,"f.crtyd","f.courtyard"],[49,18,11513775,"f.fab"],[40,19,12763842,"dwgs.user","user.drawings"],[41,20,4882372,"cmts.user","user.comments"],[45,21,16721634,"margin"],[44,22,13685453,"edge.cuts"],[1001,23,14737632,"via"],[1000,24,1118481,"hole"],[42,25,5096554,"eco1.user","user.eco1"],[43,26,12890189,"eco2.user","user.eco2"],[32,27,5791108,"b.adhes","b.adhesive"],[33,28,11513775,"f.adhes","f.adhesive"]],I=new Map;for(let[e,t,r,...n]of X){if(e>=0)I.set(e,[t,r]);for(let o of n)I.set(o,[t,r])}function _(e){switch(e){case"top":return{yaw:0,pitch:Math.PI*0.499};case"bottom":return{yaw:0,pitch:-Math.PI*0.499};case"front":return{yaw:0,pitch:0};case"right":return{yaw:Math.PI*0.5,pitch:0};case"back":return{yaw:Math.PI,pitch:0};case"left":return{yaw:-Math.PI*0.5,pitch:0};case"iso":case"fit":default:return{yaw:0.6,pitch:0.7}}}function E(e,t){if(e.length<2)return[0,0,0];let r=0;while(r<e.length-2&&e[r+1]<=t)r++;return[r,r+1,Math.min(1,Math.max(0,(t-e[r])/(e[r+1]-e[r])))]}var Y=(e,t,r)=>{let[n,o,i]=E(e,r);return t[n]+(t[o]-t[n])*i};function C(e,t,r){let n=e.bodies?.[t],[o,i,s]=E(e.at,r);if(n)return[n.back?-n.high:n.high,...n.t[o].map((l,h)=>l+(n.t[i][h]-l)*s-e.ambient_c)];let a=e.parts[t];return[1,...Array(6).fill(a?Y(e.at,a,r)-e.ambient_c:-1)]}function G(e){let t=Uint8Array.from(atob(e),(o)=>o.charCodeAt(0)),r=new DataView(t.buffer),n=new Uint16Array(t.length/2);for(let o=0;o<n.length;o++)n[o]=r.getUint16(o*2,!0);return n}function U(e){let t=[1/0,1/0,1/0],r=[-1/0,-1/0,-1/0];for(let s=0;s+2<e.length;s+=3)for(let a=0;a<3;a++){let l=e[s+a];if(l<t[a])t[a]=l;if(l>r[a])r[a]=l}if(!(r[0]>t[0]))return U(new Float32Array([0,0,0,1,1,1]));let n=Math.max(0.05,(Math.max(r[0]-t[0],r[1]-t[1])+4)/256),o=Math.ceil((r[0]-t[0]+4)/n),i=Math.ceil((r[1]-t[1]+4)/n);return{nx:o,ny:i,x0:t[0]-2,y0:t[1]-2,cell:n,mid:(t[2]+r[2])/2,half:(r[2]-t[2])/2,high:[new Float32Array(o*i),new Float32Array(o*i)]}}function V(e,t){let{nx:r,ny:n,x0:o,y0:i,cell:s}=e,a=[0,0,0],l=[0,0,0],h=[0,0,0];for(let m=0;m+8<t.length;m+=9){for(let c=0;c<3;c++)a[c]=(t[m+c*3]-o)/s-0.5,l[c]=(t[m+c*3+1]-i)/s-0.5,h[c]=t[m+c*3+2]-e.mid;let g=(a[1]-a[0])*(l[2]-l[0])-(a[2]-a[0])*(l[1]-l[0]);for(let c of[0,1]){let b=h.map((u)=>(c?-u:u)-e.half),x=e.high[c];if(Math.max(...b)<=0)continue;let v=(u,d,w)=>{if(u>=0&&d>=0&&u<r&&d<n&&w>x[d*r+u])x[d*r+u]=w};for(let u=0;u<3;u++)v(Math.round(a[u]),Math.round(l[u]),b[u]);if(Math.abs(g)<0.000001)continue;for(let u=Math.max(0,Math.ceil(Math.min(...l)));u<=Math.min(n-1,Math.max(...l));u++)for(let d=Math.max(0,Math.ceil(Math.min(...a)));d<=Math.min(r-1,Math.max(...a));d++){let w=((a[1]-d)*(l[2]-u)-(a[2]-d)*(l[1]-u))/g,f=((a[2]-d)*(l[0]-u)-(a[0]-d)*(l[2]-u))/g,A=1-w-f;if(w>=-0.0001&&f>=-0.0001&&A>=-0.0001)v(d,u,w*b[0]+f*b[1]+A*b[2])}}}}var j=[0.8,2,4.5,9],F=[-0.42,0.34,0.84],J=9;function W(e,t){let{nx:r,ny:n,cell:o}=e,i=e.high[t],s=new Float32Array(r*n).fill(1);if(!i.some((h)=>h>0))return s;let a=(h,m)=>i[Math.min(n-1,Math.max(0,Math.round(m)))*r+Math.min(r-1,Math.max(0,Math.round(h)))],l=Array.from({length:8},(h,m)=>[Math.cos(m*Math.PI/4),Math.sin(m*Math.PI/4)]);for(let h=0;h<n;h++)for(let m=0;m<r;m++){let g=i[h*r+m]+o*0.5,c=0;for(let[x,v]of l){let u=0;for(let d of j){let w=a(m+x*d/o,h+v*d/o)-g;if(w>0)u=Math.max(u,w*w/(w*w+d*d))}c+=u/8}let b=0;for(let x=0,v=0.4;x<J;x++,v*=1.6)b=Math.max(b,Math.min(1,(a(m+F[0]*v/o,h+F[1]*v/o)-g-F[2]*v)/(0.2+0.25*v)));s[h*r+m]=(1-0.85*c)*(1-0.6*b)}return s}function z(e){let t=new Float32Array(e.nx*e.ny*4),r=[W(e,0),W(e,1)];for(let n=0;n<e.nx*e.ny;n++)for(let o of[0,1])t[n*4+o*2]=e.high[o][n],t[n*4+o*2+1]=r[o][n];return t}var Q=`#version 300 es
precision highp float;
out vec2 vUv;
void main() {
  float x = (gl_VertexID & 1) == 0 ? -1.0 : 1.0;
  float y = (gl_VertexID & 2) == 0 ? -1.0 : 1.0;
  vUv = vec2(x * 0.5 + 0.5, 1.0 - (y * 0.5 + 0.5));
  gl_Position = vec4(x, y, 0.0, 1.0);
}
`,Z=`#version 300 es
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
`,ee=`#version 300 es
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
`,te=`#version 300 es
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

// a moulded surface's fine texture: noise on a grid of the model's own, the same bits in solid.wgsl and raster.rs
vec3 bump(ivec3 c) {
  uint h = uint(c.x) * 73856093u ^ uint(c.y) * 19349663u ^ uint(c.z) * 83492791u;
  h = (h ^ (h >> 13)) * 1274126177u;
  h = h ^ (h >> 16);
  return vec3(float(h & 1023u), float((h >> 10) & 1023u), float((h >> 20) & 1023u)) / 1023.0 - 0.5;
}
vec3 grained(vec3 p) {
  vec3 q = p / 0.07;
  ivec3 a = ivec3(floor(q));
  vec3 f = q - floor(q);
  f = f * f * (3.0 - 2.0 * f);
  vec3 lo = mix(mix(bump(a), bump(a + ivec3(1, 0, 0)), f.x), mix(bump(a + ivec3(0, 1, 0)), bump(a + ivec3(1, 1, 0)), f.x), f.y);
  vec3 hi = mix(mix(bump(a + ivec3(0, 0, 1)), bump(a + ivec3(1, 0, 1)), f.x), mix(bump(a + ivec3(0, 1, 1)), bump(a + ivec3(1, 1, 1)), f.x), f.y);
  return mix(lo, hi, f.z);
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
  float through = 0.0;
  bool told = vLook != 0u;
  if (told) {
    rough = float(vLook >> 11) / 31.0;
    metal = float((vLook >> 8) & 7u) / 7.0;
    coat = float((vLook >> 5) & 7u) / 7.0;
    through = float(vLook & 7u) / 7.0;
  }

  vec3 V = normalize(uEye - vPos);
  vec3 N = normalize(vNrm);
  if (dot(N, V) < 0.0) N = -N;
  float texture3 = float((vLook >> 3) & 3u) / 3.0 * (1.0 - smoothstep(0.015, 0.05, dot(vPos - uEye, uFwd) * uPixel));
  if (texture3 > 0.0 && uShadeMode == 0) N = normalize(N + grained(vPos) * texture3 * 0.24);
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
    // the board's side that is seen has the room over it and the board under it: a surface turned down gets and mirrors less
    float side = clamp(V.z * 4.0, -1.0, 1.0);
    vec3 R = reflect(-V, N);
    float room = told ? mix(0.30, 1.0, smoothstep(-0.45, 0.25, R.z * side)) : 1.0;
    float around = told ? 0.34 + 0.16 * N.z * side : mix(0.30, 0.72, step(0.70, rough));
    rgb = base * (1.0 - metal) * (around + 0.12 * max(dot(N, uUp), 0.0) + 0.06 * max(dot(N, -uUp), 0.0));
    rgb += lit(N, V, keyDir, base, f0, rough, metal) * 1.55;
    rgb += lit(N, V, fillDir, base, f0, rough, metal) * 0.85;
    rgb += lit(N, V, rimDir, base, f0, rough, metal) * 0.38;

    rgb += studio(R, rough, metal) * fresnel(f0, nv) * (1.0 - rough * 0.35) * room;
    if (coat > 0.0) {
      rgb += studio(R, 0.12, 0.0) * fresnel(vec3(0.048), nv) * coat * 0.95 * room;
    }
    // what a metal mirrors of the room at large, beside the lamps
    if (told) rgb += base * metal * (0.20 + 0.10 * N.z * side) * room;
    // a lens or a glass glows with what goes through it: at its edges, and against the lamp
    rgb += base * through * (0.32 + 0.50 * (1.0 - nv) * (1.0 - nv) + 0.30 * max(-dot(N, keyDir), 0.0));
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
`;function S(e){let t=e/255;return t<=0.04045?t/12.92:Math.pow((t+0.055)/1.055,2.4)}var re=[S(77),S(83),S(94)],ne=[S(53),S(58),S(67)],ie=[S(245),S(246),S(248)],oe=[S(225),S(228),S(233)];function H(e,t,r){let n=e.createShader(t);if(!n)throw Error("createShader failed");if(e.shaderSource(n,r),e.compileShader(n),!e.getShaderParameter(n,e.COMPILE_STATUS)){let o=e.getShaderInfoLog(n)||"shader compile error";throw e.deleteShader(n),Error(o)}return n}function O(e,t,r){let n=H(e,e.VERTEX_SHADER,t),o=H(e,e.FRAGMENT_SHADER,r),i=e.createProgram();if(!i)throw Error("createProgram failed");if(e.attachShader(i,n),e.attachShader(i,o),e.linkProgram(i),e.deleteShader(n),e.deleteShader(o),!e.getProgramParameter(i,e.LINK_STATUS)){let s=e.getProgramInfoLog(i)||"program link error";throw e.deleteProgram(i),Error(s)}return i}function ae(e,t){let r=new Float32Array(16);for(let n=0;n<4;n++)for(let o=0;o<4;o++)r[n*4+o]=e[0+o]*t[n*4+0]+e[4+o]*t[n*4+1]+e[8+o]*t[n*4+2]+e[12+o]*t[n*4+3];return r}function se(e,t,r,n){let o=1/Math.tan(e*0.5),i=1/(r-n),s=new Float32Array(16);return s[0]=o/t,s[5]=o,s[10]=(n+r)*i,s[11]=-1,s[14]=2*n*r*i,s}function q(e){let t=Math.hypot(e[0],e[1],e[2])||1;return[e[0]/t,e[1]/t,e[2]/t]}function K(e,t){return[e[1]*t[2]-e[2]*t[1],e[2]*t[0]-e[0]*t[2],e[0]*t[1]-e[1]*t[0]]}function D(e,t){return e[0]*t[0]+e[1]*t[1]+e[2]*t[2]}class le{canvas;gl=null;bgProg=null;bgVao=null;uBgTop=null;uBgBot=null;prog=null;uMvp=null;uEye=null;uRight=null;uUp=null;uFwd=null;uFade=null;uWireMode=null;uShadeMode=null;uPixel=null;worker=null;film=null;heatTex=null;relief=null;boardBatch=null;partBatches=[];activeKey="";lastMeshId="";nextJobId=1;partsTotal=0;partsDone=0;center=[0,0,0];target=[0,0,0];moved="";radius=50;dist=120;yaw=0.6;pitch=0.7;lightTheme=!1;wireMode="off";shadeMode="studio";dirty=!1;rafId=0;pointers=new Map;pinchDist=0;resizeObs;cbs;constructor(e,t={}){this.cbs=t,this.canvas=document.createElement("canvas"),this.canvas.className="bp-viewer-canvas",this.canvas.style.width="100%",this.canvas.style.height="100%",this.canvas.style.display="block",this.canvas.style.touchAction="none",e.appendChild(this.canvas);let r=this.canvas.getContext("webgl2",{antialias:!0,alpha:!1,preserveDrawingBuffer:!0});if(r)this.gl=r,this.bgProg=O(r,Q,Z),this.bgVao=r.createVertexArray(),this.uBgTop=r.getUniformLocation(this.bgProg,"uBgTop"),this.uBgBot=r.getUniformLocation(this.bgProg,"uBgBot"),this.prog=O(r,ee,te),this.uMvp=r.getUniformLocation(this.prog,"uMvp"),this.uEye=r.getUniformLocation(this.prog,"uEye"),this.uRight=r.getUniformLocation(this.prog,"uRight"),this.uUp=r.getUniformLocation(this.prog,"uUp"),this.uFwd=r.getUniformLocation(this.prog,"uFwd"),this.uFade=r.getUniformLocation(this.prog,"uFade"),this.uWireMode=r.getUniformLocation(this.prog,"uWireMode"),this.uShadeMode=r.getUniformLocation(this.prog,"uShadeMode"),this.uPixel=r.getUniformLocation(this.prog,"uPixel"),r.enable(r.DEPTH_TEST),r.blendFunc(r.SRC_ALPHA,r.ONE_MINUS_SRC_ALPHA);else this.cbs.onStatus?.("WebGL2 is unavailable in this browser");try{this.worker=new Worker("/assets/mesh-worker.js",{type:"module"}),this.worker.onmessage=(n)=>this.onWorkerMessage(n.data)}catch{this.cbs.onStatus?.("3D worker unavailable")}this.resizeObs=new ResizeObserver(()=>this.scheduleDraw()),this.resizeObs.observe(this.canvas),this.canvas.addEventListener("pointerdown",this.onPointerDown),this.canvas.addEventListener("pointermove",this.onPointerMove),this.canvas.addEventListener("pointerup",this.onPointerUp),this.canvas.addEventListener("pointercancel",this.onPointerUp),this.canvas.addEventListener("wheel",this.onWheel,{passive:!1}),this.canvas.addEventListener("dblclick",this.onDblClick),this.canvas.addEventListener("contextmenu",this.onContextMenu)}texture(e,t,r){let n=e.createTexture();e.activeTexture(e.TEXTURE0+t),e.bindTexture(e.TEXTURE_2D,n);for(let o of[e.TEXTURE_MIN_FILTER,e.TEXTURE_MAG_FILTER])e.texParameteri(e.TEXTURE_2D,o,r);for(let o of[e.TEXTURE_WRAP_S,e.TEXTURE_WRAP_T])e.texParameteri(e.TEXTURE_2D,o,e.CLAMP_TO_EDGE);return n}putRelief(e,t){let r=(m)=>e.getUniformLocation(t,m),n=this.relief;if(e.uniform1i(r("uReliefOn"),n?.any?1:0),e.uniform1i(r("uRelief"),3),e.uniform3f(r("uHeatMix"),0,1,n?.of.mid??this.center[2]),!n)return;let{nx:o,ny:i,x0:s,y0:a,cell:l,half:h}=n.of;if(e.uniform4f(r("uReliefAt"),s,a,l,h),!n.any||!n.stale)return;n.stale=!1,n.tex??=this.texture(e,3,e.LINEAR),e.activeTexture(e.TEXTURE3),e.texImage2D(e.TEXTURE_2D,0,e.RGBA16F,o,i,0,e.RGBA,e.FLOAT,z(n.of))}sway(e){if(!this.pointers.size)this.yaw+=e,this.scheduleDraw()}setHeat(e){let t=this.gl;if(!t)return;if(!e){this.film=null,this.scheduleDraw();return}let r=(o,i)=>this.texture(t,o,i);this.heatTex??={faces:r(0,t.LINEAR),shades:r(1,t.LINEAR),parts:r(2,t.NEAREST)};let n=new Uint8Array(e.colors.flatMap((o)=>[1,3,5].map((i)=>parseInt(o.slice(i,i+2),16)).concat(255)));t.activeTexture(t.TEXTURE1),t.texImage2D(t.TEXTURE_2D,0,t.RGBA8,e.colors.length,1,0,t.RGBA,t.UNSIGNED_BYTE,n),this.film={of:e,cells:G(e.faces),at:0,instant:-1},this.scheduleDraw()}setHeatTime(e){if(this.film)this.film.at=e,this.scheduleDraw()}putHeat(e,t){let r=(d)=>e.getUniformLocation(t,d),n=this.film,o=this.heatTex;if(e.uniform1i(r("uHeatOn"),n&&o?1:0),e.uniform1i(r("uHeat"),0),e.uniform1i(r("uShades"),1),e.uniform1i(r("uPartHeat"),2),this.uPart=r("uPart"),!n||!o)return;let{nx:i,ny:s,pitch:a,x0:l,y0:h,scale:m,at:g}=n.of,[c,b,x]=E(g,n.at),v=i*s;if(n.instant!==c){n.instant=c;let d=new Float32Array(v*4);for(let w=0;w<v;w++)[c*2,c*2+1,b*2,b*2+1].forEach((f,A)=>{d[w*4+A]=n.cells[f*v+w]*m});e.activeTexture(e.TEXTURE0),e.texImage2D(e.TEXTURE_2D,0,e.RGBA16F,i,s,0,e.RGBA,e.FLOAT,d)}let u=this.partBatches.flatMap((d)=>(d.refs??[]).map((w)=>C(n.of,w,n.at)));e.activeTexture(e.TEXTURE2),e.texImage2D(e.TEXTURE_2D,0,e.R32F,7,Math.max(1,u.length),0,e.RED,e.FLOAT,new Float32Array(u.length?u.flat():Array(7).fill(-1))),e.uniform4f(r("uHeatAt"),l,h,i*a,s*a),e.uniform3f(r("uHeatMix"),x,n.of.high-n.of.ambient_c,this.relief?.of.mid??this.center[2])}uPart=null;keptToken(){return this.activeKey&&this.lastMeshId?`${this.activeKey}	${this.lastMeshId}`:""}setTheme(e){if(this.lightTheme!==e)this.lightTheme=e,this.scheduleDraw()}getWireframe(){return this.wireMode}setWireframe(e){if(this.wireMode!==e)this.wireMode=e,this.scheduleDraw()}cycleWireframe(){let e=this.wireMode==="off"?"overlay":this.wireMode==="overlay"?"only":"off";return this.setWireframe(e),e}getShading(){return this.shadeMode}setShading(e){if(this.shadeMode!==e)this.shadeMode=e,this.scheduleDraw()}cycleShading(){let e=this.shadeMode==="studio"?"clay":this.shadeMode==="clay"?"normals":"studio";return this.setShading(e),e}loadRawMesh(e,t,r,n,o,i){if(!this.gl)return;this.activeKey=e,this.clearParts(),this.deleteBatch(this.boardBatch);let s=Math.floor(t.length/9),a=new Uint32Array(s);for(let l=0;l<s;l++){let h=l*12,m=Math.max(0,Math.min(255,Math.round((n[h]??0.7)*255))),g=Math.max(0,Math.min(255,Math.round((n[h+1]??0.7)*255))),c=Math.max(0,Math.min(255,Math.round((n[h+2]??0.7)*255))),b=n[h+3]??1,x=Math.max(0,Math.min(255,Math.round((1-b)*255)));a[l]=(x<<24|m<<16|g<<8|c)>>>0}this.boardBatch=this.uploadBatch(t,r,a,0),this.center=[o[0],o[1],o[2]],this.target=[o[0],o[1],o[2]],this.radius=Math.max(i,0.001),this.fit(),this.cbs.onStatus?.(""),this.scheduleDraw()}handleFrame(e){let t=typeof e.key==="string"?e.key:"";if(!t)return;if(e.mesh instanceof Uint8Array&&typeof e.n==="number"&&!e.part){this.activeKey=t;let r=e.same instanceof Uint8Array?new Uint8Array(e.same):void 0;this.lastMeshId=r&&typeof e.id==="string"?e.id:N(e.mesh),this.clearParts(),this.cbs.onStatus?.("Building 3D model…");let n=new Uint8Array(e.mesh),o=e.faces instanceof Uint8Array?new Uint8Array(e.faces):void 0,i=[n.buffer];if(o)i.push(o.buffer);if(r)i.push(r.buffer);this.worker?.postMessage({id:this.nextJobId++,kind:"solid",key:t,n:e.n,mesh:n,faces:o,same:r},i);return}if(e.parts&&typeof e.parts==="object"&&!Array.isArray(e.parts)&&!(e.parts instanceof Uint8Array)){if(this.activeKey&&t!==this.activeKey)return;if(this.activeKey=t,this.clearParts(),this.partsTotal=typeof e.parts.of==="number"?e.parts.of:0,this.partsDone=0,this.partsTotal>0)this.cbs.onStatus?.(`Loading parts 0/${this.partsTotal}…`);this.scheduleDraw();return}if(typeof e.part==="string"&&e.mesh instanceof Uint8Array&&e.at instanceof Uint8Array&&typeof e.n==="number"){if(this.activeKey&&t!==this.activeKey)return;let r=new Uint8Array(e.mesh),n=new Uint8Array(e.at),o=e.faces instanceof Uint8Array?new Uint8Array(e.faces):void 0,i=[r.buffer,n.buffer];if(o)i.push(o.buffer);this.worker?.postMessage({id:this.nextJobId++,kind:"part",key:t,partId:e.part,n:e.n,mesh:r,at:n,faces:o,looks:e.looks instanceof Uint8Array?new Uint8Array(e.looks):void 0,refs:Array.isArray(e.refs)?e.refs:[],done:typeof e.done==="number"?e.done:0},i)}}onWorkerMessage(e){if(e.error){this.cbs.onStatus?.(e.error);return}if(e.key!==this.activeKey||!this.gl)return;if(e.kind==="solid"){if(this.deleteBatch(this.boardBatch),this.boardBatch=this.uploadBatch(e.positions,e.normals,e.colors,0),this.center=[e.center[0],e.center[1],e.center[2]],this.relief={of:U(e.positions),tex:this.relief?.tex??null,stale:!0,any:!1},this.radius=e.radius,!this.moved||this.moved!==e.key)this.fit();this.cbs.onStatus?.(""),this.scheduleDraw()}else if(e.kind==="part"){let t=this.uploadBatch(e.positions,e.normals,e.colors,performance.now(),e.looks);if(t)this.partBatches.push({...t,refs:e.refs});let r=this.relief;if(t&&r&&this.boardBatch)V(r.of,e.positions),r.any=r.stale=!0;if(this.partsDone=e.done||this.partsDone+1,this.partsTotal>0&&this.partsDone<this.partsTotal)this.cbs.onStatus?.(`Loading parts ${this.partsDone}/${this.partsTotal}…`,!0);else this.cbs.onStatus?.("",!0);this.scheduleDraw()}}createSubBatch(e,t,r,n,o){let i=this.gl;if(!i||n===0)return null;let s=i.createVertexArray(),a=i.createBuffer(),l=i.createBuffer(),h=i.createBuffer();if(!s||!a||!l||!h)return null;i.bindVertexArray(s),i.bindBuffer(i.ARRAY_BUFFER,a),i.bufferData(i.ARRAY_BUFFER,e,i.STATIC_DRAW),i.enableVertexAttribArray(0),i.vertexAttribPointer(0,3,i.FLOAT,!1,0,0),i.bindBuffer(i.ARRAY_BUFFER,l),i.bufferData(i.ARRAY_BUFFER,t,i.STATIC_DRAW),i.enableVertexAttribArray(1),i.vertexAttribPointer(1,3,i.FLOAT,!1,0,0),i.bindBuffer(i.ARRAY_BUFFER,h),i.bufferData(i.ARRAY_BUFFER,r,i.STATIC_DRAW),i.enableVertexAttribArray(2),i.vertexAttribPointer(2,4,i.UNSIGNED_BYTE,!0,0,0);let m=o?i.createBuffer():null;if(o&&m)i.bindBuffer(i.ARRAY_BUFFER,m),i.bufferData(i.ARRAY_BUFFER,o,i.STATIC_DRAW),i.enableVertexAttribArray(3),i.vertexAttribIPointer(3,1,i.UNSIGNED_SHORT,0,0);else i.vertexAttribI4ui(3,0,0,0,0);return i.bindVertexArray(null),{vao:s,posBuf:a,nrmBuf:l,colBuf:h,lookBuf:m,vertCount:n}}uploadBatch(e,t,r,n,o){if(!this.gl)return null;let i=r.length,s=(f)=>o?Uint16Array.from(Array.from(o).filter((A,L)=>f===null||r[L]>>>24>0===f).flatMap((A)=>[A,A,A])):null,a=0,l=0;for(let f=0;f<i;f++)if(r[f]>>>24===0)a++;else l++;if(l===0||a===0){let f=new Uint8Array(i*12);for(let L=0;L<i;L++){let T=r[L],k=255-(T>>>24&255),P=T>>>16&255,p=T>>>8&255,B=T&255,M=L*12;f[M]=P,f[M+1]=p,f[M+2]=B,f[M+3]=k,f[M+4]=P,f[M+5]=p,f[M+6]=B,f[M+7]=k,f[M+8]=P,f[M+9]=p,f[M+10]=B,f[M+11]=k}let A=this.createSubBatch(e,t,f,i*3,s(null));if(!A)return null;return l===0?{opaque:A,translucent:null,fadeStartMs:n}:{opaque:null,translucent:A,fadeStartMs:n}}let h=new Float32Array(a*9),m=new Float32Array(a*9),g=new Uint8Array(a*12),c=new Float32Array(l*9),b=new Float32Array(l*9),x=new Uint8Array(l*12),v=0,u=0;for(let f=0;f<i;f++){let A=r[f],L=A>>>24&255,T=255-L,k=A>>>16&255,P=A>>>8&255,p=A&255,B=f*9;if(L===0){let M=v*9;for(let R=0;R<9;R++)h[M+R]=e[B+R],m[M+R]=t[B+R];let y=v*12;g[y]=k,g[y+1]=P,g[y+2]=p,g[y+3]=255,g[y+4]=k,g[y+5]=P,g[y+6]=p,g[y+7]=255,g[y+8]=k,g[y+9]=P,g[y+10]=p,g[y+11]=255,v++}else{let M=u*9;for(let R=0;R<9;R++)c[M+R]=e[B+R],b[M+R]=t[B+R];let y=u*12;x[y]=k,x[y+1]=P,x[y+2]=p,x[y+3]=T,x[y+4]=k,x[y+5]=P,x[y+6]=p,x[y+7]=T,x[y+8]=k,x[y+9]=P,x[y+10]=p,x[y+11]=T,u++}}let d=this.createSubBatch(h,m,g,a*3,s(!1)),w=this.createSubBatch(c,b,x,l*3,s(!0));if(!d&&!w)return null;return{opaque:d,translucent:w,fadeStartMs:n}}deleteSubBatch(e){let t=this.gl;if(!t||!e)return;t.deleteVertexArray(e.vao),t.deleteBuffer(e.posBuf),t.deleteBuffer(e.nrmBuf),t.deleteBuffer(e.colBuf),t.deleteBuffer(e.lookBuf)}deleteBatch(e){if(!e)return;this.deleteSubBatch(e.opaque),this.deleteSubBatch(e.translucent)}clearParts(){for(let e of this.partBatches)this.deleteBatch(e);if(this.partBatches=[],this.relief?.any){for(let e of this.relief.of.high)e.fill(0);this.relief.any=!1}}fit(){this.setView("fit")}setView(e){this.moved="";let t=35*Math.PI/180,r=this.canvas.getBoundingClientRect(),n=r.width>1&&r.height>1?r.width/r.height:1,o=n<1?Math.atan(Math.tan(t*0.5)*n):t*0.5;this.dist=this.radius/Math.sin(o)*1.18,this.target=[this.center[0],this.center[1],this.center[2]];let{yaw:i,pitch:s}=_(e);this.yaw=i,this.pitch=s,this.scheduleDraw()}lookAt(e){if(this.target=[e.at[0],e.at[1],this.center[2]],this.dist=Math.min(this.radius*4,Math.max(e.half,1)*9),e.back?this.pitch>-0.3:this.pitch<0.3)this.pitch=e.back?-0.8:0.8;this.moved=this.activeKey,this.cbs.onUserMove?.(),this.scheduleDraw()}snapPng(){return this.draw(performance.now()),new Promise((e)=>{this.canvas.toBlob((t)=>e(t),"image/png")})}scheduleDraw(){if(this.dirty)return;this.dirty=!0,this.rafId=requestAnimationFrame((e)=>{if(this.dirty=!1,this.rafId=0,this.draw(e))this.scheduleDraw()})}drawSubBatch(e){if(!e||!this.gl)return;if(this.film){let t=0,n=this.partBatches.find((o)=>o.opaque===e||o.translucent===e||(t+=o.refs?.length??0,!1))?.refs?.length??0;this.gl.uniform2i(this.uPart,t,n?e.vertCount/n:0)}this.gl.bindVertexArray(e.vao),this.gl.drawArrays(this.gl.TRIANGLES,0,e.vertCount)}draw(e){let t=this.gl;if(!t||!this.prog)return!1;let r=this.canvas.getBoundingClientRect(),n=Math.max(1,Math.round(r.width)),o=Math.max(1,Math.round(r.height)),i=Math.min(window.devicePixelRatio||1,2),s=Math.round(n*i),a=Math.round(o*i);if(this.canvas.width!==s||this.canvas.height!==a)this.canvas.width=s,this.canvas.height=a;if(t.viewport(0,0,s,a),!this.boardBatch&&this.partBatches.length===0)return!1;if(t.depthMask(!0),t.clear(t.DEPTH_BUFFER_BIT),this.bgProg&&this.bgVao){t.disable(t.DEPTH_TEST),t.disable(t.BLEND),t.depthMask(!1),t.useProgram(this.bgProg);let p=this.lightTheme?ie:re,B=this.lightTheme?oe:ne;t.uniform3f(this.uBgTop,p[0],p[1],p[2]),t.uniform3f(this.uBgBot,B[0],B[1],B[2]),t.bindVertexArray(this.bgVao),t.drawArrays(t.TRIANGLE_STRIP,0,4),t.bindVertexArray(null)}let l=Math.cos(this.pitch),h=Math.sin(this.pitch),m=Math.cos(this.yaw),g=Math.sin(this.yaw),c=[this.target[0]+this.dist*l*g,this.target[1]-this.dist*l*m,this.target[2]+this.dist*h],b=q([this.target[0]-c[0],this.target[1]-c[1],this.target[2]-c[2]]),x=Math.abs(b[2])>0.99?[0,1,0]:[0,0,1],v=q(K(b,x)),u=K(v,b),d=new Float32Array([v[0],u[0],-b[0],0,v[1],u[1],-b[1],0,v[2],u[2],-b[2],0,-D(v,c),-D(u,c),D(b,c),1]),w=Math.max(0.01,this.dist*0.01),f=Math.max(this.dist*12,this.radius*24),A=se(35*Math.PI/180,s/a,w,f),L=ae(A,d);t.useProgram(this.prog),t.uniformMatrix4fv(this.uMvp,!1,L),t.uniform3f(this.uEye,c[0],c[1],c[2]),t.uniform3f(this.uRight,v[0],v[1],v[2]),t.uniform3f(this.uUp,u[0],u[1],u[2]),t.uniform3f(this.uFwd,b[0],b[1],b[2]),t.uniform1i(this.uWireMode,this.wireMode==="only"?2:this.wireMode==="overlay"?1:0),t.uniform1f(this.uPixel,2*Math.tan(17.5*Math.PI/180)/a),t.uniform1i(this.uShadeMode,this.shadeMode==="normals"?2:this.shadeMode==="clay"?1:0),this.putRelief(t,this.prog),this.putHeat(t,this.prog);let T=!1,k=[],P=[];for(let p of this.partBatches){let B=e-p.fadeStartMs,M=p.fadeStartMs===0?1:Math.min(1,Math.max(0,B/300));if(M<1){if(T=!0,M>0)P.push({batch:p,fade:M})}else k.push(p)}if(t.enable(t.DEPTH_TEST),t.depthMask(!0),t.disable(t.BLEND),t.uniform1f(this.uFade,1),this.boardBatch)this.drawSubBatch(this.boardBatch.opaque);for(let p of k)this.drawSubBatch(p.opaque);if(t.colorMask(!1,!1,!1,!1),t.depthMask(!0),t.depthFunc(t.LESS),t.disable(t.BLEND),t.uniform1f(this.uFade,1),this.boardBatch)this.drawSubBatch(this.boardBatch.translucent);for(let p of k)this.drawSubBatch(p.translucent);if(t.colorMask(!0,!0,!0,!0),t.depthMask(!1),t.depthFunc(t.LEQUAL),t.enable(t.BLEND),this.boardBatch)this.drawSubBatch(this.boardBatch.translucent);for(let p of k)this.drawSubBatch(p.translucent);t.depthFunc(t.LESS);for(let{batch:p,fade:B}of P)t.uniform1f(this.uFade,B),this.drawSubBatch(p.opaque),this.drawSubBatch(p.translucent);return t.depthMask(!0),t.bindVertexArray(null),T}onPointerDown=(e)=>{if(this.canvas.setPointerCapture(e.pointerId),this.pointers.set(e.pointerId,{x:e.clientX,y:e.clientY,button:e.button,shift:e.shiftKey}),this.pointers.size===2){let[t,r]=Array.from(this.pointers.values());this.pinchDist=Math.hypot(r.x-t.x,r.y-t.y)||1}};onPointerMove=(e)=>{let t=this.pointers.get(e.pointerId);if(!t)return;let r=e.clientX-t.x,n=e.clientY-t.y;if(t.x=e.clientX,t.y=e.clientY,this.pointers.size===2){let[o,i]=Array.from(this.pointers.values()),s=Math.hypot(i.x-o.x,i.y-o.y)||1;if(this.pinchDist>0)this.dist=Math.max(Math.min(this.radius*0.015,0.5),Math.min(this.radius*20,this.dist*(this.pinchDist/s)));this.pinchDist=s,this.moved=this.activeKey,this.cbs.onUserMove?.(),this.scheduleDraw();return}if(t.button===2||t.button===1||t.shift){let o=this.dist*0.0014,i=Math.cos(this.yaw),s=Math.sin(this.yaw);this.target[0]-=r*i*o,this.target[1]-=r*s*o,this.target[2]+=n*o}else this.yaw+=r*0.008,this.pitch=Math.max(-Math.PI*0.49,Math.min(Math.PI*0.49,this.pitch+n*0.008));this.moved=this.activeKey,this.cbs.onUserMove?.(),this.scheduleDraw()};onPointerUp=(e)=>{if(this.pointers.delete(e.pointerId),this.pointers.size<2)this.pinchDist=0};onWheel=(e)=>{e.preventDefault();let t=e.deltaY<0?0.8620689655172414:1.16;this.dist=Math.max(Math.min(this.radius*0.015,0.5),Math.min(this.radius*20,this.dist*t)),this.moved=this.activeKey,this.cbs.onUserMove?.(),this.scheduleDraw()};onDblClick=()=>{this.fit()};onContextMenu=(e)=>{e.preventDefault()};destroy(){if(this.rafId)cancelAnimationFrame(this.rafId);if(this.resizeObs.disconnect(),this.canvas.removeEventListener("pointerdown",this.onPointerDown),this.canvas.removeEventListener("pointermove",this.onPointerMove),this.canvas.removeEventListener("pointerup",this.onPointerUp),this.canvas.removeEventListener("pointercancel",this.onPointerUp),this.canvas.removeEventListener("wheel",this.onWheel),this.canvas.removeEventListener("dblclick",this.onDblClick),this.canvas.removeEventListener("contextmenu",this.onContextMenu),this.deleteBatch(this.boardBatch),this.clearParts(),this.gl){if(this.bgVao)this.gl.deleteVertexArray(this.bgVao);if(this.bgProg)this.gl.deleteProgram(this.bgProg);if(this.prog)this.gl.deleteProgram(this.prog)}this.worker?.terminate(),this.canvas.remove()}}export{le as Solid3DViewer};
