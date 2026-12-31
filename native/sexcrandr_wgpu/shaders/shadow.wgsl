// Shadow-map depth-only pass (jittered across the Key softbox scrim per sample)

struct ShadowUniforms {
    lightVP : mat4x4<f32>,
    model   : mat4x4<f32>,
    clipMin : vec4<f32>,
    clipMax : vec4<f32>,
};

@group(0) @binding(0) var<uniform> uShadow : ShadowUniforms;

struct PartAt { foot : vec4<f32>, off : vec4<f32> }; // Renderer.h, mPartsBuf
@group(0) @binding(1) var<storage, read> uParts : array<PartAt>;

struct VsIn {
    @location(0) pos : vec3<f32>,
    @location(4) part : u32,
};

struct VsOut {
    @builtin(position) clipPos : vec4<f32>,
    @location(0) worldPos      : vec3<f32>,
};

@vertex
fn vs_main(v : VsIn) -> VsOut {
    let at = uParts[v.part];
    let wp = (uShadow.model * vec4<f32>(at.foot.xyz + (v.pos - at.foot.xyz) * at.foot.w + at.off.xyz, 1.0)).xyz;
    var out : VsOut;
    out.clipPos = uShadow.lightVP * vec4<f32>(wp, 1.0);
    out.worldPos = wp;
    return out;
}

@fragment
fn fs_main(in : VsOut) {
    let p = in.worldPos;
    let mn = uShadow.clipMin.xyz;
    let mx = uShadow.clipMax.xyz;
    if ((mx.x > mn.x && (p.x < mn.x || p.x > mx.x)) ||
        (mx.y > mn.y && (p.y < mn.y || p.y > mx.y)) ||
        (mx.z > mn.z && (p.z < mn.z || p.z > mx.z))) {
        discard;
    }
}
