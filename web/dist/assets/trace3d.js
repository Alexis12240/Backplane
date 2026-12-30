var ae=[{at:[-0.86,-0.02,0.62],half:[0.36,0.3],light:[12.4,11.7,10.7]},{at:[0.86,0.3,0.4],half:[0.12,0.52],light:[4.6,5.4,6.4]},{at:[-0.25,0.95,0.2],half:[0.8,0.09],light:[3.4,3.6,4]},{at:[-0.3,0.66,0.6],half:[0.42,0.24],light:[0.8,0.86,0.95]},{at:[0.1,-0.55,0.9],half:[0.34,0.16],light:[2.2,2.2,2.2]}],D={over:[0.36,0.39,0.44],side:[0.16,0.175,0.2],under:[0.1,0.1,0.105]},k=ae.length;var ee=`
uniform vec3 uLampAt[${k}];
uniform vec4 uLampRight[${k}];
uniform vec4 uLampUp[${k}];
uniform vec3 uLampLight[${k}];
uniform float uSide; 
float soften(vec2 q) { float r = max(0.0, 1.0 - dot(q, q) * 0.5); return 0.45 + 0.75 * r * r; }
vec3 room(vec3 d) {
float z = d.z * uSide;
vec3 side = vec3(${D.side.join(", ")});
return z > 0.0 ? mix(side, vec3(${D.over.join(", ")}), z) : mix(side, vec3(${D.under.join(", ")}), min(1.0, -z * 2.0));
}
vec4 lampAt(int i, vec3 d) {
float c = dot(d, uLampAt[i]);
if (c <= 0.05) return vec4(0.0);
vec2 q = vec2(dot(d, uLampRight[i].xyz) / uLampRight[i].w, dot(d, uLampUp[i].xyz) / uLampUp[i].w) / c;
if (max(abs(q.x), abs(q.y)) > 1.0) return vec4(0.0);
return vec4(uLampLight[i] * soften(q), 1.0 / (4.0 * uLampRight[i].w * uLampUp[i].w * c * c * c));
}
`;function te(r,e,t,a){let o=(h)=>r.getUniformLocation(e,h);r.uniform3fv(o("uLampAt"),t.at),r.uniform4fv(o("uLampRight"),t.right),r.uniform4fv(o("uLampUp"),t.up),r.uniform3fv(o("uLampLight"),t.light),r.uniform1f(o("uSide"),a)}var z={gold:[1,0.737,0.363],copper:[0.952,0.63,0.519],aluminium:[0.907,0.916,0.922],steel:[0.531,0.514,0.494],tin:[0.828,0.828,0.828]},S=(r)=>((r-1)/(r+1))**2,E=(r)=>`vec3(${r.map((e)=>e.toFixed(3)).join(", ")})`,re=[0.9,0.76,0.62],ie=`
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
if (hi - lo > hi * 0.18) return c.g > c.r * 0.55 ? ${E(z.gold)} : ${E(z.copper.map((r,e)=>r*re[e]))};
return rough > 0.40 ? ${E(z.steel)} : rough > 0.33 ? ${E(z.aluminium)} : ${E(z.tin)};
}
Skin skinOf(vec4 col, uint look) {
Skin s;
vec3 c = col.rgb;
s.base = c; s.metal = 0.0; s.rough = 0.55; s.coat = 0.0; s.grain = 0.0; s.through = 0.0; s.f0 = ${S(1.52).toFixed(4)}; s.mask = 0.0; s.soft = 0.0;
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
s.f0 = ceramic ? ${S(1.77).toFixed(4)} : ${S(1.585).toFixed(4)};
s.soft = s.grain < 0.9 ? (ceramic ? 0.10 : 0.22) * smoothstep(0.03, 0.30, hi) : 0.0;
}
return s;
}
if (col.a < 0.999 && lo < 0.85) { s.mask = col.a; s.rough = 0.24; s.coat = 1.0; return s; }
if (lo > 0.80) { s.rough = 0.62; return s; } 
bool gold = c.r > 0.18 && c.g > c.r * 0.50 && c.g < c.r * 1.02 && c.b < c.g * 0.50;
bool copper = c.r > 0.22 && c.g > c.r * 0.22 && c.g <= c.r * 0.50 && c.b < c.g * 0.50;
bool grey = hi - lo < hi * 0.16 && lo > 0.18;
if (gold || copper || grey) { s.metal = 1.0; s.rough = gold ? 0.20 : 0.26; s.base = gold ? ${E(z.gold)} : copper ? ${E(z.copper.map((r,e)=>r*re[e]))} : ${E(z.tin)}; return s; }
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
`;var V=3072;var O=(r,e,t)=>{let a=Math.abs(r)+Math.abs(e)+Math.abs(t)||1,o=r/a,h=e/a;if(t<0){let n=(1-Math.abs(h))*(o>=0?1:-1);h=(1-Math.abs(o))*(h>=0?1:-1),o=n}let i=(n)=>Math.max(0,Math.min(65535,Math.round((n*0.5+0.5)*65535)));return(i(h)<<16|i(o))>>>0};function he(r){let e=r.reduce((f,s)=>f+s.colors.length,0),t=new Float32Array(e*6),a=new Float32Array(e*3),o=new Uint32Array(e),h=new Uint32Array(e),i=0;r.forEach((f,s)=>{for(let c=0;c<f.colors.length;c++,i++){o[i]=s,h[i]=c;for(let u=0;u<3;u++){let p=f.positions[c*9+u],m=f.positions[c*9+3+u],x=f.positions[c*9+6+u],v=Math.min(p,m,x),U=Math.max(p,m,x);t[i*6+u]=v,t[i*6+3+u]=U,a[i*3+u]=(v+U)/2}}});let n=Uint32Array.from({length:e},(f,s)=>s),d=new Float32Array(Math.max(2,2*e)*8),R=1,q=(f,s)=>{let c=[1/0,1/0,1/0,-1/0,-1/0,-1/0];for(let u=f;u<s;u++){let p=n[u]*6;for(let m=0;m<3;m++){if(t[p+m]<c[m])c[m]=t[p+m];if(t[p+3+m]>c[3+m])c[3+m]=t[p+3+m]}}return c},I=(f,s=0)=>{let c=f[s+3]-f[s],u=f[s+4]-f[s+1],p=f[s+5]-f[s+2];return c<0?0:c*u+u*p+p*c},G=[[0,0,e,0]],y=new Float32Array(96),A=new Uint32Array(16),C=new Float32Array(16);while(G.length){let[f,s,c,u]=G.pop(),p=e?q(s,c):[0,0,0,0,0,0],m=f*8;if(d.set([p[0],p[1],p[2],s,p[3],p[4],p[5],c-s],m),c-s<=3)continue;let x=[1/0,1/0,1/0],v=[-1/0,-1/0,-1/0];for(let w=s;w<c;w++)for(let T=0;T<3;T++){let F=a[n[w]*3+T];if(F<x[T])x[T]=F;if(F>v[T])v[T]=F}let U=I(p)*(c-s),N=-1,J=0;if(u<40)for(let w=0;w<3;w++){let T=v[w]-x[w];if(!(T>0.000001))continue;A.fill(0);for(let l=0;l<16;l++)y.fill(1/0,l*6,l*6+3),y.fill(-1/0,l*6+3,l*6+6);let F=16/T*0.9999;for(let l=s;l<c;l++){let g=n[l],b=(a[g*3+w]-x[w])*F|0;A[b]++;for(let L=0;L<3;L++){if(t[g*6+L]<y[b*6+L])y[b*6+L]=t[g*6+L];if(t[g*6+3+L]>y[b*6+3+L])y[b*6+3+L]=t[g*6+3+L]}}let B=(l,g)=>{for(let b=0;b<3;b++)l[b]=Math.min(l[b],y[g*6+b]),l[3+b]=Math.max(l[3+b],y[g*6+3+b])},P=[1/0,1/0,1/0,-1/0,-1/0,-1/0],Q=[...P];for(let l=15,g=0;l>0;l--)B(P,l),g+=A[l],C[l]=g?I(P)*g:0;for(let l=0,g=0;l<15;l++){B(Q,l),g+=A[l];let b=I(Q)*g+C[l+1]+I(p)*0.5;if(g&&g<c-s&&b<U)U=b,N=w,J=x[w]+(l+1)/F}}let _=s;if(N>=0){let w=16/(v[N]-x[N])*0.9999,T=Math.round((J-x[N])*w);for(let F=s,B=c;F<B;)if(((a[n[F]*3+N]-x[N])*w|0)<T)F++,_=F;else{let P=n[F];n[F]=n[--B],n[B]=P}}else if(c-s<=8)continue;if(_<=s||_>=c)_=s+c>>1;d[m+3]=R,d[m+7]=0,G.push([R,s,_,u+1],[R+1,_,c,u+1]),R+=2}let H=(f)=>Math.max(1,Math.ceil(f/3072)),X=H(R*2),j=H(e*3),K=H(e),Y=new Float32Array(X*3072*4),M=new Float32Array(j*3072*4),Z=new Uint32Array(K*3072*4);Y.set(d.subarray(0,R*8));for(let f=0;f<e;f++){let s=r[o[n[f]]],c=h[n[f]],u=c*9,{positions:p,normals:m}=s,x=f*12;for(let v=0;v<3;v++)M[x+v]=p[u+v],M[x+4+v]=p[u+3+v]-p[u+v],M[x+8+v]=p[u+6+v]-p[u+v];M[x+3]=s.looks?.[c]??0,M[x+7]=s.first<0?-1:s.first+(s.each?c/s.each|0:0),Z.set([O(m[u],m[u+1],m[u+2]),O(m[u+3],m[u+4],m[u+5]),O(m[u+6],m[u+7],m[u+8]),s.colors[c]],f*4)}return{tris:e,wide:3072,nodes:Y,nodeRows:X,tri:M,triRows:j,attr:Z,attrRows:K,low:[d[0],d[1],d[2]],high:[d[4],d[5],d[6]]}}var W=`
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
`;var oe=256,se=`#version 300 es
void main() { gl_Position = vec4(float((gl_VertexID & 1) * 4 - 1), float((gl_VertexID & 2) * 2 - 1), 0.0, 1.0); }
`,ne=`#version 300 es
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
uniform bool uHeatOn;
uniform sampler2D uHeat, uShades, uPartHeat;
uniform vec4 uHeatAt;
uniform vec3 uHeatMix;
uniform float uHeatHalf;
layout(location = 0) out vec4 outSum;   
layout(location = 1) out vec4 outBase;  
layout(location = 2) out vec4 outFace;  
const float PI = 3.14159265;
${ee}
${ie}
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
vec2 rnd() {
int d = dims++;
if (d < 8) { uvec2 h = pcg(seed + uvec2(d * 7919, d * 104729)); return fract(vec2(h >> 8) / 16777216.0 + float(uAt) * STEP[d]); }
uvec2 h = pcg(seed + uvec2(uint(uAt) * 65537u + uint(d), uint(d) * 7919u + uint(uAt)));
return vec2(h >> 8) / 16777216.0;
}
ivec2 texel(int i) { return ivec2(i % ${V}, i / ${V}); }
float boxAt(vec3 o, vec3 inv, vec3 lo, vec3 hi, float far) {
vec3 a = (lo - o) * inv, b = (hi - o) * inv, n = min(a, b), f = max(a, b);
float t0 = max(max(n.x, n.y), max(n.z, 0.0)), t1 = min(min(f.x, f.y), min(f.z, far));
return t1 >= t0 ? t0 : 1e30;
}
struct Hit { float t; int tri; vec2 uv; };
int stack[64];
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
${W}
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
float seenFar = 0.0, solid = 0.0, chance = 0.0; 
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
if (free < h.t) { 
o += d * free; way *= exp(-thick * free);
vec2 r = rnd(); int i = min(int(r.x * float(${k})), ${k-1}); vec2 q = rnd() * 2.0 - 1.0;
vec3 L = normalize(uLampAt[i] + uLampRight[i].xyz * q.x * uLampRight[i].w + uLampUp[i].xyz * q.y * uLampUp[i].w);
vec4 lamp = lampAt(i, L);
if (lamp.w > 0.0) { vec3 clear = vec3(1.0); walk(o, L, 1e6, true, clear); sum += way * clear * lamp.rgb * float(${k}) / (lamp.w * 4.0 * PI); }
d = anyWay(rnd()); spent = true;
if (max(way.r, max(way.g, way.b)) < 0.02) break;
continue;
}
way *= exp(-thick * h.t);
}
if (h.tri < 0 && !table) {
if (first || offTable) { sum += way * backdrop; break; }
vec3 l = room(d);
for (int i = 0; i < ${k}; i++) { vec4 lamp = lampAt(i, d); if (lamp.w > 0.0 && !spent) l += lamp.rgb * (chance > 0.0 ? mis(chance, lamp.w / float(${k})) : 1.0); }
sum += way * (turns > 1 ? min(l, vec3(4.0)) : l);
break;
}
Skin s; vec3 p, N, G;
int row = -1; bool part = false;
if (table) {
p = o + d * down; N = G = vec3(0.0, 0.0, uSide);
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
s.f0 = mix(s.f0, 0.012, hot.a); s.rough = mix(s.rough, max(s.rough, 0.4), hot.a); 
}
if (dot(N, V) < 0.02) N = normalize(N + V * (0.02 - dot(N, V)));
float nv = max(dot(N, V), 1e-3);
if (first) {
seenFace = N; seenFar = h.tri >= 0 && !table ? h.t : down; solid = 1.0;
seenBase = table ? backdrop : s.metal > 0.5 ? vec3(0.7) : clamp(s.base, vec3(0.03), vec3(1.0));
}
if (s.through > 0.0) { 
float n = inside ? 1.52 : 1.0 / 1.52;
vec3 H = facet(N, V, s.rough, rnd());
float c = max(dot(V, H), 0.0), sin2 = n * n * (1.0 - c * c);
float F = sin2 >= 1.0 ? 1.0 : schlick(${S(1.52).toFixed(4)}, inside ? sqrt(1.0 - sin2) : c);
float often = first ? max(F, 0.35) : F; 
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
vec3 mirror = mix(vec3(s.f0), s.base, s.metal);
float Fc = s.coat * schlick(${S(1.52).toFixed(4)}, nv);
float Fs = lum(schlick3(mirror, nv));
float pick = rnd().x, pc = s.coat > 0.0 ? max(Fc, 0.12 * s.coat) : 0.0, ps = (1.0 - pc) * (s.metal > 0.5 ? 1.0 : clamp(Fs / (Fs + lum(s.base) * (1.0 - s.metal)), 0.12, 0.88)), pd = 1.0 - pc - ps;
if (s.mask > 0.0) { ps = 0.0; pd = 1.0 - pc; }
if (table) { ps = Fs * 0.55; pd = 1.0 - ps; }
int lobe = pick < pc ? 0 : pick < pc + ps ? 1 : 2;
float rough = lobe == 0 ? (s.mask > 0.0 ? s.rough : 0.12 + 0.3 * s.rough * s.rough) : s.rough;
float under = 1.0 - Fc;
if (lobe == 2) {
way *= under / pd;
if (table) way *= 1.0 - 0.55 * Fs; 
else if (s.mask > 0.0) {
if (rnd().x > s.mask) { o = p - G * eps; continue; } 
} else way *= 1.0 - schlick(s.f0, nv);
way *= s.base;
if (s.soft > 0.0 && turns == 0) { 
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
if (!(table && lobe == 1)) {
vec2 r = rnd(); int i = min(int(r.x * float(${k})), ${k-1}); vec2 q = rnd() * 2.0 - 1.0;
vec3 L = normalize(uLampAt[i] + uLampRight[i].xyz * q.x * uLampRight[i].w + uLampUp[i].xyz * q.y * uLampUp[i].w);
vec4 lamp = lampAt(i, L);
float nl = dot(N, L);
if (lamp.w > 0.0 && nl > 0.0 && dot(G, L) > 0.0) {
float pdfL = lamp.w / float(${k}), pdfB; vec3 f;
if (lobe == 2) { pdfB = nl / PI; f = vec3(pdfB); }
else { vec2 g = ggx(N, V, L, rough); pdfB = g.y; float vh = dot(V, normalize(V + L)); f = g.x * (lobe == 0 ? vec3(s.coat * schlick(${S(1.52).toFixed(4)}, vh)) : schlick3(mirror, vh)); }
vec3 c = way * f * lamp.rgb * mis(pdfL, pdfB) / pdfL;
if (max(c.r, max(c.g, c.b)) > 1e-4) {
vec3 clear = vec3(1.0); walk(from, L, 1e6, true, clear);
c *= clear;
sum += turns > 0 ? min(c, vec3(5.0)) : c;
}
}
}
offTable = table && lobe == 1 && first;
if (lobe == 2) { d = bounced(N, rnd()); chance = max(dot(N, d), 1e-4) / PI; }
else {
vec3 H = facet(N, V, rough, rnd());
d = reflect(-V, H);
vec2 g = ggx(N, V, d, rough);
if (g.y <= 0.0) break;
way *= g.x / g.y * (lobe == 0 ? vec3(s.coat * schlick(${S(1.52).toFixed(4)}, dot(V, H))) : schlick3(mirror, dot(V, H)));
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
`,ce=`#version 300 es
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
for (int y = -1; y <= 1; y++) for (int x = -1; x <= 1; x++) { vec4 q = texelFetch(uSum, clamp(p + ivec2(x, y), ivec2(0), top), 0); float l = lum(q.rgb); m += max(q.a - l * l, 0.0) / 9.0; }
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
`,ue=`#version 300 es
precision highp float;
uniform sampler2D uSum, uBase;
uniform float uIn;
out vec4 outColor;
${W}
void main() {
ivec2 p = ivec2(gl_FragCoord.xy);
vec3 c = texelFetch(uSum, p, 0).rgb * (texelFetch(uBase, p, 0).rgb + 0.04);
float d = fract(52.9829189 * fract(dot(vec2(p), vec2(0.06711056, 0.00583715)))) - 0.5;
outColor = vec4(toned(c) + d / 255.0, uIn);
}
`;class le{gl;count=0;samples=oe;prog;vao;scene=null;sums=null;wash=null;size=[0,0];view=null;tile=0;side=128;wait=null;pace=0;begun=0;constructor(r){this.gl=r;r.getExtension("KHR_parallel_shader_compile"),this.vao=r.createVertexArray(),this.prog={trace:this.start(ne),clean:this.start(ce),show:this.start(ue)}}start(r){let e=this.gl,t=e.createProgram();for(let[a,o]of[[e.VERTEX_SHADER,se],[e.FRAGMENT_SHADER,r]]){let h=e.createShader(a);e.shaderSource(h,o),e.compileShader(h),e.attachShader(t,h),e.deleteShader(h)}return e.linkProgram(t),t}state="making";get ready(){if(this.state==="making"){let r=this.gl,e=r.getExtension("KHR_parallel_shader_compile"),t=Object.values(this.prog);if(e&&!t.every((o)=>r.getProgramParameter(o,e.COMPLETION_STATUS_KHR)))return!1;let a=t.find((o)=>!r.getProgramParameter(o,r.LINK_STATUS));if(this.state=a?"bad":"good",a)console.warn("3D view: the traced picture is not available here",r.getProgramInfoLog(a),...(r.getAttachedShaders(a)??[]).map((o)=>r.getShaderInfoLog(o)))}return this.state==="good"}get broken(){return this.state==="bad"}tex(r,e,t,a,o,h){let i=this.gl,n=i.createTexture();i.activeTexture(i.TEXTURE8),i.bindTexture(i.TEXTURE_2D,n);for(let d of[i.TEXTURE_MIN_FILTER,i.TEXTURE_MAG_FILTER])i.texParameteri(i.TEXTURE_2D,d,i.NEAREST);for(let d of[i.TEXTURE_WRAP_S,i.TEXTURE_WRAP_T])i.texParameteri(i.TEXTURE_2D,d,i.CLAMP_TO_EDGE);return i.texImage2D(i.TEXTURE_2D,0,t,r,e,0,a,o,h),n}setScene(r){let e=this.gl;if(this.scene)for(let t of Object.values(this.scene))e.deleteTexture(t);this.scene=r&&Math.max(r.nodeRows,r.triRows,r.attrRows)<=e.getParameter(e.MAX_TEXTURE_SIZE)?{nodes:this.tex(r.wide,r.nodeRows,e.RGBA32F,e.RGBA,e.FLOAT,r.nodes),tri:this.tex(r.wide,r.triRows,e.RGBA32F,e.RGBA,e.FLOAT,r.tri),attr:this.tex(r.wide,r.attrRows,e.RGBA32UI,e.RGBA_INTEGER,e.UNSIGNED_INT,r.attr)}:null,this.restart()}get hasScene(){return!!this.scene}frame(r,e,t){let a=this.gl,o=t.map((i)=>this.tex(r,e,i,a.RGBA,a.FLOAT,null)),h=a.createFramebuffer();return a.bindFramebuffer(a.FRAMEBUFFER,h),o.forEach((i,n)=>a.framebufferTexture2D(a.FRAMEBUFFER,a.COLOR_ATTACHMENT0+n,a.TEXTURE_2D,i,0)),a.drawBuffers(t.map((i,n)=>a.COLOR_ATTACHMENT0+n)),a.bindFramebuffer(a.FRAMEBUFFER,null),{fbo:h,tex:o}}free(){for(let r of[...this.sums??[],...this.wash??[]]){this.gl.deleteFramebuffer(r.fbo);for(let e of r.tex)this.gl.deleteTexture(e)}this.sums=this.wash=null}restart(){this.count=0,this.tile=0,this.begun=0}look(r){this.view=r,this.restart()}put(r,e,t,a){let o=this.gl;o.activeTexture(o.TEXTURE0+e),o.bindTexture(o.TEXTURE_2D,a),o.uniform1i(o.getUniformLocation(r,t),e)}quad(){let r=this.gl;r.bindVertexArray(this.vao),r.drawArrays(r.TRIANGLES,0,3),r.bindVertexArray(null)}step(r){let e=this.gl,t=this.view,a=this.scene;if(!t||!a||!this.ready||this.count>=oe)return!1;if(this.wait){if(e.clientWaitSync(this.wait.sync,0,0)===e.TIMEOUT_EXPIRED)return!1;e.deleteSync(this.wait.sync);let A=r-this.wait.since;if(this.wait=null,this.tile===0)this.side=Math.max(64,Math.min(4096,Math.round(this.side*(A<20?1.5:A>45?0.7:1))))}if(!this.sums||this.size[0]!==t.width||this.size[1]!==t.height){this.free(),this.size=[t.width,t.height];let y=[e.RGBA32F,e.RGBA16F,e.RGBA16F];this.sums=[this.frame(t.width,t.height,y),this.frame(t.width,t.height,y)],this.wash=[this.frame(t.width,t.height,[e.RGBA16F]),this.frame(t.width,t.height,[e.RGBA16F])]}if(this.tile===0)this.begun=r,this.cols=Math.ceil(t.width/this.side),this.rows=Math.ceil(t.height/this.side);let o=this.sums[this.count%2],h=this.sums[(this.count+1)%2],i=this.prog.trace,n=(y)=>e.getUniformLocation(i,y);e.useProgram(i),e.disable(e.BLEND),e.disable(e.DEPTH_TEST),e.colorMask(!0,!0,!0,!0),e.bindFramebuffer(e.FRAMEBUFFER,h.fbo),e.viewport(0,0,t.width,t.height),this.put(i,8,"uNodes",a.nodes),this.put(i,9,"uTri",a.tri),this.put(i,10,"uAttr",a.attr),this.put(i,11,"uSum",o.tex[0]),this.put(i,12,"uBase",o.tex[1]),this.put(i,13,"uFace",o.tex[2]);for(let[y,A]of[["uEye",t.eye],["uRight",t.right],["uUp",t.up],["uFwd",t.fwd],["uTop",t.top],["uBottom",t.bottom],["uOpen",t.rig.open]])e.uniform3f(n(y),A[0],A[1],A[2]);e.uniform2f(n("uSize"),t.width,t.height),e.uniform1f(n("uTan"),t.tan),e.uniform1f(n("uTable"),t.table),e.uniform1f(n("uLens"),t.lens),e.uniform1f(n("uFocus"),t.focus),e.uniform1i(n("uAt"),this.count),te(e,i,t.rig,t.side),e.uniform1i(n("uHeatOn"),0),t.heat?.(i);let d=Math.ceil(t.width/this.cols),R=Math.ceil(t.height/this.rows),q=this.tile%this.cols,I=this.rows-1-(this.tile/this.cols|0);e.enable(e.SCISSOR_TEST),e.scissor(q*d,I*R,d,R),this.quad(),e.disable(e.SCISSOR_TEST),e.bindFramebuffer(e.FRAMEBUFFER,null);let G=e.fenceSync(e.SYNC_GPU_COMMANDS_COMPLETE,0);if(G)this.wait={sync:G,since:r};if(e.flush(),++this.tile<this.cols*this.rows)return!1;return this.tile=0,this.count++,this.pace=r-this.begun,!0}cols=1;rows=1;show(r){let e=this.gl,t=this.sums?.[this.count%2],a=this.wash;if(!t||!a||!this.count)return;e.disable(e.BLEND),e.disable(e.DEPTH_TEST),e.viewport(0,0,this.size[0],this.size[1]);let o=this.prog.clean;e.useProgram(o),this.put(o,12,"uBase",t.tex[1]),this.put(o,13,"uFace",t.tex[2]),e.uniform1f(e.getUniformLocation(o,"uCount"),this.count);let h=t.tex[0];for(let n=0;n<5;n++)e.bindFramebuffer(e.FRAMEBUFFER,a[n%2].fbo),this.put(o,11,"uSum",h),e.uniform1i(e.getUniformLocation(o,"uWide"),1<<n),this.quad(),h=a[n%2].tex[0];e.bindFramebuffer(e.FRAMEBUFFER,null);let i=this.prog.show;if(e.useProgram(i),this.put(i,11,"uSum",h),this.put(i,12,"uBase",t.tex[1]),e.uniform1f(e.getUniformLocation(i,"uIn"),r),r<1)e.enable(e.BLEND);this.quad(),e.disable(e.BLEND),e.enable(e.DEPTH_TEST)}destroy(){if(this.setScene(null),this.free(),this.wait)this.gl.deleteSync(this.wait.sync);for(let r of Object.values(this.prog))this.gl.deleteProgram(r);this.gl.deleteVertexArray(this.vao)}}export{le as Tracer};
