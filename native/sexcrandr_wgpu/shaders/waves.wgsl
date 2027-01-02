// The ways of the light of pathtrace.wgsl's seenFrom, a step of them all at a time (Waves.cpp). In one shader each group of 32 points takes as long as
// the longest way in it, and holds all the while what any of them may need: more than a card has room for beside it, so few groups run
// at once. Here each step is small, and is only for the ways that are still on (Laine, Karras and Aila, Megakernels Considered
// Harmful, HPG 2013). Goes behind pathtrace.wgsl; the random numbers are the same, and so is the picture.

// A band of the picture goes through at a time. A pixel of it has one way out at a time, which goes by the pixel's place in the band, its slot.
struct Step {
    row  : u32, // where the band begins
    look : u32, // which look of the pixels that show a clear body
    list : u32, // which of `told` says how many there are to do
    ways : u32, // and which is told of those to follow through clear bodies
    hits : u32, // and of those that came to a surface
};
// How many groups of 64 do a list, as an indirect dispatch has it, and how many are in it.
struct Told { groups : atomic<u32>, one : u32, and_one : u32, count : atomic<u32> };

struct Hit {
    pos     : vec3<f32>, slot : u32,
    dir     : vec3<f32>, seed : u32,
    through : vec3<f32>, tri  : u32,
    u       : f32, v : f32, what : u32, spare : u32,
};
struct Way {
    orig    : vec3<f32>, pdf  : f32,
    dir     : vec3<f32>, slot : u32,
    through : vec3<f32>, seed : u32,
    N       : u32, lamp : u32, more : u32, enters : f32, // the surface it left; `more`: the rest of `lamp`, then `what`
};
// of Hit and Way, in `what`: the bounce in the lowest bits
const ON_FLOOR : u32 = 16u;
const FROM_SKIN : u32 = 32u;
const OF_LOOKS : u32 = 64u;  // the pixel has more looks than one
const NO_FLOOR : u32 = 128u;
const CUT_AT : u32 = 8u;     // from this bit: 1 to 3 for the axis of the cut, and 4 when it faces the other way

@group(3) @binding(0) var<uniform> now : Step;
@group(3) @binding(1) var<storage, read> hitsNow : array<Hit>;
@group(3) @binding(2) var<storage, read_write> hitsNext : array<Hit>;
@group(3) @binding(3) var<storage, read_write> ways : array<Way>;
@group(3) @binding(4) var<storage, read_write> light : array<vec4<f32>>; // of a slot; w: the random numbers' seed, or, where there is nothing, x under 0
@group(3) @binding(5) var<storage, read_write> told : array<Told>;
@group(3) @binding(6) var<storage, read_write> clears : array<u32>; // the slots that show a clear body

fn listed(list : u32) -> u32 {
    let i = atomicAdd(&told[list].count, 1u);
    if (i % 64u == 0u) { atomicAdd(&told[list].groups, 1u); }
    return i;
}
fn pixelOf(slot : u32) -> u32 { return slot + now.row * u32(uPt.screenInfo.x); }
fn placeOf(slot : u32) -> vec2<i32> {
    let W = u32(uPt.screenInfo.x);
    return vec2<i32>(vec2<u32>(slot % W, now.row + slot / W));
}
fn sampleOf(what : u32) -> u32 {
    let sample = u32(uPt.screenInfo.z) - 1u;
    return select(sample, sample * u32(uPt.studio.z) + now.look, (what & OF_LOOKS) != 0u);
}
fn add(slot : u32, what : u32, some : vec3<f32>) {
    let share = select(1.0, 1.0 / uPt.studio.z, (what & OF_LOOKS) != 0u);
    light[slot] += vec4<f32>(sound(some) * share, 0.0);
}

fn packed(N : vec3<f32>) -> u32 {
    let p = N.xy / (abs(N.x) + abs(N.y) + abs(N.z));
    return pack2x16snorm(select((1.0 - abs(p.yx)) * select(vec2<f32>(-1.0), vec2<f32>(1.0), p >= vec2<f32>(0.0)), p, N.z >= 0.0));
}
fn unpacked(bits : u32) -> vec3<f32> {
    let p = unpack2x16snorm(bits);
    let N = vec3<f32>(p, 1.0 - abs(p.x) - abs(p.y));
    let t = max(-N.z, 0.0);
    return normalize(vec3<f32>(N.xy - select(vec2<f32>(-t), vec2<f32>(t), N.xy >= vec2<f32>(0.0)), N.z));
}

// It came to a surface: that is for the next wave, if it goes on.
fn lands(hit : HitInfo, skin : bool, pos : vec3<f32>, dir : vec3<f32>, through : vec3<f32>, slot : u32, what : u32) {
    let bounce = i32(what & 15u);
    if (bounce + 1 >= i32(round(uPt.studio.w))) { return; }
    let many = standsFor(through, bounce, pixelOf(slot), sampleOf(what));
    if (many == 0.0) { return; }
    var next = (what & OF_LOOKS) + u32(bounce + 1);
    if (skin) { next |= FROM_SKIN; }
    else if (hit.isFloor) { next |= ON_FLOOR; }
    else if (dot(hit.cut, hit.cut) > 0.5) {
        let axis = select(select(3u, 2u, abs(hit.cut.y) > 0.5), 1u, abs(hit.cut.x) > 0.5);
        next |= (axis + select(0u, 4u, hit.cut.x + hit.cut.y + hit.cut.z < 0.0)) << CUT_AT;
    }
    hitsNext[listed(now.hits)] = Hit(pos, slot, dir, walkSeed, through * many, hit.triIdx, hit.u, hit.v, next, 0u);
}

// On from a surface. Most ways meet nothing clear, and are followed here; the others are for `inside`.
fn sends(s : Surface, V : vec3<f32>, medium : f32, before : vec3<f32>, slot : u32, what : u32) {
    let o = onward(s, V, medium, i32(what & 15u), pixelOf(slot), sampleOf(what));
    if (!o.goes) { return; }
    let through = before * o.weight;
    let floor = s.role != 5;
    if (o.enters == 0.0) {
        let hit = traceScene(o.orig, o.dir, 0.00001, 100.0, floor, false);
        if (!hit.hit) { add(slot, what, openLight(o.orig, o.dir, o.pdf, o.lamp, through, i32(what & 15u))); return; }
        if (hit.isFloor || dot(hit.cut, hit.cut) > 0.5 || fieldOn() || bvhMats[readTriangle(hit.triIdx).matIdx].medium < 2.0) {
            lands(hit, false, o.orig + o.dir * hit.t, o.dir, through, slot, what);
            return;
        }
    }
    let more = pack2x16unorm(vec2<f32>(o.lamp.b, 0.0)) | ((what | select(NO_FLOOR, 0u, floor)) << 16u);
    ways[listed(now.ways)] = Way(o.orig, o.pdf, o.dir, slot, through, walkSeed, packed(s.N), pack2x16unorm(o.lamp.rg), more, o.enters);
}

// What a pixel shows, and the light that falls straight on it.
@compute @workgroup_size(8, 8, 1)
fn first(@builtin(global_invocation_id) gid : vec3<u32>) {
    let W = u32(uPt.screenInfo.x);
    let px = vec2<i32>(vec2<u32>(gid.x, gid.y + now.row));
    if (gid.x >= W || px.y >= i32(uPt.screenInfo.y)) { return; }
    let slot = gid.x + gid.y * W;
    let depth = textureLoad(tDepth, px, 0);
    if (depth >= 0.99999) {
        backdrop(px);
        light[slot] = vec4<f32>(-1.0);
        return;
    }
    let shown = shownAt(px, depth);
    guide(px, shown.surf);
    let s = skinOf(shown);
    let looks = looksAt(s.medium);
    let sample = (u32(uPt.screenInfo.z) - 1u) * looks;
    let pixel = pixelOf(slot);
    walkSeed = walkSeedOf(pixel, sample);
    let straight = sound(firstLight(s.surf, s.V, pixel, sample, f32(looks))) / f32(looks);
    light[slot] = vec4<f32>(straight, bitcast<f32>(walkSeed));
    if (looks > 1u) { clears[listed(0u)] = slot; }
}

// Where its light comes from besides.
@compute @workgroup_size(8, 8, 1)
fn begin(@builtin(global_invocation_id) gid : vec3<u32>) {
    let W = u32(uPt.screenInfo.x);
    let px = vec2<i32>(vec2<u32>(gid.x, gid.y + now.row));
    if (gid.x >= W || px.y >= i32(uPt.screenInfo.y)) { return; }
    let slot = gid.x + gid.y * W;
    if (light[slot].x < 0.0) { return; }
    walkSeed = bitcast<u32>(light[slot].w);
    let s = skinOf(shownAt(px, textureLoad(tDepth, px, 0)));
    sends(s.surf, s.V, s.medium, vec3<f32>(1.0), slot, select(0u, OF_LOOKS, looksAt(s.medium) > 1u));
}

// The other looks at the clear bodies.
@compute @workgroup_size(64, 1, 1)
fn again(@builtin(global_invocation_id) gid : vec3<u32>) {
    if (gid.x >= atomicLoad(&told[now.list].count)) { return; }
    let slot = clears[gid.x];
    let px = placeOf(slot);
    walkSeed = walkSeedOf(pixelOf(slot), sampleOf(OF_LOOKS));
    for (var i = 0; i < 3; i++) { _ = walkRandom(); } // firstLight's
    let s = skinOf(shownAt(px, textureLoad(tDepth, px, 0)));
    sends(s.surf, s.V, s.medium, vec3<f32>(1.0), slot, OF_LOOKS);
}

// The light on what the ways came to, and on from there.
@compute @workgroup_size(64, 1, 1)
fn onSurfaces(@builtin(global_invocation_id) gid : vec3<u32>) {
    if (gid.x >= atomicLoad(&told[now.list].count)) { return; }
    let h = hitsNow[gid.x];
    walkSeed = h.seed;
    var at : Passage;
    at.ends = select(SURFACE, SKIN, (h.what & FROM_SKIN) != 0u);
    at.orig = h.pos;
    at.dir = h.dir;
    at.hit.triIdx = h.tri;
    at.hit.u = h.u;
    at.hit.v = h.v;
    at.hit.isFloor = (h.what & ON_FLOOR) != 0u;
    let axis = (h.what >> CUT_AT) & 3u;
    at.hit.cut = select(vec3<f32>(0.0), vec3<f32>(1.0), vec3<u32>(axis) == vec3<u32>(1u, 2u, 3u)) * select(1.0, -1.0, ((h.what >> CUT_AT) & 4u) != 0u);
    let s = arrived(at);
    let V = select(-h.dir, s.N, dot(s.N, h.dir) > 0.0); // scattered light comes from within
    let what = h.what & (15u | OF_LOOKS);
    add(h.slot, what, laterLight(s, V, i32(what & 15u), h.through, pixelOf(h.slot), sampleOf(what)));
    sends(s, V, 0.0, h.through, h.slot, what);
}

// Through the clear bodies. Some ways take many more steps than others, so who is done with one takes the next of the list.
@compute @workgroup_size(64, 1, 1)
fn inside() {
    let all = atomicLoad(&told[now.list].count);
    var t : Travel;
    var w : Way;
    var on = false;
    loop {
        if (!on) {
            let i = atomicAdd(&told[now.list + 1u].count, 1u);
            if (i >= all) { break; }
            w = ways[i];
            walkSeed = w.seed;
            var body = vec3<f32>(0.0);
            if (w.enters > 0.0) { body = textureLoad(tRT0, placeOf(w.slot), 0).rgb; }
            t = setOut(w.orig, w.dir, w.enters, body, ((w.more >> 16u) & NO_FLOOR) == 0u);
            on = true;
        }
        stepOn(&t);
        if (t.way.ends != GOES_ON) {
            on = false;
            let what = (w.more >> 16u) & (15u | OF_LOOKS);
            let bounce = i32(what & 15u);
            let N = unpacked(w.N);
            var got = glowMet(t.way, w.orig - N * 0.00002, N, w.pdf, w.through, bounce);
            let through = w.through * t.way.weight;
            if (t.way.ends == OPEN) {
                let lamp = vec3<f32>(unpack2x16unorm(w.lamp), unpack2x16unorm(w.more).x);
                got += openLight(t.way.orig, t.way.dir, select(w.pdf, 1e12, t.way.turned), lamp, through, bounce);
            } else {
                lands(t.way.hit, t.way.ends == SKIN, t.way.orig + select(t.way.dir * t.way.hit.t, vec3<f32>(0.0), t.way.ends == SKIN), t.way.dir, through, w.slot, what);
            }
            add(w.slot, what, got);
        }
    }
}

// The picture.
@compute @workgroup_size(8, 8, 1)
fn last(@builtin(global_invocation_id) gid : vec3<u32>) {
    let W = u32(uPt.screenInfo.x);
    let px = vec2<i32>(vec2<u32>(gid.x, gid.y + now.row));
    if (gid.x >= W || px.y >= i32(uPt.screenInfo.y)) { return; }
    let sum = light[gid.x + gid.y * W];
    if (sum.x >= 0.0) { textureStore(outHdr, px, vec4<f32>(sum.rgb, 1.0)); }
}
