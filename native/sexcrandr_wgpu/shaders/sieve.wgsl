// Takes the grain out of a path traced picture of few samples, on the graphics card: a wavelet filter with
// growing holes ("a trous", Dammertz et al. 2010) that stops at edges, with the noise measured around each
// pixel as in SVGF (Schied et al. 2017). The colour of the surface is divided out first, so what is
// printed on the board stays sharp. It is for the picture on the way: the one that stays is OIDN's.

struct Step { hole : i32, first : u32, last : u32, pad : u32 };
@group(0) @binding(0) var<uniform> step : Step;
@group(0) @binding(1) var tLight : texture_2d<f32>;  // the light so far; its noise in alpha
@group(0) @binding(2) var tAlbedo : texture_2d<f32>;
@group(0) @binding(3) var tNormal : texture_2d<f32>;
@group(0) @binding(4) var tDepth : texture_depth_2d;
@group(0) @binding(5) var tTraced : texture_2d<f32>; // the picture as it was traced

@vertex fn vs_main(@builtin(vertex_index) i : u32) -> @builtin(position) vec4<f32> {
    return vec4<f32>(f32((i << 1u) & 2u) * 2.0 - 1.0, 1.0 - f32(i & 2u) * 2.0, 0.0, 1.0);
}

fn lum(c : vec3<f32>) -> f32 { return dot(c, vec3<f32>(0.2126, 0.7152, 0.0722)); }
fn colour(p : vec2<i32>) -> vec3<f32> { return textureLoad(tAlbedo, p, 0).rgb + 0.02; }

struct Seen { n : vec3<f32>, flat : f32, albedo : vec3<f32>, z : f32, slope : vec2<f32>, whole : f32 };

// How much the pixel `q` is of the same surface as `s`.
fn same(s : Seen, q : vec2<i32>, off : vec2<f32>) -> f32 {
    let n = textureLoad(tNormal, q, 0).xyz;
    let bend = max(dot(s.n, n) / max(1e-4, length(n) * s.flat), 0.0);
    let away = abs(textureLoad(tDepth, q, 0) - s.z) / (abs(dot(s.slope, off)) + 2e-5);
    let other = length(textureLoad(tAlbedo, q, 0).rgb - s.albedo);
    let hole = abs(textureLoad(tTraced, q, 0).a - s.whole);
    return pow(bend, 4.0) * exp(-0.3 * max(0.0, away - 1.0) - 9.0 * other - 40.0 * hole);
}

fn slopeAt(p : vec2<i32>, hi : vec2<i32>, z : f32) -> vec2<f32> {
    let r = textureLoad(tDepth, clamp(p + vec2<i32>(1, 0), vec2<i32>(0), hi), 0) - z;
    let l = z - textureLoad(tDepth, clamp(p - vec2<i32>(1, 0), vec2<i32>(0), hi), 0);
    let d = textureLoad(tDepth, clamp(p + vec2<i32>(0, 1), vec2<i32>(0), hi), 0) - z;
    let u = z - textureLoad(tDepth, clamp(p - vec2<i32>(0, 1), vec2<i32>(0), hi), 0);
    return vec2<f32>(select(l, r, abs(r) < abs(l)), select(u, d, abs(d) < abs(u)));
}

@fragment fn fs_main(@builtin(position) at : vec4<f32>) -> @location(0) vec4<f32> {
    let p = vec2<i32>(at.xy);
    let hi = vec2<i32>(textureDimensions(tLight)) - 1;
    let traced = textureLoad(tTraced, p, 0);
    var s : Seen;
    s.n = textureLoad(tNormal, p, 0).xyz;
    s.flat = length(s.n);
    if (s.flat < 0.01) { return select(vec4<f32>(traced.rgb, 0.0), traced, step.last == 1u); }
    s.albedo = textureLoad(tAlbedo, p, 0).rgb;
    s.z = textureLoad(tDepth, p, 0);
    s.slope = slopeAt(p, hi, s.z);
    s.whole = traced.a;

    if (step.first == 1u) { // the light alone, and how much it jumps around here
        var own = traced.rgb / colour(p);
        var sum = vec2<f32>(0.0);
        var mean = vec3<f32>(0.0);
        var all = 1e-6;
        for (var y = -3; y <= 3; y++) {
            for (var x = -3; x <= 3; x++) {
                if (x == 0 && y == 0) { continue; }
                let q = p + vec2<i32>(x, y);
                if (any(q < vec2<i32>(0)) || any(q > hi)) { continue; }
                let w = same(s, q, vec2<f32>(f32(x), f32(y)));
                let c = textureLoad(tTraced, q, 0).rgb / colour(q);
                let l = lum(c);
                sum += vec2<f32>(l, l * l) * w;
                mean += c * w;
                all += w;
            }
        }
        let m = sum.x / all;
        let noise = max(0.0, sum.y / all - m * m);
        // One dot alone, far from all around it, is a path that hit the lamp by chance.
        let most = m + 3.0 * sqrt(noise) + 0.02;
        let l = lum(own);
        if (all > 1.5 && l > most) { own *= most / l; }
        return vec4<f32>(own, noise);
    }

    let own = textureLoad(tLight, p, 0);
    var spread = 0.0; // the noise itself is noisy: of the 3 x 3 around
    var parts = 0.0;
    for (var y = -1; y <= 1; y++) {
        for (var x = -1; x <= 1; x++) {
            let k = f32((2 - abs(x)) * (2 - abs(y)));
            spread += k * textureLoad(tLight, clamp(p + vec2<i32>(x, y), vec2<i32>(0), hi), 0).a;
            parts += k;
        }
    }
    let far = 1.0 / (STOP * sqrt(max(0.0, spread / parts)) + 1e-3);
    let l = lum(own.rgb);
    var sum = own.rgb * 0.140625;
    var noise = own.a * 0.140625 * 0.140625;
    var all = 0.140625;
    let kernel = array<f32, 3>(0.375, 0.25, 0.0625);
    for (var y = -2; y <= 2; y++) {
        for (var x = -2; x <= 2; x++) {
            if (x == 0 && y == 0) { continue; }
            let q = p + vec2<i32>(x, y) * step.hole;
            if (any(q < vec2<i32>(0)) || any(q > hi)) { continue; }
            let c = textureLoad(tLight, q, 0);
            let w = kernel[abs(x)] * kernel[abs(y)] * same(s, q, vec2<f32>(f32(x), f32(y)) * f32(step.hole))
                * exp(-abs(lum(c.rgb) - l) * far);
            sum += c.rgb * w;
            noise += c.a * w * w;
            all += w;
        }
    }
    let light = sum / all;
    if (step.last == 1u) { return vec4<f32>(light * colour(p), traced.a); }
    return vec4<f32>(light, noise / (all * all));
}

const STOP : f32 = 5.0; // how many times its noise the light may differ and still be mixed
