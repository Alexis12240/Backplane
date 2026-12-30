// After the G-buffer of a cut board: the depth of the cut itself, where that is what is seen. The G-buffer marks such a point with a
// quarter in the role and says which way the cut faces.

struct FrameUniforms {
    viewProj    : mat4x4<f32>,
    invViewProj : mat4x4<f32>,
    model       : mat4x4<f32>,
    cameraPos   : vec4<f32>,
    clipMin     : vec4<f32>,
    clipMax     : vec4<f32>,
};

@group(0) @binding(0) var<uniform> uFrame : FrameUniforms;
@group(0) @binding(1) var tFacing : texture_2d<f32>;
@group(0) @binding(2) var tRole : texture_2d<f32>;

@vertex
fn vs_main(@builtin(vertex_index) i : u32) -> @builtin(position) vec4<f32> {
    return vec4<f32>(f32((i << 1u) & 2u) * 2.0 - 1.0, f32(i & 2u) * 2.0 - 1.0, 0.0, 1.0);
}

@fragment
fn fs_main(@builtin(position) at : vec4<f32>) -> @builtin(frag_depth) f32 {
    let px = vec2<i32>(at.xy);
    if (abs(fract(textureLoad(tRole, px, 0).w) - 0.25) > 0.1) { discard; }
    let facing = textureLoad(tFacing, px, 0).xyz;
    let axis = abs(facing);
    let uv = at.xy / vec2<f32>(textureDimensions(tRole, 0));
    let ndc = vec2<f32>(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0);
    let a = uFrame.invViewProj * vec4<f32>(ndc, 0.0, 1.0);
    let b = uFrame.invViewProj * vec4<f32>(ndc, 1.0, 1.0);
    let start = a.xyz / a.w;
    let way = normalize(b.xyz / b.w - start);
    let side = dot(select(uFrame.clipMin.xyz, uFrame.clipMax.xyz, facing > vec3<f32>(0.0)), axis);
    let p = start + way * ((side - dot(start, axis)) / dot(way, axis));
    let q = uFrame.viewProj * vec4<f32>(p, 1.0);
    return clamp(q.z / q.w, 0.0, 1.0);
}
