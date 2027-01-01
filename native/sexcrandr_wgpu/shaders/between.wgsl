// A picture of a traced film between two that were traced (Between.h): its surfaces are drawn, and their light is looked up where each place stood in
// those two. Drawn a few times over, each a part of a pixel off the last, and added up, or its outlines would be steps.

struct Key {
    now  : mat4x4<f32>,     // the world to its screen, without its samples' offsets
    back : mat4x4<f32>,     // the screen of its last sample, whose depth is kept, to the world
    off  : vec2<f32>,       // how far off that one looked, pixels
    much : f32,             // how near in time it is: the two make 1
    unused : f32,
};
struct Uniforms {
    back   : mat4x4<f32>,   // the screen of this sample to the world
    steady : mat4x4<f32>,   // the same without its offset
    now    : mat4x4<f32>,   // the world to the screen, without
    size   : vec2<f32>,
    pixel  : f32,           // across one at a distance of 1
    share  : f32,           // of this sample in the picture
    keys   : array<Key, 2>,
};
@group(0) @binding(0) var<uniform> u : Uniforms;
@group(0) @binding(1) var smooth_ : sampler;
@group(0) @binding(2) var tDepth : texture_depth_2d;
@group(0) @binding(3) var tColour : texture_2d<f32>;
@group(0) @binding(4) var tLightA : texture_2d<f32>;
@group(0) @binding(5) var tDepthA : texture_depth_2d;
@group(0) @binding(6) var tLightB : texture_2d<f32>;
@group(0) @binding(7) var tDepthB : texture_depth_2d;

@vertex
fn vs_main(@builtin(vertex_index) i : u32) -> @builtin(position) vec4<f32> {
    return vec4<f32>(f32((i << 1u) & 2u) * 2.0 - 1.0, 1.0 - f32(i & 2u) * 2.0, 0.0, 1.0);
}

fn across(m : mat4x4<f32>, v : vec3<f32>) -> vec3<f32> { let p = m * vec4<f32>(v, 1.0); return p.xyz / p.w; }
fn place(m : mat4x4<f32>, at : vec2<f32>, depth : f32) -> vec3<f32> {
    let uv = at / u.size;
    return across(m, vec3<f32>(uv.x * 2.0 - 1.0, 1.0 - 2.0 * uv.y, min(depth, 0.99999)));
}
fn hi() -> vec2<i32> { return vec2<i32>(u.size) - 1; }
fn here(q : vec2<i32>) -> vec3<f32> { let p = clamp(q, vec2<i32>(0), hi()); return place(u.back, vec2<f32>(p) + 0.5, textureLoad(tDepth, p, 0)); }

// Catmull-Rom in five looks, as in past.wgsl.
fn lightAt(tex : texture_2d<f32>, at : vec2<f32>) -> vec3<f32> {
    let mid = floor(at - 0.5) + 0.5;
    let f = at - mid;
    let w0 = f * (-0.5 + f * (1.0 - 0.5 * f));
    let w1 = 1.0 + f * f * (-2.5 + 1.5 * f);
    let w2 = f * (0.5 + f * (2.0 - 1.5 * f));
    let w3 = f * f * (-0.5 + 0.5 * f);
    let w12 = w1 + w2;
    let p0 = (mid - 1.0) / u.size;
    let p3 = (mid + 2.0) / u.size;
    let p12 = (mid + w2 / w12) / u.size;
    var sum = textureSampleLevel(tex, smooth_, p12, 0.0).rgb * (w12.x * w12.y);
    sum += textureSampleLevel(tex, smooth_, vec2<f32>(p12.x, p0.y), 0.0).rgb * (w12.x * w0.y);
    sum += textureSampleLevel(tex, smooth_, vec2<f32>(p0.x, p12.y), 0.0).rgb * (w0.x * w12.y);
    sum += textureSampleLevel(tex, smooth_, vec2<f32>(p3.x, p12.y), 0.0).rgb * (w3.x * w12.y);
    sum += textureSampleLevel(tex, smooth_, vec2<f32>(p12.x, p3.y), 0.0).rgb * (w12.x * w3.y);
    return max(sum / (w12.x * w12.y + w12.x * (w0.y + w3.y) + w12.y * (w0.x + w3.x)), vec3<f32>(0.0));
}

struct Plane { at : vec3<f32>, up : vec3<f32>, pixel : f32, far : bool };

// The flat piece that a pixel shows, by the depths round about it: of each two that face each other the one that is less far off.
fn planeOf(px : vec2<i32>) -> Plane {
    var p : Plane;
    p.far = textureLoad(tDepth, px, 0) >= 0.99999;
    p.at = here(px);
    p.pixel = u.pixel * abs((u.now * vec4<f32>(p.at, 1.0)).w);
    let l = p.at - here(px - vec2<i32>(1, 0));
    let r = here(px + vec2<i32>(1, 0)) - p.at;
    let t = p.at - here(px - vec2<i32>(0, 1));
    let b = here(px + vec2<i32>(0, 1)) - p.at;
    let x = select(l, r, dot(r, r) < dot(l, l));
    let y = select(t, b, dot(b, b) < dot(t, t));
    let n = cross(x, y);
    p.up = n / max(length(n), 1e-20);
    return p;
}

struct Seen { light : vec3<f32>, much : f32, whole : bool };

// What a key shows of a place. Whole: nothing else is near it there, whose light would have run into it.
fn seenIn(k : i32, light : texture_2d<f32>, depth : texture_depth_2d, p : Plane) -> Seen {
    var s : Seen;
    let clip = u.keys[k].now * vec4<f32>(p.at, 1.0);
    if (clip.w <= 0.0) { return s; }
    let at = (vec2<f32>(0.5, 0.5) + vec2<f32>(0.5, -0.5) * clip.xy / clip.w) * u.size;
    if (any(at < vec2<f32>(0.0)) || any(at > u.size)) { return s; }
    // Its light is kept at the pixels' middles, and what they show by the depth that is nearest to there.
    let mid = vec2<i32>(floor(at));
    var all_ = true;
    for (var y = -1; y <= 1; y++) {
        for (var x = -1; x <= 1; x++) {
            let l = mid + vec2<i32>(x, y);
            let middle = vec2<f32>(l) + 0.5;
            let q = vec2<i32>(floor(middle + u.keys[k].off));
            if (any(min(l, q) < vec2<i32>(0)) || any(max(l, q) > hi())) { continue; }
            let d = textureLoad(depth, q, 0);
            var same = (d >= 0.99999) == p.far;
            if (same && !p.far) {
                let v = place(u.keys[k].back, vec2<f32>(q) + 0.5, d) - p.at;
                same = abs(dot(v, p.up)) < 1.5 * p.pixel && dot(v, v) < 400.0 * p.pixel * p.pixel;
            }
            if (!same) { all_ = false; continue; }
            // One at a time, where not all will do.
            let w = exp(-2.0 * dot(middle - at, middle - at));
            s.light += textureLoad(light, l, 0).rgb * w;
            s.much += w;
        }
    }
    if (s.much <= 0.0) { return s; }
    s.light /= s.much;
    s.whole = all_;
    if (all_) { s.light = lightAt(light, at); }
    s.much = select(0.02 * min(s.much, 1.0), 1.0, all_) * u.keys[k].much;
    return s;
}

fn both(p : Plane) -> vec4<f32> {
    let a = seenIn(0, tLightA, tDepthA, p);
    let b = seenIn(1, tLightB, tDepthB, p);
    return vec4<f32>(a.light * a.much + b.light * b.much, a.much + b.much);
}

@fragment
fn fs_main(@builtin(position) at : vec4<f32>) -> @location(0) vec4<f32> {
    let px = vec2<i32>(at.xy);
    var p = planeOf(px);
    // Away from its edges a surface is looked up at the pixel's own middle: what is printed on it stays as sharp as it was.
    var alone = !p.far;
    for (var i = 0; i < 9 && alone; i++) {
        let v = here(px + vec2<i32>(i % 3, i / 3) - 1) - p.at;
        alone = abs(dot(v, p.up)) < 1.5 * p.pixel && dot(v, v) < 400.0 * p.pixel * p.pixel;
    }
    if (alone) {
        let eye_ = place(u.steady, at.xy, 0.0);
        let to = place(u.steady, at.xy, 0.9) - eye_;
        let on = dot(to, p.up);
        let moved = eye_ + to * (dot(p.at - eye_, p.up) / on) - p.at;
        if (abs(on) > 0.02 * length(to) && dot(moved, moved) < 400.0 * p.pixel * p.pixel) { p.at += moved; }
    }
    var light = both(p);
    if (light.w < 1e-4) {
        // It was hidden in both: what is beside it on the same surface is lit much as it is.
        let own = textureLoad(tColour, px, 0).rgb;
        for (var ring = 2; ring <= 32 && light.w < 1e-4; ring *= 2) {
            for (var i = 0; i < 8; i++) {
                let a = 0.7853982 * f32(i);
                let q = clamp(px + vec2<i32>(round(vec2<f32>(cos(a), sin(a)) * f32(ring))), vec2<i32>(0), hi());
                if (abs(dot(here(q) - p.at, p.up)) > 2.0 * p.pixel) { continue; }
                let there = both(planeOf(q));
                let was = textureLoad(tColour, q, 0).rgb;
                light += vec4<f32>(there.rgb * clamp((own + 0.02) / (was + 0.02), vec3<f32>(0.25), vec3<f32>(4.0)), there.w);
            }
        }
    }
    if (light.w < 1e-4) { // nor that: what stood there
        let clip = u.keys[0].now * vec4<f32>(p.at, 1.0);
        light = vec4<f32>(textureSampleLevel(tLightA, smooth_, vec2<f32>(0.5, 0.5) + vec2<f32>(0.5, -0.5) * clip.xy / clip.w, 0.0).rgb, 1.0);
    }
    return vec4<f32>(light.rgb / light.w, 1.0) * u.share;
}
