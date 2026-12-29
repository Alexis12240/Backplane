// The heat film over the finished picture: the board's and the parts' temperatures by the
// hub's own scale, and smoke over a part past its limit. The temperatures are the hub's.
// The smoke only says which part and from when: its shape and colour are made up.
// Colours are mixed as they are displayed, after the tonemap, so they match the scale's.

struct Heat {
    viewProj    : mat4x4<f32>,
    invViewProj : mat4x4<f32>,
    invAssembly : mat4x4<f32>,
    field  : vec4<f32>, // left and top of the cells, mm; their pitch, mm; the scale's length, K
    board  : vec4<f32>, // bottom and top faces, mm; diagonal, mm; shades
    size   : vec4<u32>, // cells across and down; part grid across and down
    smoke  : array<vec4<f32>, 6>,
    burned : array<vec4<f32>, 6>,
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

// ---- smoke, in world millimetres with Y up
fn hash2(p : vec2<f32>) -> f32 {
    var q = fract(vec3<f32>(p.xyx) * 0.1031);
    q += dot(q, q.yzx + 33.33);
    return fract((q.x + q.y) * q.z);
}
fn cell(a : vec3<f32>) -> f32 {
    var p = fract(a * vec3<f32>(0.1031, 0.1030, 0.0973));
    p += dot(p, p.yxz + 33.33);
    return fract((p.x + p.y) * p.z);
}
fn puff(p : vec3<f32>) -> f32 {
    let i = floor(p);
    var f = p - i;
    f = f * f * (3.0 - 2.0 * f);
    let o = vec2<f32>(0.0, 1.0);
    return mix(mix(mix(cell(i), cell(i + o.yxx), f.x), mix(cell(i + o.xyx), cell(i + o.yyx), f.x), f.y),
               mix(mix(cell(i + o.xxy), cell(i + o.yxy), f.x), mix(cell(i + o.xyy), cell(i + o.yyy), f.x), f.y), f.z);
}
fn tallOf(i : u32) -> f32 { return heat.board.z * 0.42 * (1.0 - exp(-heat.burned[i].x * 0.55)) + 0.01; }
fn wideAt(i : u32, h : f32) -> f32 { return heat.smoke[i].w * 0.7 + h * 0.19; }
fn drift(i : u32, h : f32) -> vec2<f32> {
    let s = f32(i) * 17.0;
    let at = h / (heat.board.z * 0.12) - heat.burned[i].y * 0.5;
    return (vec2<f32>(puff(vec3<f32>(at, s, 1.5)), puff(vec3<f32>(at, s, 8.5))) - 0.5) * h * 0.95;
}
// How much of the light a millimetre of it takes.
fn thick(p : vec3<f32>, i : u32) -> f32 {
    let d = p - heat.smoke[i].xyz;
    let h = d.y;
    let top = tallOf(i);
    if (h < 0.0 || h > top) { return 0.0; }
    let r = wideAt(i, h);
    let o = d.xz - drift(i, h);
    let q = dot(o, o) / (r * r);
    if (q > 2.5) { return 0.0; }
    let grain = heat.smoke[i].w * 0.55 + h * 0.13 + heat.board.z * 0.012;
    let at = vec3<f32>(o.x, h - heat.burned[i].y * heat.board.z * 0.075, o.y) / grain + f32(i) * 7.0;
    let n = puff(at) * 0.6 + puff(at * 2.1 + 5.0) * 0.28 + puff(at * 4.3 + 11.0) * 0.12;
    let body = smoothstep(0.26 + 0.22 * h / top, 1.0, exp(-q * 1.2) * (0.10 + 1.55 * n));
    return body * 2.7 / r * (1.0 - smoothstep(0.25, 1.0, h / top)) * min(1.0, heat.burned[i].x * 0.8);
}
// rgb: what the smoke gives back, a: what it lets through.
fn smoked(eye : vec3<f32>, way : vec3<f32>, far : f32, dither : f32, pixel : vec2<f32>) -> vec4<f32> {
    var left = 1.0;
    var sum = vec3<f32>(0.0);
    let lamp = normalize(vec3<f32>(-0.53, 0.62, 0.58)); // the studio's key light
    for (var i = 0u; i < 6u; i++) {
        if (heat.burned[i].x <= 0.0) { break; }
        let base = heat.smoke[i].xyz;
        let top = tallOf(i);
        let R = wideAt(i, top) * 1.6 + top * 0.48;
        let o = eye.xz - base.xz;
        let a = max(dot(way.xz, way.xz), 1e-6);
        let b = dot(o, way.xz);
        let k = b * b - a * (dot(o, o) - R * R);
        if (k > 0.0) {
            let wy = select(way.y, 1e-6, abs(way.y) < 1e-6);
            let y0 = (base.y - eye.y) / wy;
            let y1 = (base.y + top - eye.y) / wy;
            let t0 = max(max((-b - sqrt(k)) / a, min(y0, y1)), 0.0);
            let t1 = min(min((-b + sqrt(k)) / a, max(y0, y1)), far);
            let dt = (t1 - t0) / 42.0;
            for (var s = 0; s < 42 && t1 > t0 && left > 0.02; s++) {
                let p = eye + way * (t0 + (f32(s) + dither) * dt);
                let x = thick(p, i);
                if (x < 1e-4) { continue; }
                let r = wideAt(i, p.y - base.y);
                let lit = exp(-(thick(p + lamp * r * 0.45, i) + thick(p + lamp * r * 1.1, i)) * r * 0.9);
                let stops = 1.0 - exp(-x * dt);
                sum += left * stops * vec3<f32>(0.80, 0.81, 0.84) * (0.32 + 0.68 * lit);
                left *= 1.0 - stops;
            }
        }
        for (var s = 0; s < 9; s++) { // sparks: each a while on its way up, then again from another place
            let seed = vec2<f32>(f32(s) * 3.7 + f32(i) * 11.0, 5.3);
            let w = heat.burned[i].y * (0.45 + 0.5 * hash2(seed)) + hash2(seed + 2.0);
            let life = fract(w);
            if (life * 1.6 > heat.burned[i].x) { continue; }
            let h = top * 0.75 * life;
            let turn = 6.2831853 * hash2(seed + floor(w) * 1.7) + life * 5.0;
            let side = drift(i, h) + vec2<f32>(cos(turn), sin(turn)) * wideAt(i, h) * 0.8;
            let at = base + vec3<f32>(side.x, h, side.y);
            let along = dot(at - eye, way);
            if (along <= 0.0 || along > far) { continue; }
            let off = at - eye - way * along;
            let size = max(heat.board.z * 0.0011 * (1.3 - life), along * pixel.x);
            sum += vec3<f32>(1.6, 0.72, 0.22) * exp(-dot(off, off) / (size * size)) * (1.0 - life) * (1.0 - life);
        }
    }
    return vec4<f32>(sum, left);
}

struct Sample {
    @location(0) heat : vec4<f32>,  // the scale's colour that the studio lights, and how much of it there is
    @location(1) smoke : vec4<f32>, // smoke and what glows by itself, and how much is seen through it
    @location(2) own : vec4<f32>,   // how light the surface is by itself
};
@fragment fn fs_sample(in : VsOut) -> Sample {
    let px = vec2<i32>(in.pos.xy);
    let depth = textureLoad(tDepth, px, 0);
    let eye = unproject(in.uv, 0.0) * 1000.0;
    let seen = unproject(in.uv, depth) * 1000.0;
    var far = 1e6;
    var way = normalize(unproject(in.uv, 1.0) * 1000.0 - eye);
    var out : Sample;
    out.own = vec4<f32>(dot(textureLoad(tAlbedo, px, 0).rgb, vec3<f32>(0.2126, 0.7152, 0.0722)));
    var glow = vec3<f32>(0.0);
    if (depth < 0.99999) {
        far = distance(seen, eye);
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
    let size = vec2<f32>(textureDimensions(tDepth));
    let pixel = distance(unproject(in.uv + vec2<f32>(0.0, 1.0) / size, 1.0), unproject(in.uv, 1.0)) * 1000.0
              / distance(unproject(in.uv, 1.0) * 1000.0, eye);
    let s = smoked(eye, way, far, fract(hash2(in.pos.xy) + heat.burned[0].z * 0.61803399), vec2<f32>(pixel));
    out.smoke = vec4<f32>(s.rgb + glow * s.a, s.a);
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
