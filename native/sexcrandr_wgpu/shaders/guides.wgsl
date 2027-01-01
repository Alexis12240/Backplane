// What a denoiser that goes on from one picture of a film to the next has to know of a traced one (Steady.h): the light, and for each point what it
// gives back of it, which way it faces, how rough and how far away it is, and where it was in the picture before.

struct Uniforms {
    fromNow : mat4x4<f32>,  // the screen of the last sample to the world, with that sample's offset
    now     : mat4x4<f32>,  // the world to the screen, without
    past    : mat4x4<f32>,  // the same of the picture before
    onBoard : mat4x4<f32>,  // the world to the board, m
    eye     : vec4<f32>,    // w: whether there is a picture before
    begun   : array<array<vec4<f32>, 2>, 4>, // displays that show another picture (past.wgsl)
};

@group(0) @binding(0) var<uniform> u : Uniforms;
@group(0) @binding(1) var tLight : texture_2d<f32>;
@group(0) @binding(2) var tRT0 : texture_2d<f32>; // as gbuffer.wgsl writes them
@group(0) @binding(3) var tRT1 : texture_2d<f32>;
@group(0) @binding(4) var tRT2 : texture_2d<f32>;
@group(0) @binding(5) var tRT3 : texture_2d<f32>;
@group(0) @binding(6) var tRT4 : texture_2d<f32>;
@group(0) @binding(7) var tDepth : texture_depth_2d;
// Six pictures one after the other, eight bytes a point: light, diffuse and specular share, normal, motion (half floats), and roughness with distance (floats).
@group(0) @binding(8) var<storage, read_write> to : array<vec2<u32>>;

fn halves(v : vec3<f32>) -> vec2<u32> { return vec2<u32>(pack2x16float(v.xy), pack2x16float(vec2<f32>(v.z, 1.0))); }
fn screen(clip : vec4<f32>) -> vec2<f32> { return vec2<f32>(0.5, 0.5) + vec2<f32>(0.5, -0.5) * clip.xy / clip.w; }

// The part of all light around that a rough mirror sends to the eye. (Karis, Physically Based Shading on Mobile, 2014.)
fn mirrored(f0 : vec3<f32>, rough : f32, toEye : f32) -> vec3<f32> {
    let r = rough * vec4<f32>(-1.0, -0.0275, -0.572, 0.022) + vec4<f32>(1.0, 0.0425, 1.04, -0.04);
    let a = min(r.x * r.x, exp2(-9.28 * toEye)) * r.x + r.y;
    return f0 * (-1.04 * a + r.z) + 1.04 * a + r.w;
}

@compute @workgroup_size(8, 8)
fn cs_main(@builtin(global_invocation_id) gid : vec3<u32>) {
    let size = textureDimensions(tLight);
    if (any(gid.xy >= size)) { return; }
    let px = vec2<i32>(gid.xy);
    let at = gid.x + gid.y * size.x;
    let whole = size.x * size.y;
    let light = clamp(textureLoad(tLight, px, 0).rgb, vec3<f32>(0.0), vec3<f32>(60000.0));
    let depth = textureLoad(tDepth, px, 0);
    let uv = (vec2<f32>(gid.xy) + 0.5) / vec2<f32>(size);
    let point = u.fromNow * vec4<f32>(uv.x * 2.0 - 1.0, 1.0 - 2.0 * uv.y, min(depth, 0.99999), 1.0);
    let world = vec4<f32>(point.xyz / point.w, 1.0);
    let clipNow = u.now * world;
    let clipPast = u.past * world;

    var motion = vec3<f32>(0.0);
    if (u.eye.w > 0.5) {
        motion = vec3<f32>((screen(clipPast) - screen(clipNow)) * vec2<f32>(size), clipPast.w - clipNow.w);
        // Numbers one over the other cannot be read: a display's new picture comes from nowhere.
        let spot = (u.onBoard * world).xyz * 1000.0;
        for (var i = 0; i < 4; i++) {
            let a = u.begun[i][0];
            let b = u.begun[i][1];
            if (b.z < 0.5) { break; }
            let q = vec2<f32>(dot(spot.xz - a.xy, a.zw) / dot(a.zw, a.zw), dot(spot.xz - a.xy, b.xy) / dot(b.xy, b.xy));
            if (all(q > vec2<f32>(0.0)) && all(q < vec2<f32>(1.0))) { motion = vec3<f32>(30000.0, 30000.0, 0.0); }
        }
        if (clipPast.w <= 0.0) { motion = vec3<f32>(30000.0, 30000.0, 0.0); }
    }
    to[at] = halves(light);
    to[at + 4u * whole] = halves(clamp(motion, vec3<f32>(-30000.0), vec3<f32>(30000.0)));
    if (depth >= 0.99999) {
        to[at + whole] = halves(min(light, vec3<f32>(1.0)));
        to[at + 2u * whole] = halves(vec3<f32>(0.0));
        to[at + 3u * whole] = halves(vec3<f32>(0.0));
        to[at + 5u * whole] = vec2<u32>(bitcast<u32>(1.0), 0u); // no distance: the sky
        return;
    }

    let rt0 = textureLoad(tRT0, px, 0);
    let rt1 = textureLoad(tRT1, px, 0);
    let rt2 = textureLoad(tRT2, px, 0);
    let rt3 = textureLoad(tRT3, px, 0);
    let rt4 = textureLoad(tRT4, px, 0);
    let mat = i32(round(rt3.w)) == 5;
    let metal = rt3.x;
    let rough = max(0.055, rt1.a);
    let coatRough = max(0.055, rt3.y);
    let coated = select(rt2.a, 0.0, mat);
    let reflectance = select(select(max(0.15, rt4.a), 0.5, rt4.a > 1.5), rt4.a, mat);
    let N = normalize(rt1.xyz);
    let coatN = normalize(rt2.xyz);
    let V = normalize(u.eye.xyz - world.xyz);
    let f0 = mix(vec3<f32>(0.16 * reflectance * reflectance), rt0.rgb, metal);
    let coat = mirrored(vec3<f32>(0.04), coatRough, saturate(abs(dot(coatN, V)))) * coated;
    let specular = mirrored(f0, rough, saturate(abs(dot(N, V)))) * (1.0 - coat) + coat;
    let diffuse = rt0.rgb * (1.0 - metal) * (1.0 - coat);
    to[at + whole] = halves(saturate(diffuse));
    to[at + 2u * whole] = halves(saturate(specular));
    to[at + 3u * whole] = halves(mix(N, coatN, coated));
    to[at + 5u * whole] = vec2<u32>(bitcast<u32>(select(rough, coatRough, coated > 0.5)), bitcast<u32>(clipNow.w));
}
