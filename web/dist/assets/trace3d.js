var W=[{at:[-0.86,-0.02,0.62],half:[0.36,0.3],light:[12.4,11.7,10.7]},{at:[0.86,0.3,0.4],half:[0.12,0.52],light:[4.6,5.4,6.4]},{at:[-0.25,0.95,0.2],half:[0.8,0.09],light:[3.4,3.6,4]},{at:[-0.3,0.66,0.6],half:[0.42,0.24],light:[0.8,0.86,0.95]},{at:[0.1,-0.55,0.9],half:[0.34,0.16],light:[2.2,2.2,2.2]}],q={over:[0.36,0.39,0.44],side:[0.16,0.175,0.2],under:[0.1,0.1,0.105]},R=W.length,te=(t)=>{let e=Math.hypot(t[0],t[1],t[2])||1;return[t[0]/e,t[1]/e,t[2]/e]},re=(t,e)=>[t[1]*e[2]-t[2]*e[1],t[2]*e[0]-t[0]*e[2],t[0]*e[1]-t[1]*e[0]];function pe(t){let e=W.length,r={at:new Float32Array(e*3),right:new Float32Array(e*4),up:new Float32Array(e*4),light:new Float32Array(e*3),falls:new Float32Array(e*3),open:[0,0,0]};W.forEach((i,a)=>{let c=te([i.at[0],i.at[1],i.at[2]*t]),o=te(re([0,0,1],c)),s=re(c,o);r.at.set(c,a*3),r.right.set([...o,i.half[0]],a*4),r.up.set([...s,i.half[1]],a*4),r.light.set(i.light,a*3);let m=24;for(let w=0;w<m;w++)for(let F=0;F<m;F++){let S=((w+0.5)/m*2-1)*i.half[0],N=((F+0.5)/m*2-1)*i.half[1],d=[0,1,2].map((L)=>c[L]+o[L]*S+s[L]*N),k=Math.hypot(...d),H=4*i.half[0]*i.half[1]/(m*m)/k**3*ce(S/i.half[0],N/i.half[1]),D=Math.max(0,t*d[2]/k);for(let L=0;L<3;L++)r.open[L]+=i.light[L]*H*D/Math.PI,r.falls[a*3+L]+=i.light[L]*H/k}});for(let i=0;i<3;i++){let a=0;for(let c=0;c<64;c++){let o=(c+0.5)/64;a+=(q.side[i]+(q.over[i]-q.side[i])*o)*2*o/64}r.open[i]+=a}return r}var ce=(t,e)=>0.45+0.75*Math.max(0,1-(t*t+e*e)/2)**2,ie=`
uniform vec3 uLampAt[${R}];
uniform vec4 uLampRight[${R}];
uniform vec4 uLampUp[${R}];
uniform vec3 uLampLight[${R}];
uniform float uSide; 
float soften(vec2 q) { float r = max(0.0, 1.0 - dot(q, q) * 0.5); return 0.45 + 0.75 * r * r; }
vec3 room(vec3 d) {
float z = d.z * uSide;
vec3 side = vec3(${q.side.join(", ")});
return z > 0.0 ? mix(side, vec3(${q.over.join(", ")}), z) : mix(side, vec3(${q.under.join(", ")}), min(1.0, -z * 2.0));
}
vec4 lampAt(int i, vec3 d) {
float c = dot(d, uLampAt[i]);
if (c <= 0.05) return vec4(0.0);
vec2 q = vec2(dot(d, uLampRight[i].xyz) / uLampRight[i].w, dot(d, uLampUp[i].xyz) / uLampUp[i].w) / c;
if (max(abs(q.x), abs(q.y)) > 1.0) return vec4(0.0);
return vec4(uLampLight[i] * soften(q), 1.0 / (4.0 * uLampRight[i].w * uLampUp[i].w * c * c * c));
}
`;function oe(t,e,r,i){let a=(c)=>t.getUniformLocation(e,c);t.uniform3fv(a("uLampAt"),r.at),t.uniform4fv(a("uLampRight"),r.right),t.uniform4fv(a("uLampUp"),r.up),t.uniform3fv(a("uLampLight"),r.light),t.uniform1f(a("uSide"),i)}var I={gold:[1,0.737,0.363],copper:[0.952,0.63,0.519],aluminium:[0.907,0.916,0.922],steel:[0.531,0.514,0.494],tin:[0.828,0.828,0.828]},M=(t)=>((t-1)/(t+1))**2,G=(t)=>`vec3(${t.map((e)=>e.toFixed(3)).join(", ")})`,ae=[0.9,0.76,0.62],se=`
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
if (hi - lo > hi * 0.18) return c.g > c.r * 0.55 ? ${G(I.gold)} : ${G(I.copper.map((t,e)=>t*ae[e]))};
return rough > 0.40 ? ${G(I.steel)} : rough > 0.33 ? ${G(I.aluminium)} : ${G(I.tin)};
}
Skin skinOf(vec4 col, uint look) {
Skin s;
vec3 c = col.rgb;
s.base = c; s.metal = 0.0; s.rough = 0.55; s.coat = 0.0; s.grain = 0.0; s.through = 0.0; s.f0 = ${M(1.52).toFixed(4)}; s.mask = 0.0; s.soft = 0.0;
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
s.f0 = ceramic ? ${M(1.77).toFixed(4)} : ${M(1.585).toFixed(4)};
s.soft = s.grain < 0.9 ? (ceramic ? 0.10 : 0.22) * smoothstep(0.03, 0.30, hi) : 0.0;
}
return s;
}
if (col.a < 0.999 && lo < 0.85) { s.mask = col.a; s.rough = 0.24; s.coat = 1.0; return s; }
if (lo > 0.80) { s.rough = 0.62; return s; } 
bool gold = c.r > 0.18 && c.g > c.r * 0.50 && c.g < c.r * 1.02 && c.b < c.g * 0.50;
bool copper = c.r > 0.22 && c.g > c.r * 0.22 && c.g <= c.r * 0.50 && c.b < c.g * 0.50;
bool grey = hi - lo < hi * 0.16 && lo > 0.18;
if (gold || copper || grey) { s.metal = 1.0; s.rough = gold ? 0.20 : 0.26; s.base = gold ? ${G(I.gold)} : copper ? ${G(I.copper.map((t,e)=>t*ae[e]))} : ${G(I.tin)}; return s; }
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
`;var X=3072;var C=(t,e,r)=>{let i=Math.abs(t)+Math.abs(e)+Math.abs(r)||1,a=t/i,c=e/i;if(r<0){let s=(1-Math.abs(c))*(a>=0?1:-1);c=(1-Math.abs(a))*(c>=0?1:-1),a=s}let o=(s)=>Math.max(0,Math.min(65535,Math.round((s*0.5+0.5)*65535)));return(o(c)<<16|o(a))>>>0};function xe(t){let e=t.reduce((h,n)=>h+n.colors.length,0),r=new Float32Array(e*6),i=new Float32Array(e*3),a=new Uint32Array(e),c=new Uint32Array(e),o=0;t.forEach((h,n)=>{for(let u=0;u<h.colors.length;u++,o++){a[o]=n,c[o]=u;for(let l=0;l<3;l++){let v=h.positions[u*9+l],p=h.positions[u*9+3+l],g=h.positions[u*9+6+l],x=Math.min(v,p,g),O=Math.max(v,p,g);r[o*6+l]=x,r[o*6+3+l]=O,i[o*3+l]=(x+O)/2}}});let s=Uint32Array.from({length:e},(h,n)=>n),m=new Float32Array(Math.max(2,2*e)*8),w=1,F=(h,n)=>{let u=[1/0,1/0,1/0,-1/0,-1/0,-1/0];for(let l=h;l<n;l++){let v=s[l]*6;for(let p=0;p<3;p++){if(r[v+p]<u[p])u[p]=r[v+p];if(r[v+3+p]>u[3+p])u[3+p]=r[v+3+p]}}return u},S=(h,n=0)=>{let u=h[n+3]-h[n],l=h[n+4]-h[n+1],v=h[n+5]-h[n+2];return u<0?0:u*l+l*v+v*u},N=[[0,0,e,0]],d=new Float32Array(96),k=new Uint32Array(16),H=new Float32Array(16);while(N.length){let[h,n,u,l]=N.pop(),v=e?F(n,u):[0,0,0,0,0,0],p=h*8;if(m.set([v[0],v[1],v[2],n,v[3],v[4],v[5],u-n],p),u-n<=3)continue;let g=[1/0,1/0,1/0],x=[-1/0,-1/0,-1/0];for(let T=n;T<u;T++)for(let z=0;z<3;z++){let A=i[s[T]*3+z];if(A<g[z])g[z]=A;if(A>x[z])x[z]=A}let O=S(v)*(u-n),_=-1,Q=0;if(l<40)for(let T=0;T<3;T++){let z=x[T]-g[T];if(!(z>0.000001))continue;k.fill(0);for(let f=0;f<16;f++)d.fill(1/0,f*6,f*6+3),d.fill(-1/0,f*6+3,f*6+6);let A=16/z*0.9999;for(let f=n;f<u;f++){let b=s[f],y=(i[b*3+T]-g[T])*A|0;k[y]++;for(let E=0;E<3;E++){if(r[b*6+E]<d[y*6+E])d[y*6+E]=r[b*6+E];if(r[b*6+3+E]>d[y*6+3+E])d[y*6+3+E]=r[b*6+3+E]}}let P=(f,b)=>{for(let y=0;y<3;y++)f[y]=Math.min(f[y],d[b*6+y]),f[3+y]=Math.max(f[3+y],d[b*6+3+y])},V=[1/0,1/0,1/0,-1/0,-1/0,-1/0],ee=[...V];for(let f=15,b=0;f>0;f--)P(V,f),b+=k[f],H[f]=b?S(V)*b:0;for(let f=0,b=0;f<15;f++){P(ee,f),b+=k[f];let y=S(ee)*b+H[f+1]+S(v)*0.5;if(b&&b<u-n&&y<O)O=y,_=T,Q=g[T]+(f+1)/A}}let U=n;if(_>=0){let T=16/(x[_]-g[_])*0.9999,z=Math.round((Q-g[_])*T);for(let A=n,P=u;A<P;)if(((i[s[A]*3+_]-g[_])*T|0)<z)A++,U=A;else{let V=s[A];s[A]=s[--P],s[P]=V}}else if(u-n<=8)continue;if(U<=n||U>=u)U=n+u>>1;m[p+3]=w,m[p+7]=0,N.push([w,n,U,l+1],[w+1,U,u,l+1]),w+=2}let D=(h)=>Math.max(1,Math.ceil(h/3072)),L=D(w*2),K=D(e*3),Y=D(e),Z=new Float32Array(L*3072*4),B=new Float32Array(K*3072*4),J=new Uint32Array(Y*3072*4);Z.set(m.subarray(0,w*8));for(let h=0;h<e;h++){let n=t[a[s[h]]],u=c[s[h]],l=u*9,{positions:v,normals:p}=n,g=h*12;for(let x=0;x<3;x++)B[g+x]=v[l+x],B[g+4+x]=v[l+3+x]-v[l+x],B[g+8+x]=v[l+6+x]-v[l+x];B[g+3]=n.looks?.[u]??0,B[g+7]=n.first<0?-1:n.first+(n.each?u/n.each|0:0),J.set([C(p[l],p[l+1],p[l+2]),C(p[l+3],p[l+4],p[l+5]),C(p[l+6],p[l+7],p[l+8]),n.colors[u]],h*4)}return{tris:e,wide:3072,nodes:Z,nodeRows:L,tri:B,triRows:K,attr:J,attrRows:Y,low:[m[0],m[1],m[2]],high:[m[4],m[5],m[6]]}}var j=`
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
`;function be(t){let e=t.map((o)=>{let s=0,m=1;for(let w=0;w<40;w++){let F=(s+m)/2;if(F+(F*F*(3-2*F)-F)*0.22<o)s=F;else m=F}return s<=0.04045?s/12.92:((s+0.055)/1.055)**2.4}),r=Math.max(...e),i=r<0.76?1:(0.0576/(1-Math.min(r,0.995))+0.52)/r,a=Math.min(...e)*i,c=a<0.04?Math.sqrt(a/6.25)-a:0.04;return e.map((o)=>o*i+c)}var ne=256,ue=`#version 300 es
void main() { gl_Position = vec4(float((gl_VertexID & 1) * 4 - 1), float((gl_VertexID & 2) * 2 - 1), 0.0, 1.0); }
`,le=`#version 300 es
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
${ie}
${se}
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
ivec2 texel(int i) { return ivec2(i % ${X}, i / ${X}); }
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
${j}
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
vec2 r = rnd(); int i = min(int(r.x * float(${R})), ${R-1}); vec2 q = rnd() * 2.0 - 1.0;
vec3 L = normalize(uLampAt[i] + uLampRight[i].xyz * q.x * uLampRight[i].w + uLampUp[i].xyz * q.y * uLampUp[i].w);
vec4 lamp = lampAt(i, L);
if (lamp.w > 0.0) { vec3 clear = vec3(1.0); walk(o, L, 1e6, true, clear); sum += way * clear * lamp.rgb * float(${R}) / (lamp.w * 4.0 * PI); }
d = anyWay(rnd()); spent = true;
if (max(way.r, max(way.g, way.b)) < 0.02) break;
continue;
}
way *= exp(-thick * h.t);
}
if (h.tri < 0 && !table) {
if (first || offTable) { sum += way * backdrop; break; }
vec3 l = room(d);
for (int i = 0; i < ${R}; i++) { vec4 lamp = lampAt(i, d); if (lamp.w > 0.0 && !spent) l += lamp.rgb * (chance > 0.0 ? mis(chance, lamp.w / float(${R})) : 1.0); }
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
float F = sin2 >= 1.0 ? 1.0 : schlick(${M(1.52).toFixed(4)}, inside ? sqrt(1.0 - sin2) : c);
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
float Fc = s.coat * schlick(${M(1.52).toFixed(4)}, nv);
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
vec2 r = rnd(); int i = min(int(r.x * float(${R})), ${R-1}); vec2 q = rnd() * 2.0 - 1.0;
vec3 L = normalize(uLampAt[i] + uLampRight[i].xyz * q.x * uLampRight[i].w + uLampUp[i].xyz * q.y * uLampUp[i].w);
vec4 lamp = lampAt(i, L);
float nl = dot(N, L);
if (lamp.w > 0.0 && nl > 0.0 && dot(G, L) > 0.0) {
float pdfL = lamp.w / float(${R}), pdfB; vec3 f;
if (lobe == 2) { pdfB = nl / PI; f = vec3(pdfB); }
else { vec2 g = ggx(N, V, L, rough); pdfB = g.y; float vh = dot(V, normalize(V + L)); f = g.x * (lobe == 0 ? vec3(s.coat * schlick(${M(1.52).toFixed(4)}, vh)) : schlick3(mirror, vh)); }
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
way *= g.x / g.y * (lobe == 0 ? vec3(s.coat * schlick(${M(1.52).toFixed(4)}, dot(V, H))) : schlick3(mirror, dot(V, H)));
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
`,fe=`#version 300 es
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
`,me=`#version 300 es
precision highp float;
uniform sampler2D uSum, uBase;
uniform float uIn;
out vec4 outColor;
${j}
void main() {
ivec2 p = ivec2(gl_FragCoord.xy);
vec3 c = texelFetch(uSum, p, 0).rgb * (texelFetch(uBase, p, 0).rgb + 0.04);
float d = fract(52.9829189 * fract(dot(vec2(p), vec2(0.06711056, 0.00583715)))) - 0.5;
outColor = vec4(toned(c) + d / 255.0, uIn);
}
`;class he{gl;count=0;samples=ne;prog;vao;scene=null;sums=null;wash=null;size=[0,0];view=null;tile=0;side=128;wait=null;pace=0;begun=0;constructor(t){this.gl=t;t.getExtension("KHR_parallel_shader_compile"),this.vao=t.createVertexArray(),this.prog={trace:this.start(le),clean:this.start(fe),show:this.start(me)}}start(t){let e=this.gl,r=e.createProgram();for(let[i,a]of[[e.VERTEX_SHADER,ue],[e.FRAGMENT_SHADER,t]]){let c=e.createShader(i);e.shaderSource(c,a),e.compileShader(c),e.attachShader(r,c),e.deleteShader(c)}return e.linkProgram(r),r}state="making";get ready(){if(this.state==="making"){let t=this.gl,e=t.getExtension("KHR_parallel_shader_compile"),r=Object.values(this.prog);if(e&&!r.every((a)=>t.getProgramParameter(a,e.COMPLETION_STATUS_KHR)))return!1;let i=r.find((a)=>!t.getProgramParameter(a,t.LINK_STATUS));if(this.state=i?"bad":"good",i)console.warn("3D view: the traced picture is not available here",t.getProgramInfoLog(i),...(t.getAttachedShaders(i)??[]).map((a)=>t.getShaderInfoLog(a)))}return this.state==="good"}get broken(){return this.state==="bad"}tex(t,e,r,i,a,c){let o=this.gl,s=o.createTexture();o.activeTexture(o.TEXTURE8),o.bindTexture(o.TEXTURE_2D,s);for(let m of[o.TEXTURE_MIN_FILTER,o.TEXTURE_MAG_FILTER])o.texParameteri(o.TEXTURE_2D,m,o.NEAREST);for(let m of[o.TEXTURE_WRAP_S,o.TEXTURE_WRAP_T])o.texParameteri(o.TEXTURE_2D,m,o.CLAMP_TO_EDGE);return o.texImage2D(o.TEXTURE_2D,0,r,t,e,0,i,a,c),s}setScene(t){let e=this.gl;if(this.scene)for(let r of Object.values(this.scene))e.deleteTexture(r);this.scene=t&&Math.max(t.nodeRows,t.triRows,t.attrRows)<=e.getParameter(e.MAX_TEXTURE_SIZE)?{nodes:this.tex(t.wide,t.nodeRows,e.RGBA32F,e.RGBA,e.FLOAT,t.nodes),tri:this.tex(t.wide,t.triRows,e.RGBA32F,e.RGBA,e.FLOAT,t.tri),attr:this.tex(t.wide,t.attrRows,e.RGBA32UI,e.RGBA_INTEGER,e.UNSIGNED_INT,t.attr)}:null,this.restart()}get hasScene(){return!!this.scene}frame(t,e,r){let i=this.gl,a=r.map((o)=>this.tex(t,e,o,i.RGBA,i.FLOAT,null)),c=i.createFramebuffer();return i.bindFramebuffer(i.FRAMEBUFFER,c),a.forEach((o,s)=>i.framebufferTexture2D(i.FRAMEBUFFER,i.COLOR_ATTACHMENT0+s,i.TEXTURE_2D,o,0)),i.drawBuffers(r.map((o,s)=>i.COLOR_ATTACHMENT0+s)),i.bindFramebuffer(i.FRAMEBUFFER,null),{fbo:c,tex:a}}free(){for(let t of[...this.sums??[],...this.wash??[]]){this.gl.deleteFramebuffer(t.fbo);for(let e of t.tex)this.gl.deleteTexture(e)}this.sums=this.wash=null}restart(){this.count=0,this.tile=0,this.begun=0}look(t){this.view=t,this.restart()}put(t,e,r,i){let a=this.gl;a.activeTexture(a.TEXTURE0+e),a.bindTexture(a.TEXTURE_2D,i),a.uniform1i(a.getUniformLocation(t,r),e)}quad(){let t=this.gl;t.bindVertexArray(this.vao),t.drawArrays(t.TRIANGLES,0,3),t.bindVertexArray(null)}step(t){let e=this.gl,r=this.view,i=this.scene;if(!r||!i||!this.ready||this.count>=ne)return!1;if(this.wait){if(e.clientWaitSync(this.wait.sync,0,0)===e.TIMEOUT_EXPIRED)return!1;e.deleteSync(this.wait.sync);let k=t-this.wait.since;if(this.wait=null,this.tile===0)this.side=Math.max(64,Math.min(4096,Math.round(this.side*(k<20?1.5:k>45?0.7:1))))}if(!this.sums||this.size[0]!==r.width||this.size[1]!==r.height){this.free(),this.size=[r.width,r.height];let d=[e.RGBA32F,e.RGBA16F,e.RGBA16F];this.sums=[this.frame(r.width,r.height,d),this.frame(r.width,r.height,d)],this.wash=[this.frame(r.width,r.height,[e.RGBA16F]),this.frame(r.width,r.height,[e.RGBA16F])]}if(this.tile===0)this.begun=t,this.cols=Math.ceil(r.width/this.side),this.rows=Math.ceil(r.height/this.side);let a=this.sums[this.count%2],c=this.sums[(this.count+1)%2],o=this.prog.trace,s=(d)=>e.getUniformLocation(o,d);e.useProgram(o),e.disable(e.BLEND),e.disable(e.DEPTH_TEST),e.colorMask(!0,!0,!0,!0),e.bindFramebuffer(e.FRAMEBUFFER,c.fbo),e.viewport(0,0,r.width,r.height),this.put(o,8,"uNodes",i.nodes),this.put(o,9,"uTri",i.tri),this.put(o,10,"uAttr",i.attr),this.put(o,11,"uSum",a.tex[0]),this.put(o,12,"uBase",a.tex[1]),this.put(o,13,"uFace",a.tex[2]);for(let[d,k]of[["uEye",r.eye],["uRight",r.right],["uUp",r.up],["uFwd",r.fwd],["uTop",r.top],["uBottom",r.bottom],["uOpen",r.rig.open]])e.uniform3f(s(d),k[0],k[1],k[2]);e.uniform2f(s("uSize"),r.width,r.height),e.uniform1f(s("uTan"),r.tan),e.uniform1f(s("uTable"),r.table),e.uniform1f(s("uLens"),r.lens),e.uniform1f(s("uFocus"),r.focus),e.uniform1i(s("uAt"),this.count),oe(e,o,r.rig,r.side),e.uniform1i(s("uHeatOn"),0),r.heat?.(o);let m=Math.ceil(r.width/this.cols),w=Math.ceil(r.height/this.rows),F=this.tile%this.cols,S=this.rows-1-(this.tile/this.cols|0);e.enable(e.SCISSOR_TEST),e.scissor(F*m,S*w,m,w),this.quad(),e.disable(e.SCISSOR_TEST),e.bindFramebuffer(e.FRAMEBUFFER,null);let N=e.fenceSync(e.SYNC_GPU_COMMANDS_COMPLETE,0);if(N)this.wait={sync:N,since:t};if(e.flush(),++this.tile<this.cols*this.rows)return!1;return this.tile=0,this.count++,this.pace=t-this.begun,!0}cols=1;rows=1;show(t){let e=this.gl,r=this.sums?.[this.count%2],i=this.wash;if(!r||!i||!this.count)return;e.disable(e.BLEND),e.disable(e.DEPTH_TEST),e.viewport(0,0,this.size[0],this.size[1]);let a=this.prog.clean;e.useProgram(a),this.put(a,12,"uBase",r.tex[1]),this.put(a,13,"uFace",r.tex[2]),e.uniform1f(e.getUniformLocation(a,"uCount"),this.count);let c=r.tex[0];for(let s=0;s<5;s++)e.bindFramebuffer(e.FRAMEBUFFER,i[s%2].fbo),this.put(a,11,"uSum",c),e.uniform1i(e.getUniformLocation(a,"uWide"),1<<s),this.quad(),c=i[s%2].tex[0];e.bindFramebuffer(e.FRAMEBUFFER,null);let o=this.prog.show;if(e.useProgram(o),this.put(o,11,"uSum",c),this.put(o,12,"uBase",r.tex[1]),e.uniform1f(e.getUniformLocation(o,"uIn"),t),t<1)e.enable(e.BLEND);this.quad(),e.disable(e.BLEND),e.enable(e.DEPTH_TEST)}destroy(){if(this.setScene(null),this.free(),this.wait)this.gl.deleteSync(this.wait.sync);for(let t of Object.values(this.prog))this.gl.deleteProgram(t);this.gl.deleteVertexArray(this.vao)}}export{he as Tracer};
