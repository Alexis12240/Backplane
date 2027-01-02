// A picture of a moving view goes on from the ones before it: each point is looked up where it stood then, so a few samples a
// picture look like many, and their grain does not crawl. What was hidden then, or has another light now, starts anew.
// (Karis: High Quality Temporal Supersampling, SIGGRAPH 2014. Salvi: An Excursion in Temporal Supersampling, GDC 2016.)

struct Uniforms {
    fromNow : mat4x4<f32>,  // the screen of the last sample to the world, with that sample's offset
    now     : mat4x4<f32>,  // the world to the screen, without
    past    : mat4x4<f32>,  // the same of the picture before
    size    : vec2<f32>,    // of the joined picture
    samples : f32,          // in this picture
    known   : f32,          // whether there is a picture before
    onBoard : mat4x4<f32>,  // the world to the board, m
    taken   : vec4<f32>,    // xy: how far off the samples of this picture looked on average, as a part of it; z: the most pictures a traced film goes on from; w: 1 where it has hardly a grain
    begun   : array<array<vec4<f32>, 2>, 4>, // displays that show another picture: corner and one side, mm; the other side, and whether there is one
};

@group(0) @binding(0) var<uniform> u : Uniforms;
@group(0) @binding(1) var smooth_ : sampler;
@group(0) @binding(2) var tNow : texture_2d<f32>;
@group(0) @binding(3) var tDepth : texture_depth_2d;
@group(0) @binding(4) var tPast : texture_2d<f32>;
@group(0) @binding(5) var tPastFar : texture_2d<f32>; // how far away each point was, and from how many samples it is

@vertex
fn vs_main(@builtin(vertex_index) i : u32) -> @builtin(position) vec4<f32> {
    return vec4<f32>(f32((i << 1u) & 2u) * 2.0 - 1.0, 1.0 - f32(i & 2u) * 2.0, 0.0, 1.0);
}

struct Out {
    @location(0) light : vec4<f32>,
    @location(1) far : vec2<f32>,
};

// A glint is weighed as the eye sees it, or one sample of it would outshine all the others.
fn dim(c : vec3<f32>) -> vec3<f32> { return c / (1.0 + max(c.r, max(c.g, c.b))); }
fn undim(c : vec3<f32>) -> vec3<f32> { return c / max(1.0 - max(c.r, max(c.g, c.b)), 1e-3); }

// Lightness and two colour differences (YCoCg): a grain's colours lie along the first.
fn split(c : vec3<f32>) -> vec3<f32> {
    return vec3<f32>(0.25 * c.r + 0.5 * c.g + 0.25 * c.b, 0.5 * c.r - 0.5 * c.b, -0.25 * c.r + 0.5 * c.g - 0.25 * c.b);
}
fn joined(c : vec3<f32>) -> vec3<f32> { return vec3<f32>(c.x + c.y - c.z, c.x + c.z, c.x - c.y - c.z); }

fn screen(clip : vec4<f32>) -> vec2<f32> { return vec2<f32>(0.5, 0.5) + vec2<f32>(0.5, -0.5) * clip.xy / clip.w; }

// Catmull-Rom in five looks: looked up again and again, a picture read the plain way goes soft.
fn pastAt(tex : texture_2d<f32>, uv : vec2<f32>) -> vec3<f32> {
    let at = uv * u.size;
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
    let total = w12.x * w12.y + w12.x * (w0.y + w3.y) + w12.y * (w0.x + w3.x);
    return sum / total;
}

// How far away what a pixel of the depth shows is.
fn farOf(q : vec2<i32>) -> f32 {
    let uv = (vec2<f32>(q) + 0.5) / vec2<f32>(textureDimensions(tDepth));
    let point = u.fromNow * vec4<f32>(uv.x * 2.0 - 1.0, 1.0 - 2.0 * uv.y, min(textureLoad(tDepth, q, 0), 0.99999), 1.0);
    return (u.now * vec4<f32>(point.xyz / point.w, 1.0)).w;
}

// Where the point of a pixel was in the picture before: xy, how far away the pixel's own `self_` is now, and from how many samples it was,
// 0 where it is new. It moves with the nearest round about; where that was not seen then, the pixel may still be what it was behind it.
fn found(at : vec2<f32>, self_ : vec2<i32>, near : vec2<i32>) -> vec4<f32> {
    var was = foundWith(at, near);
    if (was.w == 0.0 && any(near != self_)) { was = foundWith(at, self_); }
    return vec4<f32>(was.xy, farOf(self_), was.w);
}
// The same, 0 and the samples, where it moves with what a pixel of the depth shows.
fn foundWith(at : vec2<f32>, near : vec2<i32>) -> vec4<f32> {
    let hi = vec2<i32>(u.size) - 1;
    let uvNear = (vec2<f32>(near) + 0.5) / vec2<f32>(textureDimensions(tDepth));
    let point = u.fromNow * vec4<f32>(uvNear.x * 2.0 - 1.0, 1.0 - 2.0 * uvNear.y, min(textureLoad(tDepth, near, 0), 0.99999), 1.0);
    let world = vec4<f32>(point.xyz / point.w, 1.0);
    let clipNow = u.now * world;
    let clipPast = u.past * world;

    let anew = vec4<f32>(0.0);
    if (u.known < 0.5 || clipPast.w <= 0.0) { return anew; }
    // Numbers one over the other cannot be read: a display's new picture has nothing of the one before.
    let spot = (u.onBoard * world).xyz * 1000.0;
    for (var i = 0; i < 4; i++) {
        let a = u.begun[i][0];
        let b = u.begun[i][1];
        if (b.z < 0.5) { break; }
        let q = vec2<f32>(dot(spot.xz - a.xy, a.zw) / dot(a.zw, a.zw), dot(spot.xz - a.xy, b.xy) / dot(b.xy, b.xy));
        if (all(q > vec2<f32>(0.0)) && all(q < vec2<f32>(1.0))) { return anew; }
    }
    let uv = at / u.size + screen(clipPast) - screen(clipNow);
    if (any(uv < vec2<f32>(0.0)) || any(uv > vec2<f32>(1.0))) { return anew; }

    // Was this point seen then? One of the four around it must be as far away as it was, or one as far off as the nearest was looked for:
    // along an edge the offset of each picture has now the body in that reach, now not, and the edge would start anew again and again.
    let corner = vec2<i32>(floor(uv * u.size - 0.5));
    var off = 1.0;
    var held = 0.0;
    for (var i = 0; i < 4; i++) {
        let was = textureLoad(tPastFar, clamp(corner + vec2<i32>(i & 1, i >> 1u), vec2<i32>(0), hi), 0).xy;
        let d = abs(was.x - clipPast.w) / clipPast.w;
        if (d < off) { off = d; held = was.y; }
    }
    let reach = i32(ceil(u.size.x / f32(textureDimensions(tDepth).x)));
    for (var i = 0; i < 4 && off > 0.008; i++) {
        let o = vec2<i32>(select(-reach, 1 + reach, (i & 1) == 1), select(-reach, 1 + reach, i > 1));
        let was = textureLoad(tPastFar, clamp(corner + o, vec2<i32>(0), hi), 0).xy;
        let d = abs(was.x - clipPast.w) / clipPast.w;
        if (d < off) { off = d; held = was.y; }
    }
    if (off > 0.008) { return anew; }
    return vec4<f32>(uv, 0.0, held);
}

@fragment
fn fs_main(@builtin(position) at : vec4<f32>) -> Out {
    let px = vec2<i32>(at.xy);
    let hi = vec2<i32>(u.size) - 1;
    let own = textureLoad(tNow, px, 0);

    // What is around it, and which of that is nearest: an edge moves with the body it belongs to.
    var mean = vec3<f32>(0.0);
    var square = vec3<f32>(0.0);
    var near = px;
    var nearest = 2.0;
    for (var y = -1; y <= 1; y++) {
        for (var x = -1; x <= 1; x++) {
            let q = clamp(px + vec2<i32>(x, y), vec2<i32>(0), hi);
            let c = split(dim(textureLoad(tNow, q, 0).rgb));
            mean += c / 9.0;
            square += c * c / 9.0;
            let z = textureLoad(tDepth, q, 0);
            if (z < nearest) { nearest = z; near = q; }
        }
    }
    let wide = sqrt(max(square - mean * mean, vec3<f32>(0.0)));

    let was = found(at.xy, px, near);
    var out : Out;
    out.light = own;
    out.far = vec2<f32>(was.z, u.samples);
    if (was.w == 0.0) { return out; }

    let before = split(dim(max(pastAt(tPast, was.xy), vec3<f32>(0.0))));
    let room = max(wide * 1.25, vec3<f32>(0.002));
    let away = abs(before - mean) / room;
    let far = max(away.x, max(away.y, away.z));
    let kept = mean + (before - mean) / max(far, 1.0);
    let held = min(was.w, 28.0);
    let light = mix(kept, split(dim(own.rgb)), u.samples / (held + u.samples));
    out.light = vec4<f32>(undim(max(joined(light), vec3<f32>(0.0))), own.a);
    out.far = vec2<f32>(was.z, held + u.samples);
    return out;
}

// The same for a picture of a traced film, whose grain has been taken out of each picture by itself. What that leaves is soft and
// differs from one picture to the next, so what is around a pixel is looked at wider, or it would be taken for a change and shimmer.
// The film may be larger than what is traced for it. Each picture is taken a part of a pixel off the last, so a point of the film is
// met now by one, now by another, and takes from each as much as it lies near one of its pixels' middles.
@fragment
fn fs_traced(@builtin(position) at : vec4<f32>) -> Out { return larger(at, TRACED_ROOM, TRACED_SHIMMER, u.taken.z); }
// And for a drawn one larger than what is drawn for it.
@fragment
fn fs_larger(@builtin(position) at : vec4<f32>) -> Out { return larger(at, 1.25, 0.0, 28.0); }

// `room` in standard deviations, `shimmer` of the light there, `most` pictures
fn larger(at : vec4<f32>, room : f32, shimmer : f32, most : f32) -> Out {
    let size = vec2<i32>(textureDimensions(tDepth));
    let hi = size - 1;
    let times = u.size.y / f32(size.y);
    // Where the point is in the picture as it was taken, with the middle of its samples' offsets: that of the last one alone shook the film.
    let own = at.xy / times - u.taken.xy * vec2<f32>(size);
    let px = clamp(vec2<i32>(floor(own)), vec2<i32>(0), hi);
    var mean = vec3<f32>(0.0);
    var square = vec3<f32>(0.0);
    var here = vec4<f32>(0.0);
    var total = 0.0;
    var near = px;
    var nearest = 2.0;
    for (var y = -1; y <= 1; y++) {
        for (var x = -1; x <= 1; x++) {
            let q = clamp(px + vec2<i32>(x, y), vec2<i32>(0), hi);
            let taken = textureLoad(tNow, q, 0);
            let c = split(dim(taken.rgb));
            mean += c / 9.0;
            square += c * c / 9.0;
            let away = own - (vec2<f32>(px + vec2<i32>(x, y)) + 0.5);
            let w = exp(-TRACED_REACH * dot(away, away));
            here += vec4<f32>(c, taken.a) * w;
            total += w;
            let z = textureLoad(tDepth, q, 0);
            if (z < nearest) { nearest = z; near = q; }
        }
    }
    here /= total;
    let away = (own - vec2<f32>(px) - 0.5) * times;
    let worth = u.samples * exp(-0.5 * dot(away, away) * (times - 1.0));
    let was = found(at.xy, px, near);
    var out : Out;
    out.light = vec4<f32>(undim(max(joined(here.rgb), vec3<f32>(0.0))), here.a);
    out.far = vec2<f32>(was.z, worth);
    if (was.w == 0.0) { return out; }
    let wide = room * sqrt(max(square - mean * mean, vec3<f32>(0.0))) + (shimmer * mean.x + 0.002) * mix(vec3<f32>(1.0), TRACED_SURE, u.taken.w);
    let before = split(dim(max(pastAt(tPast, was.xy), vec3<f32>(0.0))));
    let off = abs(before - mean) / wide;
    let kept = mean + (before - mean) / max(max(off.x, max(off.y, off.z)), 1.0);
    let held = min(was.w, most * u.samples);
    let light = mix(kept, here.rgb, worth / (held + worth));
    out.light = vec4<f32>(undim(max(joined(light), vec3<f32>(0.0))), here.a);
    out.far = vec2<f32>(was.z, held + worth);
    return out;
}
const TRACED_REACH : f32 = 4.0;    // how fast a pixel counts for less with its distance, in pixels squared
const TRACED_ROOM : f32 = 1.5;     // in standard deviations
const TRACED_SHIMMER : f32 = 0.15; // of the light there
// As much of that where there is hardly a grain: reflections would come late, and what comes out from behind a lamp keep some of its colour.
const TRACED_SURE : vec3<f32> = vec3<f32>(0.25, 0.1, 0.1);
