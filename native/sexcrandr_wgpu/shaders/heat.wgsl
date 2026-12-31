// Smoke over a part past its limit, laid over the finished picture. It only says which part and from when: its shape and
// its colour are made up. The temperatures are painted on the surfaces themselves (field.wgsl).

struct Heat {
    invViewProj : mat4x4<f32>,
    board  : vec4<f32>, // the board's diagonal, mm
    smoke  : array<vec4<f32>, 6>,
    burned : array<vec4<f32>, 6>,
};
@group(0) @binding(0) var<uniform> heat : Heat;
@group(0) @binding(1) var tDepth : texture_depth_2d;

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
// A plume off a small hot spot: a thin even thread first, which starts to sway and then breaks into curls that spread.
fn tallOf(i : u32) -> f32 { return heat.board.x * 0.46 * (1.0 - exp(-heat.burned[i].x * 0.4)) + 0.01; }
fn wideAt(i : u32, h : f32) -> f32 { return heat.smoke[i].w * 0.42 * (1.0 - 0.35 * smoothstep(0.0, 0.05, h / heat.board.x)) + h * 0.13; }
fn loose(h : f32) -> f32 { return smoothstep(0.03, 0.2, h / heat.board.x); } // how far it has broken up
fn drift(i : u32, h : f32) -> vec2<f32> {
    let s = f32(i) * 17.0;
    let slow = h / (heat.board.x * 0.17) - heat.burned[i].y * 0.42;
    let quick = h / (heat.board.x * 0.06) - heat.burned[i].y * 1.1;
    let a = vec2<f32>(puff(vec3<f32>(slow, s, 1.5)), puff(vec3<f32>(slow, s, 8.5))) - 0.5;
    let b = vec2<f32>(puff(vec3<f32>(quick, s, 21.5)), puff(vec3<f32>(quick, s, 28.5))) - 0.5;
    return (a * 0.75 + b * 0.22 * loose(h)) * h * smoothstep(0.0, 0.12, h / heat.board.x);
}
// How much of the light a millimetre of it takes. `fine`: with its smallest curls.
fn thick(p : vec3<f32>, i : u32, fine : bool) -> f32 {
    let d = p - heat.smoke[i].xyz;
    let h = d.y;
    let top = tallOf(i);
    if (h < 0.0 || h > top) { return 0.0; }
    let r = wideAt(i, h);
    var o = d.xz - drift(i, h);
    if (dot(o, o) > 4.5 * r * r) { return 0.0; }
    let up = heat.burned[i].y * heat.board.x * 0.085;
    let size = heat.board.x * 0.016 + h * 0.13;
    let at = vec3<f32>(o.x, h - up, o.y) / size + f32(i) * 7.0;
    let free = loose(h);
    // the curls push it about before it is thinned
    let push = vec3<f32>(puff(at * 0.9 + 3.1), puff(at * 0.9 + 17.7), puff(at * 0.9 + 31.3)) - 0.5;
    o += push.xz * r * 1.9 * free;
    let q = dot(o, o) / (r * r);
    if (q > 3.0) { return 0.0; }
    // sheets of it seen edge on are the bright threads in smoke
    let w = at + push * 2.2;
    var sheet = 1.0 - abs(2.0 * puff(w * 1.3) - 1.0);
    if (fine) { sheet = sheet * 0.68 + (1.0 - abs(2.0 * puff(w * 2.9 + 9.0) - 1.0)) * 0.32; }
    let body = mix(1.0, smoothstep(0.45, 1.0, sheet) * 1.9, free);
    let thin = heat.smoke[i].w * 0.42 / (heat.smoke[i].w * 0.42 + h * 0.10);
    return exp(-q * 1.7) * body * thin * 0.95 * smoothstep(-0.004, 0.03, h / heat.board.x) / r * (1.0 - smoothstep(0.35, 1.0, h / top)) * smoothstep(0.0, 1.0, heat.burned[i].x * 0.6);
}
// rgb: what the smoke gives back, a: what it lets through.
fn smoked(eye : vec3<f32>, way : vec3<f32>, far : f32, dither : f32) -> vec4<f32> {
    var left = 1.0;
    var sum = vec3<f32>(0.0);
    let lamp = normalize(vec3<f32>(-0.53, 0.62, 0.58)); // the studio's key light
    // small droplets send most of the light on: smoke is brightest against its lamp
    let g = 0.45;
    let ahead = 0.55 + 0.9 * (1.0 - g * g) / pow(1.0 + g * g - 2.0 * g * dot(way, lamp), 1.5);
    for (var i = 0u; i < 6u; i++) {
        if (heat.burned[i].x <= 0.0) { break; }
        let base = heat.smoke[i].xyz;
        let top = tallOf(i);
        let R = wideAt(i, top) * 1.8 + top * 0.44;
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
            let dt = (t1 - t0) / 56.0;
            for (var s = 0; s < 56 && t1 > t0 && left > 0.02; s++) {
                let p = eye + way * (t0 + (f32(s) + dither) * dt);
                let x = thick(p, i, true);
                if (x < 1e-4) { continue; }
                let r = wideAt(i, p.y - base.y);
                let lit = exp(-(thick(p + lamp * r * 0.5, i, false) + thick(p + lamp * r * 1.2, i, false)) * r * 1.3);
                let stops = 1.0 - exp(-x * dt);
                sum += left * stops * vec3<f32>(0.70, 0.73, 0.78) * (0.22 + 0.78 * lit) * ahead;
                left *= 1.0 - stops;
            }
        }
    }
    return vec4<f32>(sum, left);
}

@fragment fn fs_sample(in : VsOut) -> @location(0) vec4<f32> {
    let depth = textureLoad(tDepth, vec2<i32>(in.pos.xy), 0);
    let eye = unproject(in.uv, 0.0) * 1000.0;
    let end = unproject(in.uv, 1.0) * 1000.0;
    let far = select(1e6, distance(unproject(in.uv, depth) * 1000.0, eye), depth < 0.99999);
    return smoked(eye, normalize(end - eye), far, fract(hash2(in.pos.xy) + heat.burned[0].z * 0.61803399));
}

// ---- the mean of the samples over the tonemapped picture
@group(0) @binding(0) var tSmoke : texture_2d<f32>;
@fragment fn fs_over(in : VsOut) -> @location(0) vec4<f32> {
    // A film may be larger than its smoke.
    let size = vec2<f32>(textureDimensions(tSmoke));
    let at = in.uv * size - 0.5;
    let f = at - floor(at);
    var s = vec4<f32>(0.0);
    for (var i = 0; i < 4; i++) {
        let o = vec2<f32>(f32(i & 1), f32(i >> 1u));
        let share = mix(1.0 - f, f, o);
        s += textureLoad(tSmoke, vec2<i32>(clamp(floor(at) + o, vec2<f32>(0.0), size - 1.0)), 0) * (share.x * share.y);
    }
    return vec4<f32>(s.rgb, 1.0 - s.a);
}
