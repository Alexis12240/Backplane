function ae(e){let t=0xcbf29ce484222325n,r=0x100000001b3n,i=0xffffffffffffffffn;for(let n=0;n<e.length;n++)t=(t^BigInt(e[n]))*r&i;return t.toString(16).padStart(16,"0")}var Ee=[[48,0,5791108,"b.fab"],[46,1,2550271,"b.crtyd","b.courtyard"],[34,2,49858,"b.paste"],[36,3,15250087,"b.silks","b.silkscreen"],[38,4,196590,"b.mask"],[31,5,5078980,"b.cu"],[6,6,8361568,"in6.cu"],[5,7,14181631,"in5.cu"],[4,8,5887065,"in4.cu"],[3,9,49858,"in3.cu"],[2,10,12714178,"in2.cu"],[1,11,12763648,"in1.cu"],[0,12,13120564,"f.cu"],[-1,13,14198848,"*.cu"],[39,14,14181631,"f.mask"],[35,15,11837594,"f.paste"],[37,16,15920545,"f.silks","f.silkscreen"],[47,17,16721634,"f.crtyd","f.courtyard"],[49,18,11513775,"f.fab"],[40,19,12763842,"dwgs.user","user.drawings"],[41,20,4882372,"cmts.user","user.comments"],[45,21,16721634,"margin"],[44,22,13685453,"edge.cuts"],[1001,23,14737632,"via"],[1000,24,1118481,"hole"],[42,25,5096554,"eco1.user","user.eco1"],[43,26,12890189,"eco2.user","user.eco2"],[32,27,5791108,"b.adhes","b.adhesive"],[33,28,11513775,"f.adhes","f.adhesive"]],ne=new Map;for(let[e,t,r,...i]of Ee){if(e>=0)ne.set(e,[t,r]);for(let n of i)ne.set(n,[t,r])}function oe(e){switch(e){case"top":return{yaw:0,pitch:Math.PI*0.499};case"bottom":return{yaw:0,pitch:-Math.PI*0.499};case"front":return{yaw:0,pitch:0};case"right":return{yaw:Math.PI*0.5,pitch:0};case"back":return{yaw:Math.PI,pitch:0};case"left":return{yaw:-Math.PI*0.5,pitch:0};case"iso":case"fit":default:return{yaw:0.6,pitch:0.7}}}function H(e,t){if(e.length<2)return[0,0,0];let r=0;while(r<e.length-2&&e[r+1]<=t)r++;return[r,r+1,Math.min(1,Math.max(0,(t-e[r])/(e[r+1]-e[r])))]}var Re=(e,t,r)=>{let[i,n,a]=H(e,r);return t[i]+(t[n]-t[i])*a};function se(e,t,r){let i=e.bodies?.[t],[n,a,o]=H(e.at,r);if(i)return[i.back?-i.high:i.high,...i.t[n].map((c,d)=>c+(i.t[a][d]-c)*o-e.ambient_c)];let s=e.parts[t];return[1,...Array(6).fill(s?Re(e.at,s,r)-e.ambient_c:-1)]}function ue(e){let t=Uint8Array.from(atob(e),(n)=>n.charCodeAt(0)),r=new DataView(t.buffer),i=new Uint16Array(t.length/2);for(let n=0;n<i.length;n++)i[n]=r.getUint16(n*2,!0);return i}var O=[{at:[-0.86,-0.02,0.62],half:[0.36,0.3],light:[12.4,11.7,10.7]},{at:[0.86,0.3,0.4],half:[0.12,0.52],light:[4.6,5.4,6.4]},{at:[-0.25,0.95,0.2],half:[0.8,0.09],light:[3.4,3.6,4]},{at:[-0.3,0.66,0.6],half:[0.42,0.24],light:[0.8,0.86,0.95]},{at:[0.1,-0.55,0.9],half:[0.34,0.16],light:[2.2,2.2,2.2]}],W={over:[0.36,0.39,0.44],side:[0.16,0.175,0.2],under:[0.1,0.1,0.105]},D=O.length,ce=(e)=>{let t=Math.hypot(e[0],e[1],e[2])||1;return[e[0]/t,e[1]/t,e[2]/t]},he=(e,t)=>[e[1]*t[2]-e[2]*t[1],e[2]*t[0]-e[0]*t[2],e[0]*t[1]-e[1]*t[0]];function Y(e){let t=O.length,r={at:new Float32Array(t*3),right:new Float32Array(t*4),up:new Float32Array(t*4),light:new Float32Array(t*3),falls:new Float32Array(t*3),open:[0,0,0]};O.forEach((i,n)=>{let a=ce([i.at[0],i.at[1],i.at[2]*e]),o=ce(he([0,0,1],a)),s=he(a,o);r.at.set(a,n*3),r.right.set([...o,i.half[0]],n*4),r.up.set([...s,i.half[1]],n*4),r.light.set(i.light,n*3);let c=24;for(let d=0;d<c;d++)for(let u=0;u<c;u++){let l=((d+0.5)/c*2-1)*i.half[0],h=((u+0.5)/c*2-1)*i.half[1],b=[0,1,2].map((m)=>a[m]+o[m]*l+s[m]*h),y=Math.hypot(...b),p=4*i.half[0]*i.half[1]/(c*c)/y**3*Te(l/i.half[0],h/i.half[1]),f=Math.max(0,e*b[2]/y);for(let m=0;m<3;m++)r.open[m]+=i.light[m]*p*f/Math.PI,r.falls[n*3+m]+=i.light[m]*p/y}});for(let i=0;i<3;i++){let n=0;for(let a=0;a<64;a++){let o=(a+0.5)/64;n+=(W.side[i]+(W.over[i]-W.side[i])*o)*2*o/64}r.open[i]+=n}return r}var Te=(e,t)=>0.45+0.75*Math.max(0,1-(e*e+t*t)/2)**2,V=`
uniform vec3 uLampAt[${D}];
uniform vec4 uLampRight[${D}];
uniform vec4 uLampUp[${D}];
uniform vec3 uLampLight[${D}];
uniform float uSide; 
float soften(vec2 q) { float r = max(0.0, 1.0 - dot(q, q) * 0.5); return 0.45 + 0.75 * r * r; }
vec3 room(vec3 d) {
float z = d.z * uSide;
vec3 side = vec3(${W.side.join(", ")});
return z > 0.0 ? mix(side, vec3(${W.over.join(", ")}), z) : mix(side, vec3(${W.under.join(", ")}), min(1.0, -z * 2.0));
}
vec4 lampAt(int i, vec3 d) {
float c = dot(d, uLampAt[i]);
if (c <= 0.05) return vec4(0.0);
vec2 q = vec2(dot(d, uLampRight[i].xyz) / uLampRight[i].w, dot(d, uLampUp[i].xyz) / uLampUp[i].w) / c;
if (max(abs(q.x), abs(q.y)) > 1.0) return vec4(0.0);
return vec4(uLampLight[i] * soften(q), 1.0 / (4.0 * uLampRight[i].w * uLampUp[i].w * c * c * c));
}
`;function X(e,t,r,i){let n=(a)=>e.getUniformLocation(t,a);e.uniform3fv(n("uLampAt"),r.at),e.uniform4fv(n("uLampRight"),r.right),e.uniform4fv(n("uLampUp"),r.up),e.uniform3fv(n("uLampLight"),r.light),e.uniform1f(n("uSide"),i)}var q=`
vec3 toned(vec3 c) {
c = max(c, vec3(0.0));
float x = min(c.r, min(c.g, c.b)), off = x < 0.08 ? x - 6.25 * x * x : 0.04;
c -= off;
float peak = max(c.r, max(c.g, c.b));
if (peak >= 0.76) {
float d = 0.24, to = 1.0 - d * d / (peak + d - 0.76);
c *= to / peak;
c = mix(c, vec3(to), 1.0 - 1.0 / (0.15 * (peak - to) + 1.0));
}
vec3 s = mix(12.92 * c, 1.055 * pow(max(c, vec3(1e-6)), vec3(1.0 / 2.4)) - 0.055, step(vec3(0.0031308), c));
return mix(s, s * s * (3.0 - 2.0 * s), 0.22);
}
vec3 untoned(vec3 s) {
s = clamp(s, 0.0, 0.98);
vec3 c = s;
for (int i = 0; i < 3; i++) c -= (mix(c, c * c * (3.0 - 2.0 * c), 0.22) - s) / (0.78 + 1.32 * c * (1.0 - c));
c = mix(c / 12.92, pow((c + 0.055) / 1.055, vec3(2.4)), step(vec3(0.04045), c));
float peak = max(c.r, max(c.g, c.b));
if (peak > 0.76) c *= (0.0576 / (1.0 - min(peak, 0.995)) + 0.52) / peak;
float x = min(c.r, min(c.g, c.b));
return c + (x < 0.04 ? sqrt(x / 6.25) - x : 0.04);
}
`;function le(e){let t=e.map((o)=>{let s=0,c=1;for(let d=0;d<40;d++){let u=(s+c)/2;if(u+(u*u*(3-2*u)-u)*0.22<o)s=u;else c=u}return s<=0.04045?s/12.92:((s+0.055)/1.055)**2.4}),r=Math.max(...t),i=r<0.76?1:(0.0576/(1-Math.min(r,0.995))+0.52)/r,n=Math.min(...t)*i,a=n<0.04?Math.sqrt(n/6.25)-n:0.04;return t.map((o)=>o*i+a)}var I={gold:[1,0.737,0.363],copper:[0.952,0.63,0.519],aluminium:[0.907,0.916,0.922],steel:[0.531,0.514,0.494],tin:[0.828,0.828,0.828]},J=(e)=>((e-1)/(e+1))**2,G=(e)=>`vec3(${e.map((t)=>t.toFixed(3)).join(", ")})`,fe=[0.9,0.76,0.62],me=`
struct Skin {
vec3 base;     
float metal, rough, coat, grain, through, f0;
float mask;    
float soft;    
};
float n31(ivec3 c) {
uint h = uint(c.x) * 73856093u ^ uint(c.y) * 19349663u ^ uint(c.z) * 83492791u;
h = (h ^ (h >> 13)) * 1274126177u;
return float((h ^ (h >> 16)) & 65535u) / 65535.0;
}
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
if (hi - lo > hi * 0.18) return c.g > c.r * 0.55 ? ${G(I.gold)} : ${G(I.copper.map((e,t)=>e*fe[t]))};
return rough > 0.40 ? ${G(I.steel)} : rough > 0.33 ? ${G(I.aluminium)} : ${G(I.tin)};
}
Skin skinOf(vec4 col, uint look) {
Skin s;
vec3 c = col.rgb;
s.base = c; s.metal = 0.0; s.rough = 0.55; s.coat = 0.0; s.grain = 0.0; s.through = 0.0; s.f0 = ${J(1.52).toFixed(4)}; s.mask = 0.0; s.soft = 0.0;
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
s.f0 = ceramic ? ${J(1.77).toFixed(4)} : ${J(1.585).toFixed(4)};
s.soft = s.grain < 0.9 ? (ceramic ? 0.10 : 0.22) * smoothstep(0.03, 0.30, hi) : 0.0;
}
return s;
}
if (col.a < 0.999 && lo < 0.85) { s.mask = col.a; s.rough = 0.24; s.coat = 1.0; return s; }
if (lo > 0.80) { s.rough = 0.62; return s; } 
bool gold = c.r > 0.18 && c.g > c.r * 0.50 && c.g < c.r * 1.02 && c.b < c.g * 0.50;
bool copper = c.r > 0.22 && c.g > c.r * 0.22 && c.g <= c.r * 0.50 && c.b < c.g * 0.50;
bool grey = hi - lo < hi * 0.16 && lo > 0.18;
if (gold || copper || grey) { s.metal = 1.0; s.rough = gold ? 0.20 : 0.26; s.base = gold ? ${G(I.gold)} : copper ? ${G(I.copper.map((e,t)=>e*fe[t]))} : ${G(I.tin)}; return s; }
if (hi < 0.12 && hi - lo < max(0.015, hi * 0.45)) { s.rough = 0.60; s.grain = 1.0; }
else { s.rough = 0.66; s.grain = 0.5; }
return s;
}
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
`;var z=4,N=3,j=2048,Q=`
uniform highp sampler2DArrayShadow uShadow;
uniform highp sampler2DArray uShadowFar;
uniform mat4 uShadowAt[${z}];
uniform vec2 uShadowSpan[${z}]; 
float hashAt(vec2 p) { return fract(52.9829189 * fract(dot(p, vec2(0.06711056, 0.00583715)))); }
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
`,Le=`#version 300 es
out vec2 vUv;
void main() { vec2 p = vec2(float((gl_VertexID & 1) * 4 - 1), float((gl_VertexID & 2) * 2 - 1)); vUv = p * 0.5 + 0.5; gl_Position = vec4(p, 0.0, 1.0); }
`,Fe=`#version 300 es
precision highp float;
layout(location = 0) in vec3 aPos;
layout(location = 2) in vec4 aCol;
layout(location = 3) in uint aLook;
uniform mat4 uMvp;
flat out float vStop;
void main() { vStop = aCol.a > 0.999 && (aLook & 7u) == 0u ? 1.0 : 0.0; gl_Position = uMvp * vec4(aPos, 1.0); }
`,Se=`#version 300 es
precision highp float;
flat in float vStop;
void main() { if (vStop < 0.5) discard; }
`,ke=`#version 300 es
precision highp float;
precision highp sampler2D;
in vec2 vUv;
uniform sampler2D uLight, uFaces, uDepth, uMirror;
uniform vec3 uEye, uRight, uUp, uFwd, uTop, uBottom, uOpen;
uniform vec4 uLens; 
uniform float uTable, uReach;
uniform vec3 uShare[${N}]; 
uniform float uHalf[${N}];
uniform bool uRich;
out vec4 outColor;
${V}
${Q}
${q}
float farOf(vec2 uv) { float z = texture(uDepth, uv).r * 2.0 - 1.0; return 2.0 * uLens.z * uLens.w / (uLens.w + uLens.z - z * (uLens.w - uLens.z)); }
vec3 wayOf(vec2 uv) { vec2 q = (uv * 2.0 - 1.0) * vec2(uLens.x * uLens.y, uLens.x); return uFwd + uRight * q.x + uUp * q.y; }
vec2 onScreen(vec3 p, out float far) { vec3 d = p - uEye; far = dot(d, uFwd); return vec2(dot(d, uRight) / (far * uLens.x * uLens.y), dot(d, uUp) / (far * uLens.x)) * 0.5 + 0.5; }
void main() {
vec4 light = texture(uLight, vUv);
vec3 way = wayOf(vUv), V = -normalize(way);
float turn = hashAt(gl_FragCoord.xy) * 6.2831853;
if (any(isnan(light))) light = vec4(0.0, 0.0, 0.0, 1.0);
vec3 c = light.rgb;
vec4 face = texture(uFaces, vUv);
if (uRich && light.a > 0.5) {
float far = farOf(vUv);
vec3 p = uEye + way * far, N = normalize(face.xyz * 2.0 - 1.0 + 1e-4);
float shut = 0.0, reach = clamp(0.03 * far, 0.4, 5.0);
for (int i = 0; i < 12; i++) {
float r = reach * (float(i) + 0.5) / 12.0, a = float(i) * 2.4 + turn;
vec2 uv = vUv + r * vec2(cos(a) / uLens.y, sin(a)) / (2.0 * uLens.x * far);
vec3 d = uEye + wayOf(uv) * farOf(uv) - p;
float l = dot(d, d);
shut += max(dot(N, d) - 0.02 * reach, 0.0) / sqrt(l + 1e-6) * max(0.0, 1.0 - l / (reach * reach * 2.0));
}
c *= max(0.25, 1.0 - 1.5 * shut / 12.0);
if (face.w > 0.05) {
vec3 R = reflect(-V, N);
float len = min(uReach * 0.35, far * 0.3), f = 0.04 + 0.96 * pow(1.0 - clamp(dot(N, V), 0.0, 1.0), 5.0);
float was = 0.0;
if (dot(R, N) > 0.02) for (int i = 0; i < 20; i++) {
float t = len * pow((float(i) + 0.3 + 0.7 * hashAt(gl_FragCoord.yx + 3.7)) / 20.0, 1.6) + 0.02, at;
vec2 uv = onScreen(p + N * 0.03 + R * t, at);
if (at <= 0.0 || any(lessThan(uv, vec2(0.0))) || any(greaterThan(uv, vec2(1.0)))) break;
if (at > farOf(uv)) {
float lo = was, hi = t;
for (int j = 0; j < 5; j++) { float m = (lo + hi) * 0.5; uv = onScreen(p + N * 0.03 + R * m, at); if (at > farOf(uv)) hi = m; else lo = m; }
uv = onScreen(p + N * 0.03 + R * hi, at);
vec3 to = uEye + wayOf(uv) * farOf(uv) - p;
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
for (int i = 0; i < ${N}; i++) on -= uShare[i] * (1.0 - seen(i, p, uHalf[i], turn, 16));
vec3 lamps = vec3(0.0);
for (int i = 0; i < ${N}; i++) lamps += uShare[i];
on -= (vec3(1.0) - lamps) * 0.75 * (1.0 - seen(${N}, p, 1.1, turn, 16));
back *= max(on, vec3(0.04));
if (uRich) { vec4 m = textureLod(uMirror, vUv, 1.6); float f = 0.55 * (0.04 + 0.96 * pow(1.0 - min(abs(V.z), 1.0), 5.0)); back = mix(back, m.rgb, f * m.a); }
}
c += back * (1.0 - light.a);
}
outColor = vec4(toned(c) + (hashAt(gl_FragCoord.xy + 11.0) - 0.5) / 255.0, 1.0);
}
`;function de(e,t,r){let i=e.createProgram();for(let[n,a]of[[e.VERTEX_SHADER,t],[e.FRAGMENT_SHADER,r]]){let o=e.createShader(n);if(e.shaderSource(o,a),e.compileShader(o),!e.getShaderParameter(o,e.COMPILE_STATUS))throw Error(e.getShaderInfoLog(o)??"shader");e.attachShader(i,o),e.deleteShader(o)}if(e.linkProgram(i),!e.getProgramParameter(i,e.LINK_STATUS))throw Error(e.getProgramInfoLog(i)??"program");return i}class K{gl;rich=!0;deep;last;vao;maps;mapFbo;samplers;at=new Float32Array(z*16);span=new Float32Array(z*2);size="";made=null;stale=!0;forSide=0;static able(e){return!!e.getExtension("EXT_color_buffer_float")&&!!e.getExtension("OES_texture_float_linear")}constructor(e){this.gl=e;this.deep=de(e,Fe,Se),this.last=de(e,Le,ke),this.vao=e.createVertexArray(),this.maps=e.createTexture(),e.activeTexture(e.TEXTURE4),e.bindTexture(e.TEXTURE_2D_ARRAY,this.maps),e.texStorage3D(e.TEXTURE_2D_ARRAY,1,e.DEPTH_COMPONENT24,j,j,z),this.mapFbo=e.createFramebuffer(),this.samplers=[e.createSampler(),e.createSampler()],this.samplers.forEach((t,r)=>{for(let i of[e.TEXTURE_MIN_FILTER,e.TEXTURE_MAG_FILTER])e.samplerParameteri(t,i,r?e.NEAREST:e.LINEAR);for(let i of[e.TEXTURE_WRAP_S,e.TEXTURE_WRAP_T])e.samplerParameteri(t,i,e.CLAMP_TO_EDGE);if(!r)e.samplerParameteri(t,e.TEXTURE_COMPARE_MODE,e.COMPARE_REF_TO_TEXTURE),e.samplerParameteri(t,e.TEXTURE_COMPARE_FUNC,e.LEQUAL)})}putShadows(e){let t=this.gl,r=(i)=>t.getUniformLocation(e,i);for(let i of[0,1])t.activeTexture(t.TEXTURE4+i),t.bindTexture(t.TEXTURE_2D_ARRAY,this.maps),t.bindSampler(4+i,this.samplers[i]);t.uniform1i(r("uShadow"),4),t.uniform1i(r("uShadowFar"),5),t.uniformMatrix4fv(r("uShadowAt"),!1,this.at),t.uniform2fv(r("uShadowSpan"),this.span)}shadows(e,t){if(!this.stale&&this.forSide===e.side)return;this.stale=!1,this.forSide=e.side;let r=this.gl,i=[0,1,2].map((a)=>(e.low[a]+e.high[a])/2),n=Math.hypot(...[0,1,2].map((a)=>e.high[a]-e.low[a]))/2+1;r.bindFramebuffer(r.FRAMEBUFFER,this.mapFbo),r.viewport(0,0,j,j),r.drawBuffers([r.NONE]),r.readBuffer(r.NONE),r.useProgram(this.deep),r.enable(r.DEPTH_TEST),r.depthMask(!0),r.depthFunc(r.LESS),r.disable(r.BLEND);for(let a=0;a<z;a++){let o=a===N,s=o?[0,0,e.side]:[...e.rig.at.subarray(a*3,a*3+3)],c=o?[1,0,0]:[...e.rig.right.subarray(a*4,a*4+3)],d=o?[0,e.side,0]:[...e.rig.up.subarray(a*4,a*4+3)],u=new Float32Array(16),l=(h)=>h[0]*i[0]+h[1]*i[1]+h[2]*i[2];for(let h=0;h<3;h++)u[h*4]=c[h]/n,u[h*4+1]=d[h]/n,u[h*4+2]=-s[h]/(n*2);u[12]=-l(c)/n,u[13]=-l(d)/n,u[14]=l(s)/(n*2),u[15]=1,this.at.set(u,a*16),this.span.set([2*n,4*n],a*2),r.framebufferTextureLayer(r.FRAMEBUFFER,r.DEPTH_ATTACHMENT,this.maps,0,a),r.clear(r.DEPTH_BUFFER_BIT),r.uniformMatrix4fv(r.getUniformLocation(this.deep,"uMvp"),!1,u),t.opaque()}r.bindFramebuffer(r.FRAMEBUFFER,null)}make(e,t){let r=this.gl,i=this.rich?Math.min(4,r.getParameter(r.MAX_SAMPLES)):0,n=`${e} ${t} ${i}`;if(this.made&&this.size===n)return this.made;this.free(),this.size=n;let a=(f,m,g,A=e,v=t,E=!1)=>{let T=r.createTexture();r.activeTexture(r.TEXTURE6),r.bindTexture(r.TEXTURE_2D,T),r.texImage2D(r.TEXTURE_2D,0,f,A,v,0,m,g,null);let L=f===r.DEPTH_COMPONENT24;r.texParameteri(r.TEXTURE_2D,r.TEXTURE_MIN_FILTER,L?r.NEAREST:E?r.LINEAR_MIPMAP_LINEAR:r.LINEAR),r.texParameteri(r.TEXTURE_2D,r.TEXTURE_MAG_FILTER,L?r.NEAREST:r.LINEAR);for(let S of[r.TEXTURE_WRAP_S,r.TEXTURE_WRAP_T])r.texParameteri(r.TEXTURE_2D,S,r.CLAMP_TO_EDGE);return T},o=(f,m=e,g=t,A=i)=>{let v=r.createRenderbuffer();return r.bindRenderbuffer(r.RENDERBUFFER,v),r.renderbufferStorageMultisample(r.RENDERBUFFER,A,f,m,g),v},s=()=>{let f=r.createFramebuffer();return r.bindFramebuffer(r.FRAMEBUFFER,f),f},c=[o(r.RGBA16F),o(r.RGBA8),o(r.DEPTH_COMPONENT24)],d=s();r.framebufferRenderbuffer(r.FRAMEBUFFER,r.COLOR_ATTACHMENT0,r.RENDERBUFFER,c[0]),r.framebufferRenderbuffer(r.FRAMEBUFFER,r.COLOR_ATTACHMENT1,r.RENDERBUFFER,c[1]),r.framebufferRenderbuffer(r.FRAMEBUFFER,r.DEPTH_ATTACHMENT,r.RENDERBUFFER,c[2]),r.drawBuffers([r.COLOR_ATTACHMENT0,r.COLOR_ATTACHMENT1]);let u=Math.max(1,e>>1),l=Math.max(1,t>>1),h=[a(r.RGBA16F,r.RGBA,r.HALF_FLOAT),a(r.RGBA8,r.RGBA,r.UNSIGNED_BYTE),a(r.DEPTH_COMPONENT24,r.DEPTH_COMPONENT,r.UNSIGNED_INT),a(r.RGBA16F,r.RGBA,r.HALF_FLOAT,u,l,!0)],b=[s()];r.framebufferTexture2D(r.FRAMEBUFFER,r.COLOR_ATTACHMENT0,r.TEXTURE_2D,h[0],0),r.framebufferTexture2D(r.FRAMEBUFFER,r.DEPTH_ATTACHMENT,r.TEXTURE_2D,h[2],0),b.push(s()),r.framebufferTexture2D(r.FRAMEBUFFER,r.COLOR_ATTACHMENT0,r.TEXTURE_2D,h[1],0);let y=o(r.DEPTH_COMPONENT24,u,l,0),p=s();return r.framebufferTexture2D(r.FRAMEBUFFER,r.COLOR_ATTACHMENT0,r.TEXTURE_2D,h[3],0),r.framebufferRenderbuffer(r.FRAMEBUFFER,r.DEPTH_ATTACHMENT,r.RENDERBUFFER,y),this.made={msaa:d,bufs:c,flat:b,tex:h,mirror:p,mirrorDepth:y}}frame(e,t,r=null){let i=this.gl,n=this.make(e.width,e.height),a=()=>{i.disable(i.SCISSOR_TEST),i.colorMask(!0,!0,!0,!0),i.depthMask(!0),i.clearBufferfv(i.COLOR,0,[0,0,0,0]),i.clearBufferfv(i.DEPTH,0,[1])},o=(e.eye[2]-e.table)*e.side>0;if(this.rich&&o){i.bindFramebuffer(i.FRAMEBUFFER,n.mirror),i.viewport(0,0,Math.max(1,e.width>>1),Math.max(1,e.height>>1)),a();let u=new Float32Array(e.mvp);for(let l=0;l<4;l++)u[12+l]=e.mvp[12+l]+e.mvp[8+l]*2*e.table,u[8+l]=-e.mvp[8+l];t(u,!0),i.activeTexture(i.TEXTURE6),i.bindTexture(i.TEXTURE_2D,n.tex[3]),i.generateMipmap(i.TEXTURE_2D)}i.bindFramebuffer(i.FRAMEBUFFER,n.msaa),i.viewport(0,0,e.width,e.height),a(),i.clearBufferfv(i.COLOR,1,[0.5,0.5,1,0]),t(e.mvp,!1),i.bindFramebuffer(i.READ_FRAMEBUFFER,n.msaa),n.flat.forEach((u,l)=>{i.bindFramebuffer(i.DRAW_FRAMEBUFFER,u),i.readBuffer(i.COLOR_ATTACHMENT0+l),i.blitFramebuffer(0,0,e.width,e.height,0,0,e.width,e.height,i.COLOR_BUFFER_BIT,i.NEAREST)}),i.bindFramebuffer(i.DRAW_FRAMEBUFFER,n.flat[0]),i.blitFramebuffer(0,0,e.width,e.height,0,0,e.width,e.height,i.DEPTH_BUFFER_BIT,i.NEAREST),i.bindFramebuffer(i.FRAMEBUFFER,r),i.viewport(0,0,e.width,e.height);let s=this.last,c=(u)=>i.getUniformLocation(s,u);i.useProgram(s),i.disable(i.DEPTH_TEST),i.disable(i.BLEND),n.tex.forEach((u,l)=>{i.activeTexture(i.TEXTURE8+l),i.bindTexture(i.TEXTURE_2D,u),i.uniform1i(c(["uLight","uFaces","uDepth","uMirror"][l]),8+l)});for(let[u,l]of[["uEye",e.eye],["uRight",e.right],["uUp",e.up],["uFwd",e.fwd],["uTop",e.top],["uBottom",e.bottom],["uOpen",e.rig.open]])i.uniform3f(c(u),l[0],l[1],l[2]);i.uniform4f(c("uLens"),e.tan,e.width/e.height,e.near,e.far),i.uniform1f(c("uTable"),e.table),i.uniform1f(c("uReach"),Math.hypot(e.high[0]-e.low[0],e.high[1]-e.low[1])),i.uniform1i(c("uRich"),this.rich?1:0);let d=new Float32Array(N*3);for(let u=0;u<N;u++)for(let l=0;l<3;l++)d[u*3+l]=e.rig.falls[u*3+l]*Math.max(0,e.rig.at[u*3+2]*e.side)/Math.PI/e.rig.open[l];i.uniform3fv(c("uShare"),d),i.uniform1fv(c("uHalf"),O.slice(0,N).map((u)=>(u.half[0]+u.half[1])/2)),X(i,s,e.rig,e.side),this.putShadows(s),i.bindVertexArray(this.vao),i.drawArrays(i.TRIANGLES,0,3),i.bindVertexArray(null),i.bindSampler(4,null),i.bindSampler(5,null),i.enable(i.DEPTH_TEST)}free(){let e=this.gl,t=this.made;if(!t)return;for(let r of[t.msaa,t.mirror,...t.flat])e.deleteFramebuffer(r);for(let r of[...t.bufs,t.mirrorDepth])e.deleteRenderbuffer(r);for(let r of t.tex)e.deleteTexture(r);this.made=null}destroy(){let e=this.gl;this.free(),e.deleteTexture(this.maps),e.deleteFramebuffer(this.mapFbo);for(let t of this.samplers)e.deleteSampler(t);e.deleteProgram(this.deep),e.deleteProgram(this.last),e.deleteVertexArray(this.vao)}}var pe=`
uniform vec3 uFalls[${D}]; 
uniform float uLampWide[${D}];
float mirrored(int i, vec3 R, float rough) {
float c = dot(R, uLampAt[i]);
if (c <= 0.02) return 0.0;
vec2 h = vec2(uLampRight[i].w, uLampUp[i].w), w = vec2(0.03 + 1.1 * rough * rough), q = abs(vec2(dot(R, uLampRight[i].xyz), dot(R, uLampUp[i].xyz)) / c);
vec2 in_ = 1.0 - smoothstep(max(h - w, vec2(0.0)), h + w, q), dim = min(vec2(1.0), h / (h + w * 0.5));
return in_.x * in_.y * dim.x * dim.y * soften(min(q / h, vec2(1.0)) * 0.8);
}
`;function ee(e){let t=[1/0,1/0,1/0],r=[-1/0,-1/0,-1/0];for(let o=0;o+2<e.length;o+=3)for(let s=0;s<3;s++){let c=e[o+s];if(c<t[s])t[s]=c;if(c>r[s])r[s]=c}if(!(r[0]>t[0]))return ee(new Float32Array([0,0,0,1,1,1]));let i=Math.max(0.05,(Math.max(r[0]-t[0],r[1]-t[1])+4)/256),n=Math.ceil((r[0]-t[0]+4)/i),a=Math.ceil((r[1]-t[1]+4)/i);return{nx:n,ny:a,x0:t[0]-2,y0:t[1]-2,cell:i,mid:(t[2]+r[2])/2,half:(r[2]-t[2])/2,high:[new Float32Array(n*a),new Float32Array(n*a)]}}function ve(e,t){let{nx:r,ny:i,x0:n,y0:a,cell:o}=e,s=[0,0,0],c=[0,0,0],d=[0,0,0];for(let u=0;u+8<t.length;u+=9){for(let h=0;h<3;h++)s[h]=(t[u+h*3]-n)/o-0.5,c[h]=(t[u+h*3+1]-a)/o-0.5,d[h]=t[u+h*3+2]-e.mid;let l=(s[1]-s[0])*(c[2]-c[0])-(s[2]-s[0])*(c[1]-c[0]);for(let h of[0,1]){let b=d.map((f)=>(h?-f:f)-e.half),y=e.high[h];if(Math.max(...b)<=0)continue;let p=(f,m,g)=>{if(f>=0&&m>=0&&f<r&&m<i&&g>y[m*r+f])y[m*r+f]=g};for(let f=0;f<3;f++)p(Math.round(s[f]),Math.round(c[f]),b[f]);if(Math.abs(l)<0.000001)continue;for(let f=Math.max(0,Math.ceil(Math.min(...c)));f<=Math.min(i-1,Math.max(...c));f++)for(let m=Math.max(0,Math.ceil(Math.min(...s)));m<=Math.min(r-1,Math.max(...s));m++){let g=((s[1]-m)*(c[2]-f)-(s[2]-m)*(c[1]-f))/l,A=((s[2]-m)*(c[0]-f)-(s[0]-m)*(c[2]-f))/l,v=1-g-A;if(g>=-0.0001&&A>=-0.0001&&v>=-0.0001)p(m,f,g*b[0]+A*b[1]+v*b[2])}}}}var Pe=[0.8,2,4.5,9],Z=[-0.42,0.34,0.84],Be=9;function be(e,t,r=!0){let{nx:i,ny:n,cell:a}=e,o=e.high[t],s=new Float32Array(i*n).fill(1);if(!o.some((u)=>u>0))return s;let c=(u,l)=>o[Math.min(n-1,Math.max(0,Math.round(l)))*i+Math.min(i-1,Math.max(0,Math.round(u)))],d=Array.from({length:8},(u,l)=>[Math.cos(l*Math.PI/4),Math.sin(l*Math.PI/4)]);for(let u=0;u<n;u++)for(let l=0;l<i;l++){let h=o[u*i+l]+a*0.5,b=0;for(let[p,f]of d){let m=0;for(let g of Pe){let A=c(l+p*g/a,u+f*g/a)-h;if(A>0)m=Math.max(m,A*A/(A*A+g*g))}b+=m/8}let y=0;if(r)for(let p=0,f=0.4;p<Be;p++,f*=1.6)y=Math.max(y,Math.min(1,(c(l+Z[0]*f/a,u+Z[1]*f/a)-h-Z[2]*f)/(0.2+0.25*f)));s[u*i+l]=(1-0.85*b)*(1-0.6*y)}return s}function ge(e,t=!0){let r=new Float32Array(e.nx*e.ny*4),i=[be(e,0,t),be(e,1,t)];for(let n=0;n<e.nx*e.ny;n++)for(let a of[0,1])r[n*4+a*2]=e.high[a][n],r[n*4+a*2+1]=i[a][n];return r}var Ue=`#version 300 es
precision highp float;
out vec2 vUv;
void main() {
float x = (gl_VertexID & 1) == 0 ? -1.0 : 1.0;
float y = (gl_VertexID & 2) == 0 ? -1.0 : 1.0;
vUv = vec2(x * 0.5 + 0.5, 1.0 - (y * 0.5 + 0.5));
gl_Position = vec4(x, y, 0.0, 1.0);
}
`,_e=`#version 300 es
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
`,De=`#version 300 es
precision highp float;
layout(location = 0) in vec3 aPos;
layout(location = 1) in vec3 aNrm;
layout(location = 2) in vec4 aCol;
layout(location = 3) in uint aLook;
uniform mat4 uMvp;
uniform ivec2 uPart; 
flat out uint vLook; 
flat out int vPart; 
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
`,Ne=`#version 300 es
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
uniform float uPixel; 
uniform bool uHeatOn;
uniform highp sampler2D uPartHeat; 
uniform bool uReliefOn;
uniform sampler2D uRelief; 
uniform vec4 uReliefAt; 
uniform sampler2D uHeat; 
uniform sampler2D uShades;
uniform vec4 uHeatAt; 
uniform vec3 uHeatMix; 
uniform bool uDirect; 
layout(location = 0) out vec4 outColor;
layout(location = 1) out vec4 outFace; 
const float PI = 3.14159265;
${V}
${pe}
${Q}
${me}
${q}
vec3 linearToSrgb(vec3 c) { return mix(c * 12.92, 1.055 * pow(max(c, vec3(0.0)), vec3(1.0 / 2.4)) - 0.055, step(vec3(0.0031308), c)); }
vec4 reliefAt(vec2 p) { return texture(uRelief, (p - uReliefAt.xy) / (uReliefAt.z * vec2(textureSize(uRelief, 0)))); }
float standing(vec3 p, vec3 N) {
float side = p.z > uHeatMix.z ? 1.0 : -1.0;
float z = side * (p.z - uHeatMix.z) - uReliefAt.w;
float cell = uReliefAt.z;
vec4 o = reliefAt(p.xy + N.xy * cell * 1.5), i = reliefAt(p.xy - N.xy * cell * 1.5);
vec2 there = side > 0.0 ? o.xy : o.zw;
float inside = side > 0.0 ? i.x : i.z;
float up = clamp(z / max(inside, 0.5), 0.0, 1.0);
float own = clamp((z - 0.3) / 1.2, 0.0, 1.0) * abs(N.z);
float under = clamp((there.x - z - cell) / (cell * 3.0 + 1.0), 0.0, 1.0) * (1.0 - 0.8 * own);
float light = mix(there.y, 1.0, 0.65 * own);
return mix(light, mix(light, 1.0, up) * mix(0.8, 1.0, up), 1.0 - abs(N.z)) * (1.0 - 0.55 * under);
}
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
vec3 N = dot(vNrm, vNrm) > 1e-8 ? normalize(vNrm) : V; 
if (dot(N, V) < 0.0) N = -N;
Skin s = skinOf(vCol, vLook);
float size = dot(vPos - uEye, uFwd) * uPixel;
if (uShadeMode == 0) wear(s, N, vPos, 1.0 - smoothstep(0.02, 0.07, size));
vec3 keyDir = normalize(-uRight * 0.55 + uUp * 0.75 - uFwd * 0.65);
vec3 fillDir = normalize(uRight * 0.85 + uUp * 0.25 - uFwd * 0.35);
vec3 rimDir = normalize(-uRight * 0.35 - uUp * 0.45 + uFwd * 0.82);
float lamps = uReliefOn && uShadeMode != 2 ? standing(vPos, N) : 1.0;
vec3 shine = vec3(0.0); 
float gloss = 0.0;
vec3 rgb;
if (uShadeMode == 2) {
rgb = N * 0.5 + vec3(0.5);
} else if (uShadeMode == 1) {
vec3 clay = vec3(0.62, 0.65, 0.70);
float keyN = max(dot(N, keyDir), 0.0);
float fillN = max(dot(N, fillDir), 0.0);
float rimN = max(dot(N, rimDir), 0.0);
rgb = clay * (0.24 + 0.68 * keyN + 0.32 * fillN + 0.18 * rimN);
} else {
float nv = clamp(dot(N, V), 0.02, 1.0), turn = hashAt(gl_FragCoord.xy) * 6.2831853;
vec3 R = reflect(-V, N), f0 = mix(vec3(s.f0), s.base, s.metal);
vec4 k = s.rough * vec4(-1.0, -0.0275, -0.572, 0.022) + vec4(1.0, 0.0425, 1.04, -0.04);
float e = min(k.x * k.x, exp2(-9.28 * nv)) * k.x + k.y;
vec3 back = f0 * (-1.04 * e + k.z) + (1.04 * e + k.w);
float coat = s.coat * (0.0426 + 0.9574 * pow(1.0 - nv, 5.0)), roughC = s.mask > 0.0 ? s.rough : 0.12 + 0.3 * s.rough * s.rough;
vec3 under = room(N) * 0.75 + room(vec3(N.xy, -N.z)) * 0.1, spec = mix(room(R), room(N), s.rough * s.rough), top = room(R);
vec3 lit = vec3(0.0);
for (int i = 0; i < ${D}; i++) {
float nl = dot(N, uLampAt[i]), wide = uLampWide[i], in_ = 1.0;
float falls = max(0.0, (nl + 0.3 * wide) / (1.0 + 0.3 * wide));
if (!uDirect && i < 3) in_ = seen(i, vPos + N * 0.05, wide, turn, 8);
lit += uFalls[i] * falls * in_;
float hid = mix(1.0, in_, 0.65);
spec += uLampLight[i] * mirrored(i, R, s.rough) * hid;
top += uLampLight[i] * mirrored(i, R, roughC) * hid;
}
vec3 inner = s.base * (1.0 - s.metal) * (1.0 - s.f0) * (under * lamps + lit / PI);
inner += s.base * s.soft * 0.35 * (1.0 - nv) * under;
if (s.through > 0.0) inner = inner * 0.55 + sqrt(max(s.base, vec3(0.0))) * s.through * (0.10 + 0.30 * (1.0 - nv) * (1.0 - nv)) * (under + uFalls[0] * 0.3 * max(0.0, -dot(N, uLampAt[0])));
rgb = (inner + (s.mask > 0.0 ? vec3(0.0) : spec * back * mix(0.35, 1.0, lamps))) * (1.0 - coat); 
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
hot *= mix(0.35 + 0.72 * shade, 1.0, smoothstep(0.55, 1.0, way) * 0.7) * (0.9 + 0.3 * dot(toned(rgb), vec3(0.3, 0.59, 0.11)));
warm = smoothstep(0.6, 9.0, rise) * 0.93;
rgb = mix(rgb, untoned(hot), warm);
gloss *= 1.0 - 0.6 * warm;
}
vec4 light = s.mask > 0.0 && uShadeMode == 0 ? vec4(rgb * outAlpha + shine * uFade * (1.0 - warm), outAlpha) : vec4(rgb * outAlpha, outAlpha);
if (uDirect) { vec3 c = light.rgb / max(outAlpha, 1e-3); light = vec4((uShadeMode == 0 ? toned(c) : linearToSrgb(clamp(c, 0.0, 1.0))) * outAlpha, outAlpha); }
outColor = light;
outFace = vec4(N * 0.5 + 0.5, gloss * uFade);
outFace.rgb *= vCol.a > 0.999 && uFade > 0.999 ? 1.0 : outFace.a;
}
`;function B(e){let t=e/255;return t<=0.04045?t/12.92:Math.pow((t+0.055)/1.055,2.4)}var Ce=[B(77),B(83),B(94)],Ie=[B(53),B(58),B(67)],Ge=[B(245),B(246),B(248)],Oe=[B(225),B(228),B(233)];function xe(e,t,r){let i=e.createShader(t);if(!i)throw Error("createShader failed");if(e.shaderSource(i,r),e.compileShader(i),!e.getShaderParameter(i,e.COMPILE_STATUS)){let n=e.getShaderInfoLog(i)||"shader compile error";throw e.deleteShader(i),Error(n)}return i}function ye(e,t,r){let i=xe(e,e.VERTEX_SHADER,t),n=xe(e,e.FRAGMENT_SHADER,r),a=e.createProgram();if(!a)throw Error("createProgram failed");if(e.attachShader(a,i),e.attachShader(a,n),e.linkProgram(a),e.deleteShader(i),e.deleteShader(n),!e.getProgramParameter(a,e.LINK_STATUS)){let o=e.getProgramInfoLog(a)||"program link error";throw e.deleteProgram(a),Error(o)}return a}function We(e,t){let r=new Float32Array(16);for(let i=0;i<4;i++)for(let n=0;n<4;n++)r[i*4+n]=e[0+n]*t[i*4+0]+e[4+n]*t[i*4+1]+e[8+n]*t[i*4+2]+e[12+n]*t[i*4+3];return r}function ze(e,t,r,i){let n=1/Math.tan(e*0.5),a=1/(r-i),o=new Float32Array(16);return o[0]=n/t,o[5]=n,o[10]=(i+r)*a,o[11]=-1,o[14]=2*i*r*a,o}function Ae(e){let t=Math.hypot(e[0],e[1],e[2])||1;return[e[0]/t,e[1]/t,e[2]/t]}function we(e,t){return[e[1]*t[2]-e[2]*t[1],e[2]*t[0]-e[0]*t[2],e[0]*t[1]-e[1]*t[0]]}function te(e,t){return e[0]*t[0]+e[1]*t[1]+e[2]*t[2]}var re=Math.tan(17.5*Math.PI/180);class He{canvas;gl=null;bgProg=null;bgVao=null;uBgTop=null;uBgBot=null;prog=null;uMvp=null;uEye=null;uRight=null;uUp=null;uFwd=null;uFade=null;uWireMode=null;uShadeMode=null;uPixel=null;worker=null;film=null;heatTex=null;relief=null;boardBatch=null;partBatches=[];activeKey="";lastMeshId="";nextJobId=1;partsTotal=0;partsDone=0;center=[0,0,0];target=[0,0,0];radius=50;dist=120;yaw=0.6;pitch=0.7;lightTheme=!1;wireMode="off";shadeMode="studio";dirty=!1;rafId=0;pointers=new Map;pinchDist=0;resizeObs;cbs;constructor(e,t={}){this.cbs=t,this.canvas=document.createElement("canvas"),this.canvas.className="bp-viewer-canvas",this.canvas.style.width="100%",this.canvas.style.height="100%",this.canvas.style.display="block",this.canvas.style.touchAction="none",e.appendChild(this.canvas);let r=this.canvas.getContext("webgl2",{antialias:!0,alpha:!1,preserveDrawingBuffer:!0});if(r)this.gl=r,this.bgProg=ye(r,Ue,_e),this.bgVao=r.createVertexArray(),this.uBgTop=r.getUniformLocation(this.bgProg,"uBgTop"),this.uBgBot=r.getUniformLocation(this.bgProg,"uBgBot"),this.prog=ye(r,De,Ne),this.uMvp=r.getUniformLocation(this.prog,"uMvp"),this.uEye=r.getUniformLocation(this.prog,"uEye"),this.uRight=r.getUniformLocation(this.prog,"uRight"),this.uUp=r.getUniformLocation(this.prog,"uUp"),this.uFwd=r.getUniformLocation(this.prog,"uFwd"),this.uFade=r.getUniformLocation(this.prog,"uFade"),this.uWireMode=r.getUniformLocation(this.prog,"uWireMode"),this.uShadeMode=r.getUniformLocation(this.prog,"uShadeMode"),this.uPixel=r.getUniformLocation(this.prog,"uPixel"),r.enable(r.DEPTH_TEST),r.blendFunc(r.ONE,r.ONE_MINUS_SRC_ALPHA);else this.cbs.onStatus?.("WebGL2 is unavailable in this browser");try{this.worker=new Worker("/assets/mesh-worker.js",{type:"module"}),this.worker.onmessage=(i)=>this.onWorkerMessage(i.data)}catch{this.cbs.onStatus?.("3D worker unavailable")}this.resizeObs=new ResizeObserver(()=>this.scheduleDraw()),this.resizeObs.observe(this.canvas),this.canvas.addEventListener("pointerdown",this.onPointerDown),this.canvas.addEventListener("pointermove",this.onPointerMove),this.canvas.addEventListener("pointerup",this.onPointerUp),this.canvas.addEventListener("pointercancel",this.onPointerUp),this.canvas.addEventListener("wheel",this.onWheel,{passive:!1}),this.canvas.addEventListener("dblclick",this.onDblClick),this.canvas.addEventListener("contextmenu",this.onContextMenu)}texture(e,t,r){let i=e.createTexture();e.activeTexture(e.TEXTURE0+t),e.bindTexture(e.TEXTURE_2D,i);for(let n of[e.TEXTURE_MIN_FILTER,e.TEXTURE_MAG_FILTER])e.texParameteri(e.TEXTURE_2D,n,r);for(let n of[e.TEXTURE_WRAP_S,e.TEXTURE_WRAP_T])e.texParameteri(e.TEXTURE_2D,n,e.CLAMP_TO_EDGE);return i}putRelief(e,t){let r=(u)=>e.getUniformLocation(t,u),i=this.relief;if(e.uniform1i(r("uReliefOn"),i?.any?1:0),e.uniform1i(r("uRelief"),3),e.uniform3f(r("uHeatMix"),0,1,i?.of.mid??this.center[2]),!i)return;let{nx:n,ny:a,x0:o,y0:s,cell:c,half:d}=i.of;if(e.uniform4f(r("uReliefAt"),o,s,c,d),!i.any||!i.stale)return;i.stale=!1,i.tex??=this.texture(e,3,e.LINEAR),e.activeTexture(e.TEXTURE3),e.texImage2D(e.TEXTURE_2D,0,e.RGBA16F,n,a,0,e.RGBA,e.FLOAT,ge(i.of,!this.moving))}sway(e){if(!this.pointers.size)this.yaw+=e,this.scheduleDraw()}setHeat(e){let t=this.gl;if(!t)return;if(!e){this.film=null,this.scheduleDraw();return}let r=(n,a)=>this.texture(t,n,a);this.heatTex??={faces:r(0,t.LINEAR),shades:r(1,t.LINEAR),parts:r(2,t.NEAREST)};let i=new Uint8Array(e.colors.flatMap((n)=>[1,3,5].map((a)=>parseInt(n.slice(a,a+2),16)).concat(255)));t.activeTexture(t.TEXTURE1),t.texImage2D(t.TEXTURE_2D,0,t.RGBA8,e.colors.length,1,0,t.RGBA,t.UNSIGNED_BYTE,i),this.film={of:e,cells:ue(e.faces),at:0,instant:-1},this.scheduleDraw()}setHeatTime(e){if(this.film)this.film.at=e,this.scheduleDraw()}putHeat(e,t,r=!1){let i=(m)=>e.getUniformLocation(t,m),n=this.film,a=this.heatTex;if(e.uniform1i(i("uHeatOn"),n&&a?1:0),e.uniform1i(i("uHeat"),0),e.uniform1i(i("uShades"),1),e.uniform1i(i("uPartHeat"),2),!r)this.uPart=i("uPart");if(!n||!a)return;let{nx:o,ny:s,pitch:c,x0:d,y0:u,scale:l,at:h}=n.of,[b,y,p]=H(h,n.at),f=o*s;if([a.faces,a.shades,a.parts].forEach((m,g)=>{e.activeTexture(e.TEXTURE0+g),e.bindTexture(e.TEXTURE_2D,m)}),n.instant!==b){n.instant=b;let m=new Float32Array(f*4);for(let g=0;g<f;g++)[b*2,b*2+1,y*2,y*2+1].forEach((A,v)=>{m[g*4+v]=n.cells[A*f+g]*l});e.activeTexture(e.TEXTURE0),e.texImage2D(e.TEXTURE_2D,0,e.RGBA16F,o,s,0,e.RGBA,e.FLOAT,m)}if(!r){let m=this.partBatches.flatMap((g)=>(g.refs??[]).map((A)=>se(n.of,A,n.at)));e.activeTexture(e.TEXTURE2),e.texImage2D(e.TEXTURE_2D,0,e.R32F,7,Math.max(1,m.length),0,e.RED,e.FLOAT,new Float32Array(m.length?m.flat():Array(7).fill(-1)))}e.uniform4f(i("uHeatAt"),d,u,o*c,s*c),e.uniform3f(i("uHeatMix"),p,n.of.high-n.of.ambient_c,this.relief?.of.mid??this.center[2])}uPart=null;keptToken(){return this.activeKey&&this.lastMeshId?`${this.activeKey}	${this.lastMeshId}`:""}setTheme(e){if(this.lightTheme!==e)this.lightTheme=e,this.scheduleDraw()}getWireframe(){return this.wireMode}setWireframe(e){if(this.wireMode!==e)this.wireMode=e,this.scheduleDraw()}cycleWireframe(){let e=this.wireMode==="off"?"overlay":this.wireMode==="overlay"?"only":"off";return this.setWireframe(e),e}getShading(){return this.shadeMode}setShading(e){if(this.shadeMode!==e)this.shadeMode=e,this.scheduleDraw()}cycleShading(){let e=this.shadeMode==="studio"?"clay":this.shadeMode==="clay"?"normals":"studio";return this.setShading(e),e}loadRawMesh(e,t,r,i,n,a){if(!this.gl)return;this.activeKey=e,this.clearParts(),this.deleteBatch(this.boardBatch);let o=Math.floor(t.length/9),s=new Uint32Array(o);for(let c=0;c<o;c++){let d=c*12,u=Math.max(0,Math.min(255,Math.round((i[d]??0.7)*255))),l=Math.max(0,Math.min(255,Math.round((i[d+1]??0.7)*255))),h=Math.max(0,Math.min(255,Math.round((i[d+2]??0.7)*255))),b=i[d+3]??1,y=Math.max(0,Math.min(255,Math.round((1-b)*255)));s[c]=(y<<24|u<<16|l<<8|h)>>>0}this.boardBatch=this.uploadBatch(t,r,s,0),this.changed(),this.changed(t),this.center=[n[0],n[1],n[2]],this.target=[n[0],n[1],n[2]],this.radius=Math.max(a,0.001),this.fit(),this.cbs.onStatus?.(""),this.scheduleDraw()}handleFrame(e){let t=typeof e.key==="string"?e.key:"";if(!t)return;if(e.mesh instanceof Uint8Array&&typeof e.n==="number"&&!e.part){this.activeKey=t;let r=e.same instanceof Uint8Array?new Uint8Array(e.same):void 0;this.lastMeshId=r&&typeof e.id==="string"?e.id:ae(e.mesh),this.clearParts(),this.cbs.onStatus?.("Building 3D model…");let i=new Uint8Array(e.mesh),n=e.faces instanceof Uint8Array?new Uint8Array(e.faces):void 0,a=[i.buffer];if(n)a.push(n.buffer);if(r)a.push(r.buffer);this.worker?.postMessage({id:this.nextJobId++,kind:"solid",key:t,n:e.n,mesh:i,faces:n,same:r},a);return}if(e.parts&&typeof e.parts==="object"&&!Array.isArray(e.parts)&&!(e.parts instanceof Uint8Array)){if(this.activeKey&&t!==this.activeKey)return;if(this.activeKey=t,this.clearParts(),this.partsTotal=typeof e.parts.of==="number"?e.parts.of:0,this.partsDone=0,this.partsTotal>0)this.cbs.onStatus?.(`Loading parts 0/${this.partsTotal}…`);this.scheduleDraw();return}if(typeof e.part==="string"&&e.mesh instanceof Uint8Array&&e.at instanceof Uint8Array&&typeof e.n==="number"){if(this.activeKey&&t!==this.activeKey)return;let r=new Uint8Array(e.mesh),i=new Uint8Array(e.at),n=e.faces instanceof Uint8Array?new Uint8Array(e.faces):void 0,a=[r.buffer,i.buffer];if(n)a.push(n.buffer);this.worker?.postMessage({id:this.nextJobId++,kind:"part",key:t,partId:e.part,n:e.n,mesh:r,at:i,faces:n,looks:e.looks instanceof Uint8Array?new Uint8Array(e.looks):void 0,refs:Array.isArray(e.refs)?e.refs:[],done:typeof e.done==="number"?e.done:0},a)}}onWorkerMessage(e){if(e.error){this.cbs.onStatus?.(e.error);return}if(e.key!==this.activeKey||!this.gl)return;if(e.kind==="trace"){if(this.packed==="asked"&&e.id===this.packJob)this.packed="yes",this.gotPack(e.pack);return}if(e.kind==="solid")this.deleteBatch(this.boardBatch),this.boardBatch=this.uploadBatch(e.positions,e.normals,e.colors,0),this.changed(),this.changed(e.positions),this.center=[e.center[0],e.center[1],e.center[2]],this.relief={of:ee(e.positions),tex:this.relief?.tex??null,stale:!0,any:!1},this.target=[e.center[0],e.center[1],e.center[2]],this.radius=e.radius,this.fit(),this.cbs.onStatus?.(""),this.scheduleDraw();else if(e.kind==="part"){let t=this.uploadBatch(e.positions,e.normals,e.colors,performance.now(),e.looks);if(t)this.partBatches.push({...t,refs:e.refs}),this.changed(e.positions);let r=this.relief;if(t&&r&&this.boardBatch)ve(r.of,e.positions),r.any=r.stale=!0;if(this.partsDone=e.done||this.partsDone+1,this.partsTotal>0&&this.partsDone<this.partsTotal)this.cbs.onStatus?.(`Loading parts ${this.partsDone}/${this.partsTotal}…`,!0);else this.cbs.onStatus?.("",!0);this.scheduleDraw()}}createSubBatch(e,t,r,i,n){let a=this.gl;if(!a||i===0)return null;let o=a.createVertexArray(),s=a.createBuffer(),c=a.createBuffer(),d=a.createBuffer();if(!o||!s||!c||!d)return null;a.bindVertexArray(o),a.bindBuffer(a.ARRAY_BUFFER,s),a.bufferData(a.ARRAY_BUFFER,e,a.STATIC_DRAW),a.enableVertexAttribArray(0),a.vertexAttribPointer(0,3,a.FLOAT,!1,0,0),a.bindBuffer(a.ARRAY_BUFFER,c),a.bufferData(a.ARRAY_BUFFER,t,a.STATIC_DRAW),a.enableVertexAttribArray(1),a.vertexAttribPointer(1,3,a.FLOAT,!1,0,0),a.bindBuffer(a.ARRAY_BUFFER,d),a.bufferData(a.ARRAY_BUFFER,r,a.STATIC_DRAW),a.enableVertexAttribArray(2),a.vertexAttribPointer(2,4,a.UNSIGNED_BYTE,!0,0,0);let u=n?a.createBuffer():null;if(n&&u)a.bindBuffer(a.ARRAY_BUFFER,u),a.bufferData(a.ARRAY_BUFFER,n,a.STATIC_DRAW),a.enableVertexAttribArray(3),a.vertexAttribIPointer(3,1,a.UNSIGNED_SHORT,0,0);else a.vertexAttribI4ui(3,0,0,0,0);return a.bindVertexArray(null),{vao:o,posBuf:s,nrmBuf:c,colBuf:d,lookBuf:u,vertCount:i}}uploadBatch(e,t,r,i,n){if(!this.gl)return null;let a=r.length,o={positions:e,normals:t,colors:r,looks:n,first:-1,each:0},s=(v)=>n?Uint16Array.from(Array.from(n).filter((E,T)=>v===null||r[T]>>>24>0===v).flatMap((E)=>[E,E,E])):null,c=0,d=0;for(let v=0;v<a;v++)if(r[v]>>>24===0)c++;else d++;if(d===0||c===0){let v=new Uint8Array(a*12);for(let T=0;T<a;T++){let L=r[T],S=255-(L>>>24&255),R=L>>>16&255,F=L>>>8&255,U=L&255,w=T*12;v[w]=R,v[w+1]=F,v[w+2]=U,v[w+3]=S,v[w+4]=R,v[w+5]=F,v[w+6]=U,v[w+7]=S,v[w+8]=R,v[w+9]=F,v[w+10]=U,v[w+11]=S}let E=this.createSubBatch(e,t,v,a*3,s(null));if(!E)return null;return d===0?{opaque:E,translucent:null,fadeStartMs:i,kept:o}:{opaque:null,translucent:E,fadeStartMs:i,kept:o}}let u=new Float32Array(c*9),l=new Float32Array(c*9),h=new Uint8Array(c*12),b=new Float32Array(d*9),y=new Float32Array(d*9),p=new Uint8Array(d*12),f=0,m=0;for(let v=0;v<a;v++){let E=r[v],T=E>>>24&255,L=255-T,S=E>>>16&255,R=E>>>8&255,F=E&255,U=v*9;if(T===0){let w=f*9;for(let M=0;M<9;M++)u[w+M]=e[U+M],l[w+M]=t[U+M];let x=f*12;h[x]=S,h[x+1]=R,h[x+2]=F,h[x+3]=255,h[x+4]=S,h[x+5]=R,h[x+6]=F,h[x+7]=255,h[x+8]=S,h[x+9]=R,h[x+10]=F,h[x+11]=255,f++}else{let w=m*9;for(let M=0;M<9;M++)b[w+M]=e[U+M],y[w+M]=t[U+M];let x=m*12;p[x]=S,p[x+1]=R,p[x+2]=F,p[x+3]=L,p[x+4]=S,p[x+5]=R,p[x+6]=F,p[x+7]=L,p[x+8]=S,p[x+9]=R,p[x+10]=F,p[x+11]=L,m++}}let g=this.createSubBatch(u,l,h,c*3,s(!1)),A=this.createSubBatch(b,y,p,d*3,s(!0));if(!g&&!A)return null;return{opaque:g,translucent:A,fadeStartMs:i,kept:o}}deleteSubBatch(e){let t=this.gl;if(!t||!e)return;t.deleteVertexArray(e.vao),t.deleteBuffer(e.posBuf),t.deleteBuffer(e.nrmBuf),t.deleteBuffer(e.colBuf),t.deleteBuffer(e.lookBuf)}deleteBatch(e){if(!e)return;this.deleteSubBatch(e.opaque),this.deleteSubBatch(e.translucent)}clearParts(){for(let e of this.partBatches)this.deleteBatch(e);if(this.partBatches=[],this.packed="no",this.moving)this.moving.stale=!0;if(this.relief?.any){for(let e of this.relief.of.high)e.fill(0);this.relief.any=!1}}fit(){this.setView("fit")}setView(e){let t=35*Math.PI/180,r=this.canvas.getBoundingClientRect(),i=r.width>1&&r.height>1?r.width/r.height:1,n=i<1?Math.atan(Math.tan(t*0.5)*i):t*0.5;this.dist=this.radius/Math.sin(n)*1.18,this.target=[this.center[0],this.center[1],this.center[2]];let{yaw:a,pitch:o}=oe(e);this.yaw=a,this.pitch=o,this.scheduleDraw()}snapPng(){if(!this.shownAt)this.draw(performance.now());return new Promise((e)=>{this.canvas.toBlob((t)=>e(t),"image/png")})}scheduleDraw(){if(this.dirty)return;this.dirty=!0,this.rafId=requestAnimationFrame((e)=>{this.dirty=!1,this.rafId=0;let t=this.draw(e);if(this.settle(t),t)this.scheduleDraw()})}tracer=null;packed="no";packJob=0;stillAt=0;traceRaf=0;shownAt=0;traceMode="auto";cam=null;setTracing(e){this.traceMode=e,this.stopTrace(),this.scheduleDraw()}tracingNow(){return this.traceMode==="on"||this.traceMode==="auto"&&!this.slow&&!this.noTracer&&!this.tracer?.broken}traced(){return this.shownAt&&this.tracer?this.tracer.count/this.tracer.samples:0}stopTrace(){if(this.traceRaf)cancelAnimationFrame(this.traceRaf),this.traceRaf=0;if(this.shownAt)this.cbs.onTraced?.(0);this.shownAt=0,this.stillAt=0,this.tracing=!1,this.drawnCount=-1}settle(e){if(this.stopTrace(),!this.gl||e||this.traceMode==="off"||this.wireMode!=="off"||this.shadeMode!=="studio"||!this.boardBatch)return;if(this.slow&&this.traceMode==="auto"||this.noTracer||!this.gl.getExtension("EXT_color_buffer_float"))return;this.stillAt=performance.now(),this.traceRaf=requestAnimationFrame(this.traceStep)}gotPack(e){this.tracer?.setScene(e)}slow=!1;noTracer=!1;gone=!1;traceStep=(e)=>{this.traceRaf=0;let t=this.gl,r=this.cam;if(!t||!r||this.pointers.size&&this.stillAt+200>e){this.traceRaf=requestAnimationFrame(this.traceStep);return}if(e-this.stillAt<180){this.traceRaf=requestAnimationFrame(this.traceStep);return}let i=this.tracer;if(!i){import(["","assets","trace3d.js"].join("/")).then((a)=>{if(!this.gone&&!this.tracer)this.tracer=new a.Tracer(t);this.traceRaf||=requestAnimationFrame(this.traceStep)},()=>{this.noTracer=!0,this.cbs.onTraced?.(0)});return}if(i.broken)return;if(this.packed==="no"){let n=0,a=[this.boardBatch,...this.partBatches].map((o)=>{let s=o.refs?.length??0,c={...o.kept,first:o===this.boardBatch?-1:n,each:s?o.kept.colors.length/s:0};return n+=s,c});this.packed="asked",i.setScene(null),this.packJob=this.nextJobId++,this.worker?.postMessage({id:this.packJob,kind:"trace",key:this.activeKey,batches:a})}if(this.packed==="yes"&&i.ready){if(!this.tracing){let n=this.seenFrom(r.eye[2]),[a,o]=this.reach;i.look({...r,tan:re,width:this.canvas.width,height:this.canvas.height,table:n>0?a[2]-0.05:o[2]+0.05,side:n,rig:this.rigs[n>0?0:1],...this.backdrop(),lens:this.dist*0.0022,focus:this.dist,heat:this.film?(s)=>{this.putHeat(t,s,!0),t.uniform1f(t.getUniformLocation(s,"uHeatHalf"),this.relief?.of.half??0)}:void 0}),this.tracing=!0}if(i.step(e)){if(this.traceMode==="auto"&&i.count>=2&&i.pace>600){this.slow=!0,this.cbs.onTraced?.(0);return}let n=i.count;if(n>=4&&(n<=16||n%8===0))this.shownAt||=e}if(this.shownAt){let n=Math.min(1,(e-this.shownAt)/350);if(n<1||i.count!==this.drawnCount){if(n<1)this.draw(e);i.show(n),this.drawnCount=n<1?-1:i.count,this.cbs.onTraced?.(this.traced())}if(i.count>=i.samples&&n>=1)return}}this.traceRaf=requestAnimationFrame(this.traceStep)};drawnCount=-1;tracing=!1;drawSubBatch(e){if(!e||!this.gl)return;if(this.film){let t=0,i=this.partBatches.find((n)=>n.opaque===e||n.translucent===e||(t+=n.refs?.length??0,!1))?.refs?.length??0;this.gl.uniform2i(this.uPart,t,i?e.vertCount/i:0)}this.gl.bindVertexArray(e.vao),this.gl.drawArrays(this.gl.TRIANGLES,0,e.vertCount)}draw(e){let t=this.gl;if(!t||!this.prog)return!1;let r=this.canvas.getBoundingClientRect(),i=Math.max(1,Math.round(r.width)),n=Math.max(1,Math.round(r.height)),a=Math.min(window.devicePixelRatio||1,2),o=Math.round(i*a),s=Math.round(n*a);if(this.canvas.width!==o||this.canvas.height!==s)this.canvas.width=o,this.canvas.height=s;if(!this.boardBatch&&this.partBatches.length===0)return t.viewport(0,0,o,s),!1;let c=Math.cos(this.pitch),d=Math.sin(this.pitch),u=Math.cos(this.yaw),l=Math.sin(this.yaw),h=[this.target[0]+this.dist*c*l,this.target[1]-this.dist*c*u,this.target[2]+this.dist*d],b=Ae([this.target[0]-h[0],this.target[1]-h[1],this.target[2]-h[2]]),y=Math.abs(b[2])>0.99?[0,1,0]:[0,0,1],p=Ae(we(b,y)),f=we(p,b),m=new Float32Array([p[0],f[0],-b[0],0,p[1],f[1],-b[1],0,p[2],f[2],-b[2],0,-te(p,h),-te(f,h),te(b,h),1]);this.cam={eye:h,right:p,up:f,fwd:b};let g=Math.max(0.01,this.dist*0.01),A=Math.max(this.dist*12,this.radius*24),v=ze(35*Math.PI/180,o/s,g,A),E=We(v,m),T=!1,L=[],S=[];for(let P of this.partBatches){let C=e-P.fadeStartMs,_=P.fadeStartMs===0?1:Math.min(1,Math.max(0,C/300));if(_<1){if(T=!0,_>0)S.push({batch:P,fade:_})}else L.push(P)}this.keepUp(e);let R=this.prog,F=this.wireMode==="off"&&this.shadeMode==="studio"?this.moves():null,[U,w]=this.reach,x=this.seenFrom(h[2]),M={mvp:E,eye:h,right:p,up:f,fwd:b,tan:re,near:g,far:A,width:o,height:s,low:U,high:w,side:x,table:x>0?U[2]-0.05:w[2]+0.05,rig:this.rigs[x>0?0:1],...this.backdrop()},ie=(P,C)=>{t.useProgram(R);let _=(k)=>t.getUniformLocation(R,k);if(t.uniformMatrix4fv(this.uMvp,!1,P),t.uniform3f(this.uEye,h[0],h[1],C?2*M.table-h[2]:h[2]),t.uniform3f(this.uRight,p[0],p[1],p[2]),t.uniform3f(this.uUp,f[0],f[1],f[2]),t.uniform3f(this.uFwd,b[0],b[1],C?-b[2]:b[2]),t.uniform1i(this.uWireMode,this.wireMode==="only"?2:this.wireMode==="overlay"?1:0),t.uniform1f(this.uPixel,2*re/s),t.uniform1i(this.uShadeMode,this.shadeMode==="normals"?2:this.shadeMode==="clay"?1:0),t.uniform1i(_("uDirect"),F?0:1),X(t,R,M.rig,x),t.uniform3fv(_("uFalls"),M.rig.falls),t.uniform1fv(_("uLampWide"),O.map((k)=>(k.half[0]+k.half[1])/2)),t.uniform1i(_("uShadow"),4),t.uniform1i(_("uShadowFar"),5),F?.putShadows(R),this.putRelief(t,R),this.putHeat(t,R),t.enable(t.DEPTH_TEST),t.depthMask(!0),t.disable(t.BLEND),t.uniform1f(this.uFade,1),this.boardBatch)this.drawSubBatch(this.boardBatch.opaque);for(let k of L)this.drawSubBatch(k.opaque);if(t.colorMask(!1,!1,!1,!1),t.depthMask(!0),t.depthFunc(t.LESS),t.disable(t.BLEND),t.uniform1f(this.uFade,1),this.boardBatch)this.drawSubBatch(this.boardBatch.translucent);for(let k of L)this.drawSubBatch(k.translucent);if(t.colorMask(!0,!0,!0,!0),t.depthMask(!1),t.depthFunc(t.LEQUAL),t.enable(t.BLEND),this.boardBatch)this.drawSubBatch(this.boardBatch.translucent);for(let k of L)this.drawSubBatch(k.translucent);t.depthFunc(t.LESS);for(let{batch:k,fade:Me}of S)t.uniform1f(this.uFade,Me),this.drawSubBatch(k.opaque),this.drawSubBatch(k.translucent);t.depthMask(!0),t.bindVertexArray(null)};if(F)return F.shadows(M,{opaque:()=>{for(let P of[this.boardBatch,...this.partBatches])this.drawPlain(P?.opaque)}}),F.frame(M,ie),T;if(t.viewport(0,0,o,s),t.depthMask(!0),t.clear(t.DEPTH_BUFFER_BIT),this.bgProg&&this.bgVao){t.disable(t.DEPTH_TEST),t.disable(t.BLEND),t.depthMask(!1),t.useProgram(this.bgProg);let P=this.lightTheme?Ge:Ce,C=this.lightTheme?Oe:Ie;t.uniform3f(this.uBgTop,P[0],P[1],P[2]),t.uniform3f(this.uBgBot,C[0],C[1],C[2]),t.bindVertexArray(this.bgVao),t.drawArrays(t.TRIANGLE_STRIP,0,4),t.bindVertexArray(null)}return ie(E,!1),T}keepUp(e){let t=e-this.lastDraw;if(this.lastDraw=e,!this.pointers.size||t>1000||!this.moving){this.late=0;return}if(this.late=t>45?this.late+1:Math.max(0,this.late-1),this.late<10)return;if(this.late=0,this.moving.rich)this.moving.rich=!1;else if(this.moving.destroy(),this.moving=null,this.relief)this.relief.stale=!0}lastDraw=0;late=0;rigs=[Y(1),Y(-1)];reach=[[0,0,0],[0,0,0]];seenFrom(e){return e<(this.reach[0][2]+this.reach[1][2])/2?-1:1}backdrop(){let e=(t)=>le([t>>16&255,t>>8&255,t&255].map((r)=>r/255));return this.lightTheme?{top:e(16119544),bottom:e(14804201)}:{top:e(5067614),bottom:e(3488323)}}moving;moves(){if(this.moving===void 0)try{this.moving=this.gl&&K.able(this.gl)?new K(this.gl):null}catch(e){console.warn("3D view: plain light only",e),this.moving=null}return this.moving}changed(e){if(this.packed="no",this.moving)this.moving.stale=!0;if(!e){this.reach=[[1/0,1/0,1/0],[-1/0,-1/0,-1/0]];return}let[t,r]=this.reach;for(let i=0;i<e.length;i++){let n=i%3,a=e[i];if(a<t[n])t[n]=a;if(a>r[n])r[n]=a}}drawPlain(e){if(!e||!this.gl)return;this.gl.bindVertexArray(e.vao),this.gl.drawArrays(this.gl.TRIANGLES,0,e.vertCount)}onPointerDown=(e)=>{if(this.canvas.setPointerCapture(e.pointerId),this.pointers.set(e.pointerId,{x:e.clientX,y:e.clientY,button:e.button,shift:e.shiftKey}),this.pointers.size===2){let[t,r]=Array.from(this.pointers.values());this.pinchDist=Math.hypot(r.x-t.x,r.y-t.y)||1}};onPointerMove=(e)=>{let t=this.pointers.get(e.pointerId);if(!t)return;let r=e.clientX-t.x,i=e.clientY-t.y;if(t.x=e.clientX,t.y=e.clientY,this.pointers.size===2){let[n,a]=Array.from(this.pointers.values()),o=Math.hypot(a.x-n.x,a.y-n.y)||1;if(this.pinchDist>0)this.dist=Math.max(Math.min(this.radius*0.015,0.5),Math.min(this.radius*20,this.dist*(this.pinchDist/o)));this.pinchDist=o,this.cbs.onUserMove?.(),this.scheduleDraw();return}if(t.button===2||t.button===1||t.shift){let n=this.dist*0.0014,a=Math.cos(this.yaw),o=Math.sin(this.yaw);this.target[0]-=r*a*n,this.target[1]-=r*o*n,this.target[2]+=i*n}else this.yaw+=r*0.008,this.pitch=Math.max(-Math.PI*0.49,Math.min(Math.PI*0.49,this.pitch+i*0.008));this.cbs.onUserMove?.(),this.scheduleDraw()};onPointerUp=(e)=>{if(this.pointers.delete(e.pointerId),this.pointers.size<2)this.pinchDist=0};onWheel=(e)=>{e.preventDefault();let t=e.deltaY<0?0.8620689655172414:1.16;this.dist=Math.max(Math.min(this.radius*0.015,0.5),Math.min(this.radius*20,this.dist*t)),this.cbs.onUserMove?.(),this.scheduleDraw()};onDblClick=()=>{this.fit()};onContextMenu=(e)=>{e.preventDefault()};destroy(){if(this.rafId)cancelAnimationFrame(this.rafId);if(this.gone=!0,this.stopTrace(),this.tracer?.destroy(),this.moving?.destroy(),this.resizeObs.disconnect(),this.canvas.removeEventListener("pointerdown",this.onPointerDown),this.canvas.removeEventListener("pointermove",this.onPointerMove),this.canvas.removeEventListener("pointerup",this.onPointerUp),this.canvas.removeEventListener("pointercancel",this.onPointerUp),this.canvas.removeEventListener("wheel",this.onWheel),this.canvas.removeEventListener("dblclick",this.onDblClick),this.canvas.removeEventListener("contextmenu",this.onContextMenu),this.deleteBatch(this.boardBatch),this.clearParts(),this.gl){if(this.bgVao)this.gl.deleteVertexArray(this.bgVao);if(this.bgProg)this.gl.deleteProgram(this.bgProg);if(this.prog)this.gl.deleteProgram(this.prog)}this.worker?.terminate(),this.canvas.remove()}}export{He as Solid3DViewer};
