// The heat film over the finished picture: the board's and the parts' temperatures by the
// hub's own scale. The temperatures are the hub's.
// Colours are mixed as they are displayed, after the tonemap, so they match the scale's.

struct Heat {
    viewProj    : mat4x4<f32>,
    invViewProj : mat4x4<f32>,
    invAssembly : mat4x4<f32>,
    field  : vec4<f32>, // left and top of the cells, mm; their pitch, mm; the scale's length, K
    board  : vec4<f32>, // bottom and top faces, mm; diagonal, mm; shades
    size   : vec4<u32>, // cells across and down; part grid across and down
};
@group(0) @binding(0) var<uniform> heat : Heat;
@group(0) @binding(1) var<storage, read> values : array<f32>; // shades, faces, rows of parts
@group(0) @binding(2) var<storage, read> grid : array<i32>;
@group(0) @binding(3) var tAlbedo : texture_2d<f32>;
@group(0) @binding(4) var tRole : texture_2d<f32>;
@group(0) @binding(5) var tDepth : texture_depth_2d;

struct VsOut {
    @builtin(position) pos : vec4<f32>,
    @location(0) uv : vec2<f32>,
};
@vertex fn vs_main(@builtin(vertex_index) vid : u32) -> VsOut {
    let x = f32((vid << 1u) & 2u);
    let y = f32(vid & 2u);
    return VsOut(vec4<f32>(x * 2.0 - 1.0, 1.0 - y * 2.0, 0.0, 1.0), vec2<f32>(x, y));
}

fn unproject(uv : vec2<f32>, depth : f32) -> vec3<f32> {
    let p = heat.invViewProj * vec4<f32>(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0, depth, 1.0);
    return p.xyz / p.w;
}

fn faceRise(p : vec2<f32>, side : u32) -> f32 {
    let last = vec2<f32>(heat.size.xy) - 1.0;
    let q = clamp((p - heat.field.xy) / heat.field.z - 0.5, vec2<f32>(0.0), last);
    let a = vec2<u32>(q);
    let b = min(a + 1u, vec2<u32>(last));
    let f = q - vec2<f32>(a);
    let at = u32(heat.board.w) * 3u + side * heat.size.x * heat.size.y;
    let w = heat.size.x;
    return mix(mix(values[at + a.y * w + a.x], values[at + a.y * w + b.x], f.x),
               mix(values[at + b.y * w + a.x], values[at + b.y * w + b.x], f.x), f.y);
}

// A part's six layers go evenly from the board to its top. Under 0: not known.
fn partRise(p : vec3<f32>, side : u32) -> f32 {
    let wide = vec2<f32>(heat.size.xy) * heat.field.z;
    let c = vec2<i32>(floor((p.xz - heat.field.xy) / wide * vec2<f32>(heat.size.zw)));
    let last = vec2<i32>(heat.size.zw) - 1;
    let q = vec2<u32>(clamp(c, vec2<i32>(0), last));
    let row = grid[side * heat.size.z * heat.size.w + q.y * heat.size.z + q.x];
    if (row < 0) { return -1.0; }
    let at = u32(heat.board.w) * 3u + 2u * heat.size.x * heat.size.y + u32(row) * 8u;
    let back = values[at + 1u] > 0.5;
    let up = select(p.y - heat.board.y, heat.board.x - p.y, back) / values[at];
    let l = clamp(up * 6.0 - 0.5, 0.0, 5.0);
    let k = min(u32(l), 4u);
    return mix(values[at + 2u + k], values[at + 3u + k], l - f32(k));
}

fn shadeOf(way : f32) -> vec3<f32> {
    let q = way * (heat.board.w - 1.0);
    let k = min(u32(q), u32(heat.board.w) - 2u);
    let a = vec3<f32>(values[k * 3u], values[k * 3u + 1u], values[k * 3u + 2u]);
    let b = vec3<f32>(values[k * 3u + 3u], values[k * 3u + 4u], values[k * 3u + 5u]);
    return mix(a, b, q - f32(k));
}

struct Sample {
    @location(0) heat : vec4<f32>,  // the scale's colour that the studio lights, and how much of it there is
    @location(1) glow : vec4<f32>,  // what glows by itself, and how much is seen through it
    @location(2) own : vec4<f32>,   // how light the surface is by itself
};
@fragment fn fs_sample(in : VsOut) -> Sample {
    let px = vec2<i32>(in.pos.xy);
    let depth = textureLoad(tDepth, px, 0);
    let seen = unproject(in.uv, depth) * 1000.0;
    var out : Sample;
    out.own = vec4<f32>(dot(textureLoad(tAlbedo, px, 0).rgb, vec3<f32>(0.2126, 0.7152, 0.0722)));
    var glow = vec3<f32>(0.0);
    if (depth < 0.99999) {
        let role = i32(round(textureLoad(tRole, px, 0).w));
        if (role < 5) {
            let p = (heat.invAssembly * vec4<f32>(seen * 0.001, 1.0)).xyz * 1000.0;
            let side = select(1u, 0u, p.y > (heat.board.x + heat.board.y) * 0.5);
            var rise = faceRise(p.xz, side);
            if (role == 3) { rise = partRise(p, side); }
            let along = clamp(rise / heat.field.w, 0.0, 1.0);
            let much = smoothstep(0.6, 9.0, rise) * 0.93;
            let shine = smoothstep(0.55, 1.0, along) * 0.7;
            let hot = shadeOf(along) * much;
            out.heat = vec4<f32>(hot * (1.0 - shine), much);
            glow = hot * shine;
        }
    }
    out.glow = vec4<f32>(glow, 1.0);
    return out;
}

// ---- the mean of the samples over the tonemapped picture
@group(0) @binding(0) var tHeat : texture_2d<f32>;
@group(0) @binding(1) var tSmoke : texture_2d<f32>;
@group(0) @binding(2) var tOwn : texture_2d<f32>;
@group(0) @binding(3) var tLight : texture_2d<f32>;
@fragment fn fs_over(in : VsOut) -> @location(0) vec4<f32> {
    let px = vec2<i32>(in.pos.xy);
    let h = textureLoad(tHeat, px, 0);
    let s = textureLoad(tSmoke, px, 0);
    // The light that falls on the surface, without the surface's own colour, so that marks,
    // edges and shadows still show under the scale's.
    let seen = dot(max(textureLoad(tLight, px, 0).rgb, vec3<f32>(0.0)), vec3<f32>(0.2126, 0.7152, 0.0722));
    let own = textureLoad(tOwn, px, 0).x;
    let light = clamp(sqrt(seen / (own + 0.03)), 0.0, 1.35);
    let rgb = h.rgb * (0.42 + 0.72 * light) * s.a + s.rgb;
    return vec4<f32>(rgb, 1.0 - (1.0 - h.a) * s.a);
}
