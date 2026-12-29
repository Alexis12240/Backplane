//! The 3D page's studio on a GPU with room for it: soft shadows, mirrors and a lamp rig while the view moves (raystudio_moving.wgsl), and, left still, its light followed
//! ray by ray (raystudio_trace.wgsl). The web's moving.ts, studio-light.ts, trace-bvh.ts and trace3d.ts in Rust, so both clients show one picture: docs/viewer-materials.md.
//! solid_gpu.rs owns the device and the models' buffers; what fails here, or is too slow, is drawn by its plain pipelines instead.
use super::{heatfilm::Smoke, raster::Backdrop, solid::{Camera, Mesh, FOV}, solid_gpu::{self as sg, Model, DEPTH, FORMAT, SAMPLES}};
use blade_graphics as gpu;
use std::sync::{atomic::{AtomicBool, AtomicU8, Ordering}, Arc, Weak};

type V3 = [f32; 3];
fn dot(a: V3, b: V3) -> f32 { a[0] * b[0] + a[1] * b[1] + a[2] * b[2] }
fn cross(a: V3, b: V3) -> V3 { [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]] }
fn unit(a: V3) -> V3 { let l = dot(a, a).sqrt(); if l > 0.0 { a.map(|v| v / l) } else { a } }
fn four(a: V3, w: f32) -> [f32; 4] { [a[0], a[1], a[2], w] }

/// A lamp: where its middle is (z up), half its width and height a unit away, its light. studio-light.ts `LAMPS`: a photographer's choice, not a measurement.
struct Lamp { at: V3, half: [f32; 2], light: V3 }
const LAMPS: [Lamp; 5] = [
    Lamp { at: [-0.86, -0.02, 0.62], half: [0.36, 0.30], light: [12.4, 11.7, 10.7] },
    Lamp { at: [0.86, 0.30, 0.40], half: [0.12, 0.52], light: [4.6, 5.4, 6.4] },
    Lamp { at: [-0.25, 0.95, 0.20], half: [0.80, 0.09], light: [3.4, 3.6, 4.0] },
    Lamp { at: [-0.30, 0.66, 0.60], half: [0.42, 0.24], light: [0.8, 0.86, 0.95] },
    Lamp { at: [0.10, -0.55, 0.90], half: [0.34, 0.16], light: [2.2, 2.2, 2.2] },
];
const SHADES: usize = 4; const THROW: usize = 3; const SIDE: u32 = 2048;

/// raystudio.wgsl `Room`
#[repr(C)] #[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable, PartialEq, Debug)]
pub struct Room { eye: [f32; 4], right: [f32; 4], up: [f32; 4], fwd: [f32; 4], lens: [f32; 4], size: [f32; 4], top: [f32; 4], bottom: [f32; 4], open: [f32; 4], blur: [f32; 4],
    lamp_at: [[f32; 4]; 5], lamp_right: [[f32; 4]; 5], lamp_up: [[f32; 4]; 5], lamp_light: [[f32; 4]; 5], falls: [[f32; 4]; 5], shade_at: [[[f32; 4]; 4]; SHADES], shade_span: [[f32; 4]; SHADES], smoke: [[f32; 4]; 6], burned: [[f32; 4]; 6] }
/// raystudio.wgsl `Leg`
#[repr(C)] #[derive(Clone, Copy, Default, bytemuck::Pod, bytemuck::Zeroable)]
struct Leg { what: u32, only: u32, n: u32, wide: u32, corner: [u32; 2], count: u32, spare: u32 }

/// The light that comes out of the studio's tone as this sRGB byte (tone.ts `lightFor`): the backdrop is the colour the setting says.
fn light_for(shown: [u8; 3]) -> V3 {
    let c = shown.map(|b| {
        let s = b as f32 / 255.0; let (mut lo, mut hi) = (0f32, 1f32);
        for _ in 0..30 { let m = (lo + hi) / 2.0; if m + (m * m * (3.0 - 2.0 * m) - m) * 0.22 < s { lo = m } else { hi = m } }
        if lo <= 0.04045 { lo / 12.92 } else { ((lo + 0.055) / 1.055).powf(2.4) }
    });
    let peak = c[0].max(c[1]).max(c[2]);
    let was = if peak < 0.76 { 1.0 } else { (0.0576 / (1.0 - peak.min(0.995)) + 0.52) / peak };
    let least = c[0].min(c[1]).min(c[2]) * was;
    let off = if least < 0.04 { (least / 6.25).sqrt() - least } else { 0.04 };
    c.map(|x| x * was + off)
}
/// The model's box, low and high.
#[derive(Clone, Copy, Debug, PartialEq)] pub struct Reach { pub low: V3, pub high: V3 }
fn reach_of(m: &Mesh) -> Reach {
    let mut r = Reach { low: [f32::INFINITY; 3], high: [f32::NEG_INFINITY; 3] };
    for t in &m.tris { for (i, v) in t.iter().enumerate() { if v.is_finite() { let k = i % 3; r.low[k] = r.low[k].min(*v); r.high[k] = r.high[k].max(*v); } } }
    r
}
/// The studio for one picture: the lamps on the side of the board that is seen, the camera, the table under it and the shadow maps' views.
pub fn room(cam: &Camera, w: usize, h: usize, back: &Backdrop, reach: Reach) -> Room {
    let eye = cam.eye(); let (low, high) = (reach.low, reach.high);
    let side = if eye[2] < (low[2] + high[2]) / 2.0 { -1.0f32 } else { 1.0 };
    let table = if side > 0.0 { low[2] - 0.05 } else { high[2] + 0.05 };
    let mut r: Room = bytemuck::Zeroable::zeroed();
    (r.eye, r.right, r.up, r.fwd) = (four(eye, 0.0), four(cam.right, 0.0), four(cam.up, 0.0), four(cam.fwd, 0.0));
    r.lens = [(FOV / 2.0).tan(), w as f32 / h as f32, (cam.dist * 0.02).max(1e-3), side];
    r.size = [w as f32, h as f32, table, (high[0] - low[0]).hypot(high[1] - low[1])];
    (r.top, r.bottom) = (four(light_for(back.top), 1.0), four(light_for(back.bottom), 1.0));
    r.blur = [cam.dist * 0.0022, cam.dist, 1.0, 0.0];
    let mut open = [0f32; 3];
    for (i, l) in LAMPS.iter().enumerate() {
        let d = unit([l.at[0], l.at[1], l.at[2] * side]); let x = unit(cross([0.0, 0.0, 1.0], d)); let y = cross(d, x);
        let mut falls = [0f32; 3];
        const S: usize = 24; // the lamp's share: its light times the cosine over its solid angle
        for a in 0..S { for b in 0..S {
            let (p, q) = ((a as f32 + 0.5) / S as f32 * 2.0 - 1.0, (b as f32 + 0.5) / S as f32 * 2.0 - 1.0);
            let v: V3 = std::array::from_fn(|k| d[k] + x[k] * p * l.half[0] + y[k] * q * l.half[1]); let len = dot(v, v).sqrt();
            let soft = 0.45 + 0.75 * (1.0 - (p * p + q * q) / 2.0).max(0.0).powi(2);
            let share = 4.0 * l.half[0] * l.half[1] / (S * S) as f32 / len.powi(3) * soft; let up = (side * v[2] / len).max(0.0);
            for k in 0..3 { open[k] += l.light[k] * share * up / std::f32::consts::PI; falls[k] += l.light[k] * share / len; }
        } }
        r.lamp_at[i] = four(d, (l.half[0] + l.half[1]) / 2.0); r.lamp_right[i] = four(x, l.half[0]); r.lamp_up[i] = four(y, l.half[1]); r.lamp_light[i] = four(l.light, 0.0); r.falls[i] = four(falls, 0.0);
    }
    // the room's: over and side go into each other evenly with the height
    const OVER: V3 = [0.36, 0.39, 0.44]; const ASIDE: V3 = [0.16, 0.175, 0.20];
    for k in 0..3 { open[k] += (0..64).map(|i| { let z = (i as f32 + 0.5) / 64.0; (ASIDE[k] + (OVER[k] - ASIDE[k]) * z) * 2.0 * z / 64.0 }).sum::<f32>(); }
    r.open = four(open, 0.0);
    let mid: V3 = std::array::from_fn(|k| (low[k] + high[k]) / 2.0); let wide: V3 = std::array::from_fn(|k| high[k] - low[k]); let round = dot(wide, wide).sqrt() / 2.0 + 1.0;
    for i in 0..SHADES {
        let of = |v: [f32; 4]| [v[0], v[1], v[2]];
        let (d, x, y) = if i == THROW { ([0.0, 0.0, side], [1.0, 0.0, 0.0], [0.0, side, 0.0]) } else { (of(r.lamp_at[i]), of(r.lamp_right[i]), of(r.lamp_up[i])) };
        for k in 0..3 { r.shade_at[i][k] = [x[k] / round, y[k] / round, -d[k] / (round * 4.0), 0.0]; }
        r.shade_at[i][3] = [-dot(x, mid) / round, -dot(y, mid) / round, 0.5 + dot(d, mid) / (round * 4.0), 1.0];
        r.shade_span[i] = [2.0 * round, 4.0 * round, 0.0, 0.0];
    }
    r
}

// ---- the tree of boxes the tracer finds its triangles by (trace-bvh.ts) --------------------------------------------------------------
#[repr(C)] #[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)] pub struct Node { pub lo: V3, pub first: u32, pub hi: V3, pub count: u32 }
#[repr(C)] #[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)] pub struct Tri { p: V3, look: u32, e: V3, group: u32, f: V3, color: u32, n: [u32; 3], spare: u32 }
const BINS: usize = 16; const LEAF: usize = 3;
fn oct(n: &[f32]) -> u32 {
    let s = (n[0].abs() + n[1].abs() + n[2].abs()).max(1e-20); let (mut u, mut v) = (n[0] / s, n[1] / s);
    if n[2] < 0.0 { let sign = |t: f32| if t >= 0.0 { 1.0 } else { -1.0 }; (u, v) = ((1.0 - v.abs()) * sign(u), (1.0 - u.abs()) * sign(v)); }
    let q = |t: f32| ((t * 0.5 + 0.5) * 65535.0).round().clamp(0.0, 65535.0) as u32;
    q(v) << 16 | q(u)
}
#[derive(Clone, Copy)] struct Bx { lo: V3, hi: V3 }
impl Bx {
    const NONE: Bx = Bx { lo: [f32::INFINITY; 3], hi: [f32::NEG_INFINITY; 3] };
    fn add(&mut self, b: &Bx) { for a in 0..3 { self.lo[a] = self.lo[a].min(b.lo[a]); self.hi[a] = self.hi[a].max(b.hi[a]); } }
    fn half(&self) -> f32 { let d: V3 = std::array::from_fn(|a| self.hi[a] - self.lo[a]); if d[0] < 0.0 { 0.0 } else { d[0] * d[1] + d[1] * d[2] + d[2] * d[0] } }
}
/// The layers' triangles in the order the tree has them, and the tree.
pub fn pack(layers: &[(&Arc<Mesh>, Option<u32>)]) -> (Vec<Node>, Vec<Tri>) {
    let n: usize = layers.iter().map(|l| l.0.tris.len()).sum();
    let mut from: Vec<(u32, u32)> = Vec::with_capacity(n); let mut boxes: Vec<Bx> = Vec::with_capacity(n);
    for (k, (m, _)) in layers.iter().enumerate() { for (i, t) in m.tris.iter().enumerate() {
        if t.iter().any(|v| !v.is_finite()) { continue }
        let mut b = Bx::NONE; for p in t.chunks_exact(3) { let p = [p[0], p[1], p[2]]; b.add(&Bx { lo: p, hi: p }); }
        from.push((k as u32, i as u32)); boxes.push(b);
    } }
    let n = from.len(); let mid = |i: u32, a: usize| (boxes[i as usize].lo[a] + boxes[i as usize].hi[a]) * 0.5;
    let mut order: Vec<u32> = (0..n as u32).collect(); let mut nodes = vec![Node { lo: [0.0; 3], first: 0, hi: [0.0; 3], count: 0 }];
    let mut work = if n > 0 { vec![(0usize, 0usize, n, 0u32)] } else { vec![] };
    while let Some((node, lo, hi, deep)) = work.pop() {
        let (mut all, mut mids) = (Bx::NONE, Bx::NONE);
        for &t in &order[lo..hi] { all.add(&boxes[t as usize]); let c: V3 = std::array::from_fn(|a| mid(t, a)); mids.add(&Bx { lo: c, hi: c }); }
        nodes[node] = Node { lo: all.lo, first: lo as u32, hi: all.hi, count: (hi - lo) as u32 };
        if hi - lo <= LEAF { continue }
        let mut best = (all.half() * (hi - lo) as f32, usize::MAX, 0usize);
        let bin = |t: u32, a: usize| (((mid(t, a) - mids.lo[a]) * (BINS as f32 / (mids.hi[a] - mids.lo[a]) * 0.9999)) as usize).min(BINS - 1);
        // past this depth the shader's stack ends, so what is left is halved evenly
        if deep < 40 { for a in 0..3 {
            if !(mids.hi[a] - mids.lo[a] > 1e-6) { continue }
            let mut bins = [(Bx::NONE, 0u32); BINS];
            for &t in &order[lo..hi] { let b = &mut bins[bin(t, a)]; b.0.add(&boxes[t as usize]); b.1 += 1; }
            let mut right = [0f32; BINS]; let (mut g, mut m) = (Bx::NONE, 0);
            for c in (1..BINS).rev() { g.add(&bins[c].0); m += bins[c].1; right[c] = if m > 0 { g.half() * m as f32 } else { 0.0 }; }
            let (mut g, mut m) = (Bx::NONE, 0);
            for c in 0..BINS - 1 { g.add(&bins[c].0); m += bins[c].1; let cost = g.half() * m as f32 + right[c + 1] + all.half() * 0.5; if m > 0 && (m as usize) < hi - lo && cost < best.0 { best = (cost, a, c + 1); } }
        } }
        let mut cut = lo;
        if best.1 < 3 { let mut e = hi; while cut < e { if bin(order[cut], best.1) < best.2 { cut += 1 } else { e -= 1; order.swap(cut, e) } } }
        else if hi - lo <= 8 { continue }
        if cut <= lo || cut >= hi { cut = (lo + hi) / 2 }
        let kids = nodes.len(); (nodes[node].first, nodes[node].count) = (kids as u32, 0);
        nodes.extend([Node { lo: [0.0; 3], first: 0, hi: [0.0; 3], count: 0 }; 2]);
        work.push((kids, lo, cut, deep + 1)); work.push((kids + 1, cut, hi, deep + 1));
    }
    let tris = order.iter().map(|&t| {
        let (k, i) = from[t as usize]; let (m, g) = (layers[k as usize].0, layers[k as usize].1); let i = i as usize; let (t, nm) = (&m.tris[i], &m.normals[i]);
        Tri { p: [t[0], t[1], t[2]], look: m.looks.get(i).copied().unwrap_or(0) as u32, e: [t[3] - t[0], t[4] - t[1], t[5] - t[2]], group: sg::tag(m, g, i), f: [t[6] - t[0], t[7] - t[1], t[8] - t[2]], color: m.colors[i], n: [oct(&nm[0..3]), oct(&nm[3..6]), oct(&nm[6..9])], spare: 0 }
    }).collect();
    (nodes, tris)
}

// ---- whether the view is traced ---------------------------------------------------------------------------------------------------------------
static TRACING: AtomicU8 = AtomicU8::new(0);
static SLOW: AtomicBool = AtomicBool::new(false);
static ABLE: AtomicBool = AtomicBool::new(false);
/// Whether a view left still turns into the traced picture: by itself where the machine is quick enough, or as the page's button says.
pub fn tracing() -> bool { ABLE.load(Ordering::Relaxed) && match TRACING.load(Ordering::Relaxed) { 1 => true, 2 => false, _ => !SLOW.load(Ordering::Relaxed) } }
/// A machine found too slow for the traced picture stays without it; another card is another machine.
pub fn is_slow() -> bool { SLOW.load(Ordering::Relaxed) }
pub fn other_card() { SLOW.store(false, Ordering::Relaxed); }
pub fn set_tracing(on: bool) { TRACING.store(if on { 1 } else { 2 }, Ordering::Relaxed); }
/// Whether a GPU here can do it at all (known once a picture was drawn).
pub fn can_trace() -> bool { ABLE.load(Ordering::Relaxed) }
/// The setting that keeps the studio however slow it is (BACKPLANE_SOLID_STUDIO=on): pictures of it on a machine without a graphics card.
pub fn kept() -> bool { std::env::var("BACKPLANE_SOLID_STUDIO").is_ok_and(|v| v.trim() == "on") }
/// Samples a pixel gets; then nothing runs over the still picture.
pub const DONE: u32 = 256;
/// Whether the picture is worth showing again after this many samples.
pub fn worth_showing(n: u32) -> bool { matches!(n, 4 | 8 | 16) || n >= 32 && n % 32 == 0 }

#[derive(blade_macros::ShaderData)] struct DeepData { room: gpu::BufferPiece, leg: Leg, verts: gpu::BufferPiece, fades: gpu::BufferPiece, heat: gpu::BufferPiece }
#[derive(blade_macros::ShaderData)] struct PartData { room: gpu::BufferPiece, leg: Leg, verts: gpu::BufferPiece, fades: gpu::BufferPiece, heat: gpu::BufferPiece, relief: gpu::BufferPiece, shadow: gpu::TextureView, shadow_cmp: gpu::Sampler }
#[derive(blade_macros::ShaderData)] struct LastData { room: gpu::BufferPiece, shadow: gpu::TextureView, shadow_cmp: gpu::Sampler, light_tex: gpu::TextureView, face_tex: gpu::TextureView, depth_tex: gpu::TextureView, mirror_tex: gpu::TextureView, smooth_: gpu::Sampler }
#[derive(blade_macros::ShaderData)] struct TraceData { room: gpu::BufferPiece, leg: Leg, heat: gpu::BufferPiece, nodes: gpu::BufferPiece, tris: gpu::BufferPiece, sums: gpu::BufferPiece }
#[derive(blade_macros::ShaderData)] struct CleanData { room: gpu::BufferPiece, leg: Leg, sums: gpu::BufferPiece, wash_a: gpu::BufferPiece, wash_b: gpu::BufferPiece }
#[derive(blade_macros::ShaderData)] struct ShowData { room: gpu::BufferPiece, sums: gpu::BufferPiece, wash_a: gpu::BufferPiece, shown: gpu::BufferPiece }

const LIGHT: gpu::TextureFormat = gpu::TextureFormat::Rgba16Float;
const FACE: gpu::TextureFormat = gpu::TextureFormat::Rgba8Unorm;
type Tex = (gpu::Texture, gpu::TextureView);
/// The parts' own light before it is a picture: samples, and what they come to.
struct Film { light_ms: Tex, face_ms: Tex, depth: Tex, light: Tex, face: Tex }
struct Target { size: (u32, u32), full: Film, half: Film, out: Tex, read: gpu::Buffer }
struct Pipes { deep: gpu::RenderPipeline, opaque: gpu::RenderPipeline, depth: gpu::RenderPipeline, coat: gpu::RenderPipeline, fade: gpu::RenderPipeline, last: gpu::RenderPipeline, trace: gpu::ComputePipeline, clean: gpu::ComputePipeline, show: gpu::ComputePipeline }
/// What the shadow maps on hand are of: the layers, the side they are lit from, and the parts' fades.
type Cast = (Vec<usize>, f32, Vec<f32>);
struct Trace { id: u64, room: gpu::Buffer, heat: gpu::Buffer, nodes: gpu::Buffer, tris: gpu::Buffer, sums: gpu::Buffer, wash: [gpu::Buffer; 2], shown: gpu::Buffer, size: (u32, u32), count: u32, row: u32, rows: u32, took: f64 }
pub struct Studio {
    pipes: Pipes, room: gpu::Buffer, maps: gpu::Texture, layers: Vec<gpu::TextureView>, all: gpu::TextureView, cmp: gpu::Sampler, smooth: gpu::Sampler, fresh: bool,
    targets: Vec<Target>, cast: Option<Cast>, reaches: Vec<(Weak<Mesh>, Reach)>, /** corners and mirrors */ rich: bool, late: u32, trace: Option<Trace>, next: u64,
}
fn tex(ctx: &gpu::Context, format: gpu::TextureFormat, size: (u32, u32), samples: u32, usage: gpu::TextureUsage) -> Tex {
    let t = ctx.create_texture(gpu::TextureDesc { name: "", format, size: gpu::Extent { width: size.0, height: size.1, depth: 1 }, array_layer_count: 1, mip_level_count: 1, sample_count: samples, dimension: gpu::TextureDimension::D2, usage, external: None });
    (t, sg::view(ctx, t, format))
}
fn drop_tex(ctx: &gpu::Context, t: Tex) { ctx.destroy_texture_view(t.1); ctx.destroy_texture(t.0); }
fn film(ctx: &gpu::Context, size: (u32, u32)) -> Film {
    use gpu::TextureUsage as U;
    Film { light_ms: tex(ctx, LIGHT, size, SAMPLES, U::TARGET), face_ms: tex(ctx, FACE, size, SAMPLES, U::TARGET), depth: tex(ctx, DEPTH, size, SAMPLES, U::TARGET | U::RESOURCE), light: tex(ctx, LIGHT, size, 1, U::TARGET | U::RESOURCE), face: tex(ctx, FACE, size, 1, U::TARGET | U::RESOURCE) }
}
impl Film { fn all(&self) -> [Tex; 5] { [self.light_ms, self.face_ms, self.depth, self.light, self.face] } }
fn send(ctx: &gpu::Context, bytes: &[u8]) -> gpu::Buffer {
    let b = ctx.create_buffer(gpu::BufferDesc { name: "", size: bytes.len().max(16) as u64, memory: gpu::Memory::Upload });
    unsafe { std::ptr::copy_nonoverlapping(bytes.as_ptr(), b.data(), bytes.len()); }
    ctx.sync_buffer(b); b
}
fn pipes(ctx: &gpu::Context) -> Option<Pipes> {
    let moving = ctx.try_create_shader(gpu::ShaderDesc { source: concat!(include_str!("raystudio.wgsl"), include_str!("raystudio_moving.wgsl")) }).ok()?;
    let trace = ctx.try_create_shader(gpu::ShaderDesc { source: concat!(include_str!("raystudio.wgsl"), include_str!("raystudio_trace.wgsl")) }).ok()?;
    let (deep, part, last) = (<DeepData as gpu::ShaderData>::layout(), <PartData as gpu::ShaderData>::layout(), <LastData as gpu::ShaderData>::layout());
    use gpu::CompareFunction::{Equal, Greater, Less};
    let depth = |write: bool, compare| Some(gpu::DepthStencilState { format: DEPTH, depth_write_enabled: write, depth_compare: compare, stencil: Default::default(), bias: Default::default() });
    let flat = || gpu::PrimitiveState { topology: gpu::PrimitiveTopology::TriangleList, ..Default::default() };
    let many = || gpu::MultisampleState { sample_count: SAMPLES, ..Default::default() };
    let over = Some(gpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING); let (all, none) = (gpu::ColorWrites::default(), gpu::ColorWrites::empty());
    let draw = |state, blend, write_mask| ctx.create_render_pipeline(gpu::RenderPipelineDesc { name: "", data_layouts: &[&part], vertex: moving.at("vs_part"), vertex_fetches: &[], primitive: flat(), depth_stencil: state, fragment: Some(moving.at("fs_part")),
        color_targets: &[gpu::ColorTargetState { format: LIGHT, blend, write_mask }, gpu::ColorTargetState { format: FACE, blend, write_mask }], multisample_state: many() });
    let compute = |layout: &gpu::ShaderDataLayout, name| ctx.create_compute_pipeline(gpu::ComputePipelineDesc { name: "", data_layouts: &[layout], compute: trace.at(name) });
    Some(Pipes {
        deep: ctx.create_render_pipeline(gpu::RenderPipelineDesc { name: "", data_layouts: &[&deep], vertex: moving.at("vs_part"), vertex_fetches: &[], primitive: flat(), depth_stencil: depth(true, Less), fragment: Some(moving.at("fs_deep")), color_targets: &[], multisample_state: Default::default() }),
        opaque: draw(depth(true, Greater), None, all), depth: draw(depth(true, Greater), None, none), coat: draw(depth(false, Equal), over, all), fade: draw(depth(false, Greater), over, all),
        last: ctx.create_render_pipeline(gpu::RenderPipelineDesc { name: "", data_layouts: &[&last], vertex: moving.at("vs_all"), vertex_fetches: &[], primitive: flat(), depth_stencil: None, fragment: Some(moving.at("fs_last")), color_targets: &[gpu::ColorTargetState { format: FORMAT, blend: None, write_mask: all }], multisample_state: Default::default() }),
        trace: compute(&<TraceData as gpu::ShaderData>::layout(), "cs_trace"), clean: compute(&<CleanData as gpu::ShaderData>::layout(), "cs_clean"), show: compute(&<ShowData as gpu::ShaderData>::layout(), "cs_show"),
    })
}
/// The buffers a picture is made of (solid_gpu.rs keeps them).
pub struct Kit<'a> { pub ctx: &'a gpu::Context, pub encoder: &'a mut gpu::CommandEncoder, pub models: &'a [Model], pub fades: gpu::Buffer, pub fading: bool, pub heat: gpu::Buffer, pub relief: gpu::Buffer, pub upload: Option<(gpu::Buffer, Vec<(u64, gpu::Buffer, u64)>)> }

impl Studio {
    /// None where the shaders do not go, or the setting says no (BACKPLANE_SOLID_STUDIO=off).
    pub fn open(ctx: &gpu::Context) -> Option<Studio> {
        if std::env::var("BACKPLANE_SOLID_STUDIO").is_ok_and(|v| v.trim() == "off") { return None }
        let pipes = pipes(ctx)?;
        let maps = ctx.create_texture(gpu::TextureDesc { name: "", format: DEPTH, size: gpu::Extent { width: SIDE, height: SIDE, depth: 1 }, array_layer_count: SHADES as u32, mip_level_count: 1, sample_count: 1, dimension: gpu::TextureDimension::D2, usage: gpu::TextureUsage::TARGET | gpu::TextureUsage::RESOURCE, external: None });
        let layer = |from: u32, n: u32, dimension| ctx.create_texture_view(maps, gpu::TextureViewDesc { name: "", format: DEPTH, dimension, subresources: &gpu::TextureSubresources { base_array_layer: from, array_layer_count: std::num::NonZeroU32::new(n), ..Default::default() } });
        let layers = (0..SHADES as u32).map(|i| layer(i, 1, gpu::ViewDimension::D2)).collect(); let all = layer(0, SHADES as u32, gpu::ViewDimension::D2Array);
        let sampler = |compare| ctx.create_sampler(gpu::SamplerDesc { name: "", mag_filter: gpu::FilterMode::Linear, min_filter: gpu::FilterMode::Linear, compare, ..Default::default() });
        ABLE.store(true, Ordering::Relaxed);
        Some(Studio { pipes, room: ctx.create_buffer(gpu::BufferDesc { name: "", size: std::mem::size_of::<Room>() as u64, memory: gpu::Memory::Upload }), maps, layers, all, cmp: sampler(Some(gpu::CompareFunction::LessEqual)), smooth: sampler(None), fresh: true,
            targets: Vec::new(), cast: None, reaches: Vec::new(), rich: true, late: 0, trace: None, next: 0 })
    }
    fn reach(&mut self, layers: &[(&Arc<Mesh>, Option<u32>)]) -> Reach {
        self.reaches.retain(|r| r.0.strong_count() > 0);
        let mut all = Bx::NONE;
        for (m, _) in layers {
            let r = match self.reaches.iter().find(|r| Weak::as_ptr(&r.0) == Arc::as_ptr(m)) { Some(r) => r.1, None => { let r = reach_of(m); self.reaches.push((Arc::downgrade(m), r)); r } };
            all.add(&Bx { lo: r.low, hi: r.high });
        }
        if all.lo[0].is_finite() && all.hi[0].is_finite() { Reach { low: all.lo, high: all.hi } } else { Reach { low: [0.0; 3], high: [1.0; 3] } }
    }
    /// Where to go on when a picture took this long: a machine that cannot keep up loses the corners and the mirrors, then (false) the studio.
    /// Whether it gave up its costlier light to keep up.
    pub fn plainer(&self) -> bool { !self.rich }
    pub fn keeps_up(&mut self, ms: f64) -> bool {
        if kept() { return true }
        self.late = if ms > 90.0 { self.late + 1 } else { 0 };
        if self.late < 4 { return true }
        self.late = 0;
        std::mem::take(&mut self.rich)
    }
    fn target(&mut self, ctx: &gpu::Context, size: (u32, u32)) -> (usize, bool) {
        if let Some(i) = self.targets.iter().position(|t| t.size == size) { return (i, false) }
        if self.targets.len() >= 2 { let t = self.targets.remove(0); Self::drop_target(ctx, t); }
        let out = tex(ctx, FORMAT, size, 1, gpu::TextureUsage::TARGET | gpu::TextureUsage::COPY);
        self.targets.push(Target { size, full: film(ctx, size), half: film(ctx, ((size.0 / 2).max(1), (size.1 / 2).max(1))), out, read: ctx.create_buffer(gpu::BufferDesc { name: "", size: size.0 as u64 * size.1 as u64 * 4, memory: gpu::Memory::Upload }) });
        (self.targets.len() - 1, true)
    }
    fn drop_target(ctx: &gpu::Context, t: Target) { for x in t.full.all().into_iter().chain(t.half.all()).chain([t.out]) { drop_tex(ctx, x); } ctx.destroy_buffer(t.read); }
    /// The moving view's picture, begun: the buffer it will be in. The device is idle.
    pub fn draw(&mut self, kit: Kit, layers: &[(&Arc<Mesh>, Option<u32>)], fades: &[f32], cam: &Camera, w: usize, h: usize, back: &Backdrop, smoke: Option<&Smoke>) -> (gpu::SyncPoint, gpu::Buffer) {
        let Kit { ctx, encoder, models, fades: fbuf, fading, heat, relief, upload } = kit;
        let reach = self.reach(layers); let mut room = room(cam, w, h, back, reach); room.blur[2] = if self.rich { 1.0 } else { 0.0 };
        if let Some(s) = smoke { (room.smoke, room.burned) = (s.at, s.burned); }
        unsafe { *(self.room.data() as *mut Room) = room; } ctx.sync_buffer(self.room);
        let (at, made) = self.target(ctx, (w as u32, h as u32));
        let cast: Cast = (layers.iter().map(|l| Arc::as_ptr(l.0) as usize).collect(), room.lens[3], fades.to_vec());
        let shade = self.cast.as_ref() != Some(&cast); self.cast = Some(cast);
        encoder.start();
        if std::mem::take(&mut self.fresh) { encoder.init_texture(self.maps); }
        let t = &self.targets[at];
        if made { for x in t.full.all().into_iter().chain(t.half.all()).chain([t.out]) { encoder.init_texture(x.0); } }
        if let Some((s, copies)) = upload { let mut x = encoder.transfer("studio-upload"); for (off, dst, n) in copies { x.copy_buffer_to_buffer(gpu::BufferPiece { buffer: s, offset: off }, dst.into(), n); } }
        if shade { for i in 0..SHADES {
            let mut pass = encoder.render("studio-shadow", gpu::RenderTargetSet { colors: &[], depth_stencil: Some(gpu::RenderTarget { view: self.layers[i], init_op: gpu::InitOp::Clear(gpu::TextureColor::White), finish_op: gpu::FinishOp::Store }) });
            let mut p = pass.with(&self.pipes.deep);
            for m in models { if m.opaque > 0 { p.bind(0, &DeepData { room: self.room.into(), leg: Leg { what: 2, n: i as u32, ..Default::default() }, verts: m.verts.into(), fades: fbuf.into(), heat: heat.into() }); p.draw(0, m.opaque, 0, 1); } }
        } }
        let over = (room.eye[2] - room.size[2]) * room.lens[3] > 0.0;
        for (what, film) in [(1u32, &t.half), (0, &t.full)] {
            if what == 1 && !(self.rich && over) { continue }
            let clear = gpu::InitOp::Clear(gpu::TextureColor::TransparentBlack);
            let mut pass = encoder.render("studio", gpu::RenderTargetSet {
                colors: &[gpu::RenderTarget { view: film.light_ms.1, init_op: clear, finish_op: gpu::FinishOp::ResolveTo(film.light.1) }, gpu::RenderTarget { view: film.face_ms.1, init_op: clear, finish_op: gpu::FinishOp::ResolveTo(film.face.1) }],
                depth_stencil: Some(gpu::RenderTarget { view: film.depth.1, init_op: clear, finish_op: gpu::FinishOp::Store }) });
            let data = |m: &Model, only: u32| PartData { room: self.room.into(), leg: Leg { what, only, ..Default::default() }, verts: m.verts.into(), fades: fbuf.into(), heat: heat.into(), relief: relief.into(), shadow: self.all, shadow_cmp: self.cmp };
            { let mut p = pass.with(&self.pipes.opaque); for m in models { if m.opaque > 0 { p.bind(0, &data(m, 0)); p.draw(0, m.opaque, 0, 1); } } }
            for pipe in [&self.pipes.depth, &self.pipes.coat] { let mut p = pass.with(pipe); for m in models { if m.total > m.opaque { p.bind(0, &data(m, 0)); p.draw(m.opaque, m.total - m.opaque, 0, 1); } } }
            if fading { let mut p = pass.with(&self.pipes.fade); for m in models { p.bind(0, &data(m, 1)); p.draw(0, m.total, 0, 1); } }
        }
        {
            let mut pass = encoder.render("studio-last", gpu::RenderTargetSet { colors: &[gpu::RenderTarget { view: t.out.1, init_op: gpu::InitOp::DontCare, finish_op: gpu::FinishOp::Store }], depth_stencil: None });
            let mut p = pass.with(&self.pipes.last);
            p.bind(0, &LastData { room: self.room.into(), shadow: self.all, shadow_cmp: self.cmp, light_tex: t.full.light.1, face_tex: t.full.face.1, depth_tex: t.full.depth.1, mirror_tex: t.half.light.1, smooth_: self.smooth });
            p.draw(0, 3, 0, 1);
        }
        encoder.transfer("studio-read").copy_texture_to_buffer(t.out.0.into(), t.read.into(), t.size.0 * 4, gpu::Extent { width: t.size.0, height: t.size.1, depth: 1 });
        (ctx.submit(encoder), t.read)
    }

    fn end_trace(&mut self, ctx: &gpu::Context) { if let Some(t) = self.trace.take() { for b in [t.room, t.heat, t.nodes, t.tris, t.sums, t.wash[0], t.wash[1], t.shown] { ctx.destroy_buffer(b); } } }
    /// Begins the traced picture of the same view: what names it from here on. The device is idle.
    pub fn trace(&mut self, ctx: &gpu::Context, layers: &[(&Arc<Mesh>, Option<u32>)], (nodes, tris): &(Vec<Node>, Vec<Tri>), heat: &[f32], cam: &Camera, w: usize, h: usize, back: &Backdrop) -> u64 {
        self.end_trace(ctx);
        let reach = self.reach(layers); let room = room(cam, w, h, back, reach); let n = (w * h) as u64;
        let own = |size: u64| ctx.create_buffer(gpu::BufferDesc { name: "", size, memory: gpu::Memory::Device });
        self.next += 1;
        self.trace = Some(Trace { id: self.next, room: upload_one(ctx, &room), heat: send(ctx, bytemuck::cast_slice(heat)), nodes: send(ctx, bytemuck::cast_slice(nodes)), tris: send(ctx, bytemuck::cast_slice(tris)),
            sums: own(n * 32), wash: [own(n * 8), own(n * 8)], shown: ctx.create_buffer(gpu::BufferDesc { name: "", size: n * 4, memory: gpu::Memory::Upload }), size: (w as u32, h as u32), count: 0, row: 0, rows: 64, took: 0.0 });
        self.next
    }
    /// Traces some rows more, few enough that the screen's own frames get their turn: how many samples each pixel has when that finished one, 0 when not.
    /// None: it is no longer that picture's turn, or the GPU did not answer.
    pub fn trace_on(&mut self, ctx: &gpu::Context, encoder: &mut gpu::CommandEncoder, id: u64, wait: u32) -> Option<u32> {
        let t = self.trace.as_mut().filter(|t| t.id == id && t.count < DONE)?;
        let rows = t.rows.min(t.size.1 - t.row); let begun = std::time::Instant::now();
        encoder.start();
        { let mut pass = encoder.compute("studio-trace"); let mut p = pass.with(&self.pipes.trace);
            p.bind(0, &TraceData { room: t.room.into(), leg: Leg { corner: [0, t.row], count: t.count, ..Default::default() }, heat: t.heat.into(), nodes: t.nodes.into(), tris: t.tris.into(), sums: t.sums.into() });
            p.dispatch([t.size.0.div_ceil(8), rows.div_ceil(8), 1]); }
        let done = ctx.submit(encoder);
        if !ctx.wait_for(&done, wait) { return None }
        let ms = begun.elapsed().as_secs_f64() * 1000.0; t.took += ms;
        t.row += rows;
        t.rows = if ms < 8.0 { t.rows * 2 } else if ms > 25.0 { (t.rows / 2).max(8) } else { t.rows }.min(t.size.1.next_multiple_of(8));
        if t.row < t.size.1 { return Some(0) }
        t.row = 0; t.count += 1;
        // a machine this slow stays with the moving view, unless it was told to
        if t.count == 2 && t.took / 2.0 > 600.0 && TRACING.load(Ordering::Relaxed) == 0 && !kept() { SLOW.store(true, Ordering::Relaxed); return None }
        Some(t.count)
    }
    /// The traced picture so far, cleaned of its grain, begun: the buffer it will be in.
    pub fn trace_show(&mut self, ctx: &gpu::Context, encoder: &mut gpu::CommandEncoder, id: u64) -> Option<(gpu::SyncPoint, gpu::Buffer)> {
        let t = self.trace.as_ref().filter(|t| t.id == id && t.count > 0)?; let groups = [t.size.0.div_ceil(8), t.size.1.div_ceil(8), 1];
        encoder.start();
        for n in 0..5 { let mut pass = encoder.compute("studio-clean"); let mut p = pass.with(&self.pipes.clean);
            p.bind(0, &CleanData { room: t.room.into(), leg: Leg { n, count: t.count, ..Default::default() }, sums: t.sums.into(), wash_a: t.wash[0].into(), wash_b: t.wash[1].into() }); p.dispatch(groups); }
        { let mut pass = encoder.compute("studio-show"); let mut p = pass.with(&self.pipes.show);
            p.bind(0, &ShowData { room: t.room.into(), sums: t.sums.into(), wash_a: t.wash[0].into(), shown: t.shown.into() }); p.dispatch(groups); }
        Some((ctx.submit(encoder), t.shown))
    }
    /// The page is put away: what is large goes.
    /// Everything given back to the card, its shadow maps (64 MB) with it: for a card that draws without the studio from here on.
    pub fn close(mut self, ctx: &gpu::Context) {
        self.forget(ctx);
        for v in std::mem::take(&mut self.layers) { ctx.destroy_texture_view(v); }
        ctx.destroy_texture_view(self.all); ctx.destroy_texture(self.maps); ctx.destroy_buffer(self.room);
        ctx.destroy_sampler(self.cmp); ctx.destroy_sampler(self.smooth);
        let p = &mut self.pipes;
        for p in [&mut p.deep, &mut p.opaque, &mut p.depth, &mut p.coat, &mut p.fade, &mut p.last] { ctx.destroy_render_pipeline(p); }
        for p in [&mut p.trace, &mut p.clean, &mut p.show] { ctx.destroy_compute_pipeline(p); }
    }
    pub fn forget(&mut self, ctx: &gpu::Context) { self.end_trace(ctx); for t in std::mem::take(&mut self.targets) { Self::drop_target(ctx, t); } self.cast = None; }
}
fn upload_one(ctx: &gpu::Context, r: &Room) -> gpu::Buffer { send(ctx, bytemuck::bytes_of(r)) }

#[cfg(test)]
mod tests {
    use super::*;
    /// Boxes [low, high, colour, look], z up.
    fn boxes(list: &[(V3, V3, u32, u16)]) -> Arc<Mesh> {
        let (mut tris, mut normals, mut colors, mut looks) = (vec![], vec![], vec![], vec![]);
        for (lo, hi, color, look) in list {
            for a in 0..3 { for up in [false, true] {
                let (b, c) = ((a + 1) % 3, (a + 2) % 3); let mut n = [0f32; 3]; n[a] = if up { 1.0 } else { -1.0 };
                let at = |p: bool, q: bool| { let mut v = [0f32; 3]; v[a] = if up { hi[a] } else { lo[a] }; v[b] = if p { hi[b] } else { lo[b] }; v[c] = if q { hi[c] } else { lo[c] }; v };
                let (p, q, r, s) = (at(false, false), at(true, false), at(true, true), at(false, true));
                for [x, y, z] in if up { [[p, q, r], [p, r, s]] } else { [[p, r, q], [p, s, r]] } {
                    tris.push([x[0], x[1], x[2], y[0], y[1], y[2], z[0], z[1], z[2]]); normals.push([n[0], n[1], n[2], n[0], n[1], n[2], n[0], n[1], n[2]]); colors.push(*color); looks.push(*look);
                }
            } }
        }
        let groups = vec![0; tris.len()];
        Arc::new(Mesh { tris, normals, colors, groups, refs: vec![String::new()], looks, without: crate::viewers::solid::LeftOut::Nothing, center: [0.0, 0.0, 0.0], radius: 14.0 })
    }
    /// A plastic board with a black body and a tin can on it (looks: solid.rs `Mesh::looks`).
    fn scene() -> Arc<Mesh> { boxes(&[([-10.0, -8.0, -0.8], [10.0, 8.0, 0.8], 0x3f8a5a, 14 << 11 | 1 << 3), ([-5.0, -3.0, 0.8], [0.0, 3.0, 4.0], 0x303034, 19 << 11 | 3 << 3), ([3.0, -3.0, 0.8], [7.0, 3.0, 5.0], 0xc8c8cc, 8 << 11 | 4 << 8)]) }
    #[test] fn the_tree_has_every_triangle_once_and_inside_its_box() {
        let m = boxes(&(0..300).map(|i| { let (x, y) = ((i % 20) as f32, (i / 20) as f32); ([x, y, 0.0], [x + 0.6, y + 0.7, 0.5 + (i % 3) as f32], i, 0u16) }).collect::<Vec<_>>());
        let (nodes, tris) = pack(&[(&m, Some(0))]);
        assert_eq!(tris.len(), m.tris.len());
        let mut seen = vec![0u32; tris.len()]; let mut work = vec![0usize];
        while let Some(k) = work.pop() {
            let n = nodes[k];
            if n.count == 0 { for c in [n.first as usize, n.first as usize + 1] { for a in 0..3 { assert!(nodes[c].lo[a] >= n.lo[a] && nodes[c].hi[a] <= n.hi[a]); } work.push(c); } continue }
            for i in n.first..n.first + n.count { seen[i as usize] += 1; let t = &tris[i as usize]; for a in 0..3 { for v in [t.p[a], t.p[a] + t.e[a], t.p[a] + t.f[a]] { assert!(v >= n.lo[a] - 1e-4 && v <= n.hi[a] + 1e-4); } } }
        }
        assert!(seen.iter().all(|n| *n == 1));
        assert!(pack(&[]).1.is_empty());
    }
    #[test] fn the_backdrop_comes_out_as_the_setting_says() {
        for shown in [[20u8, 22, 26], [120, 130, 140], [230, 232, 236]] { let l = light_for(shown); assert!(l.iter().all(|v| v.is_finite() && *v >= 0.0) && l[0] <= l[2] + 1e-4, "{shown:?} {l:?}"); }
    }
    #[test] fn the_lamps_are_on_the_side_that_is_seen() {
        let m = scene(); let r = reach_of(&m); let mut cam = Camera::fitted(&m); let back = Backdrop::DARK;
        let over = cam.eye()[2] > 0.0; let one = room(&cam, 320, 200, &back, r); assert_eq!(one.lens[3], if over { 1.0 } else { -1.0 }); assert!(one.lamp_at[0][2] * one.lens[3] > 0.0);
        assert!(one.size[2] * one.lens[3] < 0.0, "the table is behind the board");
        cam.fwd = [0.0, 0.0, 1.0]; cam.right = [1.0, 0.0, 0.0]; cam.up = [0.0, 1.0, 0.0];
        let under = room(&cam, 320, 200, &back, r); assert!(under.lens[3] < 0.0 && under.lamp_at[0][2] < 0.0 && under.size[2] > 0.0);
        // all of the model is in every shadow map
        for i in 0..SHADES { for c in 0..8 { let p: V3 = std::array::from_fn(|k| if c >> k & 1 == 1 { r.high[k] } else { r.low[k] }); let at: V3 = std::array::from_fn(|k| (0..3).map(|j| one.shade_at[i][j][k] * p[j]).sum::<f32>() + one.shade_at[i][3][k]); assert!(at[0].abs() <= 1.0 && at[1].abs() <= 1.0 && (0.0..=1.0).contains(&at[2]), "{i} {at:?}"); } }
    }
    /// The shaders go, both pictures are drawn on this machine's GPU (or its software one), and they are of one view. STUDIO_SHOTS=<dir> keeps them.
    #[test] fn both_pictures_are_of_the_same_view() {
        let Some(mut g) = sg::Gpu::for_device(0, true) else { return };
        let mut s = g.studio_for_tests().expect("the studio's shaders go where the plain ones do"); s.rich = true;
        let m = scene(); let cam = Camera::fitted(&m); let (w, h) = (480usize, 320usize); let back = Backdrop::DARK; let layers = [(&m, Some(0))];
        g.put_studio(s);
        let moving = g.render_layers(&layers, &[1.0], &cam, w, h, &back).unwrap();
        let id = g.trace(&layers, &pack(&layers), &cam, w, h, &back).unwrap();
        let mut n = 0; while n < 24 { n = g.trace_on(id).expect("goes on").max(n); }
        let traced = g.trace_show(id, w, h).unwrap();
        if let Ok(dir) = std::env::var("STUDIO_SHOTS") { for (name, px) in [("moving", &moving), ("traced", &traced)] { let mut ppm = format!("P6 {w} {h} 255\n").into_bytes(); for p in px.chunks_exact(4) { ppm.extend([p[2], p[1], p[0]]); } std::fs::write(format!("{dir}/{name}.ppm"), ppm).unwrap(); } }
        let grey = |px: &[u8], x: usize, y: usize| { let mut sum = 0u32; for j in 0..20 { for i in 0..20 { let k = ((y + j) * w + x + i) * 4; sum += px[k] as u32 + px[k + 1] as u32 + px[k + 2] as u32; } } sum as f32 / 1200.0 };
        let mut off = 0f32; for y in 0..h / 20 { for x in 0..w / 20 { off += (grey(&moving, x * 20, y * 20) - grey(&traced, x * 20, y * 20)).abs(); } }
        off /= (w / 20 * (h / 20)) as f32;
        assert!(off < 14.0, "the traced picture is {off} grey levels from the moving one");
        assert!(moving.chunks_exact(4).all(|p| p[3] == 255) && traced.chunks_exact(4).all(|p| p[3] == 255));
        g.forget(); assert!(g.trace_on(id).is_none(), "a view put away is not traced on");
    }
}
