function D(t){let e=0xcbf29ce484222325n,n=0x100000001b3n,i=0xffffffffffffffffn;for(let r=0;r<t.length;r++)e=(e^BigInt(t[r]))*n&i;return e.toString(16).padStart(16,"0")}var H=[[48,0,5791108,"b.fab"],[46,1,2550271,"b.crtyd","b.courtyard"],[34,2,49858,"b.paste"],[36,3,15250087,"b.silks","b.silkscreen"],[38,4,196590,"b.mask"],[31,5,5078980,"b.cu"],[6,6,8361568,"in6.cu"],[5,7,14181631,"in5.cu"],[4,8,5887065,"in4.cu"],[3,9,49858,"in3.cu"],[2,10,12714178,"in2.cu"],[1,11,12763648,"in1.cu"],[0,12,13120564,"f.cu"],[-1,13,14198848,"*.cu"],[39,14,14181631,"f.mask"],[35,15,11837594,"f.paste"],[37,16,15920545,"f.silks","f.silkscreen"],[47,17,16721634,"f.crtyd","f.courtyard"],[49,18,11513775,"f.fab"],[40,19,12763842,"dwgs.user","user.drawings"],[41,20,4882372,"cmts.user","user.comments"],[45,21,16721634,"margin"],[44,22,13685453,"edge.cuts"],[1001,23,14737632,"via"],[1000,24,1118481,"hole"],[42,25,5096554,"eco1.user","user.eco1"],[43,26,12890189,"eco2.user","user.eco2"],[32,27,5791108,"b.adhes","b.adhesive"],[33,28,11513775,"f.adhes","f.adhesive"]],F=new Map;for(let[t,e,n,...i]of H){if(t>=0)F.set(t,[e,n]);for(let r of i)F.set(r,[e,n])}function U(t){switch(t){case"top":return{yaw:0,pitch:Math.PI*0.499};case"bottom":return{yaw:0,pitch:-Math.PI*0.499};case"front":return{yaw:0,pitch:0};case"right":return{yaw:Math.PI*0.5,pitch:0};case"back":return{yaw:Math.PI,pitch:0};case"left":return{yaw:-Math.PI*0.5,pitch:0};case"iso":case"fit":default:return{yaw:0.6,pitch:0.7}}}var z=[],L={};for(let[t,e]of Object.entries({en:[],es:[],ja:[]})){let n={};e.forEach((i,r)=>{if(i!==null)n[z[r]]=i}),L[t]=n}var O=q();var C=new Map;for(let[t,e]of Object.entries(L.en||{}))if(typeof e==="string"&&!C.has(e))C.set(e,t);function q(){let t=typeof navigator<"u"&&navigator.language?navigator.language.toLowerCase():"en";if(t.startsWith("ja"))return"ja";if(t.startsWith("es"))return"es";return"en"}function j(){if(typeof document<"u"&&document.documentElement)document.documentElement.lang=O}j();function T(t,e){if(t.length<2)return[0,0,0];let n=0;while(n<t.length-2&&t[n+1]<=e)n++;return[n,n+1,Math.min(1,Math.max(0,(e-t[n])/(t[n+1]-t[n])))]}var _=(t,e,n)=>{let[i,r,o]=T(t,n);return e[i]+(e[r]-e[i])*o};function I(t){let e=Uint8Array.from(atob(t),(r)=>r.charCodeAt(0)),n=new DataView(e.buffer),i=new Uint16Array(e.length/2);for(let r=0;r<i.length;r++)i[r]=n.getUint16(r*2,!0);return i}var K=`#version 300 es
precision highp float;
out vec2 vUv;
void main() {
  float x = (gl_VertexID & 1) == 0 ? -1.0 : 1.0;
  float y = (gl_VertexID & 2) == 0 ? -1.0 : 1.0;
  vUv = vec2(x * 0.5 + 0.5, 1.0 - (y * 0.5 + 0.5));
  gl_Position = vec4(x, y, 0.0, 1.0);
}
`,X=`#version 300 es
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
`,Y=`#version 300 es
precision highp float;
layout(location = 0) in vec3 aPos;
layout(location = 1) in vec3 aNrm;
layout(location = 2) in vec4 aCol;

uniform mat4 uMvp;
uniform sampler2D uPartHeat; // each instance's rise over the air, K; under 0 when it is not known
uniform ivec2 uPart; // the batch's first instance there, and the vertices of one (0: the board)

flat out float vRise;
out vec3 vPos;
out vec3 vNrm;
out vec4 vCol;
out vec3 vBary;

void main() {
  vRise = uPart.y > 0 ? texelFetch(uPartHeat, ivec2(uPart.x + gl_VertexID / uPart.y, 0), 0).r : -1.0;
  vPos = aPos;
  vNrm = aNrm;
  vCol = aCol;
  int vid = gl_VertexID % 3;
  vBary = vid == 0 ? vec3(1.0, 0.0, 0.0) : (vid == 1 ? vec3(0.0, 1.0, 0.0) : vec3(0.0, 0.0, 1.0));
  gl_Position = uMvp * vec4(aPos, 1.0);
}
`,J=`#version 300 es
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
flat in float vRise;
uniform bool uHeatOn;
uniform bool uIsPart;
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
    float rise = vRise;
    if (!uIsPart) {
      vec4 h = texture(uHeat, vec2(vPos.x - uHeatAt.x, -vPos.y - uHeatAt.y) / uHeatAt.zw);
      vec2 faces = mix(h.xy, h.zw, uHeatMix.x);
      rise = vPos.z > uHeatMix.z ? faces.x : faces.y;
    }
    float way = clamp(rise / uHeatMix.y, 0.0, 1.0);
    float n = float(textureSize(uShades, 0).x);
    vec3 hot = texture(uShades, vec2((way * (n - 1.0) + 0.5) / n, 0.5)).rgb;
    float light = 0.42 + 0.45 * max(dot(N, keyDir), 0.0) + 0.18 * max(dot(N, fillDir), 0.0);
    // what is hot shines, and what has not warmed looks as it is
    hot *= mix(0.35 + 0.72 * light, 1.05, smoothstep(0.45, 1.0, way));
    shown = mix(shown, hot, smoothstep(0.6, 9.0, rise) * 0.93);
  }
  outColor = vec4(shown, outAlpha);
}
`;function A(t){let e=t/255;return e<=0.04045?e/12.92:Math.pow((e+0.055)/1.055,2.4)}var Z=[A(77),A(83),A(94)],Q=[A(53),A(58),A(67)],tt=[A(245),A(246),A(248)],et=[A(225),A(228),A(233)];function N(t,e,n){let i=t.createShader(e);if(!i)throw Error("createShader failed");if(t.shaderSource(i,n),t.compileShader(i),!t.getShaderParameter(i,t.COMPILE_STATUS)){let r=t.getShaderInfoLog(i)||"shader compile error";throw t.deleteShader(i),Error(r)}return i}function W(t,e,n){let i=N(t,t.VERTEX_SHADER,e),r=N(t,t.FRAGMENT_SHADER,n),o=t.createProgram();if(!o)throw Error("createProgram failed");if(t.attachShader(o,i),t.attachShader(o,r),t.linkProgram(o),t.deleteShader(i),t.deleteShader(r),!t.getProgramParameter(o,t.LINK_STATUS)){let s=t.getProgramInfoLog(o)||"program link error";throw t.deleteProgram(o),Error(s)}return o}function rt(t,e){let n=new Float32Array(16);for(let i=0;i<4;i++)for(let r=0;r<4;r++)n[i*4+r]=t[0+r]*e[i*4+0]+t[4+r]*e[i*4+1]+t[8+r]*e[i*4+2]+t[12+r]*e[i*4+3];return n}function nt(t,e,n,i){let r=1/Math.tan(t*0.5),o=1/(n-i),s=new Float32Array(16);return s[0]=r/e,s[5]=r,s[10]=(i+n)*o,s[11]=-1,s[14]=2*i*n*o,s}function V(t){let e=Math.hypot(t[0],t[1],t[2])||1;return[t[0]/e,t[1]/e,t[2]/e]}function G(t,e){return[t[1]*e[2]-t[2]*e[1],t[2]*e[0]-t[0]*e[2],t[0]*e[1]-t[1]*e[0]]}function R(t,e){return t[0]*e[0]+t[1]*e[1]+t[2]*e[2]}class it{canvas;gl=null;bgProg=null;bgVao=null;uBgTop=null;uBgBot=null;prog=null;uMvp=null;uEye=null;uRight=null;uUp=null;uFwd=null;uFade=null;uWireMode=null;uShadeMode=null;worker=null;film=null;heatTex=null;boardBatch=null;partBatches=[];activeKey="";lastMeshId="";nextJobId=1;partsTotal=0;partsDone=0;center=[0,0,0];target=[0,0,0];radius=50;dist=120;yaw=0.6;pitch=0.7;lightTheme=!1;wireMode="off";shadeMode="studio";dirty=!1;rafId=0;pointers=new Map;pinchDist=0;resizeObs;cbs;constructor(t,e={}){this.cbs=e,this.canvas=document.createElement("canvas"),this.canvas.className="bp-viewer-canvas",this.canvas.style.width="100%",this.canvas.style.height="100%",this.canvas.style.display="block",this.canvas.style.touchAction="none",t.appendChild(this.canvas);let n=this.canvas.getContext("webgl2",{antialias:!0,alpha:!1,preserveDrawingBuffer:!0});if(n)this.gl=n,this.bgProg=W(n,K,X),this.bgVao=n.createVertexArray(),this.uBgTop=n.getUniformLocation(this.bgProg,"uBgTop"),this.uBgBot=n.getUniformLocation(this.bgProg,"uBgBot"),this.prog=W(n,Y,J),this.uMvp=n.getUniformLocation(this.prog,"uMvp"),this.uEye=n.getUniformLocation(this.prog,"uEye"),this.uRight=n.getUniformLocation(this.prog,"uRight"),this.uUp=n.getUniformLocation(this.prog,"uUp"),this.uFwd=n.getUniformLocation(this.prog,"uFwd"),this.uFade=n.getUniformLocation(this.prog,"uFade"),this.uWireMode=n.getUniformLocation(this.prog,"uWireMode"),this.uShadeMode=n.getUniformLocation(this.prog,"uShadeMode"),n.enable(n.DEPTH_TEST),n.blendFunc(n.SRC_ALPHA,n.ONE_MINUS_SRC_ALPHA);else this.cbs.onStatus?.("WebGL2 is unavailable in this browser");try{this.worker=new Worker("/assets/mesh-worker.js",{type:"module"}),this.worker.onmessage=(i)=>this.onWorkerMessage(i.data)}catch{this.cbs.onStatus?.("3D worker unavailable")}this.resizeObs=new ResizeObserver(()=>this.scheduleDraw()),this.resizeObs.observe(this.canvas),this.canvas.addEventListener("pointerdown",this.onPointerDown),this.canvas.addEventListener("pointermove",this.onPointerMove),this.canvas.addEventListener("pointerup",this.onPointerUp),this.canvas.addEventListener("pointercancel",this.onPointerUp),this.canvas.addEventListener("wheel",this.onWheel,{passive:!1}),this.canvas.addEventListener("dblclick",this.onDblClick),this.canvas.addEventListener("contextmenu",this.onContextMenu)}setHeat(t){let e=this.gl;if(!e)return;if(!t){this.film=null,this.scheduleDraw();return}let n=(r,o)=>{let s=e.createTexture();e.activeTexture(e.TEXTURE0+r),e.bindTexture(e.TEXTURE_2D,s);for(let f of[e.TEXTURE_MIN_FILTER,e.TEXTURE_MAG_FILTER])e.texParameteri(e.TEXTURE_2D,f,o);for(let f of[e.TEXTURE_WRAP_S,e.TEXTURE_WRAP_T])e.texParameteri(e.TEXTURE_2D,f,e.CLAMP_TO_EDGE);return s};this.heatTex??={faces:n(0,e.LINEAR),shades:n(1,e.LINEAR),parts:n(2,e.NEAREST)};let i=new Uint8Array(t.colors.flatMap((r)=>[1,3,5].map((o)=>parseInt(r.slice(o,o+2),16)).concat(255)));e.activeTexture(e.TEXTURE1),e.texImage2D(e.TEXTURE_2D,0,e.RGBA8,t.colors.length,1,0,e.RGBA,e.UNSIGNED_BYTE,i),this.film={of:t,cells:I(t.faces),at:0,instant:-1},this.scheduleDraw()}setHeatTime(t){if(this.film)this.film.at=t,this.scheduleDraw()}putHeat(t,e){let n=(l)=>t.getUniformLocation(e,l),i=this.film,r=this.heatTex;if(t.uniform1i(n("uHeatOn"),i&&r?1:0),t.uniform1i(n("uHeat"),0),t.uniform1i(n("uShades"),1),t.uniform1i(n("uPartHeat"),2),this.uPart=n("uPart"),this.uIsPart=n("uIsPart"),!i||!r)return;let{nx:o,ny:s,pitch:f,x0:p,y0:h,scale:E,at:P}=i.of,[u,d,k]=T(P,i.at),g=o*s;if(i.instant!==u){i.instant=u;let l=new Float32Array(g*4);for(let m=0;m<g;m++)[u*2,u*2+1,d*2,d*2+1].forEach((S,w)=>{l[m*4+w]=i.cells[S*g+m]*E});t.activeTexture(t.TEXTURE0),t.texImage2D(t.TEXTURE_2D,0,t.RGBA16F,o,s,0,t.RGBA,t.FLOAT,l)}let x=this.partBatches.flatMap((l)=>(l.refs??[]).map((m)=>i.of.parts[m]?_(P,i.of.parts[m],i.at)-i.of.ambient_c:-1));t.activeTexture(t.TEXTURE2),t.texImage2D(t.TEXTURE_2D,0,t.R32F,Math.max(1,x.length),1,0,t.RED,t.FLOAT,new Float32Array(x.length?x:[-1])),t.uniform4f(n("uHeatAt"),p,h,o*f,s*f),t.uniform3f(n("uHeatMix"),k,i.of.high-i.of.ambient_c,this.center[2])}uPart=null;uIsPart=null;keptToken(){return this.activeKey&&this.lastMeshId?`${this.activeKey}	${this.lastMeshId}`:""}setTheme(t){if(this.lightTheme!==t)this.lightTheme=t,this.scheduleDraw()}getWireframe(){return this.wireMode}setWireframe(t){if(this.wireMode!==t)this.wireMode=t,this.scheduleDraw()}cycleWireframe(){let t=this.wireMode==="off"?"overlay":this.wireMode==="overlay"?"only":"off";return this.setWireframe(t),t}getShading(){return this.shadeMode}setShading(t){if(this.shadeMode!==t)this.shadeMode=t,this.scheduleDraw()}cycleShading(){let t=this.shadeMode==="studio"?"clay":this.shadeMode==="clay"?"normals":"studio";return this.setShading(t),t}loadRawMesh(t,e,n,i,r,o){if(!this.gl)return;this.activeKey=t,this.clearParts(),this.deleteBatch(this.boardBatch);let s=Math.floor(e.length/9),f=new Uint32Array(s);for(let p=0;p<s;p++){let h=p*12,E=Math.max(0,Math.min(255,Math.round((i[h]??0.7)*255))),P=Math.max(0,Math.min(255,Math.round((i[h+1]??0.7)*255))),u=Math.max(0,Math.min(255,Math.round((i[h+2]??0.7)*255))),d=i[h+3]??1,k=Math.max(0,Math.min(255,Math.round((1-d)*255)));f[p]=(k<<24|E<<16|P<<8|u)>>>0}this.boardBatch=this.uploadBatch(e,n,f,0),this.center=[r[0],r[1],r[2]],this.target=[r[0],r[1],r[2]],this.radius=Math.max(o,0.001),this.fit(),this.cbs.onStatus?.(""),this.scheduleDraw()}handleFrame(t){let e=typeof t.key==="string"?t.key:"";if(!e)return;if(t.mesh instanceof Uint8Array&&typeof t.n==="number"&&!t.part){this.activeKey=e;let n=t.same instanceof Uint8Array?new Uint8Array(t.same):void 0;this.lastMeshId=n&&typeof t.id==="string"?t.id:D(t.mesh),this.clearParts(),this.cbs.onStatus?.("Building 3D model…");let i=new Uint8Array(t.mesh),r=t.faces instanceof Uint8Array?new Uint8Array(t.faces):void 0,o=[i.buffer];if(r)o.push(r.buffer);if(n)o.push(n.buffer);this.worker?.postMessage({id:this.nextJobId++,kind:"solid",key:e,n:t.n,mesh:i,faces:r,same:n},o);return}if(t.parts&&typeof t.parts==="object"&&!Array.isArray(t.parts)&&!(t.parts instanceof Uint8Array)){if(this.activeKey&&e!==this.activeKey)return;if(this.activeKey=e,this.clearParts(),this.partsTotal=typeof t.parts.of==="number"?t.parts.of:0,this.partsDone=0,this.partsTotal>0)this.cbs.onStatus?.(`Loading parts 0/${this.partsTotal}…`);this.scheduleDraw();return}if(typeof t.part==="string"&&t.mesh instanceof Uint8Array&&t.at instanceof Uint8Array&&typeof t.n==="number"){if(this.activeKey&&e!==this.activeKey)return;let n=new Uint8Array(t.mesh),i=new Uint8Array(t.at),r=t.faces instanceof Uint8Array?new Uint8Array(t.faces):void 0,o=[n.buffer,i.buffer];if(r)o.push(r.buffer);this.worker?.postMessage({id:this.nextJobId++,kind:"part",key:e,partId:t.part,n:t.n,mesh:n,at:i,faces:r,refs:Array.isArray(t.refs)?t.refs:[],done:typeof t.done==="number"?t.done:0},o)}}onWorkerMessage(t){if(t.error){this.cbs.onStatus?.(t.error);return}if(t.key!==this.activeKey||!this.gl)return;if(t.kind==="solid")this.deleteBatch(this.boardBatch),this.boardBatch=this.uploadBatch(t.positions,t.normals,t.colors,0),this.center=[t.center[0],t.center[1],t.center[2]],this.target=[t.center[0],t.center[1],t.center[2]],this.radius=t.radius,this.fit(),this.cbs.onStatus?.(""),this.scheduleDraw();else if(t.kind==="part"){let e=this.uploadBatch(t.positions,t.normals,t.colors,performance.now());if(e)this.partBatches.push({...e,refs:t.refs});if(this.partsDone=t.done||this.partsDone+1,this.partsTotal>0&&this.partsDone<this.partsTotal)this.cbs.onStatus?.(`Loading parts ${this.partsDone}/${this.partsTotal}…`,!0);else this.cbs.onStatus?.("",!0);this.scheduleDraw()}}createSubBatch(t,e,n,i){let r=this.gl;if(!r||i===0)return null;let o=r.createVertexArray(),s=r.createBuffer(),f=r.createBuffer(),p=r.createBuffer();if(!o||!s||!f||!p)return null;return r.bindVertexArray(o),r.bindBuffer(r.ARRAY_BUFFER,s),r.bufferData(r.ARRAY_BUFFER,t,r.STATIC_DRAW),r.enableVertexAttribArray(0),r.vertexAttribPointer(0,3,r.FLOAT,!1,0,0),r.bindBuffer(r.ARRAY_BUFFER,f),r.bufferData(r.ARRAY_BUFFER,e,r.STATIC_DRAW),r.enableVertexAttribArray(1),r.vertexAttribPointer(1,3,r.FLOAT,!1,0,0),r.bindBuffer(r.ARRAY_BUFFER,p),r.bufferData(r.ARRAY_BUFFER,n,r.STATIC_DRAW),r.enableVertexAttribArray(2),r.vertexAttribPointer(2,4,r.UNSIGNED_BYTE,!0,0,0),r.bindVertexArray(null),{vao:o,posBuf:s,nrmBuf:f,colBuf:p,vertCount:i}}uploadBatch(t,e,n,i){if(!this.gl)return null;let r=n.length,o=0,s=0;for(let l=0;l<r;l++)if(n[l]>>>24===0)o++;else s++;if(s===0||o===0){let l=new Uint8Array(r*12);for(let S=0;S<r;S++){let w=n[S],M=255-(w>>>24&255),y=w>>>16&255,v=w>>>8&255,B=w&255,a=S*12;l[a]=y,l[a+1]=v,l[a+2]=B,l[a+3]=M,l[a+4]=y,l[a+5]=v,l[a+6]=B,l[a+7]=M,l[a+8]=y,l[a+9]=v,l[a+10]=B,l[a+11]=M}let m=this.createSubBatch(t,e,l,r*3);if(!m)return null;return s===0?{opaque:m,translucent:null,fadeStartMs:i}:{opaque:null,translucent:m,fadeStartMs:i}}let f=new Float32Array(o*9),p=new Float32Array(o*9),h=new Uint8Array(o*12),E=new Float32Array(s*9),P=new Float32Array(s*9),u=new Uint8Array(s*12),d=0,k=0;for(let l=0;l<r;l++){let m=n[l],S=m>>>24&255,w=255-S,M=m>>>16&255,y=m>>>8&255,v=m&255,B=l*9;if(S===0){let a=d*9;for(let b=0;b<9;b++)f[a+b]=t[B+b],p[a+b]=e[B+b];let c=d*12;h[c]=M,h[c+1]=y,h[c+2]=v,h[c+3]=255,h[c+4]=M,h[c+5]=y,h[c+6]=v,h[c+7]=255,h[c+8]=M,h[c+9]=y,h[c+10]=v,h[c+11]=255,d++}else{let a=k*9;for(let b=0;b<9;b++)E[a+b]=t[B+b],P[a+b]=e[B+b];let c=k*12;u[c]=M,u[c+1]=y,u[c+2]=v,u[c+3]=w,u[c+4]=M,u[c+5]=y,u[c+6]=v,u[c+7]=w,u[c+8]=M,u[c+9]=y,u[c+10]=v,u[c+11]=w,k++}}let g=this.createSubBatch(f,p,h,o*3),x=this.createSubBatch(E,P,u,s*3);if(!g&&!x)return null;return{opaque:g,translucent:x,fadeStartMs:i}}deleteSubBatch(t){let e=this.gl;if(!e||!t)return;e.deleteVertexArray(t.vao),e.deleteBuffer(t.posBuf),e.deleteBuffer(t.nrmBuf),e.deleteBuffer(t.colBuf)}deleteBatch(t){if(!t)return;this.deleteSubBatch(t.opaque),this.deleteSubBatch(t.translucent)}clearParts(){for(let t of this.partBatches)this.deleteBatch(t);this.partBatches=[]}fit(){this.setView("fit")}setView(t){let e=35*Math.PI/180,n=this.canvas.getBoundingClientRect(),i=n.width>1&&n.height>1?n.width/n.height:1,r=i<1?Math.atan(Math.tan(e*0.5)*i):e*0.5;this.dist=this.radius/Math.sin(r)*1.18,this.target=[this.center[0],this.center[1],this.center[2]];let{yaw:o,pitch:s}=U(t);this.yaw=o,this.pitch=s,this.scheduleDraw()}snapPng(){return this.draw(performance.now()),new Promise((t)=>{this.canvas.toBlob((e)=>t(e),"image/png")})}scheduleDraw(){if(this.dirty)return;this.dirty=!0,this.rafId=requestAnimationFrame((t)=>{if(this.dirty=!1,this.rafId=0,this.draw(t))this.scheduleDraw()})}drawSubBatch(t){if(!t||!this.gl)return;if(this.film){let e=0,i=this.partBatches.find((r)=>r.opaque===t||r.translucent===t||(e+=r.refs?.length??0,!1))?.refs?.length??0;this.gl.uniform2i(this.uPart,e,i?t.vertCount/i:0),this.gl.uniform1i(this.uIsPart,i?1:0)}this.gl.bindVertexArray(t.vao),this.gl.drawArrays(this.gl.TRIANGLES,0,t.vertCount)}draw(t){let e=this.gl;if(!e||!this.prog)return!1;let n=this.canvas.getBoundingClientRect(),i=Math.max(1,Math.round(n.width)),r=Math.max(1,Math.round(n.height)),o=Math.min(window.devicePixelRatio||1,2),s=Math.round(i*o),f=Math.round(r*o);if(this.canvas.width!==s||this.canvas.height!==f)this.canvas.width=s,this.canvas.height=f;if(e.viewport(0,0,s,f),!this.boardBatch&&this.partBatches.length===0)return!1;if(e.depthMask(!0),e.clear(e.DEPTH_BUFFER_BIT),this.bgProg&&this.bgVao){e.disable(e.DEPTH_TEST),e.disable(e.BLEND),e.depthMask(!1),e.useProgram(this.bgProg);let a=this.lightTheme?tt:Z,c=this.lightTheme?et:Q;e.uniform3f(this.uBgTop,a[0],a[1],a[2]),e.uniform3f(this.uBgBot,c[0],c[1],c[2]),e.bindVertexArray(this.bgVao),e.drawArrays(e.TRIANGLE_STRIP,0,4),e.bindVertexArray(null)}let p=Math.cos(this.pitch),h=Math.sin(this.pitch),E=Math.cos(this.yaw),P=Math.sin(this.yaw),u=[this.target[0]+this.dist*p*P,this.target[1]-this.dist*p*E,this.target[2]+this.dist*h],d=V([this.target[0]-u[0],this.target[1]-u[1],this.target[2]-u[2]]),k=Math.abs(d[2])>0.99?[0,1,0]:[0,0,1],g=V(G(d,k)),x=G(g,d),l=new Float32Array([g[0],x[0],-d[0],0,g[1],x[1],-d[1],0,g[2],x[2],-d[2],0,-R(g,u),-R(x,u),R(d,u),1]),m=Math.max(0.01,this.dist*0.01),S=Math.max(this.dist*12,this.radius*24),w=nt(35*Math.PI/180,s/f,m,S),M=rt(w,l);e.useProgram(this.prog),e.uniformMatrix4fv(this.uMvp,!1,M),e.uniform3f(this.uEye,u[0],u[1],u[2]),e.uniform3f(this.uRight,g[0],g[1],g[2]),e.uniform3f(this.uUp,x[0],x[1],x[2]),e.uniform3f(this.uFwd,d[0],d[1],d[2]),e.uniform1i(this.uWireMode,this.wireMode==="only"?2:this.wireMode==="overlay"?1:0),e.uniform1i(this.uShadeMode,this.shadeMode==="normals"?2:this.shadeMode==="clay"?1:0),this.putHeat(e,this.prog);let y=!1,v=[],B=[];for(let a of this.partBatches){let c=t-a.fadeStartMs,b=a.fadeStartMs===0?1:Math.min(1,Math.max(0,c/300));if(b<1){if(y=!0,b>0)B.push({batch:a,fade:b})}else v.push(a)}if(e.enable(e.DEPTH_TEST),e.depthMask(!0),e.disable(e.BLEND),e.uniform1f(this.uFade,1),this.boardBatch)this.drawSubBatch(this.boardBatch.opaque);for(let a of v)this.drawSubBatch(a.opaque);if(e.colorMask(!1,!1,!1,!1),e.depthMask(!0),e.depthFunc(e.LESS),e.disable(e.BLEND),e.uniform1f(this.uFade,1),this.boardBatch)this.drawSubBatch(this.boardBatch.translucent);for(let a of v)this.drawSubBatch(a.translucent);if(e.colorMask(!0,!0,!0,!0),e.depthMask(!1),e.depthFunc(e.LEQUAL),e.enable(e.BLEND),this.boardBatch)this.drawSubBatch(this.boardBatch.translucent);for(let a of v)this.drawSubBatch(a.translucent);e.depthFunc(e.LESS);for(let{batch:a,fade:c}of B)e.uniform1f(this.uFade,c),this.drawSubBatch(a.opaque),this.drawSubBatch(a.translucent);return e.depthMask(!0),e.bindVertexArray(null),y}onPointerDown=(t)=>{if(this.canvas.setPointerCapture(t.pointerId),this.pointers.set(t.pointerId,{x:t.clientX,y:t.clientY,button:t.button,shift:t.shiftKey}),this.pointers.size===2){let[e,n]=Array.from(this.pointers.values());this.pinchDist=Math.hypot(n.x-e.x,n.y-e.y)||1}};onPointerMove=(t)=>{let e=this.pointers.get(t.pointerId);if(!e)return;let n=t.clientX-e.x,i=t.clientY-e.y;if(e.x=t.clientX,e.y=t.clientY,this.pointers.size===2){let[r,o]=Array.from(this.pointers.values()),s=Math.hypot(o.x-r.x,o.y-r.y)||1;if(this.pinchDist>0)this.dist=Math.max(Math.min(this.radius*0.015,0.5),Math.min(this.radius*20,this.dist*(this.pinchDist/s)));this.pinchDist=s,this.cbs.onUserMove?.(),this.scheduleDraw();return}if(e.button===2||e.button===1||e.shift){let r=this.dist*0.0014,o=Math.cos(this.yaw),s=Math.sin(this.yaw);this.target[0]-=n*o*r,this.target[1]-=n*s*r,this.target[2]+=i*r}else this.yaw+=n*0.008,this.pitch=Math.max(-Math.PI*0.49,Math.min(Math.PI*0.49,this.pitch+i*0.008));this.cbs.onUserMove?.(),this.scheduleDraw()};onPointerUp=(t)=>{if(this.pointers.delete(t.pointerId),this.pointers.size<2)this.pinchDist=0};onWheel=(t)=>{t.preventDefault();let e=t.deltaY<0?0.8620689655172414:1.16;this.dist=Math.max(Math.min(this.radius*0.015,0.5),Math.min(this.radius*20,this.dist*e)),this.cbs.onUserMove?.(),this.scheduleDraw()};onDblClick=()=>{this.fit()};onContextMenu=(t)=>{t.preventDefault()};destroy(){if(this.rafId)cancelAnimationFrame(this.rafId);if(this.resizeObs.disconnect(),this.canvas.removeEventListener("pointerdown",this.onPointerDown),this.canvas.removeEventListener("pointermove",this.onPointerMove),this.canvas.removeEventListener("pointerup",this.onPointerUp),this.canvas.removeEventListener("pointercancel",this.onPointerUp),this.canvas.removeEventListener("wheel",this.onWheel),this.canvas.removeEventListener("dblclick",this.onDblClick),this.canvas.removeEventListener("contextmenu",this.onContextMenu),this.deleteBatch(this.boardBatch),this.clearParts(),this.gl){if(this.bgVao)this.gl.deleteVertexArray(this.bgVao);if(this.bgProg)this.gl.deleteProgram(this.bgProg);if(this.prog)this.gl.deleteProgram(this.prog)}this.worker?.terminate(),this.canvas.remove()}}export{it as Solid3DViewer};
