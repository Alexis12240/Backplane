// Stage 2 uses jittered raster primary hits and a world-space SAH BVH for
// secondary and shadow rays. Rectangular lights and GGX sampling share MIS.
// The same lens and subpixel samples drive beauty and both OIDN guides.

struct StudioPanel {
    center : vec4<f32>, // xyz world position, w cotangent of half spread
    right : vec4<f32>,  // xyz unit basis, w half width
    up : vec4<f32>,     // xyz unit basis, w half height
    normal : vec4<f32>, // xyz emitting direction, w area
    radiance : vec4<f32>,
};

struct PathTraceUniforms {
    invViewProj : mat4x4<f32>,
    cameraPos   : vec4<f32>, // xyz = eye, w = boardTopY
    studio      : vec4<f32>, // x = boardDiagM, y = envRotRad, z = samples of a pixel that shows a clear body, w = maxBounces
    lightParams : vec4<f32>, // x = keyIntensity, y = envIntensity, z = isLightMode, w = isHdri
    screenInfo  : vec4<f32>, // x = width, y = height, z = sampleIdx, w = numNodes
    bgParams    : vec4<f32>, // rgb = bgColor, w = gradient (-1), desk (0), transparent (1)
    matTint     : vec4<f32>, // rgb = maskTint, w = hasCustomTint
    floorInfo   : vec4<f32>, // rgb = deskColor, w = showMat
    panels : array<StudioPanel, 4>,
    clipMin : vec4<f32>, // what is left of a cut board, in each axis where max > min; w 1: of its faces, the copper alone
    clipMax : vec4<f32>, // w: a bit for each role that is not shown
};

struct BvhNode {
    bmin        : vec3<f32>,
    leftOrFirst : u32,
    bmax        : vec3<f32>,
    count       : u32,
};

struct BvhTri {
    v0     : vec3<f32>,
    u0     : f32,
    e1     : vec3<f32>,
    v0_uv  : f32,
    e2     : vec3<f32>,
    u1     : f32,
    n0     : vec3<f32>,
    v1_uv  : f32,
    n1     : vec3<f32>,
    u2     : f32,
    n2     : vec3<f32>,
    v2_uv  : f32,
    matIdx : u32,
    role   : u32,
    clear  : f32, // 1: light goes through it, 2: cut out of tMarkings
    pad1   : f32,
};

struct BvhMat {
    baseColor          : vec4<f32>,
    metallic           : f32,
    roughness          : f32,
    clearcoat          : f32,
    clearcoatRoughness : f32,
    anisotropy         : f32,
    role               : u32,
    medium             : f32, // 0 opaque, 1 + mm clouded, 2 + mm seen through; mm between two scatters
    pad1               : f32,
};

@group(0) @binding(0)  var<uniform> uPt : PathTraceUniforms;
@group(0) @binding(1)  var sLinear      : sampler;
@group(0) @binding(2)  var<storage, read> bvhNodes : array<BvhNode>;
@group(0) @binding(3)  var<storage, read> bvhTris  : array<BvhTri>;
@group(0) @binding(16) var<storage, read> bvhTriTail : array<BvhTri>;

fn readTriangle(index: u32) -> BvhTri {
    let count = arrayLength(&bvhTris);
    if (index < count) { return bvhTris[index]; }
    return bvhTriTail[index - count];
}

@group(0) @binding(17) var<storage, read> envTable : array<f32>; // EnvTable.h
@group(0) @binding(4)  var<storage, read> bvhMats  : array<BvhMat>;
@group(0) @binding(5)  var tRT0         : texture_2d<f32>;
@group(0) @binding(6)  var tRT1         : texture_2d<f32>;
@group(0) @binding(7)  var tRT2         : texture_2d<f32>;
@group(0) @binding(8)  var tRT3         : texture_2d<f32>;
@group(0) @binding(9)  var tRT4         : texture_2d<f32>;
@group(0) @binding(10) var tDepth       : texture_depth_2d;
@group(0) @binding(11) var tHdri        : texture_2d<f32>;
@group(0) @binding(12) var tBoardTopBC  : texture_2d<f32>;
@group(0) @binding(13) var tBoardBotBC  : texture_2d<f32>;

@group(0) @binding(14) var tBoardTopSurface : texture_2d<f32>;
@group(0) @binding(15) var tBoardBotSurface : texture_2d<f32>;
@group(0) @binding(18) var tBoardTopLayers : texture_2d<f32>;
@group(0) @binding(19) var tBoardBotLayers : texture_2d<f32>;
@group(0) @binding(20) var tMarkings : texture_2d<f32>; // what is printed or etched on the parts

@group(2) @binding(2) var<storage, read> lamps : Lamps;

@group(1) @binding(0) var outHdr    : texture_storage_2d<rgba32float, write>;
@group(1) @binding(1) var outAlbedo : texture_storage_2d<rgba16float, write>;
@group(1) @binding(2) var outNormal : texture_storage_2d<rgba16float, write>;

const PI     : f32 = 3.14159265359;
const INV_PI : f32 = 0.31830988618;

// Cranley-Patterson rotations decorrelate pixels and sampling dimensions.
// Integer R2 increments wrap modulo 2^32 without losing the low bits.
fn mixBits(seed : u32) -> u32 {
    var x = seed;
    x = (x ^ (x >> 16u)) * 0x7feb352du;
    x = (x ^ (x >> 15u)) * 0x846ca68bu;
    return x ^ (x >> 16u);
}

fn sequence2D(pixel : u32, dim : u32, index : u32) -> vec2<f32> {
    let seed = pixel + dim * 0x9e3779b9u;
    let rotation = vec2<u32>(mixBits(seed), mixBits(seed ^ 0x85ebca6bu));
    let step = vec2<u32>(0xc13fa9a9u, 0x91e10da5u);
    // Random axis reflections reduce correlation between increments on
    // successive bounces. Both coordinates remain in [0,1).
    let delta = select(step, vec2<u32>(0u) - step, (rotation & vec2<u32>(1u)) != vec2<u32>(0u));
    return vec2<f32>((rotation + index * delta) >> vec2<u32>(8u)) * (1.0 / 16777216.0);
}

fn sequence1D(pixel : u32, dim : u32, index : u32) -> f32 {
    let shift = mixBits(pixel + dim * 0x9e3779b9u);
    // An invertible upper-triangular scramble keeps power-of-two prefixes
    // stratified without always pairing the same lobe with the same lamp.
    var j = index ^ ((index >> 1u) & shift);
    j ^= (j >> 2u) & (shift >> 8u);
    j ^= (j >> 4u) & (shift >> 16u);
    return f32((reverseBits(j) ^ shift) >> 8u) * (1.0 / 16777216.0);
}

// ======================== Coordinate Helpers ========================
fn reconstructWorldPos(uv : vec2<f32>, depth : f32) -> vec3<f32> {
    let ndc = vec4<f32>(uv.x * 2.0 - 1.0, (1.0 - uv.y) * 2.0 - 1.0, depth, 1.0);
    let wp = uPt.invViewProj * ndc;
    return wp.xyz / wp.w;
}

fn rotStudioY(v : vec3<f32>, angle : f32) -> vec3<f32> {
    let c = cos(angle);
    let s = sin(angle);
    return vec3<f32>(c * v.x - s * v.z, v.y, s * v.x + c * v.z);
}

fn buildONB(n : vec3<f32>) -> mat3x3<f32> {
    let refAxis = select(vec3<f32>(0.0, 0.0, 1.0), vec3<f32>(1.0, 0.0, 0.0), abs(n.x) < 0.9);
    let t = normalize(cross(refAxis, n));
    let b = cross(n, t);
    return mat3x3<f32>(t, b, n);
}

// ======================== BVH2 Ray Traversal ========================
struct HitInfo {
    hit     : bool,
    t       : f32,
    triIdx  : u32,
    u       : f32,
    v       : f32,
    isFloor : bool,
    cut     : vec3<f32>, // how the cut faces, when it is what the ray meets
};

fn intersectAabb(orig : vec3<f32>, invDir : vec3<f32>, bmin : vec3<f32>, bmax : vec3<f32>,
                 tMin : f32, tMax : f32) -> f32 {
    let t0 = (bmin - orig) * invDir;
    let t1 = (bmax - orig) * invDir;
    let tSmall = min(t0, t1);
    let tBig = max(t0, t1);
    let tEnter = max(max(tSmall.x, tSmall.y), max(tSmall.z, tMin));
    let tExit  = min(min(tBig.x, tBig.y), min(tBig.z, tMax));
    return select(1e30, tEnter, tExit >= tEnter);
}

fn safeInvDir(d : vec3<f32>) -> vec3<f32> {
    return vec3<f32>(
        select(1e12, 1.0 / d.x, abs(d.x) > 1e-10),
        select(1e12, 1.0 / d.y, abs(d.y) > 1e-10),
        select(1e12, 1.0 / d.z, abs(d.z) > 1e-10)
    );
}

fn markingAt(tri : BvhTri, u : f32, v : f32) -> vec4<f32> {
    let w = 1.0 - u - v;
    let uv = vec2<f32>(tri.u0 * w + tri.u1 * u + tri.u2 * v, tri.v0_uv * w + tri.v1_uv * u + tri.v2_uv * v);
    return textureSampleLevel(tMarkings, sLinear, uv, 0.0);
}

// Whether a face of the board has copper at a point of a triangle.
fn copperAt(tri : BvhTri, u : f32, v : f32) -> bool {
    let w = 1.0 - u - v;
    let uv = vec2<f32>(tri.u0 * w + tri.u1 * u + tri.u2 * v, tri.v0_uv * w + tri.v1_uv * u + tri.v2_uv * v);
    if (tri.role == 0u) { return textureSampleLevel(tBoardTopLayers, sLinear, uv, 0.0).r >= 0.5; }
    return textureSampleLevel(tBoardBotLayers, sLinear, uv, 0.0).r >= 0.5;
}

var<private> shadowTint : vec3<f32>; // what an any-hit ray lost to the clear bodies on its way

// Whether a ray goes on through a triangle it meets: one that is not shown, is cut out there, or, for a shadow, is clear.
fn passes(tri : BvhTri, u : f32, v : f32, hidden : u32, anyHit : bool) -> bool {
    if (((hidden >> tri.role) & 1u) != 0u) { return true; }
    if (uPt.clipMin.w > 0.5 && tri.role < 2u && !copperAt(tri, u, v)) { return true; }
    // as gbuffer.wgsl leaves it out
    if (tri.clear > 1.5) { return bvhMats[tri.matIdx].baseColor.a * markingAt(tri, u, v).a < 0.08; }
    if (anyHit && tri.clear > 0.5) {
        // A lamp's lens or a glass bead colours a shadow, it does not cast a black one.
        shadowTint *= 0.94 * sqrt(max(bvhMats[tri.matIdx].baseColor.rgb, vec3<f32>(0.02)));
        return true;
    }
    return false;
}

// `meet`, the search itself, is in tree.wgsl for any card and in rays.wgsl for one with ray tracing cores.
fn traceScene(orig : vec3<f32>, dir : vec3<f32>, tMin : f32, tMax : f32, includeFloor : bool, anyHit : bool) -> HitInfo {
    var best : HitInfo;
    best.hit = false;
    best.t = tMax;
    best.triIdx = 0u;
    best.u = 0.0;
    best.v = 0.0;
    best.isFloor = false;
    best.cut = vec3<f32>(0.0);

    // Optional analytical cutting mat / studio desk plane at y = 0
    if (includeFloor && abs(uPt.bgParams.w) < 0.5 && dir.y < -1e-6) {
        let tf = -orig.y / dir.y;
        if (tf > tMin && tf < best.t) {
            let pFloor = orig + dir * tf;
            if (abs(pFloor.x) < 1.5 && abs(pFloor.z) < 1.5) {
                best.hit = true;
                best.t = tf;
                best.isFloor = true;
            }
        }
    }

    let numNodes = u32(uPt.screenInfo.w);
    if (numNodes == 0u) { return best; }

    let invDir = safeInvDir(dir);
    // Of a cut board the ray meets only what lies between where it comes into the part that is left and where it goes out.
    let hidden = u32(uPt.clipMax.w);
    var tNear = tMin;
    var tFar = 1e30;
    var enter = vec3<f32>(0.0);
    let cutAxes = uPt.clipMax.xyz > uPt.clipMin.xyz;
    if (any(cutAxes)) {
        let t0 = (uPt.clipMin.xyz - orig) * invDir;
        let t1 = (uPt.clipMax.xyz - orig) * invDir;
        let near = select(vec3<f32>(-1e30), min(t0, t1), cutAxes);
        let far = select(vec3<f32>(1e30), max(t0, t1), cutAxes);
        let tIn = max(near.x, max(near.y, near.z));
        tFar = min(far.x, min(far.y, far.z));
        if (tIn > tMin) {
            tNear = tIn;
            let axis = select(select(vec3<f32>(0.0, 0.0, 1.0), vec3<f32>(0.0, 1.0, 0.0), near.y == tIn), vec3<f32>(1.0, 0.0, 0.0), near.x == tIn);
            enter = -axis * sign(dot(dir, axis));
        }
        if (tFar <= tNear) { return best; }
    }
    if (intersectAabb(orig, invDir, bvhNodes[0].bmin, bvhNodes[0].bmax, tNear, min(best.t, tFar)) >= 1e29) {
        return best;
    }

    meet(&best, orig, dir, tNear, tFar, hidden, anyHit);
    if (anyHit && best.hit) { return best; }
    // The first thing met is the inside of a body, so the ray came into it through the cut.
    if (best.hit && !best.isFloor && dot(enter, enter) > 0.5) {
        let tri = readTriangle(best.triIdx);
        let g = cross(tri.e1, tri.e2);
        if (dot(g, dir) * dot(g, tri.n0 + tri.n1 + tri.n2) > 0.0) {
            best.t = tNear;
            best.cut = enter;
        }
    }
    return best;
}

// ======================== Physical Studio Softboxes + Gobos + HDRI ========================
fn panelEmission(sb : StudioPanel, uv : vec2<f32>, cosine : f32) -> vec3<f32> {
    let r = max(0.0, 1.0 - length(uv));
    let scrim = 0.35 + 0.90 * r * r;
    let tangent = sqrt(max(0.0, 1.0 - cosine * cosine)) / max(1e-5, cosine);
    return sb.radiance.rgb * (scrim * max(0.0, 1.0 - tangent * sb.center.w));
}

fn reflectionCard(d : vec3<f32>, center : vec3<f32>, size : vec2<f32>) -> f32 {
    let axis = normalize(center);
    let t = dot(axis, d);
    if (t <= 0.2) { return 0.0; }
    let right = normalize(vec3<f32>(axis.z, 0.0, -axis.x));
    let uv = vec2<f32>(dot(d, right), dot(d, cross(axis, right))) * (2.0 * length(center) / t) / size;
    return (1.0 - smoothstep(1.0, 1.14, max(abs(uv.x), abs(uv.y)))) * max(0.45, 1.0 - 0.28 * dot(uv, uv));
}

fn studioDome(dir : vec3<f32>) -> vec3<f32> {
    if (uPt.lightParams.z > 0.5) { return vec3<f32>(0.42, 0.44, 0.47) * uPt.lightParams.y; }
    // Blender lat-long world maps have their seam along -X.
    let d = rotStudioY(dir, -uPt.studio.y) * vec3<f32>(-1, 1, -1);
    let y = d.y - 0.12;
    let neg = abs(d.x) > 0.65 && abs(d.y) < 0.48;
    var env = vec3<f32>(0.82, 0.90, 1.0) * select(0.014 + 0.065 * exp(-10.0 * y * y), 0.002, neg);
    env += vec3<f32>(1.0, 0.96, 0.90) * 1.4 * reflectionCard(d, vec3<f32>(-16,16,10), vec2<f32>(18,22));
    env += vec3<f32>(0.76, 0.88, 1.0) * 2.2 * reflectionCard(d, vec3<f32>(18,12,-16), vec2<f32>(24,7));
    env += vec3<f32>(0.96, 0.97, 1.0) * 1.5 * reflectionCard(d, vec3<f32>(-4,24,-10), vec2<f32>(12,12));
    return env * (0.45 * uPt.lightParams.y / 0.6);
}

fn sampleHdriEnv(dir : vec3<f32>) -> vec3<f32> {
    let d = normalize(rotStudioY(dir, -uPt.studio.y));
    let u = fract(atan2(d.z, d.x) / (2.0 * PI) + 0.5);
    let v = clamp(acos(clamp(d.y, -1.0, 1.0)) / PI, 0.001, 0.999);
    return textureSampleLevel(tHdri, sLinear, vec2<f32>(u, v), 0.0).rgb * uPt.lightParams.y;
}

// How likely `sampleRoom` is to pick this direction, per steradian.
fn roomPdf(dir : vec3<f32>) -> f32 {
    let W = u32(envTable[0]);
    let H = u32(envTable[1]);
    if (W == 0u) { return 0.0; }
    let d = normalize(rotStudioY(dir, -uPt.studio.y));
    let x = min(u32(fract(atan2(d.z, d.x) / (2.0 * PI) + 0.5) * f32(W)), W - 1u);
    let y = min(u32(acos(clamp(d.y, -1.0, 1.0)) / PI * f32(H)), H - 1u);
    let row = 3u + H + y * (W + 1u);
    let share = (envTable[3u + y] - envTable[2u + y]) * (envTable[row + x + 1u] - envTable[row + x]);
    return share * f32(W) * f32(H) / (2.0 * PI * PI * max(1e-4, sqrt(max(0.0, 1.0 - d.y * d.y))));
}

// The cell of a rising list of shares that u falls in, and where in it.
fn shareAt(first : u32, count : u32, u : f32) -> vec2<f32> {
    var lo = 0u;
    var hi = count;
    while (hi - lo > 1u) {
        let mid = (lo + hi) >> 1u;
        if (envTable[first + mid] <= u) { lo = mid; } else { hi = mid; }
    }
    let a = envTable[first + lo];
    return vec2<f32>(f32(lo), clamp((u - a) / max(1e-9, envTable[first + lo + 1u] - a), 0.0, 0.9999));
}

fn sampleRoom(u : vec2<f32>) -> vec3<f32> {
    let W = u32(envTable[0]);
    let H = u32(envTable[1]);
    let y = shareAt(2u, H, u.x);
    let x = shareAt(3u + H + u32(y.x) * (W + 1u), W, u.y);
    let theta = PI * (y.x + y.y) / f32(H);
    let phi = 2.0 * PI * ((x.x + x.y) / f32(W) - 0.5);
    return rotStudioY(vec3<f32>(sin(theta) * cos(phi), cos(theta), sin(theta) * sin(phi)), uPt.studio.y);
}

// The studio's dome is sampled by the BSDF alone. Area lamps and the picture of a room
// compete with next-event estimation, including when two emitters overlap.
fn environment(orig : vec3<f32>, dir : vec3<f32>, bsdfPdf : f32, selection : f32, lamp : vec3<f32>) -> vec3<f32> {
    if (uPt.lightParams.w > 0.5) { return sampleHdriEnv(dir) * powerHeuristic(bsdfPdf, roomPdf(dir)); }
    var result = studioDome(dir);
    for (var i = 0; i < 4; i++) {
        let sb = uPt.panels[i];
        let cosine = -dot(dir, sb.normal.xyz);
        if (cosine <= 1e-4) { continue; }
        let t = dot(orig - sb.center.xyz, sb.normal.xyz) / cosine;
        if (t <= 0.0) { continue; }
        let q = orig + dir * t - sb.center.xyz;
        let uv = vec2<f32>(dot(q, sb.right.xyz) / sb.right.w, dot(q, sb.up.xyz) / sb.up.w);
        if (max(abs(uv.x), abs(uv.y)) <= 1.0) {
            let pdf = t * t / max(1e-8, sb.normal.w * cosine);
            result += lamp * panelEmission(sb, uv, cosine) * powerHeuristic(bsdfPdf, pdf * selection);
        }
    }
    return result;
}

// ======================== Physically-Based BSDF (Aniso GGX + Multiscatter + Clearcoat) ========================
fn ggxEnergy(alpha : f32, nv : f32) -> f32 {
    let t = nv / (nv + alpha);
    let basis = vec4<f32>(1.0, t, t * t, t * t * t);
    let loss = vec4<f32>(0.07346, -0.41386, 2.73212, -2.43561)
        + alpha * (vec4<f32>(-0.18107, 0.11451, 0.69862, -2.57781)
        + alpha * (vec4<f32>(0.18501, 5.43337, -12.37942, 21.93563)
        + alpha * vec4<f32>(-0.05309, -2.23232, 4.98890, -9.67176)));
    return clamp(1.0 - (1.0 - t) * dot(basis, loss), 0.30, 1.0);
}

fn fresnelSchlick(f0 : vec3<f32>, cosTheta : f32) -> vec3<f32> {
    let x = clamp(1.0 - cosTheta, 0.0, 1.0);
    let x2 = x * x;
    return f0 + (vec3<f32>(1.0) - f0) * (x2 * x2 * x);
}

// A measured metal gives back less light just before grazing than Schlick's curve has it: the dip of its n and k at 82 degrees
// (Hoffman, Eurographics MAM 2019, as OpenPBR has it). How deep, from the colour: fitted to gold, copper, aluminium, nickel, iron,
// chromium and tin (docs/viewer-materials.md). Taken from what Schlick gives, for a surface that is `metal` of a metal.
fn metalDip(f0 : vec3<f32>, cosTheta : f32, metal : f32) -> vec3<f32> {
    let top = max(f0.r, max(f0.g, f0.b));
    let coloured = smoothstep(0.2, 0.45, (top - min(f0.r, min(f0.g, f0.b))) / max(top, 1e-4));
    let kept = mix(min(0.59 + 0.34 * top, 0.92), 0.97, coloured);
    let x = clamp(1.0 - cosTheta, 0.0, 1.0);
    let x2 = x * x;
    // 1 / (m (1-m)^6) with m = 1/7 is 17.65, and (1-m)^5 is 0.4627
    return (f0 + (vec3<f32>(1.0) - f0) * 0.4627) * ((1.0 - kept) * metal * 17.651 * (1.0 - x) * x2 * x2 * x2);
}

// The angle light has inside a coat of refractive index 1.5: a metal under one is never seen at grazing.
fn underCoat(cosTheta : f32, coat : f32) -> f32 {
    return mix(cosTheta, sqrt(1.0 - (1.0 - min(1.0, cosTheta * cosTheta)) / 2.25), clamp(coat, 0.0, 1.0));
}

fn D_GGX_Aniso(hx : f32, hy : f32, hz : f32, ax : f32, ay : f32) -> f32 {
    let a2 = ax * ay;
    let d = (hx * hx) / (ax * ax) + (hy * hy) / (ay * ay) + hz * hz;
    return 1.0 / max(1e-7, PI * a2 * d * d);
}

fn G1_GGX_Aniso(vx : f32, vy : f32, vz : f32, ax : f32, ay : f32) -> f32 {
    let l = sqrt(1.0 + ((vx * ax) * (vx * ax) + (vy * ay) * (vy * ay)) / max(1e-7, vz * vz));
    return 2.0 / (1.0 + l);
}

// Heitz exact GGX VNDF importance sampling in tangent space
fn sampleGGX_VNDF(vLoc : vec3<f32>, ax : f32, ay : f32, u1 : f32, u2 : f32) -> vec3<f32> {
    let vh = normalize(vec3<f32>(ax * vLoc.x, ay * vLoc.y, vLoc.z));
    let lensq = vh.x * vh.x + vh.y * vh.y;
    let t1 = select(vec3<f32>(1.0, 0.0, 0.0), vec3<f32>(-vh.y, vh.x, 0.0) * inverseSqrt(lensq), lensq > 1e-7);
    let t2 = cross(vh, t1);
    let r = sqrt(clamp(u1, 0.0, 0.999999));
    let phi = 2.0 * PI * u2;
    let p1 = r * cos(phi);
    var p2 = r * sin(phi);
    let s = 0.5 * (1.0 + vh.z);
    p2 = (1.0 - s) * sqrt(max(0.0, 1.0 - p1 * p1)) + s * p2;
    let nh = p1 * t1 + p2 * t2 + sqrt(max(0.0, 1.0 - p1 * p1 - p2 * p2)) * vh;
    return normalize(vec3<f32>(ax * nh.x, ay * nh.y, max(0.001, nh.z)));
}

fn sampleCosineHemisphere(u1 : f32, u2 : f32) -> vec3<f32> {
    let r = sqrt(clamp(u1, 0.0, 0.999999));
    let phi = 2.0 * PI * u2;
    return vec3<f32>(r * cos(phi), r * sin(phi), sqrt(max(0.0, 1.0 - u1)));
}

struct Surface {
    pos         : vec3<f32>,
    N           : vec3<f32>,
    T           : vec3<f32>,
    B           : vec3<f32>,
    coatN       : vec3<f32>,
    albedo      : vec3<f32>,
    metal       : f32,
    rough       : f32,
    clearCoat   : f32,
    coatRough   : f32,
    aniso       : f32,
    reflectance : f32,
    glow : f32, // how brightly a lamp shines (field.wgsl)
    role        : i32,
};

const LAMP_GLARE : f32 = 0.15; // of a lamp's mirror image in the solder mask: see deferred_lighting.wgsl

struct BsdfEval {
    lamp : vec3<f32>, // the same for light straight from a lamp
    f   : vec3<f32>, // BSDF * cos(N, L)
    pdf : f32,
};

fn computeLobeWeights(s : Surface, nv : f32) -> vec3<f32> {
    let f0 = mix(vec3<f32>(0.16 * s.reflectance * s.reflectance), s.albedo, s.metal);
    let specF = dot(fresnelSchlick(f0, underCoat(nv, s.clearCoat * s.metal)), vec3<f32>(0.3333));
    // Rounding can take nv over 1, as for light that comes from within along the normal, and pow of less than 0 is not a number: the
    // weights then made a lamp count many times.
    let coatF = s.clearCoat * (0.04 + 0.96 * pow(max(0.0, 1.0 - nv), 5.0));
    let diffW = (1.0 - s.metal) * (1.0 - coatF) * max(0.08, dot(s.albedo, vec3<f32>(0.2126, 0.7152, 0.0722)));
    let specW = max(0.06, specF * (1.0 - coatF));
    let coatW = coatF * 1.4;
    let sum = max(1e-5, diffW + specW + coatW);
    return vec3<f32>(diffW / sum, specW / sum, coatW / sum);
}

fn evalBsdf(s : Surface, V : vec3<f32>, L : vec3<f32>) -> BsdfEval {
    var out : BsdfEval;
    out.f = vec3<f32>(0.0);
    out.lamp = vec3<f32>(0.0);
    out.pdf = 0.0;

    let nl = dot(s.N, L);
    let nv = dot(s.N, V);
    if (nl <= 1e-5 || nv <= 1e-5) { return out; }

    let H = normalize(V + L);
    let nh = max(1e-5, dot(s.N, H));
    let vh = max(1e-5, dot(V, H));

    var roughT = max(0.045, s.rough);
    var roughB = roughT;
    if (abs(s.aniso) > 0.01) {
        let aspect = sqrt(1.0 - 0.9 * clamp(s.aniso, -0.9, 0.9));
        roughT = clamp(roughT / sqrt(aspect), 0.035, 0.98);
        roughB = clamp(roughB * sqrt(aspect), 0.035, 0.98);
    }
    let ax = roughT * roughT;
    let ay = roughB * roughB;
    let meanA = sqrt(ax * ay);

    let vLoc = vec3<f32>(dot(V, s.T), dot(V, s.B), nv);
    let lLoc = vec3<f32>(dot(L, s.T), dot(L, s.B), nl);
    let hLoc = vec3<f32>(dot(H, s.T), dot(H, s.B), nh);

    let f0 = mix(vec3<f32>(0.16 * s.reflectance * s.reflectance), s.albedo, s.metal);
    let within = underCoat(vh, s.clearCoat * s.metal);
    let F = max(vec3<f32>(0.0), fresnelSchlick(f0, within) - metalDip(f0, within, s.metal));
    let D = D_GGX_Aniso(hLoc.x, hLoc.y, hLoc.z, ax, ay);
    let Gv = G1_GGX_Aniso(vLoc.x, vLoc.y, vLoc.z, ax, ay);
    let Gl = G1_GGX_Aniso(lLoc.x, lLoc.y, lLoc.z, ax, ay);
    let G = (Gv * Gl) / max(1e-6, Gv + Gl - Gv * Gl); // height-correlated approximation

    // Kulla-Conty multiscattering energy compensation (matches Cycles GGX Multiscatter!)
    let E_v = ggxEnergy(meanA, nv);
    let multiComp = vec3<f32>(1.0) + f0 * (1.0 / E_v - 1.0);
    let specBrdf = (D * G * F * multiComp) / max(1e-6, 4.0 * nv * nl);

    // Clearcoat lobe (IOR 1.50)
    var coatBrdf = 0.0;
    var coatPdf = 0.0;
    var coatAtten = 1.0;
    if (s.clearCoat > 0.01) {
        let cnl = dot(s.coatN, L);
        let cnv = dot(s.coatN, V);
        if (cnl > 1e-5 && cnv > 1e-5) {
            let cnh = max(1e-5, dot(s.coatN, H));
            let ca = max(0.035, s.coatRough) * max(0.035, s.coatRough);
            let ca2 = ca * ca;
            let cd = cnh * cnh * (ca2 - 1.0) + 1.0;
            let Dc = ca2 / max(1e-14, PI * cd * cd);
            let Fc = s.clearCoat * (0.04 + 0.96 * pow(max(0.0, 1.0 - vh), 5.0));
            let Gvc = 2.0 / (1.0 + sqrt(1.0 + ca2 * (1.0 - cnv * cnv) / max(1e-6, cnv * cnv)));
            let Glc = 2.0 / (1.0 + sqrt(1.0 + ca2 * (1.0 - cnl * cnl) / max(1e-6, cnl * cnl)));
            coatBrdf = (Dc * Gvc * Glc * Fc) / max(1e-6, 4.0 * cnv * cnl);
            coatPdf = (Dc * Gvc * vh) / max(1e-6, 4.0 * cnv * vh);
            // What lies under it is lit and seen through it: once in, once out.
            let inward = 1.0 - s.clearCoat * (0.04 + 0.96 * pow(max(0.0, 1.0 - cnl), 5.0));
            let outward = 1.0 - s.clearCoat * (0.04 + 0.96 * pow(max(0.0, 1.0 - cnv), 5.0));
            coatAtten = inward * outward;
        }
    }

    let diffBrdf = s.albedo * ((1.0 - s.metal) * INV_PI) * (vec3<f32>(1.0) - F);
    let totalBrdf = (diffBrdf + specBrdf) * coatAtten + vec3<f32>(coatBrdf);

    let w = computeLobeWeights(s, nv);
    let diffPdf = nl * INV_PI;
    let specPdf = (D * Gv) / max(1e-6, 4.0 * nv);
    out.f = totalBrdf * nl;
    out.lamp = out.f;
    if (s.role < 2) {
        out.lamp = ((diffBrdf + specBrdf * mix(LAMP_GLARE, 1.0, s.metal)) * coatAtten + vec3<f32>(coatBrdf * LAMP_GLARE)) * nl;
    }
    out.pdf = w.x * diffPdf + w.y * specPdf + w.z * coatPdf;
    return out;
}

fn powerHeuristic(a : f32, b : f32) -> f32 {
    let a2 = a * a;
    return a2 / max(1e-12, a2 + b * b);
}

// Evaluate Next Event Estimation on one specific softbox (with real BVH shadow ray!)
// Whether a light that would give `much` is worth the look for what stands before it. Of those that hardly show only some are looked
// for, and count for the others: on the mean it is the same light (Russian roulette; Arvo and Kirk, Particle Transport and Image Synthesis, SIGGRAPH 1990).
const WORTH_A_LOOK : f32 = 0.004; // white is 1
fn worthALook(much : vec3<f32>) -> f32 {
    let most = max(much.r, max(much.g, much.b));
    if (most >= WORTH_A_LOOK) { return 1.0; }
    if (walkRandom() * WORTH_A_LOOK >= most) { return 0.0; }
    return WORTH_A_LOOK / most;
}

// `through`: how much of the light reaches the eye from here.
fn evalSoftboxNEE(s : Surface, V : vec3<f32>, sbIdx : i32, u1 : f32, u2 : f32,
                  misScale : f32, through : vec3<f32>) -> vec3<f32> {
    let sb = uPt.panels[sbIdx];
    let su = u1 * 2.0 - 1.0;
    let sv = u2 * 2.0 - 1.0;
    let lightP = sb.center.xyz + sb.right.xyz * (su * sb.right.w) + sb.up.xyz * (sv * sb.up.w);
    let toLight = lightP - s.pos;
    let dist2 = dot(toLight, toLight);
    let dist = sqrt(dist2);
    let L = toLight / max(1e-6, dist);

    let nl = dot(s.N, L);
    let cosEmit = dot(-L, sb.normal.xyz);
    if (nl <= 1e-5 || cosEmit <= 1e-4) { return vec3<f32>(0.0); }

    let Le = panelEmission(sb, vec2<f32>(su, sv), cosEmit);
    if (all(Le <= vec3<f32>(0.0))) { return vec3<f32>(0.0); }
    let area = sb.normal.w;
    let lightPdf = dist2 / max(1e-8, area * cosEmit);
    let bsdf = evalBsdf(s, V, L);
    let wMis = powerHeuristic(lightPdf * misScale, bsdf.pdf);
    let light = bsdf.lamp * Le * (wMis / max(1e-8, lightPdf));
    let share = worthALook(light * through);
    if (share == 0.0) { return vec3<f32>(0.0); }
    shadowTint = vec3<f32>(1.0);
    if (traceScene(s.pos + s.N * 0.00002, L, 0.00001, dist - 0.0002, false, true).hit) { return vec3<f32>(0.0); }
    return light * shadowTint * share;
}

// The part of the sphere of directions over 2 pi that a lamp's lens takes up, seen from p. Nowhere does it take up more than half of what is
// round a point: there, and within it, its light comes from all that side.
fn lampCap(l : Lamp, p : vec3<f32>) -> f32 {
    let q = l.body.w / max(distance(p, l.body.xyz), l.body.w);
    return q * q / (1.0 + sqrt(1.0 - q * q));
}

// How much of a lamp's light comes to a surface, about: what lampNEE chooses among them by.
fn lampShare(l : Lamp, p : vec3<f32>, N : vec3<f32>) -> f32 {
    let q = l.body.xyz - p;
    let d2 = max(dot(q, q), l.body.w * l.body.w);
    let w = q * inverseSqrt(max(dot(q, q), 1e-12));
    return dot(lampIntensity(l, -w), vec3<f32>(0.2126, 0.7152, 0.0722)) / d2 * max(0.02, dot(N, w) + l.body.w * inverseSqrt(d2));
}

// How likely lampNEE looks one way, for a steradian, where that way meets the lamp `met`.
fn lampPdf(p : vec3<f32>, N : vec3<f32>, met : u32) -> f32 {
    var all = 0.0;
    let many = min(lamps.count, MOST_LAMPS);
    for (var i = 0u; i < many; i++) { all += lampShare(lamps.lamp[i], p, N); }
    return lampShare(lamps.lamp[met], p, N) / max(all, 1e-20) / (2.0 * PI * lampCap(lamps.lamp[met], p));
}

// Light straight from one of the board's own lamps, the likelier the more of it comes here.
fn lampNEE(s : Surface, V : vec3<f32>, pick : f32, u : vec2<f32>, through : vec3<f32>) -> vec3<f32> {
    // One of them all in one pass: each takes the place of the one chosen before it as often as its share of what there is so far
    // (Chao, A general purpose unequal probability sampling plan, Biometrika 1982). What is left of `left` is as random as it was.
    var all = 0.0;
    var share = 0.0;
    var k = 0u;
    var left = pick;
    let many = min(lamps.count, MOST_LAMPS);
    for (var i = 0u; i < many; i++) {
        let more = lampShare(lamps.lamp[i], s.pos, s.N);
        if (more <= 0.0) { continue; }
        all += more;
        let chance = more / all;
        if (left < chance) { k = i; share = more; left /= chance; } else { left = (left - chance) / (1.0 - chance); }
    }
    if (all <= 1e-7) { return vec3<f32>(0.0); }
    let l = lamps.lamp[k];
    let chosen = share / all;
    let q = l.body.xyz - s.pos;
    let d = length(q);
    let w = q / max(d, 1e-9);
    let cap = lampCap(l, s.pos);
    let down = u.x * cap; // 1 - cosine
    let r = sqrt(down * (2.0 - down));
    let onb = buildONB(w);
    let L = onb[0] * (r * cos(2.0 * PI * u.y)) + onb[1] * (r * sin(2.0 * PI * u.y)) + w * (1.0 - down);
    if (dot(s.N, L) <= 1e-4) { return vec3<f32>(0.0); }
    let bsdf = evalBsdf(s, V, L);
    let much = lampIntensity(l, -w) / max(d * d, l.body.w * l.body.w);
    let light = bsdf.f * much * (powerHeuristic(chosen / (2.0 * PI * cap), bsdf.pdf) / chosen);
    let worth = worthALook(light * through);
    if (worth == 0.0) { return vec3<f32>(0.0); }
    shadowTint = vec3<f32>(1.0);
    if (d > l.body.w * 1.1 && traceScene(s.pos + s.N * 0.00002, L, 0.00001, d - l.body.w * 1.05, false, true).hit) { return vec3<f32>(0.0); }
    return light * shadowTint * worth;
}

// Light straight from the room round the board, from where it is bright.
fn evalRoomNEE(s : Surface, V : vec3<f32>, u : vec2<f32>) -> vec3<f32> {
    if (envTable[0] < 1.0) { return vec3<f32>(0.0); }
    let L = sampleRoom(u);
    if (dot(s.N, L) <= 1e-4) { return vec3<f32>(0.0); }
    let pdf = roomPdf(L);
    let bsdf = evalBsdf(s, V, L);
    if (pdf <= 1e-7 || bsdf.pdf <= 0.0) { return vec3<f32>(0.0); }
    shadowTint = vec3<f32>(1.0);
    if (traceScene(s.pos + s.N * 0.00002, L, 0.00001, 100.0, s.role != 5, true).hit) { return vec3<f32>(0.0); }
    return bsdf.f * sampleHdriEnv(L) * shadowTint * (powerHeuristic(pdf, bsdf.pdf) / pdf);
}

// Reconstruct secondary bounce Surface from BVH HitInfo
fn buildHitSurface(hit : HitInfo, rayOrig : vec3<f32>, rayDir : vec3<f32>) -> Surface {
    var s : Surface;
    s.pos = rayOrig + rayDir * hit.t;
    if (hit.isFloor) {
        s.N = vec3<f32>(0.0, 1.0, 0.0);
        s.T = vec3<f32>(1.0, 0.0, 0.0);
        s.B = vec3<f32>(0.0, 0.0, 1.0);
        s.coatN = s.N;
        let isLight = uPt.lightParams.z > 0.5;
        s.albedo = select(vec3<f32>(0.012, 0.013, 0.015), uPt.floorInfo.rgb, isLight);
        s.metal = 0.0;
        s.rough = select(0.56, 0.62, isLight);
        s.clearCoat = 0.0;
        s.coatRough = 0.5;
        s.aniso = 0.0;
        s.reflectance = 0.35;
        if (!isLight && uPt.floorInfo.w < 0.5) {
            let r = length(s.pos.xz) / uPt.studio.x;
            let x = clamp((r - 0.42) / 0.73, 0.0, 1.0);
            let f = 1.0 - x*x*x*(x*(6.0*x - 15.0) + 10.0);
            s.albedo = mix(vec3<f32>(0.0005, 0.0006, 0.0009), uPt.floorInfo.rgb, f);
            s.rough = mix(0.94, 0.30, f);
            s.reflectance = sqrt(0.13 * f);
        }
        s.role = 5;
        return s;
    }

    let tri = readTriangle(hit.triIdx);
    let mat = bvhMats[tri.matIdx];
    let w = 1.0 - hit.u - hit.v;
    var N = normalize(tri.n0 * w + tri.n1 * hit.u + tri.n2 * hit.v);
    if (dot(N, rayDir) > 0.0) { N = -N; }
    let onb = buildONB(N);
    s.N = N;
    s.T = onb[0];
    s.B = onb[1];
    s.coatN = N;
    s.role = i32(tri.role);

    if (tri.role == 0u || tri.role == 1u) {
        // Interpolate board UVs at the secondary hit.
        let uv = vec2<f32>(tri.u0 * w + tri.u1 * hit.u + tri.u2 * hit.v,
                           tri.v0_uv * w + tri.v1_uv * hit.u + tri.v2_uv * hit.v);
        var bc : vec3<f32>;
        var surface : vec4<f32>;
        if (tri.role == 0u) {
            bc = textureSampleLevel(tBoardTopBC, sLinear, uv, 1.0).rgb;
            surface = textureSampleLevel(tBoardTopSurface, sLinear, uv, 1.0);
        } else {
            bc = textureSampleLevel(tBoardBotBC, sLinear, uv, 1.0).rgb;
            surface = textureSampleLevel(tBoardBotSurface, sLinear, uv, 1.0);
        }
        // Use the packed face maps for every finish, including silver and
        // exposed copper. A colour threshold cannot distinguish them from ink.
        s.albedo = mix(bc, bc * uPt.matTint.rgb, (1.0 - smoothstep(0.7, 1.0, surface.g)) * uPt.matTint.w);
        s.rough = clamp(surface.r, 0.06, 0.98);
        s.metal = surface.g;
        s.clearCoat = surface.b;
        s.coatRough = clamp(surface.a, 0.06, 0.60);
        s.aniso = 0.0;
        s.reflectance = 0.3436;
        if (uPt.clipMin.w > 0.5) { // bare copper, as gbuffer.wgsl reveals it
            s.albedo = vec3<f32>(0.90, 0.39, 0.14);
            s.rough = 0.22;
            s.metal = 1.0;
            s.clearCoat = 0.0;
        }
    } else {
        s.albedo = mat.baseColor.rgb;
        if (tri.clear > 1.5) { s.albedo *= markingAt(tri, hit.u, hit.v).rgb; }
        s.metal = mat.metallic;
        s.rough = clamp(mat.roughness, 0.08, 0.96);
        s.clearCoat = mat.clearcoat;
        s.coatRough = clamp(mat.clearcoatRoughness, 0.08, 0.6);
        s.aniso = mat.anisotropy;
        s.reflectance = 0.50;
    }
    if (dot(hit.cut, hit.cut) > 0.5) { // as gbuffer.wgsl has it
        s.N = hit.cut;
        s.T = select(vec3<f32>(1.0, 0.0, 0.0), vec3<f32>(0.0, 0.0, 1.0), abs(hit.cut.x) > 0.5);
        s.B = cross(s.N, s.T);
        s.coatN = s.N;
        if (tri.role <= 2u) { s.albedo = vec3<f32>(0.30, 0.235, 0.105); s.metal = 0.0; }
        s.rough = select(mix(0.55, 0.32, s.metal), 0.62, tri.role <= 2u);
        s.clearCoat = 0.0;
        s.aniso = 0.0;
        s.reflectance = 0.5;
        s.role = i32(max(tri.role, 2u));
    }
    // the simulation's colour, when there is one (field.wgsl)
    let map = mapped(s.pos, s.N, s.role, s.albedo);
    s.glow = fieldGlow(s.pos, s.N, s.role) * (1.0 - s.metal);
    s.metal = metalLeft(s.pos, s.role, s.metal);
    s.albedo = painted(s.albedo, map, s.metal);
    return s;
}

// ======================== Inside a body: glass, a lamp's lens, pale plastic, ceramic ========================
const IOR : f32 = 1.5; // glass (N-BK7 1.517) and the epoxy of a lens, near enough for both

struct Passage {
    ends    : u32, // what it came to, of the three below
    hit     : HitInfo, // of a surface
    orig    : vec3<f32>, // where it was last, and for a skin where that is
    dir     : vec3<f32>, // for a skin the way out of it
    weight  : vec3<f32>,
    turned  : bool, // no lamp was sampled for this direction
    glow    : vec3<f32>, // the light of the lamps whose bodies it went through
    met     : i32, // the first of those, if nothing had turned the way before it: lampNEE looks for that one's light as well; or -1
};
const GOES_ON : u32 = 0u;
const OPEN    : u32 = 1u; // it left for the lights and the room, along dir
const SURFACE : u32 = 2u;
const SKIN    : u32 = 3u; // of a clouded body, from within

// One on its way.
struct Travel {
    way       : Passage,
    medium    : f32,
    color     : vec3<f32>,
    scattered : bool,
    inLamp    : i32,
    step      : i32,
    floor     : bool,
};

var<private> walkSeed : u32;
fn walkRandom() -> f32 {
    walkSeed = mixBits(walkSeed + 0x9e3779b9u);
    return f32(walkSeed >> 8u) * (1.0 / 16777216.0);
}

fn fresnelDielectric(cosIn : f32, eta : f32) -> f32 { // eta: refractive index in over out; 1 beyond the critical angle
    let sin2 = eta * eta * (1.0 - cosIn * cosIn);
    if (sin2 >= 1.0) { return 1.0; }
    let cosOut = sqrt(1.0 - sin2);
    let a = (eta * cosIn - cosOut) / (eta * cosIn + cosOut);
    let b = (cosIn - eta * cosOut) / (cosIn + eta * cosOut);
    return 0.5 * (a * a + b * b);
}

// What comes out of a clouded body leaves it as from a matt skin.
fn mattSkin(p : vec3<f32>, N : vec3<f32>) -> Surface {
    var s : Surface;
    let onb = buildONB(N);
    s.pos = p;
    s.N = N;
    s.T = onb[0];
    s.B = onb[1];
    s.coatN = N;
    s.albedo = vec3<f32>(1.0);
    s.rough = 0.95;
    s.coatRough = 0.6;
    s.role = 3;
    return s;
}

// The lit lamp in whose body a point is, -1 for none.
fn lampRound(p : vec3<f32>) -> i32 {
    var best = -1;
    var near = 1.0;
    let many = min(lamps.count, MOST_LAMPS);
    for (var i = 0u; i < many; i++) {
        let d = distance(p, lamps.lamp[i].body.xyz) / (lamps.lamp[i].reach.x * 1.02);
        if (d < near) { near = d; best = i32(i); }
    }
    return best;
}

// To follow a ray through clear bodies, and inside the one it starts in when medium > 0, to the next opaque surface, the
// point where scattered light comes out, or the open.
fn setOut(orig : vec3<f32>, dir : vec3<f32>, medium : f32, color : vec3<f32>, includeFloor : bool) -> Travel {
    var t : Travel;
    t.way.orig = orig;
    t.way.dir = dir;
    t.way.weight = vec3<f32>(1.0);
    t.way.turned = medium > 0.0;
    t.way.met = -1;
    t.medium = medium;
    t.color = color;
    t.floor = includeFloor;
    t.inLamp = -1;
    if (medium >= 2.0) { t.inLamp = lampRound(orig); }
    return t;
}

// It took too long, or too little is left of it.
fn lose(t : ptr<function, Travel>) {
    (*t).way.ends = OPEN;
    (*t).way.weight = vec3<f32>(0.0);
}

// To the next thing on its way.
fn stepOn(t : ptr<function, Travel>) {
    if ((*t).step == MOST_STEPS) { lose(t); return; }
    let orig = (*t).way.orig;
    let dir = (*t).way.dir;
    let medium = (*t).medium;
    let first = (*t).step == 0;
    (*t).step++;
    let hit = traceScene(orig, dir, select(0.000004, 0.00001, first && medium == 0.0), 100.0, (*t).floor && medium == 0.0, false);
    if ((*t).inLamp >= 0 && medium >= 2.0) {
        let l = lamps.lamp[(*t).inLamp];
        let far = select(0.0, hit.t, hit.hit);
        // Looking along one way again costs little beside finding the next.
        let begin = walkRandom();
        var seen = vec3<f32>(0.0);
        for (var k = 0; k < 4; k++) { seen += lampHaze(l, orig, dir, far, (f32(k) + begin) * 0.25) * 0.25; }
        if ((*t).way.met < 0 && !(*t).way.turned) { (*t).way.met = (*t).inLamp; }
        if (!(*t).scattered) { seen += lampChip(l, orig, dir, far); }
        (*t).way.glow += (*t).way.weight * seen;
    }
    if (medium > 0.0) {
        let see = medium >= 2.0;
        let free = -log(max(1e-6, 1.0 - walkRandom())) * (medium - select(1.0, 2.0, see)) * 0.001;
        let way = min(free, select(0.0, hit.t, hit.hit));
        // A clear body's own colour is the one 4 mm of it leaves.
        if (see) { (*t).way.weight *= pow(max((*t).color, vec3<f32>(0.004)), vec3<f32>(way / 0.004)); }
        if (hit.hit && free < hit.t) {
            // The grains that cloud a clear resin, silica, chalk or titania, take no light: the dye did, on the way to them.
            if (!see) {
                // Single scattering albedo for a wanted diffuse one: Chiang, Kutz and Burley, SIGGRAPH 2016.
                let c = clamp((*t).color, vec3<f32>(0.0), vec3<f32>(0.98));
                (*t).way.weight *= vec3<f32>(1.0) - exp(c * (vec3<f32>(-5.09406) + c * (vec3<f32>(2.61188) - 4.31805 * c)));
            }
            if (max((*t).way.weight.r, max((*t).way.weight.g, (*t).way.weight.b)) < 0.004) { lose(t); return; }
            let here = orig + dir * free;
            (*t).way.orig = here;
            var on = dir;
            var z = 1.0 - 2.0 * walkRandom();
            if (see) { // mostly onward in a clear resin
                let q = (1.0 - ONWARD * ONWARD) / (1.0 + ONWARD * z);
                z = clamp((1.0 + ONWARD * ONWARD - q * q) / (2.0 * ONWARD), -1.0, 1.0);
            }
            let phi = 6.28318530718 * walkRandom();
            let r = sqrt(max(0.0, 1.0 - z * z));
            if (see && (*t).inLamp >= 0) {
                // What a way then meets of the chip's light is as one over the sine of its angle with the chip. A fifth of them are
                // drawn as that is, evenly by the angle, the rest as the resin scatters, and each is weighed by the two (Veach 1997).
                let chip = normalize(lamps.lamp[(*t).inLamp].chip.xyz - here);
                if (walkRandom() < 0.2) {
                    let a = PI * walkRandom();
                    on = normalize(buildONB(chip) * vec3<f32>(sin(a) * cos(phi), sin(a) * sin(phi), cos(a)));
                } else {
                    on = normalize(buildONB(dir) * vec3<f32>(r * cos(phi), r * sin(phi), z));
                }
                let c = dot(on, chip);
                let goes = goesOn(dot(dir, on));
                (*t).way.weight *= goes / (0.8 * goes + 0.1 / (PI * PI * sqrt(max(1e-8, 1.0 - c * c))));
            }
            else if (see) { on = normalize(buildONB(dir) * vec3<f32>(r * cos(phi), r * sin(phi), z)); }
            else { on = vec3<f32>(r * cos(phi), z, r * sin(phi)); }
            (*t).way.dir = on;
            (*t).scattered = true;
            return;
        }
    }
    if (!hit.hit && medium > 0.0 && medium < 2.0) {
        // Out by a rounded edge, or a gap in the skin: it comes out here all the same.
        (*t).way.ends = SKIN;
        return;
    }
    if (!hit.hit) { // the open
        (*t).way.ends = OPEN;
        return;
    }
    if (hit.isFloor || dot(hit.cut, hit.cut) > 0.5) {
        (*t).way.ends = SURFACE;
        (*t).way.hit = hit;
        return;
    }
    let tri = readTriangle(hit.triIdx);
    let mat = bvhMats[tri.matIdx];
    let clouds = select(mat.medium, 0.0, fieldOn()); // light does not go into a body that wears a simulation's colour
    let N = normalize(tri.n0 * (1.0 - hit.u - hit.v) + tri.n1 * hit.u + tri.n2 * hit.v);
    let leaving = dot(cross(tri.e1, tri.e2), dir) * sign(dot(cross(tri.e1, tri.e2), N)) > 0.0;
    let p = orig + dir * hit.t;
    if (medium > 0.0 && medium < 2.0 && !leaving && clouds == medium) {
        // At a rounded edge the ray can start just outside its own skin: go in.
        (*t).way.orig = p + dir * 0.000003;
        return;
    }
    if (medium > 0.0 && medium < 2.0 && leaving && clouds > 1.0) {
        (*t).way.ends = SKIN;
        (*t).way.orig = p;
        (*t).way.dir = N;
        return;
    }
    if (clouds < 2.0) {
        (*t).way.ends = SURFACE;
        (*t).way.hit = hit;
        return;
    }
    let n = select(N, -N, leaving);
    let eta = select(1.0 / IOR, IOR, leaving);
    let cosIn = clamp(-dot(dir, n), 0.001, 1.0);
    if (walkRandom() < fresnelDielectric(cosIn, eta)) {
        (*t).way.dir = reflect(dir, n);
        (*t).way.turned = true;
        (*t).way.orig = p + n * 0.000005;
    } else if ((*t).scattered && leaving) {
        // What the skin lets out has lost its way: it goes to all sides, and the lights are looked for from there.
        (*t).way.ends = SKIN;
        (*t).way.orig = p;
        (*t).way.dir = N;
        return;
    } else {
        (*t).way.dir = normalize(refract(dir, n, eta));
        let within = p - n * 0.000005;
        (*t).way.orig = within;
        (*t).medium = select(clouds, 0.0, leaving);
        (*t).color = mat.baseColor.rgb;
        if (!leaving) { (*t).inLamp = lampRound(within); } // clouds is 2 or more
    }
}
const MOST_STEPS : i32 = 24;

fn travel(orig : vec3<f32>, dir : vec3<f32>, medium : f32, color : vec3<f32>, includeFloor : bool) -> Passage {
    var t = setOut(orig, dir, medium, color, includeFloor);
    // A count of its own: llvmpipe falls over where no pixel of a group is left.
    for (var i = 0; i <= MOST_STEPS && t.way.ends == GOES_ON; i++) { stepOn(&t); }
    return t.way;
}

// The surface that a way came to.
fn arrived(at : Passage) -> Surface {
    if (at.ends == SKIN) { return mattSkin(at.orig, at.dir); }
    return buildHitSurface(at.hit, at.orig, at.dir);
}

const BRIGHTEST : f32 = 8.0; // of what comes by more than one bounce, or its grain is never gone (as Cycles' sample_clamp_indirect)
fn tamed(light : vec3<f32>, bounce : i32) -> vec3<f32> {
    let lum = dot(light, vec3<f32>(0.2126, 0.7152, 0.0722));
    return light * select(1.0, BRIGHTEST / lum, bounce > 0 && lum > BRIGHTEST);
}

// The light of the board's own lamps on a surface. What is seen of them at once, or in one mirror, is as bright as it is: the glare round a lamp is made of it.
fn lampsOn(s : Surface, V : vec3<f32>, bounce : i32, through : vec3<f32>, straight : f32) -> vec3<f32> {
    let pick = vec3<f32>(walkRandom(), walkRandom(), walkRandom());
    var light = vec3<f32>(0.0);
    if (straight * (through.x + through.y + through.z) > 0.0) { light = through * straight * lampNEE(s, V, pick.x, pick.yz, through); }
    return tamed(light, bounce);
}

// The light that falls straight on what a pixel shows, and its own. Each of the studio's lights is looked for.
fn firstLight(s : Surface, V : vec3<f32>, pixel : u32, sample : u32, straight : f32) -> vec3<f32> {
    var light = vec3<f32>(0.0);
    if (straight == 0.0) {
    } else if (uPt.lightParams.w > 0.5) {
        light = evalRoomNEE(s, V, sequence2D(pixel, 1u, sample));
    } else {
        for (var li = 0; li < 4; li = li + 1) {
            let uvLight = sequence2D(pixel, u32(li), sample);
            light += evalSoftboxNEE(s, V, li, uvLight.x, uvLight.y, 1.0, vec3<f32>(1.0));
        }
        // Subtle thin-wall warm-ivory dielectric SSS wrap on pale plastic connectors
        if (s.role == 3) {
            let baseLuma = dot(s.albedo, vec3<f32>(0.2126, 0.7152, 0.0722));
            let pale = (1.0 - s.metal) * smoothstep(0.24, 0.50, baseLuma);
            if (pale > 0.01) {
                let nv0 = clamp(dot(s.N, V), 0.0, 1.0);
                let thinRim = pow(1.0 - nv0, 2.2) * (1.0 - abs(s.N.y));
                light += s.albedo * pale * vec3<f32>(0.06, 0.05, 0.038) * (0.35 + thinRim);
            }
        }
    }
    return lampColour(s.albedo) * (s.glow * LAMP_LIGHT) + light * straight + lampsOn(s, V, 0, vec3<f32>(1.0), straight);
}

// The same on what the light comes by after that, of which `through` gets to the eye: one of the studio's lights, at random.
fn laterLight(s : Surface, V : vec3<f32>, bounce : i32, through : vec3<f32>, pixel : u32, sample : u32) -> vec3<f32> {
    let dim = u32(bounce) * 8u;
    var light = through * lampColour(s.albedo) * (s.glow * LAMP_LIGHT);
    if (through.x + through.y + through.z > 0.0) {
        let u = sequence2D(pixel, dim + 1u, sample);
        if (uPt.lightParams.w > 0.5) { light += tamed(through * evalRoomNEE(s, V, u), bounce); }
        else { light += tamed(through * evalSoftboxNEE(s, V, i32(sequence1D(pixel, dim, sample) * 4.0), u.x, u.y, 0.25, through * 4.0) * 4.0, bounce); }
    }
    return light + lampsOn(s, V, bounce, through, 1.0);
}

// Where the light that a surface sends on is looked for next.
struct Onward {
    goes   : bool,
    orig   : vec3<f32>,
    dir    : vec3<f32>,
    weight : vec3<f32>,
    pdf    : f32,
    enters : f32,       // what it goes into there, as Surface's medium
    lamp   : vec3<f32>, // of this light, what one of the studio's gives by LAMP_GLARE
};

fn onward(surf : Surface, V : vec3<f32>, medium : f32, bounce : i32, pixel : u32, sample : u32) -> Onward {
    var o : Onward;
    let dim = u32(bounce) * 8u;
    let nv = max(1e-4, dot(surf.N, V));
    o.goes = true;
    o.orig = surf.pos + surf.N * 0.00002;
    o.weight = vec3<f32>(1.0);
    o.pdf = 1e12;
    o.lamp = vec3<f32>(1.0);
    if (medium > 0.0) {
        // Most of the light goes in, but where the skin is a mirror. Its highlight keeps a fifth of the samples at least.
        let mirrors = fresnelDielectric(nv, 1.0 / IOR);
        let skin = clamp(mirrors, 0.2, 0.9);
        if (walkRandom() >= skin) {
            o.weight = vec3<f32>((1.0 - mirrors) / (1.0 - skin));
            if (medium >= 2.0) {
                o.dir = normalize(refract(-V, surf.N, 1.0 / IOR));
            } else {
                let d = sampleCosineHemisphere(walkRandom(), walkRandom());
                o.dir = -normalize(surf.T * d.x + surf.B * d.y + surf.N * d.z);
            }
            o.orig = surf.pos - surf.N * 0.000005;
            o.enters = medium;
            return o;
        }
        o.weight = vec3<f32>(1.0 / skin);
    }
    let wLobes = computeLobeWeights(surf, nv);
    let rLobe = sequence1D(pixel, dim + 4u, sample);
    let xi = sequence2D(pixel, dim + 5u, sample);
    if (rLobe < wLobes.x) {
        let dLoc = sampleCosineHemisphere(xi.x, xi.y);
        o.dir = normalize(surf.T * dLoc.x + surf.B * dLoc.y + surf.N * dLoc.z);
    } else {
        // the surface's own gloss, or its coat's
        let coat = rLobe >= wLobes.x + wLobes.y;
        var on = mat3x3<f32>(surf.T, surf.B, surf.N);
        var ax = max(0.045, surf.rough);
        var ay = ax;
        if (coat) {
            on = buildONB(surf.coatN);
            ax = max(0.035, surf.coatRough);
            ay = ax;
        } else if (abs(surf.aniso) > 0.01) {
            let aspect = sqrt(1.0 - 0.9 * clamp(surf.aniso, -0.9, 0.9));
            ax = clamp(ax / sqrt(aspect), 0.035, 0.98);
            ay = clamp(ay * sqrt(aspect), 0.035, 0.98);
        }
        let vLoc = vec3<f32>(dot(V, on[0]), dot(V, on[1]), max(1e-4, dot(on[2], V)));
        o.dir = reflect(-V, normalize(on * sampleGGX_VNDF(vLoc, ax * ax, ay * ay, xi.x, xi.y)));
    }
    o.goes = false;
    if (dot(o.dir, surf.N) <= 1e-5) { return o; }
    let bsdf = evalBsdf(surf, V, o.dir);
    if (bsdf.pdf <= 1e-7) { return o; }
    o.goes = true;
    let stepWeight = bsdf.f / bsdf.pdf;
    o.lamp = bsdf.lamp / max(bsdf.f, vec3<f32>(1e-9));
    // Clamp extreme VNDF grazing weight spikes
    let wLum = max(stepWeight.r, max(stepWeight.g, stepWeight.b));
    o.weight *= stepWeight * select(1.0, 6.0 / wLum, wLum > 6.0);
    o.pdf = bsdf.pdf;
    return o;
}

// The light of the lamps whose bodies a way went through, from `p` on. All the light of one that is met so is shared with lampNEE, though its
// lens is not quite the sphere that one looks at.
fn glowMet(way : Passage, p : vec3<f32>, N : vec3<f32>, pdf : f32, through : vec3<f32>, bounce : i32) -> vec3<f32> {
    if (all(way.glow <= vec3<f32>(0.0))) { return vec3<f32>(0.0); }
    var own = through * way.glow;
    if (way.met >= 0) { own *= powerHeuristic(pdf, lampPdf(p, N, u32(way.met))); }
    return tamed(own, bounce);
}

// The light of the studio's lights, its dark room or a photographed one, where a way comes out to it.
fn openLight(orig : vec3<f32>, dir : vec3<f32>, pdf : f32, lamp : vec3<f32>, through : vec3<f32>, bounce : i32) -> vec3<f32> {
    return tamed(through * environment(orig, dir, pdf, select(0.25, 1.0, bounce == 0), lamp), bounce);
}

// How many a way that came to another surface stands for, 0 if it goes no further: Russian roulette, after the first.
fn standsFor(through : vec3<f32>, bounce : i32, pixel : u32, sample : u32) -> f32 {
    if (bounce == 0) { return 1.0; }
    let chance = clamp(max(through.r, max(through.g, through.b)), 0.08, 0.95);
    return select(1.0 / chance, 0.0, sequence1D(pixel, u32(bounce) * 8u + 6u, sample) > chance);
}

// Not a number, or more than a picture of halves holds.
fn sound(light : vec3<f32>) -> vec3<f32> {
    if (any(light != light)) { return vec3<f32>(0.0); }
    return clamp(light, vec3<f32>(0.0), vec3<f32>(60000.0));
}

fn walkSeedOf(pixel : u32, sample : u32) -> u32 { return mixBits(pixel * 0x9e3779b9u + 0x1b873593u) ^ mixBits(sample + 0x51ed270bu); }

// The light that comes back from what a pixel shows, by one way through the scene. waves.wgsl goes the same ways, a step of them all at a time.
// `straight`: how much of the light that falls straight on `first` this look brings. One look at it is enough for all that go on inside.
fn seenFrom(first : Shown, pixel : u32, sample : u32, straight : f32) -> vec3<f32> {
    var surf = first.surf;
    var V = first.V;
    walkSeed = walkSeedOf(pixel, sample);
    var radiance = firstLight(surf, V, pixel, sample, straight);
    var through = vec3<f32>(1.0);
    let bounces = i32(round(uPt.studio.w));
    for (var bounce = 0; bounce < bounces; bounce = bounce + 1) {
        if (bounce > 0) { radiance += laterLight(surf, V, bounce, through, pixel, sample); }
        let o = onward(surf, V, select(0.0, first.medium, bounce == 0), bounce, pixel, sample);
        if (!o.goes) { break; }
        through *= o.weight;
        let next = travel(o.orig, o.dir, o.enters, first.body, surf.role != 5);
        radiance += glowMet(next, surf.pos, surf.N, o.pdf, through, bounce);
        through *= next.weight;
        if (next.ends == OPEN) {
            radiance += openLight(next.orig, next.dir, select(o.pdf, 1e12, next.turned), o.lamp, through, bounce);
            break;
        }
        let many = standsFor(through, bounce, pixel, sample);
        if (many == 0.0) { break; }
        through *= many;
        surf = arrived(next);
        V = select(-next.dir, surf.N, dot(surf.N, next.dir) > 0.0); // scattered light comes from within
    }
    return sound(radiance);
}

// ======================== What a pixel shows ========================
struct Shown {
    surf   : Surface,
    V      : vec3<f32>,
    medium : f32,       // of the body behind it, as BvhMat's
    body   : vec3<f32>, // the colour of that
};

// From Stage 1's full-detail procedural G-buffer.
fn shownAt(px : vec2<i32>, depth : f32) -> Shown {
    let uv = (vec2<f32>(px) + vec2<f32>(0.5)) / uPt.screenInfo.xy;
    let rt0 = textureLoad(tRT0, px, 0);
    let rt1 = textureLoad(tRT1, px, 0);
    let rt2 = textureLoad(tRT2, px, 0);
    let rt3 = textureLoad(tRT3, px, 0);
    let rt4 = textureLoad(tRT4, px, 0);

    var surf : Surface;
    surf.pos         = reconstructWorldPos(uv, depth);
    surf.N           = normalize(rt1.xyz);
    surf.albedo      = rt0.rgb;
    var medium       = select(0.0, rt0.a, rt0.a > 1.0 && i32(round(rt3.w)) == 3);
    surf.rough       = max(0.055, rt1.a);
    surf.coatN       = normalize(rt2.xyz);
    surf.clearCoat   = rt2.a;
    surf.metal       = rt3.x;
    surf.coatRough   = max(0.055, rt3.y);
    surf.aniso       = rt3.z;
    surf.role        = i32(round(rt3.w));
    surf.reflectance = select(max(0.15, rt4.a), 0.5, rt4.a > 1.5);
    surf.glow        = max(0.0, rt4.a - 2.0);
    // Floor role uses rt3.y for matSheen (smooth vignette falloff) & rt3.z for floorSh
    if (surf.role == 5) {
        surf.clearCoat = 0.0;
        surf.coatRough = 0.5;
        surf.aniso = 0.0;
        surf.reflectance = rt4.a;
    }

    var T = rt4.xyz - surf.N * dot(rt4.xyz, surf.N);
    if (dot(T, T) > 1e-6) {
        surf.T = normalize(T);
    } else {
        let onb = buildONB(surf.N);
        surf.T = onb[0];
    }
    surf.B = cross(surf.N, surf.T);

    var V = normalize(uPt.cameraPos.xyz - surf.pos);
    if (dot(surf.N, V) < 0.0) { surf.N = -surf.N; surf.coatN = -surf.coatN; }
    return Shown(surf, V, medium, rt0.rgb);
}

// What a pixel where there is nothing shows.
fn backdrop(px : vec2<i32>) {
    if (uPt.bgParams.w > 0.5) {
        textureStore(outHdr, px, vec4<f32>(0.0, 0.0, 0.0, 0.0));
        textureStore(outAlbedo, px, vec4<f32>(0.0));
        textureStore(outNormal, px, vec4<f32>(0.0, 0.0, 1.0, 0.0));
        return;
    }
    let uv = (vec2<f32>(px) + vec2<f32>(0.5)) / uPt.screenInfo.xy;
    let farP = reconstructWorldPos(uv, 0.999);
    let rayDir = normalize(farP - uPt.cameraPos.xyz);
    var bg : vec3<f32>;
    if (uPt.lightParams.w > 0.5) {
        bg = sampleHdriEnv(rayDir);
    } else {
        let grad = clamp(rayDir.y * 0.5 + 0.5, 0.0, 1.0);
        bg = uPt.bgParams.rgb * mix(0.65, 1.15, grad);
    }
    textureStore(outHdr, px, vec4<f32>(bg, 1.0));
    textureStore(outAlbedo, px, vec4<f32>(clamp(bg, vec3<f32>(0), vec3<f32>(1)), 1.0));
    textureStore(outNormal, px, vec4<f32>(0.0, 0.0, 1.0, 0.0));
}

// First-hit guides retain mapped normals, the actual conductor colour
// and dielectric F0. They use exactly the same AA and lens samples as beauty.
fn guide(px : vec2<i32>, surf : Surface) {
    let f0 = 0.16 * surf.reflectance * surf.reflectance;
    let dielectric = surf.albedo * (1.0 - f0) + f0;
    let aovAlb = mix(dielectric, surf.albedo, surf.metal);
    let coat = 0.04 * surf.clearCoat;
    let aovN = normalize(mix(surf.N, surf.coatN, surf.clearCoat));
    textureStore(outAlbedo, px, vec4<f32>(clamp(aovAlb * (1.0 - coat) + coat, vec3<f32>(0), vec3<f32>(1)), 1.0));
    textureStore(outNormal, px, vec4<f32>(aovN, 0.0));
}

// The samples of a pixel: what is inside a clear body comes to the eye by a way that nothing says to the denoiser, so there a film's few are more.
fn looksAt(medium : f32) -> u32 { return select(1u, max(1u, u32(uPt.studio.z)), medium >= 2.0); }

// Its colour is what comes back out of a body that light goes into.
fn skinOf(shown : Shown) -> Shown {
    var s = shown;
    if (s.medium > 0.0) { s.surf.albedo = vec3<f32>(0.0); }
    return s;
}

// ======================== Main Compute Path Tracer Entry ========================
@compute @workgroup_size(8, 8, 1)
fn cs_main(@builtin(global_invocation_id) gid : vec3<u32>) { tracePoint(gid); }

fn tracePoint(gid : vec3<u32>) {
    let W = u32(uPt.screenInfo.x);
    if (gid.x >= W || gid.y >= u32(uPt.screenInfo.y)) { return; }
    let px = vec2<i32>(gid.xy);
    let depth = textureLoad(tDepth, px, 0);
    if (depth >= 0.99999) { backdrop(px); return; }
    let shown = shownAt(px, depth);
    guide(px, shown.surf);
    let first = skinOf(shown);
    let pixel = gid.x + gid.y * W;
    let sample = u32(uPt.screenInfo.z) - 1u;
    let looks = looksAt(first.medium);
    var radiance = vec3<f32>(0.0);
    for (var i = 0u; i < looks; i++) { radiance += seenFrom(first, pixel, sample * looks + i, select(0.0, f32(looks), i == 0u)) / f32(looks); }
    textureStore(outHdr, px, vec4<f32>(radiance, 1.0));
}

// ======================== What is seen through a clear body, for the picture that is drawn ========================
// The light of a surface that is seen through one: the lamps from their middles, with no look for what stands between but for the key.
fn plainLight(s : Surface, V : vec3<f32>) -> vec3<f32> {
    var given = vec3<f32>(0.0);
    var spec = vec3<f32>(0.0);
    let R = reflect(-V, s.N);
    let f0 = mix(vec3<f32>(0.16 * s.reflectance * s.reflectance), s.albedo, s.metal);
    if (uPt.lightParams.w > 0.5) {
        given = sampleHdriEnv(s.N) * 0.8;
        spec = sampleHdriEnv(R);
    } else {
        for (var i = 0; i < 4; i++) {
            let sb = uPt.panels[i];
            let q = sb.center.xyz - s.pos;
            let d2 = dot(q, q);
            let l = q * inverseSqrt(d2);
            let c = max(0.0, -dot(l, sb.normal.xyz));
            let footprint = (sb.right.w * sb.right.w + sb.up.w * sb.up.w) / d2;
            let spread = max(0.0, c - sb.center.w * sqrt(max(0.0, 1.0 - c * c) + 0.19 * footprint));
            var e = sb.radiance.rgb * (0.468 * spread * sb.normal.w * INV_PI / d2);
            if (i == 0 && dot(s.N, l) > 0.0) {
                shadowTint = vec3<f32>(1.0);
                if (traceScene(s.pos + s.N * 0.00002, l, 0.00001, sqrt(d2) - 0.0002, false, true).hit) { e = vec3<f32>(0.0); }
                e *= shadowTint;
            }
            given += e * max(0.0, dot(s.N, l));
            // a lobe about as wide as the lamp is large
            let wide = max(s.rough * s.rough, 0.02) + footprint * 0.25;
            spec += e * (pow(max(0.0, dot(R, l)), 2.0 / wide) * (1.0 + 1.0 / wide) * 0.5);
        }
        given += vec3<f32>(0.055);
        spec += studioDome(R);
    }
    let many = min(lamps.count, 32u);
    for (var i = 0u; i < many; i++) {
        let l = lamps.lamp[i];
        let q = l.body.xyz - s.pos;
        let d2 = max(dot(q, q), l.body.w * l.body.w);
        let w = q * inverseSqrt(max(dot(q, q), 1e-12));
        let e = lampIntensity(l, -w) * (INV_PI / d2);
        given += e * max(0.0, dot(s.N, w));
        spec += e * (max(0.0, dot(R, w)) * 0.5);
    }
    return s.albedo * (1.0 - s.metal) * given + f0 * spec + lampColour(s.albedo) * (s.glow * LAMP_LIGHT);
}

// The way of the light through a clear body is one and the same in each picture, or it would crawl in a moving one: it bends at each
// surface, and its reflections within are left out but for the whole ones. rgb: the light that comes out toward the eye; a: how much of the
// body on that way is cloud, which deferred_lighting.wgsl lights as a surface.
@compute @workgroup_size(8, 8, 1)
fn cs_clear(@builtin(global_invocation_id) at : vec3<u32>) {
    let corner = u32(uPt.studio.w); // in groups, where the clear bodies begin in the picture
    let gid = at.xy + 8u * vec2<u32>(corner % 4096u, corner / 4096u);
    if (f32(gid.x) >= uPt.screenInfo.x || f32(gid.y) >= uPt.screenInfo.y) { return; }
    let px = vec2<i32>(gid);
    let rt0 = textureLoad(tRT0, px, 0);
    if (rt0.a < 2.0 || rt0.a > 100.0) { return; }
    let depth = textureLoad(tDepth, px, 0);
    if (depth >= 0.99999 || i32(round(textureLoad(tRT3, px, 0).w)) != 3) { return; }
    let p0 = reconstructWorldPos((vec2<f32>(gid) + vec2<f32>(0.5)) / uPt.screenInfo.xy, depth);
    let V = normalize(uPt.cameraPos.xyz - p0);
    var N0 = normalize(textureLoad(tRT1, px, 0).xyz);
    if (dot(N0, V) < 0.0) { N0 = -N0; }
    let jitter = fract(52.9829189 * fract(dot(vec2<f32>(gid) + 5.588238 * uPt.screenInfo.z, vec2<f32>(0.06711056, 0.00583715))));

    var weight = vec3<f32>(1.0 - fresnelDielectric(max(0.001, dot(N0, V)), 1.0 / IOR));
    var light = vec3<f32>(0.0);
    var cloud = 0.0;
    var clearSoFar = 1.0;
    var color = max(rt0.rgb, vec3<f32>(0.004));
    var medium = rt0.a;
    var dir = normalize(refract(-V, N0, 1.0 / IOR));
    var orig = p0 - N0 * 0.000005;
    var lit = -1;
    if (medium >= 2.0) { lit = lampRound(orig); }
    var done = false;
    for (var i = 0; i < 9; i++) {
        let within = medium >= 2.0;
        let hit = traceScene(orig, dir, 0.000004, 100.0, !within, false);
        if (within) {
            let way = select(0.0, hit.t, hit.hit);
            if (lit >= 0) {
                let l = lamps.lamp[lit];
                var seen = lampChip(l, orig, dir, way);
                for (var k = 0; k < 4; k++) { seen += 0.25 * lampGlow(l, orig, dir, way, (f32(k) + jitter) * 0.25); }
                light += weight * seen;
            }
            let through = exp(-way * 1000.0 / max(medium - 2.0, 0.01));
            if (i < 3) { cloud += clearSoFar * (1.0 - through); clearSoFar *= through; }
            weight *= pow(color, vec3<f32>(way / 0.004)) * through;
        }
        if (!hit.hit) {
            light += weight * environment(orig, dir, 1e12, 1.0, vec3<f32>(1.0));
            done = true;
            break;
        }
        var opaque = hit.isFloor || dot(hit.cut, hit.cut) > 0.5;
        var mat : BvhMat;
        var tri : BvhTri;
        if (!opaque) {
            tri = readTriangle(hit.triIdx);
            mat = bvhMats[tri.matIdx];
            opaque = mat.medium < 2.0 || fieldOn();
        }
        if (opaque) {
            light += weight * plainLight(buildHitSurface(hit, orig, dir), -dir);
            done = true;
            break;
        }
        let N = normalize(tri.n0 * (1.0 - hit.u - hit.v) + tri.n1 * hit.u + tri.n2 * hit.v);
        let leaving = dot(cross(tri.e1, tri.e2), dir) * sign(dot(cross(tri.e1, tri.e2), N)) > 0.0;
        let p = orig + dir * hit.t;
        let n = select(N, -N, leaving);
        let eta = select(1.0 / IOR, IOR, leaving);
        let F = fresnelDielectric(clamp(-dot(dir, n), 0.001, 1.0), eta);
        if (F > 0.5) {
            weight *= F;
            dir = reflect(dir, n);
            orig = p + n * 0.000005;
        } else {
            weight *= 1.0 - F;
            dir = normalize(refract(dir, n, eta));
            orig = p - n * 0.000005;
            medium = select(mat.medium, 0.0, leaving);
            color = max(mat.baseColor.rgb, vec3<f32>(0.004));
            lit = -1;
            if (!leaving) { lit = lampRound(orig); }
        }
    }
    if (!done) { cloud = min(1.0, cloud + clearSoFar * 0.5); }
    textureStore(outAlbedo, px, vec4<f32>(clamp(light, vec3<f32>(0.0), vec3<f32>(40.0)), clamp(cloud, 0.001, 1.0)));
}
