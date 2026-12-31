// The light that a lens and an eye spread round what is brighter than the picture can show, at every width at once: each level is half as
// large as the one before, and what they hold is added from the smallest up. How much belongs to each width is in Glare.cpp.
struct Glare { exposure : f32, share : f32, a : f32, b : f32 };
@group(0) @binding(0) var<uniform> uGlare : Glare;
@group(0) @binding(1) var smooth_ : sampler;
@group(0) @binding(2) var from_ : texture_2d<f32>;
@group(0) @binding(3) var wider : texture_2d<f32>;

struct At { @builtin(position) pos : vec4<f32>, @location(0) uv : vec2<f32> };
@vertex
fn vs_main(@builtin(vertex_index) i : u32) -> At {
    let uv = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
    return At(vec4<f32>(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0, 0.0, 1.0), uv);
}

// The first level: the middle of each block of the picture, and only what is over white in it.
@fragment
fn fs_first(in : At) -> @location(0) vec4<f32> {
    let size = vec2<i32>(textureDimensions(from_));
    let block = i32(ceil(uGlare.a));
    let corner = vec2<i32>(floor(in.pos.xy) * uGlare.a);
    var sum = vec3<f32>(0.0);
    for (var y = 0; y < block; y++) {
        for (var x = 0; x < block; x++) {
            let c = textureLoad(from_, min(corner + vec2<i32>(x, y), size - 1), 0).rgb * uGlare.exposure;
            let luma = dot(c, vec3<f32>(0.2126, 0.7152, 0.0722));
            sum += c * (clamp(luma - 1.15, 0.0, 60.0) / max(luma, 1e-4));
        }
    }
    return vec4<f32>(sum / f32(block * block), 1.0);
}

@fragment
fn fs_down(in : At) -> @location(0) vec4<f32> {
    let px = 1.0 / vec2<f32>(textureDimensions(from_));
    return 0.25 * (textureSampleLevel(from_, smooth_, in.uv + px * vec2<f32>(-1.0, -1.0), 0.0) + textureSampleLevel(from_, smooth_, in.uv + px * vec2<f32>(1.0, -1.0), 0.0)
                 + textureSampleLevel(from_, smooth_, in.uv + px * vec2<f32>(-1.0, 1.0), 0.0) + textureSampleLevel(from_, smooth_, in.uv + px, 0.0));
}

@fragment
fn fs_up(in : At) -> @location(0) vec4<f32> {
    let px = 0.5 / vec2<f32>(textureDimensions(wider));
    let more = 0.25 * (textureSampleLevel(wider, smooth_, in.uv + px * vec2<f32>(-1.0, -1.0), 0.0) + textureSampleLevel(wider, smooth_, in.uv + px * vec2<f32>(1.0, -1.0), 0.0)
                     + textureSampleLevel(wider, smooth_, in.uv + px * vec2<f32>(-1.0, 1.0), 0.0) + textureSampleLevel(wider, smooth_, in.uv + px, 0.0));
    return textureSampleLevel(from_, smooth_, in.uv, 0.0) * uGlare.share + more * uGlare.b;
}
