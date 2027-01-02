// A finished picture as a film's encoder takes it (Packed.h): NV12, one number of brightness a point and two of colour for four, as ITU-R BT.709 has
// them, from 16 to 235 and 240. Four numbers lie side by side in each point that is written: the brightness in the upper two thirds, the colour below.

@group(0) @binding(0) var tPicture : texture_2d<f32>;

@vertex
fn vs_main(@builtin(vertex_index) i : u32) -> @builtin(position) vec4<f32> {
    return vec4<f32>(f32(i32(i & 1u) * 4 - 1), f32(i32(i >> 1u) * 4 - 1), 0.0, 1.0);
}

fn at(x : i32, y : i32, size : vec2<i32>) -> vec3<f32> { return textureLoad(tPicture, clamp(vec2<i32>(x, y), vec2<i32>(0), size - 1), 0).rgb; }
fn luma(c : vec3<f32>) -> f32 { return dot(c, vec3<f32>(0.2126, 0.7152, 0.0722)); }

// The colour of four points lies on the left two of them (H.264's own place for it), so those beside them count too.
fn chroma(x : i32, y : i32, size : vec2<i32>) -> vec2<f32> {
    let c = 0.125 * (at(x - 1, y, size) + at(x - 1, y + 1, size) + at(x + 1, y, size) + at(x + 1, y + 1, size)) + 0.25 * (at(x, y, size) + at(x, y + 1, size));
    let l = luma(c);
    return (vec2<f32>(c.b - l, c.r - l) / vec2<f32>(1.8556, 1.5748) * 224.0 + 128.0) / 255.0;
}

@fragment
fn fs_main(@builtin(position) pos : vec4<f32>) -> @location(0) vec4<f32> {
    let size = vec2<i32>(textureDimensions(tPicture));
    let x = i32(pos.x) * 4;
    let y = i32(pos.y);
    if (y >= size.y) { return vec4<f32>(chroma(x, (y - size.y) * 2, size), chroma(x + 2, (y - size.y) * 2, size)); }
    return (vec4<f32>(luma(at(x, y, size)), luma(at(x + 1, y, size)), luma(at(x + 2, y, size)), luma(at(x + 3, y, size))) * 219.0 + 16.0) / 255.0;
}
