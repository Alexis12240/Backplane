// How fast this card does what a traced picture is made of, each by itself and on the scene at hand (Limits.cpp). Goes behind pathtrace.wgsl.

const LOOKS : u32 = 4u;

struct Start { ok : bool, pos : vec3<f32>, N : vec3<f32>, pixel : u32 };
fn startAt(gid : vec3<u32>) -> Start {
    var s : Start;
    if (f32(gid.x) >= uPt.screenInfo.x || f32(gid.y) >= uPt.screenInfo.y) { return s; }
    let depth = textureLoad(tDepth, vec2<i32>(gid.xy), 0);
    s.ok = depth < 0.99999;
    s.pos = reconstructWorldPos((vec2<f32>(gid.xy) + 0.5) / uPt.screenInfo.xy, min(depth, 0.99999));
    s.N = normalize(textureLoad(tRT1, vec2<i32>(gid.xy), 0).xyz);
    s.pixel = gid.x + gid.y * u32(uPt.screenInfo.x);
    return s;
}
fn anyWay(s : Start, i : u32) -> vec3<f32> {
    let u = sequence2D(s.pixel, 7u, i);
    return normalize(buildONB(s.N) * sampleCosineHemisphere(u.x, u.y));
}

// Rays from the eye: neighbours go the same way.
@compute @workgroup_size(8, 8, 1)
fn straight(@builtin(global_invocation_id) gid : vec3<u32>) {
    let s = startAt(gid);
    if (!s.ok) { return; }
    var sum = 0.0;
    for (var i = 0u; i < LOOKS; i++) { sum += traceScene(uPt.cameraPos.xyz, normalize(s.pos - uPt.cameraPos.xyz), 1e-5, 1e3 + f32(i), false, false).t; }
    textureStore(outHdr, vec2<i32>(gid.xy), vec4<f32>(sum));
}

// Rays from what is seen, each its own way, as light does.
@compute @workgroup_size(8, 8, 1)
fn scattered(@builtin(global_invocation_id) gid : vec3<u32>) {
    let s = startAt(gid);
    if (!s.ok) { return; }
    var sum = 0.0;
    for (var i = 0u; i < LOOKS; i++) { sum += traceScene(s.pos + s.N * 2e-5, anyWay(s, i), 1e-5, 1e3, false, false).t; }
    textureStore(outHdr, vec2<i32>(gid.xy), vec4<f32>(sum));
}

// The same, only for whether there is something: a shadow.
@compute @workgroup_size(8, 8, 1)
fn shadows(@builtin(global_invocation_id) gid : vec3<u32>) {
    let s = startAt(gid);
    if (!s.ok) { return; }
    var sum = 0.0;
    for (var i = 0u; i < LOOKS; i++) { sum += select(0.0, 1.0, traceScene(s.pos + s.N * 2e-5, anyWay(s, i), 1e-5, 1e3, false, true).hit); }
    textureStore(outHdr, vec2<i32>(gid.xy), vec4<f32>(sum));
}

// The same, with what the surfaces they meet are made of.
@compute @workgroup_size(8, 8, 1)
fn surfaces(@builtin(global_invocation_id) gid : vec3<u32>) {
    let s = startAt(gid);
    if (!s.ok) { return; }
    var sum = vec3<f32>(0.0);
    for (var i = 0u; i < LOOKS; i++) {
        let start = s.pos + s.N * 2e-5;
        let way = anyWay(s, i);
        let hit = traceScene(start, way, 1e-5, 1e3, false, false);
        if (hit.hit) { let there = buildHitSurface(hit, start, way); sum += there.albedo + there.N * there.rough; }
    }
    textureStore(outHdr, vec2<i32>(gid.xy), vec4<f32>(sum, 1.0));
}

// How many rays a point of the picture itself takes.
@compute @workgroup_size(8, 8, 1)
fn counted(@builtin(global_invocation_id) gid : vec3<u32>) {
    if (f32(gid.x) >= uPt.screenInfo.x || f32(gid.y) >= uPt.screenInfo.y) { return; }
    tracePoint(gid);
    textureStore(outHdr, vec2<i32>(gid.xy), vec4<f32>(f32(sought)));
}

// 4096 multiplications with an addition for each point.
@compute @workgroup_size(8, 8, 1)
fn sums(@builtin(global_invocation_id) gid : vec3<u32>) {
    if (f32(gid.x) >= uPt.screenInfo.x || f32(gid.y) >= uPt.screenInfo.y) { return; }
    var a = vec4<f32>(f32(gid.x), f32(gid.y), 1.0, 2.0) * 1e-4;
    let b = vec4<f32>(0.9999, 0.9998, 0.9997, 0.9996) * uPt.screenInfo.x / uPt.screenInfo.x;
    for (var i = 0u; i < 128u; i++) {
        a = fma(a, b, b); a = fma(a, b, a); a = fma(a, b, b); a = fma(a, b, a);
        a = fma(a, b, b); a = fma(a, b, a); a = fma(a, b, b); a = fma(a, b, a);
        a *= 0.01;
    }
    textureStore(outHdr, vec2<i32>(gid.xy), a);
}
