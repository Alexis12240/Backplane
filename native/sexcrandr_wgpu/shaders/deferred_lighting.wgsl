// Stage 1 Full-Screen Deferred PBR Studio & HDRI Lighting Pass
// Evaluates:
//  - 4 physical studio softboxes (quadratic scrims) + negative-fill gobos
//  - Anisotropic Smith GGX + energy-conserving multiscattering compensation
//  - Clearcoat (IOR 1.50), thin-wall warm-ivory dielectric SSS wrap, routed FR4 strata
//  - Shadow map PCF + 12-step screen-space contact shadows + 8-tap horizon GTAO
//  - Screen-space glossy reflections (SSR) on board clearcoat & metallic components
//  - True 360° equirectangular HDRI environment mode + Stage 2 RT GI/reflection blend hook

struct StudioPanel {
    center : vec4<f32>, // xyz world position, w cotangent of half spread
    right : vec4<f32>,  // xyz unit basis, w half width
    up : vec4<f32>,     // xyz unit basis, w half height
    normal : vec4<f32>, // xyz emitting direction, w area
    radiance : vec4<f32>,
};

struct LightingUniforms {
    viewProj      : mat4x4<f32>,
    invViewProj   : mat4x4<f32>,
    lightVP       : mat4x4<f32>,
    cameraPos     : vec4<f32>, // xyz = eye, w = topPlaneY
    studio        : vec4<f32>, // x = invDiag (0 in HDRI mode), y = boardTopY, z = studioExposureScale, w = envRotRad
    lightParams   : vec4<f32>, // x = keyIntensity, y = envIntensity, z = isLightMode, w = hdriMode (0=studio, 1=hdri)
    screenParams  : vec4<f32>, // x = width, y = height, z = sampleIdx, w = rtBlend (0 in Stage 1, 1 in Stage 2)
    keyDir        : vec4<f32>, // xyz = world direction toward key light, w = shadowBias
    bgParams      : vec4<f32>, // rgb = bgColor, w = gradient (-1), desk (0), transparent (1)
    panels : array<StudioPanel, 4>,
    room : array<vec4<f32>, 9>, // what a photographed room gives a matt surface, by its normal (RoomLight.h)
    pastViewProj : mat4x4<f32>,
    past : vec4<f32>, // x = there is a picture before, y = the view moves, z = pathtrace.wgsl has looked through the clear bodies
    above : vec4<f32>, // tAbove: x = half over its half width, a depth d is at the height y - z * d, w = it is there
};

@group(0) @binding(0) var<uniform> uLight : LightingUniforms;
@group(0) @binding(1) var sLinear : sampler;
@group(0) @binding(2) var sClamp  : sampler;
@group(0) @binding(3) var tRT0    : texture_2d<f32>; // albedo.rgb, ao
@group(0) @binding(4) var tRT1    : texture_2d<f32>; // worldNormal.xyz, roughness
@group(0) @binding(5) var tRT2    : texture_2d<f32>; // coatNormal.xyz, clearcoat
@group(0) @binding(6) var tRT3    : texture_2d<f32>; // metallic, coatRoughness/matSheen, aniso/floorSh, roleId
@group(0) @binding(7) var tRT4    : texture_2d<f32>; // worldTangent.xyz, reflectance
@group(0) @binding(8) var tDepth  : texture_depth_2d;
@group(0) @binding(9) var tShadow : texture_depth_2d;
@group(0) @binding(10) var tHdri  : texture_2d<f32>;
@group(0) @binding(11) var tRtGI  : texture_2d<f32>; // what is seen through clear bodies (cs_clear)
@group(0) @binding(12) var tPast  : texture_2d<f32>; // the picture before, linear (past.wgsl)
@group(0) @binding(14) var<storage, read> lamps : Lamps;
@group(0) @binding(13) var tAbove : texture_depth_2d; // the assembly from straight above

struct VsOut {
    @builtin(position) pos : vec4<f32>,
    @location(0) uv        : vec2<f32>,
};

@vertex
fn vs_main(@builtin(vertex_index) vid : u32) -> VsOut {
    let x = f32((vid << 1u) & 2u);
    let y = f32(vid & 2u);
    var out : VsOut;
    out.pos = vec4<f32>(x * 2.0 - 1.0, 1.0 - y * 2.0, 0.0, 1.0);
    out.uv = vec2<f32>(x, y);
    return out;
}

const PI : f32 = 3.14159265359;

fn ign(pixel : vec2<f32>, frame : f32) -> f32 {
    let p = pixel + vec2<f32>(frame * 5.588238, frame * 5.588238);
    return fract(52.9829189 * fract(0.06711056 * p.x + 0.00583715 * p.y));
}

fn reconstructWorldPos(uv : vec2<f32>, depth : f32) -> vec3<f32> {
    let ndc = vec4<f32>(uv.x * 2.0 - 1.0, (1.0 - uv.y) * 2.0 - 1.0, depth, 1.0);
    let wp = uLight.invViewProj * ndc;
    return wp.xyz / wp.w;
}

fn studioRotate(v : vec3<f32>) -> vec3<f32> {
    let a = -uLight.studio.w;
    let c = cos(a);
    let s = sin(a);
    return vec3<f32>(c * v.x - s * v.z, v.y, s * v.x + c * v.z);
}

fn studioEdge(x : f32, width : f32) -> f32 {
    let e = vec2<f32>(1.0 - x, 1.0 + x) / max(width, 1e-4);
    let n = e * inverseSqrt(vec2<f32>(1.0) + e * e);
    return 0.5 * (n.x + n.y);
}

// Approximate the dome reflection cards by convolving each rectangle
// with the projected GGX footprint. The flags attenuate the dome only.
fn domeCard(d : vec3<f32>, axisPos : vec3<f32>, size : vec2<f32>, width : f32) -> f32 {
    let axis = normalize(axisPos);
    let c = dot(d, axis);
    if (c <= 0.15) { return 0.0; }
    let right = normalize(vec3<f32>(axis.z, 0.0, -axis.x));
    let scale = (2.0 * length(axisPos)) / size;
    let uv = vec2<f32>(dot(d, right), dot(d, cross(axis, right))) * scale / c;
    let blur = scale * width / c + 0.06;
    let coverage = studioEdge(uv.x, blur.x) * studioEdge(uv.y, blur.y);
    let q = uv / (1.0 + blur);
    return coverage * max(0.45, 1.0 - 0.28 * dot(q,q));
}

// The light studio's room is one even colour (studioDome in pathtrace.wgsl), and what looks down sees the board, or a little of the desk.
fn lightRoom(up : f32) -> vec3<f32> {
    let room = vec3<f32>(0.42, 0.44, 0.47) * uLight.lightParams.y;
    return mix(uLight.bgParams.rgb * DESK_LIT, room, up);
}
const DESK_LIT : f32 = 0.12;

// What a matt white surface gives back of a photographed room that nothing hides.
fn hdriDiffuse(n : vec3<f32>) -> vec3<f32> {
    let d = normalize(studioRotate(n));
    var sum = uLight.room[0].rgb + uLight.room[1].rgb * d.y + uLight.room[2].rgb * d.z + uLight.room[3].rgb * d.x;
    sum += uLight.room[4].rgb * (d.x * d.y) + uLight.room[5].rgb * (d.y * d.z) + uLight.room[6].rgb * (3.0 * d.z * d.z - 1.0);
    sum += uLight.room[7].rgb * (d.x * d.z) + uLight.room[8].rgb * (d.x * d.x - d.y * d.y);
    return max(sum, vec3<f32>(0.0)) * uLight.lightParams.y;
}

// How much of an even light around it a surface mirrors, by its roughness and the angle it is seen at
// (Karis: Physically Based Shading on Mobile, 2014).
fn mirrored(f0 : vec3<f32>, rough : f32, nv : f32) -> vec3<f32> {
    let r = rough * vec4<f32>(-1.0, -0.0275, -0.572, 0.022) + vec4<f32>(1.0, 0.0425, 1.04, -0.04);
    let a = min(r.x * r.x, exp2(-9.28 * nv)) * r.x + r.y;
    return f0 * (-1.04 * a + r.z) + 1.04 * a + r.w;
}

// The share of a mirrored room that is not behind a neighbour (Lagarde, de Rousiers: Moving Frostbite to PBR, SIGGRAPH 2014, 4.10.2).
fn hidden(ao : f32, rough : f32, nv : f32) -> f32 {
    return clamp(pow(nv + ao, exp2(-16.0 * rough - 1.0)) - 1.0 + ao, 0.0, 1.0);
}

fn domeReflection(ray : vec3<f32>, rough : f32) -> vec3<f32> {
    if (uLight.lightParams.z > 0.5) { return lightRoom(smoothstep(-0.5 * rough - 0.02, 0.5 * rough + 0.02, ray.y)); }
    let d = studioRotate(ray) * vec3<f32>(-1, 1, -1);
    let width = 2.0 * rough * rough;
    let y = d.y - 0.12;
    let flag = abs(d.x) > 0.65 && abs(d.y) < 0.48;
    var env = vec3<f32>(0.82,0.90,1.0) * select(0.014 + 0.065 * exp(-10.0 * y * y), 0.002, flag);
    // Subtle lower-hemisphere studio bounce so vertical metallic sidewalls don't collapse to pitch black
    let downBounce = smoothstep(0.08, -0.45, ray.y);
    env += vec3<f32>(0.085, 0.088, 0.098) * downBounce;
    env += vec3<f32>(1.0,0.96,0.90) * 1.4 * domeCard(d, vec3<f32>(-16,16,10), vec2<f32>(18,22), width);
    env += vec3<f32>(0.76,0.88,1.0) * 2.2 * domeCard(d, vec3<f32>(18,12,-16), vec2<f32>(24,7), width);
    env += vec3<f32>(0.96,0.97,1.0) * 1.5 * domeCard(d, vec3<f32>(-4,24,-10), vec2<f32>(12,12), width);
    return env * (0.45 * uLight.lightParams.y / 0.6);
}

// Project the reflected GGX footprint onto each emitter. Integrate the
// two projected axes analytically instead of sampling a sparse grid that
// aliases on curved metal and narrow strips.
fn studioPanelsAniso(world : vec3<f32>, view : vec3<f32>, n : vec3<f32>, tangentW : vec3<f32>,
                     roughT : f32, roughB : f32) -> vec3<f32> {
    let ray = reflect(-view, n);
    let nv = max(0.001, dot(n, view));
    let bitangentW = cross(n, tangentW);
    let ta = (nv * tangentW + dot(tangentW, view) * n) * (2.0 * roughT * roughT);
    let ba = (nv * bitangentW + dot(bitangentW, view) * n) * (2.0 * roughB * roughB);
    var sum = vec3<f32>(0.0);
    for (var i = 0; i < 4; i++) {
        let sb = uLight.panels[i];
        let axis = -sb.normal.xyz;
        let c = dot(ray, axis);
        if (c <= 0.05) { continue; }
        let q = sb.center.xyz - world;
        let t = dot(q, axis) / c;
        if (t <= 0.0) { continue; }
        let right = sb.right.xyz / sb.right.w;
        let up = sb.up.xyz / sb.up.w;
        let h = ray * t - q;
        let uv = vec2<f32>(dot(h, right), dot(h, up));
        let a = ta - ray * (dot(ta, axis) / c);
        let b = ba - ray * (dot(ba, axis) / c);
        let sx = vec2<f32>(dot(a, right), dot(b, right));
        let sy = vec2<f32>(dot(a, up), dot(b, up));
        let blur = t * vec2<f32>(length(sx), length(sy)) + 0.002;
        let coverage = studioEdge(uv.x, blur.x) * studioEdge(uv.y, blur.y);
        let sampleUV = clamp(uv / (1.0 + blur), vec2<f32>(-1), vec2<f32>(1));
        let r = max(0.0, 1.0 - length(sampleUV));
        let scrim = mix(0.35 + 0.90 * r * r, 0.468, min(1.0, 0.5 * length(blur)));
        let delta = q + sb.right.xyz * (sb.right.w * sampleUV.x) + sb.up.xyz * (sb.up.w * sampleUV.y);
        let tangent = length(cross(delta, axis)) / (t * c);
        sum += sb.radiance.rgb * (coverage * scrim * max(0.0, 1.0 - tangent * sb.center.w));
    }
    return sum;
}

// The lamps are polarised, as a photographer's are over a glossy board: without it their mirror
// image turns the solder mask white from some sides. Metal keeps them, and what the mask mirrors
// besides them stays. The same number as LAMP_GLARE in pathtrace.wgsl.
const LAMP_GLARE : f32 = 0.15;

// Mean scrim transmission is 0.35 + 0.90*pi/24. Include off-axis
// spread and the finite aperture's contribution to the mean tangent.
struct PanelResponse {
    diffuse : vec3<f32>,
    broadSpec : vec3<f32>,
};

fn studioLighting(p : vec3<f32>, n : vec3<f32>, view : vec3<f32>, rough : f32,
                  shadow : f32, ao : f32) -> PanelResponse {
    var sum : PanelResponse;
    let nv = max(0.001, dot(n, view));
    for (var i = 0; i < 4; i++) {
        let sb = uLight.panels[i];
        let q = sb.center.xyz - p;
        let d2 = max(dot(q,q), 1e-8);
        let l = q * inverseSqrt(d2);
        let nl = max(0.0, dot(n,l));
        let c = max(0.0, -dot(l, sb.normal.xyz));
        let footprint = (sb.right.w * sb.right.w + sb.up.w * sb.up.w) / d2;
        let spread = max(0.0, c - sb.center.w * sqrt(max(0.0, 1.0 - c*c) + 0.19 * footprint));
        let visibility = select(ao, shadow, i == 0);
        let weight = sb.radiance.rgb * (0.468 * spread * visibility * sb.normal.w / (PI * d2));
        sum.diffuse += weight * nl;

        // For wide lobes, use the emitter solid angle and a GGX half vector.
        // A reflection ray alone misses the tails of off-axis lights.
        let h = normalize(l + view);
        let nh = max(0.0, dot(n, h));
        let a2 = rough * rough * rough * rough + footprint / 12.0;
        let d = nh * nh * (a2 - 1.0) + 1.0;
        let gv = nl * sqrt(nv * nv * (1.0 - a2) + a2);
        let gl = nv * sqrt(nl * nl * (1.0 - a2) + a2);
        sum.broadSpec += weight * (a2 * nl / max(1e-8, 2.0 * d * d * (gv + gl)));
    }
    return sum;
}

fn studioPanels(world : vec3<f32>, view : vec3<f32>, n : vec3<f32>, roughness : f32) -> vec3<f32> {
    var t = cross(n, view);
    if (length(t) > 1e-4) {
        t = normalize(t);
    } else {
        t = normalize(cross(n, select(vec3<f32>(0.0, 0.0, 1.0), vec3<f32>(1.0, 0.0, 0.0), abs(n.x) < 0.9)));
    }
    return studioPanelsAniso(world, view, n, t, roughness, roughness);
}

// Height-correlated Smith GGX directional albedo (matches Filament V8 & Cycles multiscattering)
fn ggxEnergy(alpha : f32, nv : f32) -> f32 {
    let t = nv / (nv + alpha);
    let basis = vec4<f32>(1.0, t, t * t, t * t * t);
    let loss = vec4<f32>(0.07346, -0.41386, 2.73212, -2.43561)
        + alpha * (vec4<f32>(-0.18107, 0.11451, 0.69862, -2.57781)
        + alpha * (vec4<f32>(0.18501, 5.43337, -12.37942, 21.93563)
        + alpha * vec4<f32>(-0.05309, -2.23232, 4.98890, -9.67176)));
    return clamp(1.0 - (1.0 - t) * dot(basis, loss), 0.30, 1.0);
}

fn sampleHdriDir(dir : vec3<f32>, mipLod : f32) -> vec3<f32> {
    let d = normalize(studioRotate(dir));
    let u = fract(atan2(d.z, d.x) / (2.0 * PI) + 0.5);
    let v = clamp(acos(clamp(d.y, -1.0, 1.0)) / PI, 0.001, 0.999);
    return textureSampleLevel(tHdri, sLinear, vec2<f32>(u, v), mipLod).rgb;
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

// The depths here are looked up through a sampler that takes the nearest, not with textureLoad: without a card that checks each place against the
// picture's size, and took a third as long again.
// One step of the golden angle, 2.39996323, and an eighth of a turn. A direction turned by them again and again needs no cos and sin of its own.
const GOLDEN = vec2<f32>(-0.73736888, 0.67549029);
const EIGHTH = vec2<f32>(0.70710678, 0.70710678);
fn turned(v : vec2<f32>, by : vec2<f32>) -> vec2<f32> { return vec2<f32>(v.x * by.x - v.y * by.y, v.x * by.y + v.y * by.x); }

// --- Shadow map PCF (multi-sample) + true contact-hardening PCSS (1 spp realtime) ---
fn sampleShadowMap(worldPos : vec3<f32>, N : vec3<f32>, noise : f32) -> f32 {
    let bias = uLight.keyDir.w;
    let sp = uLight.lightVP * vec4<f32>(worldPos + N * bias, 1.0);
    let ndc = sp.xyz / sp.w;
    let suv = vec2<f32>(ndc.x * 0.5 + 0.5, 0.5 - ndc.y * 0.5);
    if (suv.x < 0.002 || suv.x > 0.998 || suv.y < 0.002 || suv.y > 0.998 || ndc.z <= 0.0 || ndc.z >= 1.0) {
        return 1.0;
    }
    let texel = 1.0 / f32(textureDimensions(tShadow, 0).x);
    let ang = noise * 6.2831853;

    // 1 spp Realtime preview: physical Percentage-Closer Soft Shadows (PCSS) matching the wide Key softbox
    if (uLight.past.y > 0.5 || uLight.screenParams.z <= 1.5) {
        var way = vec2<f32>(cos(ang), sin(ang));
        let first = way;
        let searchR = texel * 26.0;
        var blockerSum = 0.0;
        var blockerCnt = 0.0;
        for (var i = 0; i < 12; i = i + 1) {
            let d = textureSampleLevel(tShadow, sClamp, clamp(suv + way * (sqrt((f32(i) + 0.5) / 12.0) * searchR), vec2<f32>(0.001), vec2<f32>(0.999)), 0);
            way = turned(way, GOLDEN);
            if (d + 0.00010 < ndc.z) {
                blockerSum += d;
                blockerCnt += 1.0;
            }
        }
        if (blockerCnt < 0.5) {
            return 1.0;
        }
        let avgBlocker = blockerSum / blockerCnt;
        let receiverDist = max(0.0, ndc.z - avgBlocker);
        // Contact-hardening penumbra: tight at pad contact (~3 texels), silky wide softbox falloff on tall parts (~26 texels)
        let penumbraR = clamp(3.0 + receiverDist * 3000.0, 3.0, 26.0) * texel;
        var lit = 0.0;
        way = first;
        for (var i = 0; i < 24; i = i + 1) {
            let d = textureSampleLevel(tShadow, sClamp, clamp(suv + way * (sqrt((f32(i) + 0.5) / 24.0) * penumbraR), vec2<f32>(0.001), vec2<f32>(0.999)), 0);
            way = turned(way, GOLDEN);
            lit += select(0.0, 1.0, ndc.z <= d + 0.00010);
        }
        return lit / 24.0;
    }

    let rot = mat2x2<f32>(cos(ang), -sin(ang), sin(ang), cos(ang));
    let poisson = array<vec2<f32>, 8>(
        vec2<f32>(-0.613, 0.617), vec2<f32>(0.170, -0.040),
        vec2<f32>(-0.299, 0.791), vec2<f32>(0.645, 0.521),
        vec2<f32>(-0.816, -0.071), vec2<f32>(0.040, -0.836),
        vec2<f32>(-0.345, -0.587), vec2<f32>(0.785, -0.453)
    );
    var lit = 0.0;
    for (var i = 0; i < 8; i = i + 1) {
        let off = (rot * poisson[i]) * (texel * 2.2);
        let d = textureSampleLevel(tShadow, sClamp, suv + off, 0);
        lit += select(0.0, 1.0, ndc.z <= d + 0.00008);
    }
    return lit * 0.125;
}

fn screenSpaceContactShadow(worldPos : vec3<f32>, lightDir : vec3<f32>, noise : f32) -> f32 {
    let maxDist = 0.009; // 9 mm fine contact shadow reach (under SMD pins & QFN bodies)
    let steps = 12;
    let stepLen = maxDist / f32(steps);
    let res = uLight.screenParams.xy;
    let from_ = uLight.viewProj * vec4<f32>(worldPos, 1.0); // a straight way in the world is one before the division by w
    let along = uLight.viewProj * vec4<f32>(lightDir, 0.0);
    var vis = 1.0;
    for (var i = 1; i <= steps; i = i + 1) {
        let d = (f32(i) - 0.5 + (noise - 0.5) * 0.7) * stepLen;
        let sampleP = worldPos + lightDir * d;
        let clip = from_ + along * d;
        if (clip.w <= 0.0) { break; }
        let ndc = clip.xyz / clip.w;
        let uv = vec2<f32>(ndc.x * 0.5 + 0.5, 0.5 - ndc.y * 0.5);
        if (uv.x < 0.0 || uv.x > 1.0 || uv.y < 0.0 || uv.y > 1.0) { break; }
        let px = vec2<i32>(clamp(uv * res, vec2<f32>(0.0), res - vec2<f32>(1.0)));
        let sceneZ = textureSampleLevel(tDepth, sClamp, uv, 0);
        if (sceneZ >= 0.99999) { continue; }
        let sceneP = reconstructWorldPos((vec2<f32>(px) + 0.5) / res, sceneZ);
        let diff = dot(sceneP - sampleP, lightDir);
        let thick = length(sceneP - sampleP);
        // Ray is behind scene geometry within thin component thickness
        if (ndc.z > sceneZ + 0.00008 && thick < 0.0055 && diff > -0.002) {
            let fade = 1.0 - f32(i) / f32(steps);
            vis = min(vis, mix(1.0, 0.22, fade));
            break;
        }
    }
    return vis;
}

// --- Screen-Space Horizon GTAO (8-tap jittered, accumulates cleanly across samples) ---
fn computeGTAO(uv : vec2<f32>, worldPos : vec3<f32>, N : vec3<f32>, noise : f32) -> f32 {
    let res = uLight.screenParams.xy;
    // a share of the picture, with no most: held to 26 pixels, a 4K picture had half the shade of the same one at 1080 rows
    let radiusPx = max(res.y * 0.022, 8.0);
    let maxDistM = 0.012; // 12 mm cavity AO radius
    var way = vec2<f32>(cos(noise * (PI * 0.25)), sin(noise * (PI * 0.25)));
    var occ = 0.0;
    for (var i = 0; i < 8; i = i + 1) {
        let dir2 = way;
        way = turned(way, EIGHTH);
        let rFrac = fract(noise * 1.618 + f32(i) * 0.125) * 0.85 + 0.15;
        let tapUv = uv + dir2 * (radiusPx * rFrac / res);
        if (tapUv.x < 0.0 || tapUv.x > 1.0 || tapUv.y < 0.0 || tapUv.y > 1.0) { continue; }
        let px = vec2<i32>(clamp(tapUv * res, vec2<f32>(0.0), res - vec2<f32>(1.0)));
        let z = textureSampleLevel(tDepth, sClamp, tapUv, 0);
        if (z >= 0.99999) { continue; }
        let sp = reconstructWorldPos((vec2<f32>(px) + 0.5) / res, z);
        let v = sp - worldPos;
        let dist = length(v);
        if (dist < 0.00015 || dist > maxDistM) { continue; }
        let nd = dot(N, v / dist);
        let falloff = 1.0 - smoothstep(maxDistM * 0.35, maxDistM, dist);
        occ += max(0.0, nd - 0.14) * falloff;
    }
    return clamp(1.0 - (occ / 8.0) * 1.65, 0.30, 1.0);
}

// --- Screen-Space Glossy Reflections (SSR) for board clearcoat & component proximity ---
struct Seen { px : vec2<i32>, uv : vec2<f32>, z : f32, behind : bool, inside : bool };
fn seenAt(p : vec3<f32>) -> Seen { return seenOn(uLight.viewProj * vec4<f32>(p, 1.0)); }
fn seenOn(clip : vec4<f32>) -> Seen {
    var s : Seen;
    let ndc = clip.xyz / max(clip.w, 1e-6);
    s.uv = vec2<f32>(ndc.x * 0.5 + 0.5, 0.5 - ndc.y * 0.5);
    s.inside = clip.w > 0.0 && all(s.uv > vec2<f32>(0.0)) && all(s.uv < vec2<f32>(1.0));
    s.px = vec2<i32>(clamp(s.uv * uLight.screenParams.xy, vec2<f32>(0.0), uLight.screenParams.xy - vec2<f32>(1.0)));
    s.z = textureSampleLevel(tDepth, sClamp, s.uv, 0);
    s.behind = s.z < 0.99999 && ndc.z > s.z + 0.00004;
    return s;
}

// A ray of the cone a surface mirrors, by its roughness: near the middle, for the tails are the lamps' (studioPanels).
fn glossy(ray : vec3<f32>, n : vec3<f32>, rough : f32, noise : f32) -> vec3<f32> {
    if (uLight.past.y < 0.5) { return ray; }
    let turn = 6.2831853 * fract(noise * 7.137 + 0.618034 * uLight.screenParams.z);
    let wide = rough * rough * sqrt(noise);
    let side = normalize(cross(ray, select(vec3<f32>(0.0, 1.0, 0.0), vec3<f32>(1.0, 0.0, 0.0), abs(ray.y) > 0.9)));
    let bent = normalize(ray + 1.4 * wide * (cos(turn) * side + sin(turn) * cross(ray, side)));
    return select(ray, bent, dot(bent, n) > 0.0);
}

fn traceSSR(worldPos : vec3<f32>, reflDir : vec3<f32>, noise : f32) -> vec4<f32> {
    let res = uLight.screenParams.xy;
    let steps = 20;
    let maxLen = 0.045; // 45 mm component reflection reach
    let from_ = uLight.viewProj * vec4<f32>(worldPos, 1.0); // as in screenSpaceContactShadow
    let along = uLight.viewProj * vec4<f32>(reflDir, 0.0);
    var prevT = 0.0;
    for (var i = 1; i <= steps; i = i + 1) {
        let frac = (f32(i) + (noise - 0.5) * 0.7) / f32(steps);
        let t = maxLen * frac * frac; // quadratic spacing: ultra-dense near contact!
        var seen = seenOn(from_ + along * t);
        if (!seen.inside) { break; }
        if (seen.behind) {
            // Somewhere since the last step it went in: halve the way until the place is known.
            var before = prevT;
            var after = t;
            for (var k = 0; k < 5; k++) {
                let mid = 0.5 * (before + after);
                let at = seenOn(from_ + along * mid);
                if (at.behind) { after = mid; seen = at; } else { before = mid; }
            }
            let p = worldPos + reflDir * after;
            let hitP = reconstructWorldPos((vec2<f32>(seen.px) + 0.5) / res, seen.z);
            // Behind a body is not in it: the ray goes on, and may come out on the other side.
            if (length(hitP - p) < 0.0003 + 0.4 * (t - prevT)) {
                if (textureLoad(tRT3, seen.px, 0).w > 4.5) { return vec4<f32>(0.0); } // don't reflect floor onto top of board
                let edgeFade = smoothstep(0.0, 0.08, min(min(seen.uv.x, 1.0 - seen.uv.x), min(seen.uv.y, 1.0 - seen.uv.y)));
                let fade = edgeFade * (1.0 - smoothstep(maxLen * 0.55, maxLen, after));
                return vec4<f32>(mirroredBody(seen.px, hitP), fade);
            }
        }
        prevT = t;
    }
    return vec4<f32>(0.0);
}

// Where a mirrored ray runs into something, by the heights of the assembly seen from above, which knows what the view does not
// show: xyz the place, w whether there is one. A body is taken as solid down to the board.
fn barred(p : vec3<f32>, ray : vec3<f32>, noise : f32, fromBoard : bool) -> vec4<f32> {
    if (uLight.above.w < 0.5) { return vec4<f32>(0.0); }
    var reach = 0.07;
    if (ray.y > 0.0) { reach = min(reach, (uLight.above.y - p.y) / max(ray.y, 1e-4)); }
    var free = fromBoard;
    for (var i = 0; i < 16; i++) {
        let f = (f32(i) + noise) / 16.0;
        let q = p + ray * (reach * f * (0.35 + 0.65 * f));
        let uv = vec2<f32>(0.5) + q.xz * uLight.above.x;
        if (any(uv < vec2<f32>(0.0)) || any(uv >= vec2<f32>(1.0))) { break; }
        let d = textureSampleLevel(tAbove, sClamp, uv, 0);
        let inside = d < 1.0 && q.y < uLight.above.y - uLight.above.z * d - 0.00015;
        if (inside && free) { return vec4<f32>(q, 1.0); }
        free = free || !inside;
    }
    return vec4<f32>(0.0);
}

// The light from there: the picture before's, where that shows this very place, and else what little is in the shade of the parts.
fn barredLight(p : vec3<f32>, ray : vec3<f32>) -> vec3<f32> {
    let topY = uLight.cameraPos.w;
    let onBoard = p.y < topY + 0.0004;
    if (!onBoard) { return vec3<f32>(0.012); }
    let q = p - ray * ((p.y - topY) / min(ray.y, -0.05));
    let seen = seenAt(q);
    if (seen.inside && uLight.past.x > 0.5) {
        let at = reconstructWorldPos((vec2<f32>(seen.px) + 0.5) / uLight.screenParams.xy, seen.z);
        if (length(at - q) < 0.0015) { return mirroredBody(seen.px, q); }
    }
    return vec3<f32>(0.010, 0.012, 0.011) + 0.05 * domeReflection(vec3<f32>(ray.x, -ray.y, ray.z), 0.2);
}

// What the board's own lamps give a surface, over pi. The view of the board from above says what stands between.
fn lampsAt(p : vec3<f32>, N : vec3<f32>, V : vec3<f32>, rough : f32, noise : f32) -> PanelResponse {
    var sum : PanelResponse;
    let nv = max(0.001, dot(N, V));
    for (var i = 0u; i < min(lamps.count, MOST_LAMPS); i++) {
        let l = lamps.lamp[i];
        let q = l.body.xyz - p;
        let d2 = dot(q, q);
        let d = sqrt(max(d2, 1e-12));
        let w = q / d;
        let wide = l.body.w / d;
        let facing = clamp((dot(N, w) + 0.5 * wide) / (1.0 + 0.5 * wide), 0.0, 1.0);
        let comes = lampIntensity(l, -w) / (LAMP_PI * max(d2, l.body.w * l.body.w));
        let much = comes * facing;
        if (max(much.r, max(much.g, much.b)) < 0.002) { continue; }
        var open = 1.0;
        var free = false; // under a part that hangs over, the way starts below what is seen from above
        if (uLight.above.w > 0.5 && d > l.reach.x * 1.3) {
            for (var k = 0; k < 5; k++) {
                let at = p + w * (0.0004 + (d - l.reach.x * 1.15) * (f32(k) + noise) / 5.0);
                let uv = vec2<f32>(0.5) + at.xz * uLight.above.x;
                if (any(uv < vec2<f32>(0.0)) || any(uv >= vec2<f32>(1.0))) { break; }
                let far = textureSampleLevel(tAbove, sClamp, uv, 0);
                let under = far < 1.0 && at.y < uLight.above.y - uLight.above.z * far - 0.0002;
                if (under && free) { open = 0.0; break; }
                free = free || !under;
            }
        }
        sum.diffuse += much * open;
        let nl = max(0.0, dot(N, w)); // (as studioLighting)
        let nh = max(0.0, dot(N, normalize(w + V)));
        let a2 = rough * rough * rough * rough + wide * wide * 0.25;
        let g = nh * nh * (a2 - 1.0) + 1.0;
        sum.broadSpec += comes * (open * a2 * nl / max(1e-8, 2.0 * g * g * (nl * sqrt(nv * nv * (1.0 - a2) + a2) + nv * sqrt(nl * nl * (1.0 - a2) + a2))));
    }
    return sum;
}

// The light of a body seen in a mirror: as the picture before had it, or a guess where there is none.
fn mirroredBody(px : vec2<i32>, p : vec3<f32>) -> vec3<f32> {
    if (uLight.past.x > 0.5) {
        let clip = uLight.pastViewProj * vec4<f32>(p, 1.0);
        let uv = vec2<f32>(0.5) + vec2<f32>(0.5, -0.5) * clip.xy / max(clip.w, 1e-6);
        if (clip.w > 0.0 && all(uv > vec2<f32>(0.0)) && all(uv < vec2<f32>(1.0))) {
            return min(textureSampleLevel(tPast, sLinear, uv, 0.0).rgb, vec3<f32>(24.0));
        }
    }
    let hitN = normalize(textureLoad(tRT1, px, 0).xyz);
    let nl = max(0.0, dot(hitN, normalize(uLight.keyDir.xyz))) * 0.65 + 0.22;
    return textureLoad(tRT0, px, 0).rgb * mix(nl, nl * 1.45 + 0.25, textureLoad(tRT3, px, 0).x);
}

@fragment
fn fs_main(in : VsOut) -> @location(0) vec4<f32> {
    let res = uLight.screenParams.xy;
    let px = vec2<i32>(clamp(in.uv * res, vec2<f32>(0.0), res - vec2<f32>(1.0)));
    let depth = textureLoad(tDepth, px, 0);

    // Background / skybox when depth == 1.0
    if (depth >= 0.99999) {
        if (uLight.bgParams.w > 0.5) {
            return vec4<f32>(0.0, 0.0, 0.0, 0.0);
        }
        let farP = reconstructWorldPos(in.uv, 0.999);
        let rayDir = normalize(farP - uLight.cameraPos.xyz);
        if (uLight.lightParams.w > 0.5) {
            let envCol = sampleHdriDir(rayDir, 1.5) * uLight.lightParams.y;
            return vec4<f32>(envCol, 1.0);
        }
        // Subtle dark studio gradient backdrop (matches Filament dark/light modes)
        let grad = clamp(rayDir.y * 0.5 + 0.5, 0.0, 1.0);
        let bg = uLight.bgParams.rgb * mix(0.65, 1.15, grad);
        return vec4<f32>(bg, 1.0);
    }

    let rt0 = textureLoad(tRT0, px, 0);
    let rt1 = textureLoad(tRT1, px, 0);
    let rt2 = textureLoad(tRT2, px, 0);
    let rt3 = textureLoad(tRT3, px, 0);
    let rt4 = textureLoad(tRT4, px, 0);

    // A body one sees into gives back less light than its surface would: some goes through and stays under it. The
    // clearer it is the more. The path tracer follows that light; here it is a share, set by comparing the two.
    var body = select(1.0, mix(0.72, 0.36, smoothstep(2.0, 40.0, rt0.a % 100.0 - 2.0)), rt0.a > 2.0);
    var through = vec3<f32>(0.0);
    if (uLight.past.z > 0.5 && rt0.a > 2.0 && rt0.a < 100.0 && i32(round(rt3.w)) == 3) {
        let inside = textureLoad(tRtGI, px, 0);
        through = inside.rgb;
        body = 0.64 * inside.a;
    } else if (rt0.a > 2.0 && i32(round(rt3.w)) == 3 && lamps.count > 0u) {
        // Until the tracer's shader is there to look into it, a lit body shows its chip's light at least, as through a ball of its width.
        let at = reconstructWorldPos(in.uv, depth);
        let to = normalize(at - uLight.cameraPos.xyz);
        for (var i = 0u; i < min(lamps.count, MOST_LAMPS); i++) {
            let l = lamps.lamp[i];
            if (distance(at, l.body.xyz) > l.reach.x * 1.05) { continue; }
            let far = 2.0 * l.body.w * max(0.25, dot(normalize(rt1.xyz), -to));
            for (var k = 0; k < 4; k++) { through += 0.35 * lampHaze(l, at, to, far, (f32(k) + 0.5) * 0.25); }
            break;
        }
    }
    let base = rt0.rgb * body;
    let bakedAO = min(rt0.a, 1.0); // above 1: a body light enters (gbuffer.wgsl)
    let N = normalize(rt1.xyz);
    let rough = max(0.06, rt1.a);
    let coatN = normalize(rt2.xyz);
    let clearCoat = rt2.a;
    let metal = rt3.x;
    let coatRough = max(0.06, rt3.y);
    let aniso = rt3.z;
    let role = i32(round(rt3.w));
    let tangentW = normalize(rt4.xyz);
    let glow = max(0.0, rt4.a - 2.0); // gbuffer.wgsl
    let reflectance = select(rt4.a, 0.5, rt4.a > 1.5);

    let worldPos = reconstructWorldPos(in.uv, depth);
    let V = normalize(uLight.cameraPos.xyz - worldPos);
    let nv = clamp(dot(N, V), 0.001, 1.0);
    let noise = ign(vec2<f32>(px), uLight.screenParams.z);

    let keyDir = normalize(uLight.keyDir.xyz);
    let shadowMap = sampleShadowMap(worldPos, N, noise);
    var contactSh = 1.0;
    if (shadowMap > 0.0 && role != 5) {
        contactSh = screenSpaceContactShadow(worldPos, keyDir, noise);
        if (uLight.past.y > 0.5 || uLight.screenParams.z <= 1.5) {
            contactSh = mix(1.0, contactSh, 0.55);
        }
    }
    let shadow = min(shadowMap, contactSh);
    let gtao = computeGTAO(in.uv, worldPos, N, noise);
    let totalAO = bakedAO * gtao;

    let isHdri = uLight.lightParams.w > 0.5;
    let isLightMode = uLight.lightParams.z > 0.5;
    let exposureScale = max(uLight.studio.z, 0.001);

    // =================== 1. CUTTING MAT / FLOOR SHADING (role == 5) ===================
    if (role == 5) {
        let matSheen = rt3.y;
        let floorSh = rt3.z;
        // Avoid quadruple-darkening the cutting mat around the board perimeter:
        // gbuffer.wgsl already attenuates base albedo slightly by floorSh, while the
        // shadow map + GTAO provide physical softbox contact shadowing.
        let matShadow = mix(0.24, 1.0, shadow);
        let matAO = mix(0.55, 1.0, gtao) * mix(0.70, 1.0, floorSh);
        let lighting = studioLighting(worldPos, N, V, rough, matShadow, matAO);
        var given = lighting.diffuse + select(vec3<f32>(0.075), lightRoom(1.0) * matAO, isLightMode);
        if (isHdri) { given = hdriDiffuse(N) * matAO; }
        let diffuse = base * given;
        var sheen = vec3<f32>(0.0);
        {
            let grazing = pow(1.0 - clamp(V.y, 0.0, 1.0), 5.0);
            let specF = 0.16 * reflectance * reflectance + grazing * matSheen * 0.45;
            if (isHdri) {
                sheen = sampleHdriDir(reflect(-V, N), clamp(rough * 5.0, 0.5, 6.0)) * uLight.lightParams.y;
            } else {
                let wide = smoothstep(0.28, 0.52, rough);
                sheen = mix(studioPanels(worldPos, V, N, rough), lighting.broadSpec, wide) + domeReflection(reflect(-V, N), rough);
            }
            sheen *= specF * mix(0.55, 1.0, floorSh) * mix(0.65, 1.0, gtao);
        }
        // Blend Stage 2 RT indirect bounce/reflections if active
        var color = (diffuse + sheen) * exposureScale;
        if (uLight.screenParams.w > 0.01) {
            let rtInd = textureLoad(tRtGI, px, 0).rgb;
            color = mix(color, color * 0.55 + rtInd * exposureScale, uLight.screenParams.w);
        }
        if (lamps.count > 0u) { color += base * lampsAt(worldPos, N, V, rough, noise).diffuse * exposureScale; }
        return vec4<f32>(color, 1.0);
    }

    // =================== 2. BOARD & COMPONENT STUDIO / HDRI SHADING ===================
    var roughT = rough;
    var roughB = rough;
    if (abs(aniso) > 0.01) {
        let aspect = sqrt(1.0 - 0.9 * clamp(aniso, -0.9, 0.9));
        roughT = rough / sqrt(aspect);
        roughB = rough * sqrt(aspect);
    }

    let f0 = mix(vec3<f32>(0.16 * reflectance * reflectance), base, metal);
    let within = underCoat(nv, clearCoat * metal);
    let fresnel = pow(1.0 - within, 5.0);
    let F = max(vec3<f32>(0.0), mix(f0, max(f0, vec3<f32>(1.0 - rough * 0.74)), fresnel) - metalDip(f0, within, metal));

    var spec = vec3<f32>(0.0);
    var diffuseIrrad = vec3<f32>(0.0);
    let isComponent = role >= 2;

    if (isHdri) {
        let reflDir = reflect(-V, N);
        let mipLod = clamp(rough * 6.0, 0.0, 7.0);
        let envSpec = sampleHdriDir(reflDir, mipLod) * uLight.lightParams.y;
        spec = envSpec * F * (1.0 - 0.30 * rough * rough);
        diffuseIrrad = hdriDiffuse(N) * totalAO;
    } else {
        let light = studioPanelsAniso(worldPos, V, N, tangentW, roughT, roughB);
        let energy = ggxEnergy(rough * rough, nv);
        let comp = mix(vec3<f32>(energy), vec3<f32>(1.0), f0);
        let lighting = studioLighting(worldPos, N, V, rough, shadow, totalAO);
        let wide = smoothstep(0.25, 0.48, rough) * (1.0 - abs(aniso));
        let reflDir = reflect(-V, N);
        var envSpec = mix(light, lighting.broadSpec, wide) * select(mix(LAMP_GLARE, 1.0, metal), 1.0, isComponent);
        let dome = domeReflection(reflDir, rough);
        // Glossy metallic component SSR (e.g. vertical USB-C shells, inductor end-caps reflecting the
        // PCB soldermask, pins, and neighboring components instead of empty dark space!) A dull metal
        // mirrors a cone: each sample looks along another ray of it, and the pictures before make it even.
        var around = select(dome, vec3<f32>(0.0), isLightMode);
        var seen = 0.0;
        if (isComponent && metal > 0.35 && rough < 0.45 && uLight.screenParams.w < 0.5) {
            let ray = glossy(reflDir, N, rough, noise);
            var ssrM = traceSSR(worldPos + N * 0.00015, ray, noise);
            if (ssrM.a < 0.01) {
                let bar = barred(worldPos + N * 0.0003, ray, noise, false);
                if (bar.w > 0.5) { ssrM = vec4<f32>(barredLight(bar.xyz, ray), 1.0); }
            }
            seen = ssrM.a * (1.0 - smoothstep(0.32, 0.45, rough)) * mix(0.6, 1.0, uLight.past.x);
            around = mix(around, ssrM.rgb, seen);
            // A body above hides the lamps from the mirror. The board below does not: they are on the other side.
            envSpec *= 1.0 - seen * smoothstep(-0.05, 0.15, reflDir.y);
        }
        envSpec += around;
        spec = envSpec * F * comp;
        if (isLightMode) { spec += (1.0 - seen) * dome * mirrored(f0, rough, nv) * hidden(totalAO, rough, nv); }
        diffuseIrrad = lighting.diffuse;
        if (isLightMode) { diffuseIrrad += lightRoom(0.5 + 0.5 * N.y) * totalAO; }
    }

    // Clearcoat lobe + screen-space glossy reflections on PCB soldermask & smooth surfaces
    var coatEnergy = 0.0;
    if (clearCoat > 0.01) {
        let cnv = clamp(dot(coatN, V), 0.0, 1.0);
        let coat = clearCoat * (0.04 + 0.96 * pow(1.0 - cnv, 5.0));
        var coatLight : vec3<f32>;
        if (isHdri) {
            coatLight = sampleHdriDir(reflect(-V, coatN), clamp(coatRough * 5.0, 0.0, 6.0)) * uLight.lightParams.y;
        } else {
            coatLight = studioPanels(worldPos, V, coatN, coatRough) * select(LAMP_GLARE, 1.0, isComponent) + domeReflection(reflect(-V, coatN), coatRough);
        }
        // Screen-space glossy reflections (board clearcoat reflecting components & leads)
        if (!isComponent && uLight.screenParams.w < 0.5) {
            let ray = glossy(reflect(-V, coatN), coatN, coatRough, noise);
            let ssr = traceSSR(worldPos + coatN * 0.00012, ray, noise);
            if (ssr.a < 0.01 && ray.y > 0.0 && barred(worldPos, ray, noise, true).w > 0.5) {
                coatLight = coatLight * 0.06 + vec3<f32>(0.06) * uLight.lightParams.y; // the shaded sides of the parts
                spec *= 0.3;
            }
            let ssrFade = ssr.a * (1.0 - smoothstep(0.18, 0.38, coatRough));
            coatLight = mix(coatLight, ssr.rgb, ssrFade * 0.85);
            spec = mix(spec, F * ssr.rgb, ssrFade * 0.45);
        }
        spec = mix(spec, coatLight, coat);
        coatEnergy = coat;
    }

    // Diffuse transmission under coat and approximate plastic wrap
    let diffuseScale = 1.0 - coatEnergy;
    let diffCol = base * (1.0 - metal) * diffuseScale * 0.95 * mix(0.45, 1.0, totalAO);
    var fill = vec3<f32>(1.04, 1.02, 1.00) * (0.055 + 0.020 * max(N.y, 0.0));
    if (isComponent) {
        let side = 1.0 - abs(N.y);
        let baseLuma = dot(base, vec3<f32>(0.2126, 0.7152, 0.0722));
        let darkWall = side * (1.0 - metal) * (1.0 - smoothstep(0.018, 0.075, baseLuma));
        spec *= 1.0 - darkWall * 0.18;
        fill *= 1.0 - darkWall * 0.32;
        let pale = (1.0 - metal) * smoothstep(0.24, 0.50, baseLuma);
        let wrap = clamp(dot(N, keyDir) * 0.5 + 0.5, 0.0, 1.0);
        let thinRim = pow(1.0 - nv, 2.2) * side;
        fill += pale * (vec3<f32>(0.11, 0.095, 0.075) * wrap * mix(0.35, 1.0, totalAO)
                      + vec3<f32>(0.08, 0.068, 0.052) * thinRim * totalAO);

    } else {
        fill *= 0.85 * diffuseScale;
    }

    var totalRadiance = diffCol * (diffuseIrrad + fill) + spec * mix(0.60, 1.0, totalAO);

    // Routed FR4 walls & plated drill barrels warm multi-bounce scatter below top PCB plane
    let h = worldPos.y - uLight.cameraPos.w;
    let below = smoothstep(0.00004, 0.00038, -h);
    if (role == 2 && below > 0.001) {
        // Down a plated hole there is less light the deeper it is. The bare laminate is the board's outer edge, in the open.
        let access = mix(1.0, 1.0 / (1.0 + max(0.0, -h) / 0.001), metal);
        let fr4Bounce = base * vec3<f32>(0.065, 0.048, 0.028) * (1.0 - metal);
        let barrelBounce = base * vec3<f32>(0.065, 0.054, 0.036) * metal;
        totalRadiance = mix(totalRadiance, (totalRadiance * mix(1.0, 0.65, metal) + fr4Bounce + barrelBounce) * access, below);
    }

    // Stage 2 RT GI + RT Glossy Reflection blend (no-op when rtBlend == 0)
    if (uLight.screenParams.w > 0.01) {
        let rtInd = textureLoad(tRtGI, px, 0).rgb;
        totalRadiance = mix(totalRadiance, totalRadiance * 0.62 + rtInd, uLight.screenParams.w);
    }

    if (lamps.count > 0u) {
        let own = lampsAt(worldPos, N, V, rough, noise);
        totalRadiance += diffCol * own.diffuse + F * own.broadSpec;
    }
    totalRadiance += through;
    // (field.wgsl's lampColour and LAMP_LIGHT)
    totalRadiance += base * base / max(max(base.r, max(base.g, base.b)), 0.001) * (glow * 5.0);
    return vec4<f32>(max(totalRadiance * exposureScale, vec3<f32>(0.0)), 1.0);
}
