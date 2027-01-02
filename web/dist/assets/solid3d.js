function it(t){let e=2216829733,r=3421674724;for(let i=0;i<t.length;i++){e=(e^t[i])>>>0;let n=(e&65535)*435,o=(e>>>16)*435+(n>>>16);r=Math.imul(r,435)+(e<<8)+(o>>>16)>>>0,e=((o&65535)<<16|n&65535)>>>0}return r.toString(16).padStart(8,"0")+e.toString(16).padStart(8,"0")}var Et=[[48,0,5791108,"b.fab"],[46,1,2550271,"b.crtyd","b.courtyard"],[34,2,49858,"b.paste"],[36,3,15250087,"b.silks","b.silkscreen"],[38,4,196590,"b.mask"],[31,5,5078980,"b.cu"],[6,6,8361568,"in6.cu"],[5,7,14181631,"in5.cu"],[4,8,5887065,"in4.cu"],[3,9,49858,"in3.cu"],[2,10,12714178,"in2.cu"],[1,11,12763648,"in1.cu"],[0,12,13120564,"f.cu"],[-1,13,14198848,"*.cu"],[39,14,14181631,"f.mask"],[35,15,11837594,"f.paste"],[37,16,15920545,"f.silks","f.silkscreen"],[47,17,16721634,"f.crtyd","f.courtyard"],[49,18,11513775,"f.fab"],[40,19,12763842,"dwgs.user","user.drawings"],[41,20,4882372,"cmts.user","user.comments"],[45,21,16721634,"margin"],[44,22,13685453,"edge.cuts"],[1001,23,14737632,"via"],[1000,24,1118481,"hole"],[42,25,5096554,"eco1.user","user.eco1"],[43,26,12890189,"eco2.user","user.eco2"],[32,27,5791108,"b.adhes","b.adhesive"],[33,28,11513775,"f.adhes","f.adhesive"]],rt=new Map;for(let[t,e,r,...i]of Et){if(t>=0)rt.set(t,[e,r]);for(let n of i)rt.set(n,[e,r])}function K(t,e="",r=import.meta.url){let i=t.replace(/^\/+/,""),n=e?`#${e}`:"";if(r.startsWith("http://")||r.startsWith("https://"))return new URL(i,r).pathname+n;return["","assets",i].join("/")+n}function nt(t){switch(t){case"top":return{yaw:0,pitch:Math.PI*0.499};case"bottom":return{yaw:0,pitch:-Math.PI*0.499};case"front":return{yaw:0,pitch:0};case"right":return{yaw:Math.PI*0.5,pitch:0};case"back":return{yaw:Math.PI,pitch:0};case"left":return{yaw:-Math.PI*0.5,pitch:0};case"iso":case"fit":default:return{yaw:0.6,pitch:0.7}}}function ot(t,e,r){let i=1/0;for(let n=0;n+8<t.length;n+=9){let o=t[n],u=t[n+1],s=t[n+2],a=t[n+3]-o,f=t[n+4]-u,h=t[n+5]-s,l=t[n+6]-o,c=t[n+7]-u,g=t[n+8]-s,M=r[1]*g-r[2]*c,x=r[2]*l-r[0]*g,m=r[0]*c-r[1]*l,d=a*M+f*x+h*m;if(Math.abs(d)<0.000000000001)continue;let b=e[0]-o,y=e[1]-u,p=e[2]-s,T=(b*M+y*x+p*m)/d;if(T<0||T>1)continue;let E=y*h-p*f,R=p*a-b*h,S=b*f-y*a,A=(r[0]*E+r[1]*R+r[2]*S)/d;if(A<0||T+A>1)continue;let k=(l*E+c*R+g*S)/d;if(k>0&&k<i)i=k}return i<1/0?i:null}var at=14;function O(t,e){if(t.length<2)return[0,0,0];let r=0;while(r<t.length-2&&t[r+1]<=e)r++;return[r,r+1,Math.min(1,Math.max(0,(e-t[r])/(t[r+1]-t[r])))]}var Rt=(t,e,r)=>{let[i,n,o]=O(t,r);return e[i]+(e[n]-e[i])*o};function st(t,e,r){let i=t.bodies?.[e],[n,o,u]=O(t.at,r);if(i)return[i.back?-i.high:i.high,...i.t[n].map((a,f)=>a+(i.t[o][f]-a)*u-t.ambient_c)];let s=t.parts[e];return[1,...Array(6).fill(s?Rt(t.at,s,r)-t.ambient_c:-1)]}function ut(t){let e=Uint8Array.from(atob(t),(n)=>n.charCodeAt(0)),r=new DataView(e.buffer),i=new Uint16Array(e.length/2);for(let n=0;n<i.length;n++)i[n]=r.getUint16(n*2,!0);return i}var N=[{at:[-0.86,-0.02,0.62],half:[0.36,0.3],light:[12.4,11.7,10.7]},{at:[0.86,0.3,0.4],half:[0.12,0.52],light:[4.6,5.4,6.4]},{at:[-0.25,0.95,0.2],half:[0.8,0.09],light:[3.4,3.6,4]},{at:[-0.3,0.66,0.6],half:[0.42,0.24],light:[0.8,0.86,0.95]},{at:[0.1,-0.55,0.9],half:[0.34,0.16],light:[2.2,2.2,2.2]}],I={over:[0.36,0.39,0.44],side:[0.16,0.175,0.2],under:[0.1,0.1,0.105]},B=N.length,ht=(t)=>{let e=Math.hypot(t[0],t[1],t[2])||1;return[t[0]/e,t[1]/e,t[2]/e]},lt=(t,e)=>[t[1]*e[2]-t[2]*e[1],t[2]*e[0]-t[0]*e[2],t[0]*e[1]-t[1]*e[0]];function Y(t){let e=N.length,r={at:new Float32Array(e*3),right:new Float32Array(e*4),up:new Float32Array(e*4),light:new Float32Array(e*3),falls:new Float32Array(e*3),open:[0,0,0]};N.forEach((i,n)=>{let o=ht([i.at[0],i.at[1],i.at[2]*t]),u=ht(lt([0,0,1],o)),s=lt(o,u);r.at.set(o,n*3),r.right.set([...u,i.half[0]],n*4),r.up.set([...s,i.half[1]],n*4),r.light.set(i.light,n*3);let a=24;for(let f=0;f<a;f++)for(let h=0;h<a;h++){let l=((f+0.5)/a*2-1)*i.half[0],c=((h+0.5)/a*2-1)*i.half[1],g=[0,1,2].map((d)=>o[d]+u[d]*l+s[d]*c),M=Math.hypot(...g),x=4*i.half[0]*i.half[1]/(a*a)/M**3*St(l/i.half[0],c/i.half[1]),m=Math.max(0,t*g[2]/M);for(let d=0;d<3;d++)r.open[d]+=i.light[d]*x*m/Math.PI,r.falls[n*3+d]+=i.light[d]*x/M}});for(let i=0;i<3;i++){let n=0;for(let o=0;o<64;o++){let u=(o+0.5)/64;n+=(I.side[i]+(I.over[i]-I.side[i])*u)*2*u/64}r.open[i]+=n}return r}var St=(t,e)=>0.45+0.75*Math.max(0,1-(t*t+e*e)/2)**2,W=`
uniform vec3 uLampAt[${B}];
uniform vec4 uLampRight[${B}];
uniform vec4 uLampUp[${B}];
uniform vec3 uLampLight[${B}];
uniform float uSide; 
float soften(vec2 q) { float r = max(0.0, 1.0 - dot(q, q) * 0.5); return 0.45 + 0.75 * r * r; }
vec3 room(vec3 d) {
float z = d.z * uSide;
vec3 side = vec3(${I.side.join(", ")});
return z > 0.0 ? mix(side, vec3(${I.over.join(", ")}), z) : mix(side, vec3(${I.under.join(", ")}), min(1.0, -z * 2.0));
}
vec4 lampAt(int i, vec3 d) {
float c = dot(d, uLampAt[i]);
if (c <= 0.05) return vec4(0.0);
vec2 q = vec2(dot(d, uLampRight[i].xyz) / uLampRight[i].w, dot(d, uLampUp[i].xyz) / uLampUp[i].w) / c;
if (max(abs(q.x), abs(q.y)) > 1.0) return vec4(0.0);
return vec4(uLampLight[i] * soften(q), 1.0 / (4.0 * uLampRight[i].w * uLampUp[i].w * c * c * c));
}
`;function V(t,e,r,i){let n=(o)=>t.getUniformLocation(e,o);t.uniform3fv(n("uLampAt"),r.at),t.uniform4fv(n("uLampRight"),r.right),t.uniform4fv(n("uLampUp"),r.up),t.uniform3fv(n("uLampLight"),r.light),t.uniform1f(n("uSide"),i)}var H=`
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
`;function ct(t){let e=t.map((u)=>{let s=0,a=1;for(let f=0;f<40;f++){let h=(s+a)/2;if(h+(h*h*(3-2*h)-h)*0.22<u)s=h;else a=h}return s<=0.04045?s/12.92:((s+0.055)/1.055)**2.4}),r=Math.max(...e),i=r<0.76?1:(0.0576/(1-Math.min(r,0.995))+0.52)/r,n=Math.min(...e)*i,o=n<0.04?Math.sqrt(n/6.25)-n:0.04;return e.map((u)=>u*i+o)}var U={gold:[1,0.737,0.363],copper:[0.952,0.63,0.519],aluminium:[0.907,0.916,0.922],steel:[0.531,0.514,0.494],tin:[0.828,0.828,0.828]},J=(t)=>((t-1)/(t+1))**2,D=(t)=>`vec3(${t.map((e)=>e.toFixed(3)).join(", ")})`,ft=[0.9,0.76,0.62],mt=`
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
if (hi - lo > hi * 0.18) return c.g > c.r * 0.55 ? ${D(U.gold)} : ${D(U.copper.map((t,e)=>t*ft[e]))};
return rough > 0.40 ? ${D(U.steel)} : rough > 0.33 ? ${D(U.aluminium)} : ${D(U.tin)};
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
if (gold || copper || grey) { s.metal = 1.0; s.rough = gold ? 0.20 : 0.26; s.base = gold ? ${D(U.gold)} : copper ? ${D(U.copper.map((t,e)=>t*ft[e]))} : ${D(U.tin)}; return s; }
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
`;var G=6,dt=(t,e)=>at*Math.sqrt(Math.max(0,e)/Math.max(t.at[t.at.length-1]??1,0.000001));function pt(t,e,r,i,n){let o={at:new Float32Array(G*4),age:new Float32Array(G),many:0,clock:dt(t,e)},u=new Set;for(let s of t.events){if(s.kind!=="limit"||s.at>e||u.has(s.ref)||o.many>=G)continue;u.add(s.ref);let a=n(s.ref);if(!a)continue;if((t.bodies?.[s.ref]?.back??a.high[2]-i<i-a.low[2])===r>0)continue;let h=o.clock-dt(t,s.at);if(h<=0)continue;let l=Math.min(a.high[0]-a.low[0],a.high[1]-a.low[1]);o.at.set([(a.low[0]+a.high[0])/2,(a.low[1]+a.high[1])/2,r>0?a.high[2]:a.low[2],Math.min(5,Math.max(0.5,l*0.4))],o.many*4),o.age[o.many++]=h}return o}var bt=`
uniform vec4 uSmoke[${G}];
uniform float uSmokeAge[${G}], uClock;
uniform int uSmokes;
float cell3(vec3 p) { p = fract(p * vec3(0.1031, 0.1030, 0.0973)); p += dot(p, p.yxz + 33.33); return fract((p.x + p.y) * p.z); }
float puff(vec3 p) {
  vec3 i = floor(p), f = p - i; f = f * f * (3.0 - 2.0 * f);
  return mix(mix(mix(cell3(i), cell3(i + vec3(1, 0, 0)), f.x), mix(cell3(i + vec3(0, 1, 0)), cell3(i + vec3(1, 1, 0)), f.x), f.y),
    mix(mix(cell3(i + vec3(0, 0, 1)), cell3(i + vec3(1, 0, 1)), f.x), mix(cell3(i + vec3(0, 1, 1)), cell3(i + vec3(1, 1, 1)), f.x), f.y), f.z);
}
float tall(int i) { return uReach * 0.42 * (1.0 - exp(-uSmokeAge[i] * 0.55)) + 0.01; }
float wideAt(int i, float h) { return uSmoke[i].w * 0.7 + h * 0.19; }
vec2 drift(int i, float h) { float l = uReach * 0.12, s = float(i) * 17.0; return (vec2(puff(vec3(h / l - uClock * 0.5, s, 1.5)), puff(vec3(h / l - uClock * 0.5, s, 8.5))) - 0.5) * h * 0.95; }
// how much of the light a millimetre of it takes
float thick(vec3 p, int i, bool fine) {
  vec3 d = p - uSmoke[i].xyz; float h = d.z * uSide, top = tall(i);
  if (h < 0.0 || h > top) return 0.0;
  float r = wideAt(i, h); vec2 o = d.xy - drift(i, h); float q = dot(o, o) / (r * r);
  if (q > 2.5) return 0.0;
  vec3 at = vec3(o, h - uClock * uReach * 0.075) / (uSmoke[i].w * 0.55 + h * 0.13 + uReach * 0.012) + float(i) * 7.0;
  // (its curls grow with it, slowly enough that they are not seen to stretch)
  float n = puff(at) * 0.6 + puff(at * 2.1 + 5.0) * (fine ? 0.28 : 0.4); if (fine) n += puff(at * 4.3 + 11.0) * 0.12;
  float body = smoothstep(0.26 + 0.22 * h / top, 1.0, exp(-q * 1.2) * (0.10 + 1.55 * n));
  return body * 2.7 / r * (1.0 - smoothstep(0.25, 1.0, h / top)) * min(1.0, uSmokeAge[i] * 0.8);
}
// what is seen at \`far\` along the way, through the smoke before it
vec3 smoked(vec3 c, vec3 way, float far, float dither) {
  for (int i = 0; i < uSmokes; i++) {
    vec3 base = uSmoke[i].xyz; float top = tall(i), R = wideAt(i, top) * 1.6 + top * 0.48;
    vec2 o = uEye.xy - base.xy; float a = max(dot(way.xy, way.xy), 1e-6), b = dot(o, way.xy), k = b * b - a * (dot(o, o) - R * R);
    if (k > 0.0) {
      float t0 = (-b - sqrt(k)) / a, t1 = (-b + sqrt(k)) / a, z0 = (base.z - uEye.z) / way.z, z1 = (base.z + uSide * top - uEye.z) / way.z;
      t0 = max(max(t0, min(z0, z1)), 0.0); t1 = min(min(t1, max(z0, z1)), far);
      if (t1 > t0) {
        float dt = (t1 - t0) / 42.0, mm = dt * length(way), left = 1.0; vec3 sum = vec3(0.0);
        for (int s = 0; s < 42; s++) {
          vec3 p = uEye + way * (t0 + (float(s) + dither) * dt); float x = thick(p, i, true);
          if (x < 1e-4) continue;
          float r = wideAt(i, (p.z - base.z) * uSide), lit = exp(-(thick(p + uLampAt[0] * r * 0.45, i, false) + thick(p + uLampAt[0] * r * 1.1, i, false)) * r * 0.9), stops = 1.0 - exp(-x * mm);
          sum += left * stops * uOpen * vec3(0.62, 0.63, 0.66) * (0.26 + 0.74 * lit); left *= 1.0 - stops;
          if (left < 0.02) break;
        }
        c = c * left + sum;
      }
    }
    for (int s = 0; s < 9; s++) { // sparks: each a while on its way up, then again from another place
      vec2 seed = vec2(float(s) * 3.7 + float(i) * 11.0, 5.3); float w = uClock * (0.45 + 0.5 * hashAt(seed)) + hashAt(seed + 2.0), life = fract(w), n = floor(w);
      if (life * 1.6 > uSmokeAge[i]) continue;
      float h = top * 0.75 * life, turn = 6.2831853 * hashAt(seed + n * 1.7);
      vec3 p = base + vec3(drift(i, h) + vec2(cos(turn + life * 5.0), sin(turn + life * 5.0)) * wideAt(i, h) * 0.8, h * uSide); float z; vec2 at = onScreen(p, z);
      if (z <= 0.0 || z > far) continue;
      vec2 off = (vUv - at) * vec2(uLens.y, 1.0) * 2.0 * uLens.x * z; float size = uReach * 0.0011 * (1.3 - life);
      c += vec3(9.0, 2.6, 0.5) * exp(-dot(off, off) / (size * size)) * (1.0 - life) * (1.0 - life);
    }
  }
  return c;
}
`;var C=4,_=3,q=2048,Q=`
uniform highp sampler2DArrayShadow uShadow;
uniform highp sampler2DArray uShadowFar;
uniform mat4 uShadowAt[${C}];
uniform vec2 uShadowSpan[${C}]; 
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
`,Lt=`#version 300 es
out vec2 vUv;
void main() { vec2 p = vec2(float((gl_VertexID & 1) * 4 - 1), float((gl_VertexID & 2) * 2 - 1)); vUv = p * 0.5 + 0.5; gl_Position = vec4(p, 0.0, 1.0); }
`,Ft=`#version 300 es
precision highp float;
layout(location = 0) in vec3 aPos;
layout(location = 2) in vec4 aCol;
layout(location = 3) in uint aLook;
uniform mat4 uMvp;
flat out float vStop;
void main() { vStop = aCol.a > 0.999 && (aLook & 7u) == 0u ? 1.0 : 0.0; gl_Position = uMvp * vec4(aPos, 1.0); }
`,Pt=`#version 300 es
precision highp float;
flat in float vStop;
void main() { if (vStop < 0.5) discard; }
`,Bt=`#version 300 es
precision highp float;
precision highp sampler2D;
in vec2 vUv;
uniform sampler2D uLight, uFaces, uDepth, uMirror;
uniform vec3 uEye, uRight, uUp, uFwd, uTop, uBottom, uOpen;
uniform vec4 uLens; 
uniform float uTable, uReach;
uniform vec3 uShare[${_}]; 
uniform float uHalf[${_}];
uniform bool uRich;
out vec4 outColor;
${W}
${Q}
${H}
float farOf(vec2 uv) { float z = texture(uDepth, uv).r * 2.0 - 1.0; return 2.0 * uLens.z * uLens.w / (uLens.w + uLens.z - z * (uLens.w - uLens.z)); }
vec3 wayOf(vec2 uv) { vec2 q = (uv * 2.0 - 1.0) * vec2(uLens.x * uLens.y, uLens.x); return uFwd + uRight * q.x + uUp * q.y; }
vec2 onScreen(vec3 p, out float far) { vec3 d = p - uEye; far = dot(d, uFwd); return vec2(dot(d, uRight) / (far * uLens.x * uLens.y), dot(d, uUp) / (far * uLens.x)) * 0.5 + 0.5; }
${bt}void main() {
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
for (int i = 0; i < ${_}; i++) on -= uShare[i] * (1.0 - seen(i, p, uHalf[i], turn, 16));
vec3 lamps = vec3(0.0);
for (int i = 0; i < ${_}; i++) lamps += uShare[i];
on -= (vec3(1.0) - lamps) * 0.75 * (1.0 - seen(${_}, p, 1.1, turn, 16));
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
`;function gt(t,e,r){let i=t.createProgram();for(let[n,o]of[[t.VERTEX_SHADER,e],[t.FRAGMENT_SHADER,r]]){let u=t.createShader(n);if(t.shaderSource(u,o),t.compileShader(u),!t.getShaderParameter(u,t.COMPILE_STATUS))throw Error(t.getShaderInfoLog(u)??"shader");t.attachShader(i,u),t.deleteShader(u)}if(t.linkProgram(i),!t.getProgramParameter(i,t.LINK_STATUS))throw Error(t.getProgramInfoLog(i)??"program");return i}class X{gl;rich=!0;deep;last;vao;maps;mapFbo;samplers;at=new Float32Array(C*16);span=new Float32Array(C*2);size="";made=null;stale=!0;forSide=0;static able(t){return!!t.getExtension("EXT_color_buffer_float")&&!!t.getExtension("OES_texture_float_linear")}constructor(t){this.gl=t;this.deep=gt(t,Ft,Pt),this.last=gt(t,Lt,Bt),this.vao=t.createVertexArray(),this.maps=t.createTexture(),t.activeTexture(t.TEXTURE4),t.bindTexture(t.TEXTURE_2D_ARRAY,this.maps),t.texStorage3D(t.TEXTURE_2D_ARRAY,1,t.DEPTH_COMPONENT24,q,q,C),this.mapFbo=t.createFramebuffer(),this.samplers=[t.createSampler(),t.createSampler()],this.samplers.forEach((e,r)=>{for(let i of[t.TEXTURE_MIN_FILTER,t.TEXTURE_MAG_FILTER])t.samplerParameteri(e,i,r?t.NEAREST:t.LINEAR);for(let i of[t.TEXTURE_WRAP_S,t.TEXTURE_WRAP_T])t.samplerParameteri(e,i,t.CLAMP_TO_EDGE);if(!r)t.samplerParameteri(e,t.TEXTURE_COMPARE_MODE,t.COMPARE_REF_TO_TEXTURE),t.samplerParameteri(e,t.TEXTURE_COMPARE_FUNC,t.LEQUAL)})}putShadows(t){let e=this.gl,r=(i)=>e.getUniformLocation(t,i);for(let i of[0,1])e.activeTexture(e.TEXTURE4+i),e.bindTexture(e.TEXTURE_2D_ARRAY,this.maps),e.bindSampler(4+i,this.samplers[i]);e.uniform1i(r("uShadow"),4),e.uniform1i(r("uShadowFar"),5),e.uniformMatrix4fv(r("uShadowAt"),!1,this.at),e.uniform2fv(r("uShadowSpan"),this.span)}shadows(t,e){if(!this.stale&&this.forSide===t.side)return;this.stale=!1,this.forSide=t.side;let r=this.gl,i=[0,1,2].map((o)=>(t.low[o]+t.high[o])/2),n=Math.hypot(...[0,1,2].map((o)=>t.high[o]-t.low[o]))/2+1;r.bindFramebuffer(r.FRAMEBUFFER,this.mapFbo),r.viewport(0,0,q,q),r.drawBuffers([r.NONE]),r.readBuffer(r.NONE),r.useProgram(this.deep),r.enable(r.DEPTH_TEST),r.depthMask(!0),r.depthFunc(r.LESS),r.disable(r.BLEND);for(let o=0;o<C;o++){let u=o===_,s=u?[0,0,t.side]:[...t.rig.at.subarray(o*3,o*3+3)],a=u?[1,0,0]:[...t.rig.right.subarray(o*4,o*4+3)],f=u?[0,t.side,0]:[...t.rig.up.subarray(o*4,o*4+3)],h=new Float32Array(16),l=(c)=>c[0]*i[0]+c[1]*i[1]+c[2]*i[2];for(let c=0;c<3;c++)h[c*4]=a[c]/n,h[c*4+1]=f[c]/n,h[c*4+2]=-s[c]/(n*2);h[12]=-l(a)/n,h[13]=-l(f)/n,h[14]=l(s)/(n*2),h[15]=1,this.at.set(h,o*16),this.span.set([2*n,4*n],o*2),r.framebufferTextureLayer(r.FRAMEBUFFER,r.DEPTH_ATTACHMENT,this.maps,0,o),r.clear(r.DEPTH_BUFFER_BIT),r.uniformMatrix4fv(r.getUniformLocation(this.deep,"uMvp"),!1,h),e.opaque()}r.bindFramebuffer(r.FRAMEBUFFER,null)}make(t,e){let r=this.gl,i=this.rich?Math.min(4,r.getParameter(r.MAX_SAMPLES)):0,n=`${t} ${e} ${i}`;if(this.made&&this.size===n)return this.made;this.free(),this.size=n;let o=(m,d,b,y=t,p=e,T=!1)=>{let E=r.createTexture();r.activeTexture(r.TEXTURE6),r.bindTexture(r.TEXTURE_2D,E),r.texImage2D(r.TEXTURE_2D,0,m,y,p,0,d,b,null);let R=m===r.DEPTH_COMPONENT24;r.texParameteri(r.TEXTURE_2D,r.TEXTURE_MIN_FILTER,R?r.NEAREST:T?r.LINEAR_MIPMAP_LINEAR:r.LINEAR),r.texParameteri(r.TEXTURE_2D,r.TEXTURE_MAG_FILTER,R?r.NEAREST:r.LINEAR);for(let S of[r.TEXTURE_WRAP_S,r.TEXTURE_WRAP_T])r.texParameteri(r.TEXTURE_2D,S,r.CLAMP_TO_EDGE);return E},u=(m,d=t,b=e,y=i)=>{let p=r.createRenderbuffer();return r.bindRenderbuffer(r.RENDERBUFFER,p),r.renderbufferStorageMultisample(r.RENDERBUFFER,y,m,d,b),p},s=()=>{let m=r.createFramebuffer();return r.bindFramebuffer(r.FRAMEBUFFER,m),m},a=[u(r.RGBA16F),u(r.RGBA8),u(r.DEPTH_COMPONENT24)],f=s();r.framebufferRenderbuffer(r.FRAMEBUFFER,r.COLOR_ATTACHMENT0,r.RENDERBUFFER,a[0]),r.framebufferRenderbuffer(r.FRAMEBUFFER,r.COLOR_ATTACHMENT1,r.RENDERBUFFER,a[1]),r.framebufferRenderbuffer(r.FRAMEBUFFER,r.DEPTH_ATTACHMENT,r.RENDERBUFFER,a[2]),r.drawBuffers([r.COLOR_ATTACHMENT0,r.COLOR_ATTACHMENT1]);let h=Math.max(1,t>>1),l=Math.max(1,e>>1),c=[o(r.RGBA16F,r.RGBA,r.HALF_FLOAT),o(r.RGBA8,r.RGBA,r.UNSIGNED_BYTE),o(r.DEPTH_COMPONENT24,r.DEPTH_COMPONENT,r.UNSIGNED_INT),o(r.RGBA16F,r.RGBA,r.HALF_FLOAT,h,l,!0)],g=[s()];r.framebufferTexture2D(r.FRAMEBUFFER,r.COLOR_ATTACHMENT0,r.TEXTURE_2D,c[0],0),r.framebufferTexture2D(r.FRAMEBUFFER,r.DEPTH_ATTACHMENT,r.TEXTURE_2D,c[2],0),g.push(s()),r.framebufferTexture2D(r.FRAMEBUFFER,r.COLOR_ATTACHMENT0,r.TEXTURE_2D,c[1],0);let M=u(r.DEPTH_COMPONENT24,h,l,0),x=s();return r.framebufferTexture2D(r.FRAMEBUFFER,r.COLOR_ATTACHMENT0,r.TEXTURE_2D,c[3],0),r.framebufferRenderbuffer(r.FRAMEBUFFER,r.DEPTH_ATTACHMENT,r.RENDERBUFFER,M),this.made={msaa:f,bufs:a,flat:g,tex:c,mirror:x,mirrorDepth:M}}frame(t,e,r=null){let i=this.gl,n=this.make(t.width,t.height),o=()=>{i.disable(i.SCISSOR_TEST),i.colorMask(!0,!0,!0,!0),i.depthMask(!0),i.clearBufferfv(i.COLOR,0,[0,0,0,0]),i.clearBufferfv(i.DEPTH,0,[1])},u=(t.eye[2]-t.table)*t.side>0;if(this.rich&&u){i.bindFramebuffer(i.FRAMEBUFFER,n.mirror),i.viewport(0,0,Math.max(1,t.width>>1),Math.max(1,t.height>>1)),o();let h=new Float32Array(t.mvp);for(let l=0;l<4;l++)h[12+l]=t.mvp[12+l]+t.mvp[8+l]*2*t.table,h[8+l]=-t.mvp[8+l];e(h,!0),i.activeTexture(i.TEXTURE6),i.bindTexture(i.TEXTURE_2D,n.tex[3]),i.generateMipmap(i.TEXTURE_2D)}i.bindFramebuffer(i.FRAMEBUFFER,n.msaa),i.viewport(0,0,t.width,t.height),o(),i.clearBufferfv(i.COLOR,1,[0.5,0.5,1,0]),e(t.mvp,!1),i.bindFramebuffer(i.READ_FRAMEBUFFER,n.msaa),n.flat.forEach((h,l)=>{i.bindFramebuffer(i.DRAW_FRAMEBUFFER,h),i.readBuffer(i.COLOR_ATTACHMENT0+l),i.blitFramebuffer(0,0,t.width,t.height,0,0,t.width,t.height,i.COLOR_BUFFER_BIT,i.NEAREST)}),i.bindFramebuffer(i.DRAW_FRAMEBUFFER,n.flat[0]),i.blitFramebuffer(0,0,t.width,t.height,0,0,t.width,t.height,i.DEPTH_BUFFER_BIT,i.NEAREST),i.bindFramebuffer(i.FRAMEBUFFER,r),i.viewport(0,0,t.width,t.height);let s=this.last,a=(h)=>i.getUniformLocation(s,h);i.useProgram(s),i.disable(i.DEPTH_TEST),i.disable(i.BLEND),n.tex.forEach((h,l)=>{i.activeTexture(i.TEXTURE8+l),i.bindTexture(i.TEXTURE_2D,h),i.uniform1i(a(["uLight","uFaces","uDepth","uMirror"][l]),8+l)});for(let[h,l]of[["uEye",t.eye],["uRight",t.right],["uUp",t.up],["uFwd",t.fwd],["uTop",t.top],["uBottom",t.bottom],["uOpen",t.rig.open]])i.uniform3f(a(h),l[0],l[1],l[2]);i.uniform4f(a("uLens"),t.tan,t.width/t.height,t.near,t.far),i.uniform1f(a("uTable"),t.table),i.uniform1f(a("uReach"),Math.hypot(t.high[0]-t.low[0],t.high[1]-t.low[1])),i.uniform1i(a("uRich"),this.rich?1:0);let f=new Float32Array(_*3);for(let h=0;h<_;h++)for(let l=0;l<3;l++)f[h*3+l]=t.rig.falls[h*3+l]*Math.max(0,t.rig.at[h*3+2]*t.side)/Math.PI/t.rig.open[l];if(i.uniform3fv(a("uShare"),f),i.uniform1fv(a("uHalf"),N.slice(0,_).map((h)=>(h.half[0]+h.half[1])/2)),i.uniform1i(a("uSmokes"),t.smoke?.many??0),t.smoke?.many)i.uniform4fv(a("uSmoke"),t.smoke.at),i.uniform1fv(a("uSmokeAge"),t.smoke.age),i.uniform1f(a("uClock"),t.smoke.clock);V(i,s,t.rig,t.side),this.putShadows(s),i.bindVertexArray(this.vao),i.drawArrays(i.TRIANGLES,0,3),i.bindVertexArray(null),i.bindSampler(4,null),i.bindSampler(5,null),i.enable(i.DEPTH_TEST)}free(){let t=this.gl,e=this.made;if(!e)return;for(let r of[e.msaa,e.mirror,...e.flat])t.deleteFramebuffer(r);for(let r of[...e.bufs,e.mirrorDepth])t.deleteRenderbuffer(r);for(let r of e.tex)t.deleteTexture(r);this.made=null}destroy(){let t=this.gl;this.free(),t.deleteTexture(this.maps),t.deleteFramebuffer(this.mapFbo);for(let e of this.samplers)t.deleteSampler(e);t.deleteProgram(this.deep),t.deleteProgram(this.last),t.deleteVertexArray(this.vao)}}var xt=`
uniform vec3 uFalls[${B}]; 
uniform float uLampWide[${B}];
float mirrored(int i, vec3 R, float rough) {
float c = dot(R, uLampAt[i]);
if (c <= 0.02) return 0.0;
vec2 h = vec2(uLampRight[i].w, uLampUp[i].w), w = vec2(0.03 + 1.1 * rough * rough), q = abs(vec2(dot(R, uLampRight[i].xyz), dot(R, uLampUp[i].xyz)) / c);
vec2 in_ = 1.0 - smoothstep(max(h - w, vec2(0.0)), h + w, q), dim = min(vec2(1.0), h / (h + w * 0.5));
return in_.x * in_.y * dim.x * dim.y * soften(min(q / h, vec2(1.0)) * 0.8);
}
`;function tt(t){let e=[1/0,1/0,1/0],r=[-1/0,-1/0,-1/0];for(let u=0;u+2<t.length;u+=3)for(let s=0;s<3;s++){let a=t[u+s];if(a<e[s])e[s]=a;if(a>r[s])r[s]=a}if(!(r[0]>e[0]))return tt(new Float32Array([0,0,0,1,1,1]));let i=Math.max(0.05,(Math.max(r[0]-e[0],r[1]-e[1])+4)/256),n=Math.ceil((r[0]-e[0]+4)/i),o=Math.ceil((r[1]-e[1]+4)/i);return{nx:n,ny:o,x0:e[0]-2,y0:e[1]-2,cell:i,mid:(e[2]+r[2])/2,half:(r[2]-e[2])/2,high:[new Float32Array(n*o),new Float32Array(n*o)]}}function yt(t,e){let{nx:r,ny:i,x0:n,y0:o,cell:u}=t,s=[0,0,0],a=[0,0,0],f=[0,0,0];for(let h=0;h+8<e.length;h+=9){for(let c=0;c<3;c++)s[c]=(e[h+c*3]-n)/u-0.5,a[c]=(e[h+c*3+1]-o)/u-0.5,f[c]=e[h+c*3+2]-t.mid;let l=(s[1]-s[0])*(a[2]-a[0])-(s[2]-s[0])*(a[1]-a[0]);for(let c of[0,1]){let g=f.map((m)=>(c?-m:m)-t.half),M=t.high[c];if(Math.max(...g)<=0)continue;let x=(m,d,b)=>{if(m>=0&&d>=0&&m<r&&d<i&&b>M[d*r+m])M[d*r+m]=b};for(let m=0;m<3;m++)x(Math.round(s[m]),Math.round(a[m]),g[m]);if(Math.abs(l)<0.000001)continue;for(let m=Math.max(0,Math.ceil(Math.min(...a)));m<=Math.min(i-1,Math.max(...a));m++)for(let d=Math.max(0,Math.ceil(Math.min(...s)));d<=Math.min(r-1,Math.max(...s));d++){let b=((s[1]-d)*(a[2]-m)-(s[2]-d)*(a[1]-m))/l,y=((s[2]-d)*(a[0]-m)-(s[0]-d)*(a[2]-m))/l,p=1-b-y;if(b>=-0.0001&&y>=-0.0001&&p>=-0.0001)x(d,m,b*g[0]+y*g[1]+p*g[2])}}}}var _t=[0.8,2,4.5,9],Z=[-0.42,0.34,0.84],Ut=9;function vt(t,e,r=!0){let{nx:i,ny:n,cell:o}=t,u=t.high[e],s=new Float32Array(i*n).fill(1);if(!u.some((h)=>h>0))return s;let a=(h,l)=>u[Math.min(n-1,Math.max(0,Math.round(l)))*i+Math.min(i-1,Math.max(0,Math.round(h)))],f=Array.from({length:8},(h,l)=>[Math.cos(l*Math.PI/4),Math.sin(l*Math.PI/4)]);for(let h=0;h<n;h++)for(let l=0;l<i;l++){let c=u[h*i+l]+o*0.5,g=0;for(let[x,m]of f){let d=0;for(let b of _t){let y=a(l+x*b/o,h+m*b/o)-c;if(y>0)d=Math.max(d,y*y/(y*y+b*b))}g+=d/8}let M=0;if(r)for(let x=0,m=0.4;x<Ut;x++,m*=1.6)M=Math.max(M,Math.min(1,(a(l+Z[0]*m/o,h+Z[1]*m/o)-c-Z[2]*m)/(0.2+0.25*m)));s[h*i+l]=(1-0.85*g)*(1-0.6*M)}return s}function Mt(t,e=!0){let r=new Float32Array(t.nx*t.ny*4),i=[vt(t,0,e),vt(t,1,e)];for(let n=0;n<t.nx*t.ny;n++)for(let o of[0,1])r[n*4+o*2]=t.high[o][n],r[n*4+o*2+1]=i[o][n];return r}var j=35*Math.PI/180,Dt=`#version 300 es
precision highp float;
out vec2 vUv;
void main() {
float x = (gl_VertexID & 1) == 0 ? -1.0 : 1.0;
float y = (gl_VertexID & 2) == 0 ? -1.0 : 1.0;
vUv = vec2(x * 0.5 + 0.5, 1.0 - (y * 0.5 + 0.5));
gl_Position = vec4(x, y, 0.0, 1.0);
}
`,Nt=`#version 300 es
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
`,It=`#version 300 es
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
`,Ct=`#version 300 es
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
${W}
${xt}
${Q}
${mt}
${H}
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
for (int i = 0; i < ${B}; i++) {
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
`;function P(t){let e=t/255;return e<=0.04045?e/12.92:Math.pow((e+0.055)/1.055,2.4)}var zt=[P(77),P(83),P(94)],Gt=[P(53),P(58),P(67)],Ot=[P(245),P(246),P(248)],Wt=[P(225),P(228),P(233)];function wt(t,e,r){let i=t.createShader(e);if(!i)throw Error("createShader failed");if(t.shaderSource(i,r),t.compileShader(i),!t.getShaderParameter(i,t.COMPILE_STATUS)){let n=t.getShaderInfoLog(i)||"shader compile error";throw t.deleteShader(i),Error(n)}return i}function At(t,e,r){let i=wt(t,t.VERTEX_SHADER,e),n=wt(t,t.FRAGMENT_SHADER,r),o=t.createProgram();if(!o)throw Error("createProgram failed");if(t.attachShader(o,i),t.attachShader(o,n),t.linkProgram(o),t.deleteShader(i),t.deleteShader(n),!t.getProgramParameter(o,t.LINK_STATUS)){let u=t.getProgramInfoLog(o)||"program link error";throw t.deleteProgram(o),Error(u)}return o}function Vt(t,e){let r=new Float32Array(16);for(let i=0;i<4;i++)for(let n=0;n<4;n++)r[i*4+n]=t[0+n]*e[i*4+0]+t[4+n]*e[i*4+1]+t[8+n]*e[i*4+2]+t[12+n]*e[i*4+3];return r}function Ht(t,e,r,i){let n=1/Math.tan(t*0.5),o=1/(r-i),u=new Float32Array(16);return u[0]=n/e,u[5]=n,u[10]=(i+r)*o,u[11]=-1,u[14]=2*i*r*o,u}function kt(t){let e=Math.hypot(t[0],t[1],t[2])||1;return[t[0]/e,t[1]/e,t[2]/e]}function Tt(t,e){return[t[1]*e[2]-t[2]*e[1],t[2]*e[0]-t[0]*e[2],t[0]*e[1]-t[1]*e[0]]}function z(t,e){return t[0]*e[0]+t[1]*e[1]+t[2]*e[2]}var et=Math.tan(17.5*Math.PI/180);class $t{canvas;gl=null;bgProg=null;bgVao=null;uBgTop=null;uBgBot=null;prog=null;uMvp=null;uEye=null;uRight=null;uUp=null;uFwd=null;uFade=null;uWireMode=null;uShadeMode=null;uPixel=null;worker=null;film=null;heatTex=null;relief=null;boardBatch=null;partBatches=[];activeKey="";lastMeshId="";nextJobId=1;partsTotal=0;partsDone=0;center=[0,0,0];target=[0,0,0];moved="";radius=50;dist=120;yaw=0.6;pitch=0.7;lightTheme=!1;wireMode="off";shadeMode="studio";dirty=!1;rafId=0;pointers=new Map;pinchDist=0;resizeObs;cbs;hand;corners=[];tapAt=null;pose(t,e){let r=Math.cos(this.pitch),i=Math.sin(this.pitch),n=Math.cos(this.yaw),o=Math.sin(this.yaw),u=this.target,s=[u[0]+this.dist*r*o,u[1]-this.dist*r*n,u[2]+this.dist*i],a=kt([u[0]-s[0],u[1]-s[1],u[2]-s[2]]),f=Math.abs(a[2])>0.99?[0,1,0]:[0,0,1],h=kt(Tt(a,f)),l=Tt(h,a),c=new Float32Array([h[0],l[0],-a[0],0,h[1],l[1],-a[1],0,h[2],l[2],-a[2],0,-z(h,s),-z(l,s),z(a,s),1]),g=Math.max(0.01,this.dist*0.01),M=Math.max(this.dist*12,this.radius*24);return{eye:s,fwd:a,right:h,up:l,mvp:Vt(Ht(j,t/e,g,M),c)}}lens(t){let e=this.canvas.clientWidth,r=this.canvas.clientHeight;if(!t||!e||!r)return null;let{eye:i,fwd:n,right:o,up:u}=this.pose(e,r),s=[t[0]-i[0],t[1]-i[1],t[2]-i[2]],a=z(s,n);if(a<=this.dist*0.01)return null;let f=r/2/Math.tan(j/2)/a;return{w:e,h:r,x:e/2+z(s,o)*f,y:r/2-z(s,u)*f,scale:f}}place(t){let e=this.canvas.clientWidth,r=this.canvas.clientHeight;if(!e||!r)return;let{eye:i,fwd:n,right:o,up:u}=this.pose(e,r),s=Math.tan(j/2)/(r/2),a=(t[0]-e/2)*s,f=(r/2-t[1])*s,h=[0,1,2].map((c)=>n[c]+o[c]*a+u[c]*f),l=1/0;for(let c of this.corners){let g=ot(c,i,h);if(g!==null&&g<l)l=g}if(l===1/0)l=this.dist;return[i[0]+h[0]*l,i[1]+h[1]*l,i[2]+h[2]*l]}hubPose(){let t=Array.from(this.pose(this.canvas.clientWidth||1,this.canvas.clientHeight||1).mvp);for(let e=0;e<4;e++)t[e*4+2]=(t[e*4+2]+t[e*4+3])/2;return t.map((e,r)=>r<12?e/1000*(r>=4&&r<8?-1:1):e)}size(){return[this.canvas.clientWidth,this.canvas.clientHeight]}constructor(t,e={}){this.cbs=e,this.canvas=document.createElement("canvas"),this.canvas.className="bp-viewer-canvas",this.canvas.style.width="100%",this.canvas.style.height="100%",this.canvas.style.display="block",this.canvas.style.touchAction="none",t.appendChild(this.canvas);let r=this.canvas.getContext("webgl2",{antialias:!0,alpha:!1,preserveDrawingBuffer:!0});if(r)this.gl=r,this.bgProg=At(r,Dt,Nt),this.bgVao=r.createVertexArray(),this.uBgTop=r.getUniformLocation(this.bgProg,"uBgTop"),this.uBgBot=r.getUniformLocation(this.bgProg,"uBgBot"),this.prog=At(r,It,Ct),this.uMvp=r.getUniformLocation(this.prog,"uMvp"),this.uEye=r.getUniformLocation(this.prog,"uEye"),this.uRight=r.getUniformLocation(this.prog,"uRight"),this.uUp=r.getUniformLocation(this.prog,"uUp"),this.uFwd=r.getUniformLocation(this.prog,"uFwd"),this.uFade=r.getUniformLocation(this.prog,"uFade"),this.uWireMode=r.getUniformLocation(this.prog,"uWireMode"),this.uShadeMode=r.getUniformLocation(this.prog,"uShadeMode"),this.uPixel=r.getUniformLocation(this.prog,"uPixel"),r.enable(r.DEPTH_TEST),r.blendFunc(r.ONE,r.ONE_MINUS_SRC_ALPHA);else this.cbs.onStatus?.("WebGL2 is unavailable in this browser");try{this.worker=new Worker(K("mesh-worker.js"),{type:"module"}),this.worker.onmessage=(i)=>this.onWorkerMessage(i.data)}catch{this.cbs.onStatus?.("3D worker unavailable")}if(this.resizeObs=new ResizeObserver(()=>this.scheduleDraw()),this.resizeObs.observe(this.canvas),e.hand)this.hand=e.hand({canvas:this.canvas,draw:()=>{this.draw(performance.now())},view:(i)=>this.lens(i),place:(i)=>this.place(i),panBy:(i,n)=>{this.slide(i,n),this.scheduleDraw()},keep:()=>{let i=[...this.target];return()=>{i.forEach((n,o)=>{this.target[o]=n}),this.scheduleDraw()}}});this.canvas.addEventListener("pointerdown",this.onPointerDown),this.canvas.addEventListener("pointermove",this.onPointerMove),this.canvas.addEventListener("pointerup",this.onPointerUp),this.canvas.addEventListener("pointercancel",this.onPointerUp),this.canvas.addEventListener("wheel",this.onWheel,{passive:!1}),this.canvas.addEventListener("dblclick",this.onDblClick),this.canvas.addEventListener("contextmenu",this.onContextMenu)}texture(t,e,r){let i=t.createTexture();t.activeTexture(t.TEXTURE0+e),t.bindTexture(t.TEXTURE_2D,i);for(let n of[t.TEXTURE_MIN_FILTER,t.TEXTURE_MAG_FILTER])t.texParameteri(t.TEXTURE_2D,n,r);for(let n of[t.TEXTURE_WRAP_S,t.TEXTURE_WRAP_T])t.texParameteri(t.TEXTURE_2D,n,t.CLAMP_TO_EDGE);return i}putRelief(t,e){let r=(h)=>t.getUniformLocation(e,h),i=this.relief;if(t.uniform1i(r("uReliefOn"),i?.any?1:0),t.uniform1i(r("uRelief"),3),t.uniform3f(r("uHeatMix"),0,1,i?.of.mid??this.center[2]),!i)return;let{nx:n,ny:o,x0:u,y0:s,cell:a,half:f}=i.of;if(t.uniform4f(r("uReliefAt"),u,s,a,f),!i.any||!i.stale)return;i.stale=!1,i.tex??=this.texture(t,3,t.LINEAR),t.activeTexture(t.TEXTURE3),t.texImage2D(t.TEXTURE_2D,0,t.RGBA16F,n,o,0,t.RGBA,t.FLOAT,Mt(i.of,!this.moving))}sway(t){if(!this.pointers.size)this.yaw+=t,this.scheduleDraw()}setHeat(t){let e=this.gl;if(!e)return;if(!t){this.film=null,this.scheduleDraw();return}let r=(n,o)=>this.texture(e,n,o);this.heatTex??={faces:r(0,e.LINEAR),shades:r(1,e.LINEAR),parts:r(2,e.NEAREST)};let i=new Uint8Array(t.colors.flatMap((n)=>[1,3,5].map((o)=>parseInt(n.slice(o,o+2),16)).concat(255)));e.activeTexture(e.TEXTURE1),e.texImage2D(e.TEXTURE_2D,0,e.RGBA8,t.colors.length,1,0,e.RGBA,e.UNSIGNED_BYTE,i),this.film={of:t,cells:ut(t.faces),at:0,instant:-1},this.scheduleDraw()}setHeatTime(t){if(this.film)this.film.at=t,this.scheduleDraw()}setSmoke(t){if(this.smokes!==t)this.smokes=t,this.scheduleDraw()}smokes=!0;smoke(t){let e=this.film;return e&&this.smokes?pt(e.of,e.at,t,this.boardMid??this.center[2],(r)=>this.boxOf(r)):null}get boardMid(){return this.relief?.of.mid}boxes=new Map;boxOf(t){let e=this.boxes.get(t);if(e)return e;for(let r of this.partBatches){let i=r.refs?.indexOf(t)??-1;if(i<0)continue;let n=r.kept.positions.length/r.refs.length,o=[1/0,1/0,1/0],u=[-1/0,-1/0,-1/0];for(let a=i*n;a<(i+1)*n;a++){let f=r.kept.positions[a],h=a%3;if(f<o[h])o[h]=f;if(f>u[h])u[h]=f}let s={low:o,high:u};return this.boxes.set(t,s),s}return null}putHeat(t,e,r=!1){let i=(d)=>t.getUniformLocation(e,d),n=this.film,o=this.heatTex;if(t.uniform1i(i("uHeatOn"),n&&o?1:0),t.uniform1i(i("uHeat"),0),t.uniform1i(i("uShades"),1),t.uniform1i(i("uPartHeat"),2),!r)this.uPart=i("uPart");if(!n||!o)return;let{nx:u,ny:s,pitch:a,x0:f,y0:h,scale:l,at:c}=n.of,[g,M,x]=O(c,n.at),m=u*s;if([o.faces,o.shades,o.parts].forEach((d,b)=>{t.activeTexture(t.TEXTURE0+b),t.bindTexture(t.TEXTURE_2D,d)}),n.instant!==g){n.instant=g;let d=new Float32Array(m*4);for(let b=0;b<m;b++)[g*2,g*2+1,M*2,M*2+1].forEach((y,p)=>{d[b*4+p]=n.cells[y*m+b]*l});t.activeTexture(t.TEXTURE0),t.texImage2D(t.TEXTURE_2D,0,t.RGBA16F,u,s,0,t.RGBA,t.FLOAT,d)}if(!r){let d=this.partBatches.flatMap((b)=>(b.refs??[]).map((y)=>st(n.of,y,n.at)));t.activeTexture(t.TEXTURE2),t.texImage2D(t.TEXTURE_2D,0,t.R32F,7,Math.max(1,d.length),0,t.RED,t.FLOAT,new Float32Array(d.length?d.flat():Array(7).fill(-1)))}t.uniform4f(i("uHeatAt"),f,h,u*a,s*a),t.uniform3f(i("uHeatMix"),x,n.of.high-n.of.ambient_c,this.relief?.of.mid??this.center[2])}uPart=null;keptToken(){return this.activeKey&&this.lastMeshId?`${this.activeKey}	${this.lastMeshId}`:""}setTheme(t){if(this.lightTheme!==t)this.lightTheme=t,this.scheduleDraw()}getWireframe(){return this.wireMode}setWireframe(t){if(this.wireMode!==t)this.wireMode=t,this.scheduleDraw()}cycleWireframe(){let t=this.wireMode==="off"?"overlay":this.wireMode==="overlay"?"only":"off";return this.setWireframe(t),t}getShading(){return this.shadeMode}setShading(t){if(this.shadeMode!==t)this.shadeMode=t,this.scheduleDraw()}cycleShading(){let t=this.shadeMode==="studio"?"clay":this.shadeMode==="clay"?"normals":"studio";return this.setShading(t),t}loadRawMesh(t,e,r,i,n,o){if(!this.gl)return;this.activeKey=t,this.clearParts(),this.deleteBatch(this.boardBatch);let u=Math.floor(e.length/9),s=new Uint32Array(u);for(let a=0;a<u;a++){let f=a*12,h=Math.max(0,Math.min(255,Math.round((i[f]??0.7)*255))),l=Math.max(0,Math.min(255,Math.round((i[f+1]??0.7)*255))),c=Math.max(0,Math.min(255,Math.round((i[f+2]??0.7)*255))),g=i[f+3]??1,M=Math.max(0,Math.min(255,Math.round((1-g)*255)));s[a]=(M<<24|h<<16|l<<8|c)>>>0}this.boardBatch=this.uploadBatch(e,r,s,0),this.changed(),this.changed(e),this.center=[n[0],n[1],n[2]],this.target=[n[0],n[1],n[2]],this.radius=Math.max(o,0.001),this.fit(),this.cbs.onStatus?.(""),this.scheduleDraw()}handleFrame(t){let e=typeof t.key==="string"?t.key:"";if(!e)return;if(t.mesh instanceof Uint8Array&&typeof t.n==="number"&&!t.part){this.activeKey=e;let r=t.same instanceof Uint8Array?new Uint8Array(t.same):void 0;this.lastMeshId=r&&typeof t.id==="string"?t.id:it(t.mesh),this.clearParts(),this.cbs.onStatus?.("Building 3D model…");let i=new Uint8Array(t.mesh),n=t.faces instanceof Uint8Array?new Uint8Array(t.faces):void 0,o=[i.buffer];if(n)o.push(n.buffer);if(r)o.push(r.buffer);this.worker?.postMessage({id:this.nextJobId++,kind:"solid",key:e,n:t.n,mesh:i,faces:n,same:r},o);return}if(t.parts&&typeof t.parts==="object"&&!Array.isArray(t.parts)&&!(t.parts instanceof Uint8Array)){if(this.activeKey&&e!==this.activeKey)return;if(this.activeKey=e,this.clearParts(),this.partsTotal=typeof t.parts.of==="number"?t.parts.of:0,this.partsDone=0,this.partsTotal>0)this.cbs.onStatus?.(`Loading parts 0/${this.partsTotal}…`);this.scheduleDraw();return}if(typeof t.part==="string"&&t.mesh instanceof Uint8Array&&t.at instanceof Uint8Array&&typeof t.n==="number"){if(this.activeKey&&e!==this.activeKey)return;let r=new Uint8Array(t.mesh),i=new Uint8Array(t.at),n=t.faces instanceof Uint8Array?new Uint8Array(t.faces):void 0,o=[r.buffer,i.buffer];if(n)o.push(n.buffer);this.worker?.postMessage({id:this.nextJobId++,kind:"part",key:e,partId:t.part,n:t.n,mesh:r,at:i,faces:n,looks:t.looks instanceof Uint8Array?new Uint8Array(t.looks):void 0,refs:Array.isArray(t.refs)?t.refs:[],done:typeof t.done==="number"?t.done:0},o)}}onWorkerMessage(t){if(t.error){this.cbs.onStatus?.(t.error);return}if(t.key!==this.activeKey||!this.gl)return;if(t.kind==="trace"){if(this.packed==="asked"&&t.id===this.packJob)this.packed="yes",this.gotPack(t.pack);return}if(t.kind==="solid"){if(this.deleteBatch(this.boardBatch),this.boardBatch=this.uploadBatch(t.positions,t.normals,t.colors,0),this.changed(),this.changed(t.positions),this.hand)this.corners=[t.positions];if(this.center=[t.center[0],t.center[1],t.center[2]],this.relief={of:tt(t.positions),tex:this.relief?.tex??null,stale:!0,any:!1},this.radius=t.radius,!this.moved||this.moved!==t.key)this.fit();this.cbs.onStatus?.(""),this.scheduleDraw()}else if(t.kind==="part"){let e=this.uploadBatch(t.positions,t.normals,t.colors,performance.now(),t.looks);if(e)this.partBatches.push({...e,refs:t.refs}),this.changed(t.positions);let r=this.relief;if(e&&r&&this.boardBatch)yt(r.of,t.positions),r.any=r.stale=!0;if(this.hand)this.corners.push(t.positions);if(this.partsDone=t.done||this.partsDone+1,this.partsTotal>0&&this.partsDone<this.partsTotal)this.cbs.onStatus?.(`Loading parts ${this.partsDone}/${this.partsTotal}…`,!0);else this.cbs.onStatus?.("",!0);this.scheduleDraw()}}createSubBatch(t,e,r,i,n){let o=this.gl;if(!o||i===0)return null;let u=o.createVertexArray(),s=o.createBuffer(),a=o.createBuffer(),f=o.createBuffer();if(!u||!s||!a||!f)return null;o.bindVertexArray(u),o.bindBuffer(o.ARRAY_BUFFER,s),o.bufferData(o.ARRAY_BUFFER,t,o.STATIC_DRAW),o.enableVertexAttribArray(0),o.vertexAttribPointer(0,3,o.FLOAT,!1,0,0),o.bindBuffer(o.ARRAY_BUFFER,a),o.bufferData(o.ARRAY_BUFFER,e,o.STATIC_DRAW),o.enableVertexAttribArray(1),o.vertexAttribPointer(1,3,o.FLOAT,!1,0,0),o.bindBuffer(o.ARRAY_BUFFER,f),o.bufferData(o.ARRAY_BUFFER,r,o.STATIC_DRAW),o.enableVertexAttribArray(2),o.vertexAttribPointer(2,4,o.UNSIGNED_BYTE,!0,0,0);let h=n?o.createBuffer():null;if(n&&h)o.bindBuffer(o.ARRAY_BUFFER,h),o.bufferData(o.ARRAY_BUFFER,n,o.STATIC_DRAW),o.enableVertexAttribArray(3),o.vertexAttribIPointer(3,1,o.UNSIGNED_SHORT,0,0);else o.vertexAttribI4ui(3,0,0,0,0);return o.bindVertexArray(null),{vao:u,posBuf:s,nrmBuf:a,colBuf:f,lookBuf:h,vertCount:i}}uploadBatch(t,e,r,i,n){if(!this.gl)return null;let o=r.length,u={positions:t,normals:e,colors:r,looks:n,first:-1,each:0},s=(p)=>n?Uint16Array.from(Array.from(n).filter((T,E)=>p===null||r[E]>>>24>0===p).flatMap((T)=>[T,T,T])):null,a=0,f=0;for(let p=0;p<o;p++)if(r[p]>>>24===0)a++;else f++;if(f===0||a===0){let p=new Uint8Array(o*12);for(let E=0;E<o;E++){let R=r[E],S=255-(R>>>24&255),A=R>>>16&255,k=R>>>8&255,L=R&255,v=E*12;p[v]=A,p[v+1]=k,p[v+2]=L,p[v+3]=S,p[v+4]=A,p[v+5]=k,p[v+6]=L,p[v+7]=S,p[v+8]=A,p[v+9]=k,p[v+10]=L,p[v+11]=S}let T=this.createSubBatch(t,e,p,o*3,s(null));if(!T)return null;return f===0?{opaque:T,translucent:null,fadeStartMs:i,kept:u}:{opaque:null,translucent:T,fadeStartMs:i,kept:u}}let h=new Float32Array(a*9),l=new Float32Array(a*9),c=new Uint8Array(a*12),g=new Float32Array(f*9),M=new Float32Array(f*9),x=new Uint8Array(f*12),m=0,d=0;for(let p=0;p<o;p++){let T=r[p],E=T>>>24&255,R=255-E,S=T>>>16&255,A=T>>>8&255,k=T&255,L=p*9;if(E===0){let v=m*9;for(let F=0;F<9;F++)h[v+F]=t[L+F],l[v+F]=e[L+F];let w=m*12;c[w]=S,c[w+1]=A,c[w+2]=k,c[w+3]=255,c[w+4]=S,c[w+5]=A,c[w+6]=k,c[w+7]=255,c[w+8]=S,c[w+9]=A,c[w+10]=k,c[w+11]=255,m++}else{let v=d*9;for(let F=0;F<9;F++)g[v+F]=t[L+F],M[v+F]=e[L+F];let w=d*12;x[w]=S,x[w+1]=A,x[w+2]=k,x[w+3]=R,x[w+4]=S,x[w+5]=A,x[w+6]=k,x[w+7]=R,x[w+8]=S,x[w+9]=A,x[w+10]=k,x[w+11]=R,d++}}let b=this.createSubBatch(h,l,c,a*3,s(!1)),y=this.createSubBatch(g,M,x,f*3,s(!0));if(!b&&!y)return null;return{opaque:b,translucent:y,fadeStartMs:i,kept:u}}deleteSubBatch(t){let e=this.gl;if(!e||!t)return;e.deleteVertexArray(t.vao),e.deleteBuffer(t.posBuf),e.deleteBuffer(t.nrmBuf),e.deleteBuffer(t.colBuf),e.deleteBuffer(t.lookBuf)}deleteBatch(t){if(!t)return;this.deleteSubBatch(t.opaque),this.deleteSubBatch(t.translucent)}clearParts(){for(let t of this.partBatches)this.deleteBatch(t);if(this.partBatches=[],this.packed="no",this.moving)this.moving.stale=!0;if(this.relief?.any){for(let t of this.relief.of.high)t.fill(0);this.relief.any=!1}this.corners=this.corners.slice(0,1)}fit(){this.setView("fit")}setView(t){this.moved="";let e=35*Math.PI/180,r=this.canvas.getBoundingClientRect(),i=r.width>1&&r.height>1?r.width/r.height:1,n=i<1?Math.atan(Math.tan(e*0.5)*i):e*0.5;this.dist=this.radius/Math.sin(n)*1.18,this.target=[this.center[0],this.center[1],this.center[2]];let{yaw:o,pitch:u}=nt(t);this.yaw=o,this.pitch=u,this.scheduleDraw()}lookAt(t){if(this.target=[t.at[0],t.at[1],this.center[2]],this.dist=Math.min(this.radius*4,Math.max(t.half,1)*9),t.back?this.pitch>-0.3:this.pitch<0.3)this.pitch=t.back?-0.8:0.8;this.moved=this.activeKey,this.cbs.onUserMove?.(),this.scheduleDraw()}snapPng(){if(!this.shownAt)this.draw(performance.now());return new Promise((t)=>{this.canvas.toBlob((e)=>t(e),"image/png")})}scheduleDraw(){if(this.dirty)return;this.dirty=!0,this.rafId=requestAnimationFrame((t)=>{this.dirty=!1,this.rafId=0;let e=this.draw(t);if(this.settle(e),this.hand?.paint(),e)this.scheduleDraw()})}tracer=null;packed="no";packJob=0;stillAt=0;traceRaf=0;shownAt=0;traceMode="auto";cam=null;setTracing(t){this.traceMode=t,this.stopTrace(),this.scheduleDraw()}tracingNow(){return this.traceMode==="on"||this.traceMode==="auto"&&!this.slow&&!this.noTracer&&!this.tracer?.broken}traced(){return this.shownAt&&this.tracer?this.tracer.count/this.tracer.samples:0}stopTrace(){if(this.traceRaf)cancelAnimationFrame(this.traceRaf),this.traceRaf=0;if(this.shownAt)this.cbs.onTraced?.(0);this.shownAt=0,this.stillAt=0,this.tracing=!1,this.drawnCount=-1}settle(t){if(this.stopTrace(),!this.gl||t||this.traceMode==="off"||this.wireMode!=="off"||this.shadeMode!=="studio"||!this.boardBatch)return;if(this.smoke(this.seenFrom(this.cam?.eye[2]??1))?.many)return;if(this.slow&&this.traceMode==="auto"||this.noTracer||!this.gl.getExtension("EXT_color_buffer_float"))return;this.stillAt=performance.now(),this.traceRaf=requestAnimationFrame(this.traceStep)}gotPack(t){this.tracer?.setScene(t)}slow=!1;noTracer=!1;gone=!1;traceStep=(t)=>{this.traceRaf=0;let e=this.gl,r=this.cam;if(!e||!r||this.pointers.size&&this.stillAt+200>t){this.traceRaf=requestAnimationFrame(this.traceStep);return}if(t-this.stillAt<180){this.traceRaf=requestAnimationFrame(this.traceStep);return}let i=this.tracer;if(!i){import(K("trace3d.js")).then((o)=>{if(!this.gone&&!this.tracer)this.tracer=new o.Tracer(e);this.traceRaf||=requestAnimationFrame(this.traceStep)},()=>{this.noTracer=!0,this.cbs.onTraced?.(0)});return}if(i.broken)return;if(this.packed==="no"){let n=0,o=[this.boardBatch,...this.partBatches].map((u)=>{let s=u.refs?.length??0,a={...u.kept,first:u===this.boardBatch?-1:n,each:s?u.kept.colors.length/s:0};return n+=s,a});this.packed="asked",i.setScene(null),this.packJob=this.nextJobId++,this.worker?.postMessage({id:this.packJob,kind:"trace",key:this.activeKey,batches:o})}if(this.packed==="yes"&&i.ready){if(!this.tracing){let n=this.seenFrom(r.eye[2]),[o,u]=this.reach;i.look({...r,tan:et,width:this.canvas.width,height:this.canvas.height,table:n>0?o[2]-0.05:u[2]+0.05,side:n,rig:this.rigs[n>0?0:1],...this.backdrop(),lens:this.dist*0.0022,focus:this.dist,heat:this.film?(s)=>{this.putHeat(e,s,!0),e.uniform1f(e.getUniformLocation(s,"uHeatHalf"),this.relief?.of.half??0)}:void 0}),this.tracing=!0}if(i.step(t)){if(this.traceMode==="auto"&&i.count>=2&&i.pace>600){this.slow=!0,this.cbs.onTraced?.(0);return}let n=i.count;if(n>=4&&(n<=16||n%8===0))this.shownAt||=t}if(this.shownAt){let n=Math.min(1,(t-this.shownAt)/350);if(n<1||i.count!==this.drawnCount){if(n<1)this.draw(t);i.show(n),this.drawnCount=n<1?-1:i.count,this.cbs.onTraced?.(this.traced())}if(i.count>=i.samples&&n>=1)return}}this.traceRaf=requestAnimationFrame(this.traceStep)};drawnCount=-1;tracing=!1;drawSubBatch(t){if(!t||!this.gl)return;if(this.film){let e=0,i=this.partBatches.find((n)=>n.opaque===t||n.translucent===t||(e+=n.refs?.length??0,!1))?.refs?.length??0;this.gl.uniform2i(this.uPart,e,i?t.vertCount/i:0)}this.gl.bindVertexArray(t.vao),this.gl.drawArrays(this.gl.TRIANGLES,0,t.vertCount)}draw(t){let e=this.gl;if(!e||!this.prog)return!1;let r=this.canvas.getBoundingClientRect(),i=Math.max(1,Math.round(r.width)),n=Math.max(1,Math.round(r.height)),o=Math.min(window.devicePixelRatio||1,2),u=Math.round(i*o),s=Math.round(n*o);if(this.canvas.width!==u||this.canvas.height!==s)this.canvas.width=u,this.canvas.height=s;if(!this.boardBatch&&this.partBatches.length===0)return e.viewport(0,0,u,s),!1;let{eye:a,fwd:f,right:h,up:l,mvp:c}=this.pose(u,s);this.cam={eye:a,right:h,up:l,fwd:f};let g=Math.max(0.01,this.dist*0.01),M=Math.max(this.dist*12,this.radius*24),x=!1,m=[],d=[];for(let A of this.partBatches){let k=t-A.fadeStartMs,L=A.fadeStartMs===0?1:Math.min(1,Math.max(0,k/300));if(L<1){if(x=!0,L>0)d.push({batch:A,fade:L})}else m.push(A)}this.keepUp(t);let b=this.prog,y=this.wireMode==="off"&&this.shadeMode==="studio"?this.moves():null,[p,T]=this.reach,E=this.seenFrom(a[2]),R={mvp:c,eye:a,right:h,up:l,fwd:f,tan:et,near:g,far:M,width:u,height:s,low:p,high:T,side:E,table:E>0?p[2]-0.05:T[2]+0.05,rig:this.rigs[E>0?0:1],...this.backdrop(),smoke:this.smoke(E)},S=(A,k)=>{e.useProgram(b);let L=(v)=>e.getUniformLocation(b,v);if(e.uniformMatrix4fv(this.uMvp,!1,A),e.uniform3f(this.uEye,a[0],a[1],k?2*R.table-a[2]:a[2]),e.uniform3f(this.uRight,h[0],h[1],h[2]),e.uniform3f(this.uUp,l[0],l[1],l[2]),e.uniform3f(this.uFwd,f[0],f[1],k?-f[2]:f[2]),e.uniform1i(this.uWireMode,this.wireMode==="only"?2:this.wireMode==="overlay"?1:0),e.uniform1f(this.uPixel,2*et/s),e.uniform1i(this.uShadeMode,this.shadeMode==="normals"?2:this.shadeMode==="clay"?1:0),e.uniform1i(L("uDirect"),y?0:1),V(e,b,R.rig,E),e.uniform3fv(L("uFalls"),R.rig.falls),e.uniform1fv(L("uLampWide"),N.map((v)=>(v.half[0]+v.half[1])/2)),e.uniform1i(L("uShadow"),4),e.uniform1i(L("uShadowFar"),5),y?.putShadows(b),this.putRelief(e,b),this.putHeat(e,b),e.enable(e.DEPTH_TEST),e.depthMask(!0),e.disable(e.BLEND),e.uniform1f(this.uFade,1),this.boardBatch)this.drawSubBatch(this.boardBatch.opaque);for(let v of m)this.drawSubBatch(v.opaque);if(e.colorMask(!1,!1,!1,!1),e.depthMask(!0),e.depthFunc(e.LESS),e.disable(e.BLEND),e.uniform1f(this.uFade,1),this.boardBatch)this.drawSubBatch(this.boardBatch.translucent);for(let v of m)this.drawSubBatch(v.translucent);if(e.colorMask(!0,!0,!0,!0),e.depthMask(!1),e.depthFunc(e.LEQUAL),e.enable(e.BLEND),this.boardBatch)this.drawSubBatch(this.boardBatch.translucent);for(let v of m)this.drawSubBatch(v.translucent);e.depthFunc(e.LESS);for(let{batch:v,fade:w}of d)e.uniform1f(this.uFade,w),this.drawSubBatch(v.opaque),this.drawSubBatch(v.translucent);e.depthMask(!0),e.bindVertexArray(null)};if(y)return y.shadows(R,{opaque:()=>{for(let A of[this.boardBatch,...this.partBatches])this.drawPlain(A?.opaque)}}),y.frame(R,S),x;if(e.viewport(0,0,u,s),e.depthMask(!0),e.clear(e.DEPTH_BUFFER_BIT),this.bgProg&&this.bgVao){e.disable(e.DEPTH_TEST),e.disable(e.BLEND),e.depthMask(!1),e.useProgram(this.bgProg);let A=this.lightTheme?Ot:zt,k=this.lightTheme?Wt:Gt;e.uniform3f(this.uBgTop,A[0],A[1],A[2]),e.uniform3f(this.uBgBot,k[0],k[1],k[2]),e.bindVertexArray(this.bgVao),e.drawArrays(e.TRIANGLE_STRIP,0,4),e.bindVertexArray(null)}return S(c,!1),x}keepUp(t){let e=t-this.lastDraw;if(this.lastDraw=t,!this.pointers.size||e>1000||!this.moving){this.late=0;return}if(this.late=e>45?this.late+1:Math.max(0,this.late-1),this.late<10)return;if(this.late=0,this.moving.rich)this.moving.rich=!1;else if(this.moving.destroy(),this.moving=null,this.relief)this.relief.stale=!0}lastDraw=0;late=0;rigs=[Y(1),Y(-1)];reach=[[0,0,0],[0,0,0]];seenFrom(t){return t<(this.reach[0][2]+this.reach[1][2])/2?-1:1}backdrop(){let t=(e)=>ct([e>>16&255,e>>8&255,e&255].map((r)=>r/255));return this.lightTheme?{top:t(16119544),bottom:t(14804201)}:{top:t(5067614),bottom:t(3488323)}}moving;moves(){if(this.moving===void 0)try{this.moving=this.gl&&X.able(this.gl)?new X(this.gl):null}catch(t){console.warn("3D view: plain light only",t),this.moving=null}return this.moving}changed(t){if(this.packed="no",this.boxes.clear(),this.moving)this.moving.stale=!0;if(!t){this.reach=[[1/0,1/0,1/0],[-1/0,-1/0,-1/0]];return}let[e,r]=this.reach;for(let i=0;i<t.length;i++){let n=i%3,o=t[i];if(o<e[n])e[n]=o;if(o>r[n])r[n]=o}}drawPlain(t){if(!t||!this.gl)return;this.gl.bindVertexArray(t.vao),this.gl.drawArrays(this.gl.TRIANGLES,0,t.vertCount)}onPointerDown=(t)=>{if(this.canvas.setPointerCapture(t.pointerId),this.pointers.set(t.pointerId,{x:t.clientX,y:t.clientY,button:t.button,shift:t.shiftKey}),this.tapAt=this.pointers.size===1&&t.button===0?{id:t.pointerId,x:t.clientX,y:t.clientY}:null,this.hand?.down(t,this.pointers.size))return;if(this.pointers.size===2){let[e,r]=Array.from(this.pointers.values());this.pinchDist=Math.hypot(r.x-e.x,r.y-e.y)||1,this.pinchMid=[(e.x+r.x)/2,(e.y+r.y)/2]}};onPointerMove=(t)=>{let e=this.pointers.get(t.pointerId);if(!e)return;let r=t.clientX-e.x,i=t.clientY-e.y;if(e.x=t.clientX,e.y=t.clientY,this.hand?.move(t))return;if(this.tapAt&&Math.hypot(t.clientX-this.tapAt.x,t.clientY-this.tapAt.y)>6)this.tapAt=null;if(this.pointers.size===2){let[n,o]=Array.from(this.pointers.values()),u=Math.hypot(o.x-n.x,o.y-n.y)||1;if(this.pinchDist>0)this.dist=Math.max(Math.min(this.radius*0.015,0.5),Math.min(this.radius*20,this.dist*(this.pinchDist/u)));this.pinchDist=u;let s=[(n.x+o.x)/2,(n.y+o.y)/2];if(this.hand)this.slide(s[0]-this.pinchMid[0],s[1]-this.pinchMid[1]);this.pinchMid=s,this.moved=this.activeKey,this.cbs.onUserMove?.(),this.scheduleDraw();return}if(e.button===2||e.button===1||e.shift){let n=this.dist*0.0014,o=Math.cos(this.yaw),u=Math.sin(this.yaw);this.target[0]-=r*o*n,this.target[1]-=r*u*n,this.target[2]+=i*n}else this.yaw+=r*0.008,this.pitch=Math.max(-Math.PI*0.49,Math.min(Math.PI*0.49,this.pitch+i*0.008));this.moved=this.activeKey,this.cbs.onUserMove?.(),this.scheduleDraw()};pinchMid=[0,0];slide(t,e){let r=this.canvas.clientHeight||1,{right:i,up:n}=this.pose(this.canvas.clientWidth||1,r),o=2*this.dist*Math.tan(j/2)/r;for(let u of[0,1,2])this.target[u]+=(n[u]*e-i[u]*t)*o}onPointerUp=(t)=>{let e=this.hand?.up(t);if(this.pointers.delete(t.pointerId),!e&&this.hand&&t.type==="pointerup"&&this.tapAt?.id===t.pointerId){let r=this.canvas.getBoundingClientRect();this.hand.tapped([t.clientX-r.left,t.clientY-r.top])}if(this.tapAt=null,this.pointers.size<2)this.pinchDist=0};onWheel=(t)=>{t.preventDefault();let e=t.deltaY<0?0.8620689655172414:1.16;this.dist=Math.max(Math.min(this.radius*0.015,0.5),Math.min(this.radius*20,this.dist*e)),this.moved=this.activeKey,this.cbs.onUserMove?.(),this.scheduleDraw()};onDblClick=()=>{if(this.hand&&this.hand.mode!=="move")return;this.fit()};onContextMenu=(t)=>{t.preventDefault()};destroy(){if(this.hand?.destroy(),this.rafId)cancelAnimationFrame(this.rafId);if(this.gone=!0,this.stopTrace(),this.tracer?.destroy(),this.moving?.destroy(),this.resizeObs.disconnect(),this.canvas.removeEventListener("pointerdown",this.onPointerDown),this.canvas.removeEventListener("pointermove",this.onPointerMove),this.canvas.removeEventListener("pointerup",this.onPointerUp),this.canvas.removeEventListener("pointercancel",this.onPointerUp),this.canvas.removeEventListener("wheel",this.onWheel),this.canvas.removeEventListener("dblclick",this.onDblClick),this.canvas.removeEventListener("contextmenu",this.onContextMenu),this.deleteBatch(this.boardBatch),this.clearParts(),this.gl){if(this.bgVao)this.gl.deleteVertexArray(this.bgVao);if(this.bgProg)this.gl.deleteProgram(this.bgProg);if(this.prog)this.gl.deleteProgram(this.prog);this.gl.getExtension("WEBGL_lose_context")?.loseContext(),this.gl=null}this.worker?.terminate(),this.canvas.width=0,this.canvas.height=0,this.canvas.remove()}}export{$t as Solid3DViewer};
