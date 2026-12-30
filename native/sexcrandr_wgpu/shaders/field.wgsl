// What a simulation says, as the colour of the surface itself: the board's heat, or the volts or the current of its
// copper. It takes the place of a surface's own colour before the light comes, so that the light, the shadows, the
// gloss and what is mirrored are the scene's. The numbers and the scale are the hub's.
// gbuffer.wgsl and pathtrace.wgsl are compiled with this in front of them; HeatLayer fills the group.

struct Field {
    inv    : mat4x4<f32>, // from the world to the assembly
    cells  : vec4<f32>,   // left and top of the cells, mm; their two pitches, mm
    board  : vec4<f32>,   // bottom and top faces, mm; how much of the map there is, 0 to 1; its kind: 1 heat, 2 copper
    size   : vec4<u32>,   // cells across and down; the part grid across and down
    start  : vec4<u32>,   // where in the numbers begin: the shades' count; the faces; the parts' rows; the part grid
};
@group(2) @binding(0) var<uniform> uField : Field;
@group(2) @binding(1) var<storage, read> fieldAt : array<f32>;

const LUMA : vec3<f32> = vec3<f32>(0.2126, 0.7152, 0.0722);

// A place on the scale, 0 to 1, as a surface's own colour.
fn fieldShade(way : f32) -> vec3<f32> {
    let last = uField.start.x - 1u;
    let q = clamp(way, 0.0, 1.0) * f32(last);
    let k = min(u32(q), last - 1u) * 3u;
    let a = vec3<f32>(fieldAt[k], fieldAt[k + 1u], fieldAt[k + 2u]);
    let b = vec3<f32>(fieldAt[k + 3u], fieldAt[k + 4u], fieldAt[k + 5u]);
    return mix(a, b, q - floor(min(q, f32(last) - 1.0)));
}

// The four cells round a point of a face. y: how much of them has a value (a cell under 0 has none).
fn fieldFace(p : vec2<f32>, side : u32) -> vec2<f32> {
    let last = vec2<f32>(uField.size.xy) - 1.0;
    let q = clamp((p - uField.cells.xy) / uField.cells.zw - 0.5, vec2<f32>(0.0), last);
    let a = vec2<u32>(q);
    let b = min(a + 1u, vec2<u32>(last));
    let f = q - vec2<f32>(a);
    let w = uField.size.x;
    let at = uField.start.y + side * w * uField.size.y;
    let v = vec4<f32>(fieldAt[at + a.y * w + a.x], fieldAt[at + a.y * w + b.x], fieldAt[at + b.y * w + a.x], fieldAt[at + b.y * w + b.x]);
    let g = vec4<f32>((1.0 - f.x) * (1.0 - f.y), f.x * (1.0 - f.y), (1.0 - f.x) * f.y, f.x * f.y) * step(vec4<f32>(0.0), v);
    let all = dot(g, vec4<f32>(1.0));
    return vec2<f32>(dot(g, v) / max(all, 1e-6), all);
}

// The row of the part that stands over a point on a side of the board (of copper: what the map says of it), -1 for none.
fn fieldPart(p : vec2<f32>, side : u32) -> i32 {
    let wide = vec2<f32>(uField.size.xy) * uField.cells.zw;
    let last = vec2<i32>(uField.size.zw) - 1;
    let q = vec2<u32>(clamp(vec2<i32>(floor((p - uField.cells.xy) / wide * vec2<f32>(uField.size.zw))), vec2<i32>(0), last));
    return i32(fieldAt[uField.start.w + (side * uField.size.w + q.y) * uField.size.z + q.x]);
}

// One layer of a part's cells, evenly from middle to middle.
fn fieldLayer(at : u32, n : vec2<u32>, q : vec2<f32>, k : u32) -> f32 {
    let a = vec2<u32>(q);
    let b = min(a + 1u, n - 1u);
    let f = q - vec2<f32>(a);
    let o = at + k * n.x * n.y;
    return mix(mix(fieldAt[o + a.y * n.x + a.x], fieldAt[o + a.y * n.x + b.x], f.x),
               mix(fieldAt[o + b.y * n.x + a.x], fieldAt[o + b.y * n.x + b.x], f.x), f.y);
}

// A part's own heat at a point of it: by its cells inside of its body, and along a lead from the body to the copper it
// is soldered to. A row holds the body's left, top, right and bottom, its height, whether it is on the back, how far its
// leads reach, its cells across and down, and where they begin.
fn fieldBody(p : vec3<f32>, side : u32, row : u32) -> f32 {
    let o = uField.start.z + row * 10u;
    let box = vec4<f32>(fieldAt[o], fieldAt[o + 1u], fieldAt[o + 2u], fieldAt[o + 3u]);
    let back = fieldAt[o + 5u] > 0.5;
    let up = select(p.y - uField.board.y, uField.board.x - p.y, back);
    // a lead's end on the other side of the board
    if (up < -0.02) { return fieldFace(p.xz, select(1u, 0u, back)).x; }
    let n = vec2<u32>(u32(fieldAt[o + 7u]), u32(fieldAt[o + 8u]));
    let at = u32(fieldAt[o + 9u]);
    let q = clamp((p.xz - box.xy) / max(box.zw - box.xy, vec2<f32>(1e-3)) * vec2<f32>(n) - 0.5, vec2<f32>(0.0), vec2<f32>(n - 1u));
    let l = clamp(up / fieldAt[o + 4u] * 6.0 - 0.5, 0.0, 5.0);
    let k = min(u32(l), 4u);
    let body = mix(fieldLayer(at, n, q, k), fieldLayer(at, n, q, k + 1u), l - f32(k));
    let off = length(max(max(box.xy - p.xz, p.xz - box.zw), vec2<f32>(0.0)));
    let lead = clamp((off - 0.15) / max(fieldAt[o + 6u], 0.3), 0.0, 1.0);
    if (lead <= 0.0) { return body; }
    return mix(body, fieldFace(p.xz, side).x, lead);
}

// Whether a simulation has taken the surfaces over.
fn fieldOn() -> bool { return uField.board.w > 0.5 && uField.board.z > 0.5; }

// rgb: the surface's colour by the map, a: how much of it is the map's.
fn mapped(world : vec3<f32>, normal : vec3<f32>, role : i32, base : vec3<f32>) -> vec4<f32> {
    if (uField.board.w < 0.5 || role > 4) { return vec4<f32>(0.0); }
    let p = (uField.inv * vec4<f32>(world, 1.0)).xyz * 1000.0;
    let side = select(1u, 0u, p.y > (uField.board.x + uField.board.y) * 0.5);
    // what the surface has of its own: print, copper and bands still show, by how light they are
    let own = sqrt(clamp(dot(base, LUMA), 0.0, 1.0));
    if (uField.board.w > 1.5) {
        // copper: what carries has the scale's colour, and the rest steps back
        let grey = vec3<f32>(dot(base, LUMA));
        let rest = mix(grey, base, 0.35) * 0.55;
        var c = vec2<f32>(0.0);
        var o = vec2<f32>(0.0);
        if (role < 2 || role == 4) {
            c = fieldFace(p.xz, side);
            // the other face's copper shows through the board, fainter; not through what is soldered on this one
            if (role < 2) { o = fieldFace(p.xz, 1u - side); }
        }
        var out = mix(rest, fieldShade(o.x) * 0.55 + 0.012, 0.8 * smoothstep(0.35, 0.65, o.y));
        out = mix(out, fieldShade(c.x), smoothstep(0.35, 0.65, c.y));
        if (role == 3) {
            // a part at fault is red and one past a limit amber, and one that feeds or draws keeps its own colour
            let say = fieldPart(p.xz, side);
            if (say == 1) { out = base; }
            if (say == 2) { out = vec3<f32>(0.90, 0.36, 0.03) * (0.35 + 0.8 * own); }
            if (say == 3) { out = vec3<f32>(0.80, 0.035, 0.03) * (0.35 + 0.8 * own); }
        }
        return vec4<f32>(out, uField.board.z);
    }
    var way = 0.0;
    if (role == 2) { way = mix(fieldFace(p.xz, 1u).x, fieldFace(p.xz, 0u).x, clamp((p.y - uField.board.x) / max(uField.board.y - uField.board.x, 1e-3), 0.0, 1.0)); }
    else {
        way = fieldFace(p.xz, side).x;
        if (role == 3) { let row = fieldPart(p.xz, side); if (row >= 0) { way = fieldBody(p, side, u32(row)); } }
    }
    return vec4<f32>(fieldShade(way) * (0.72 + 0.5 * own) + 0.02 * own * own, uField.board.z);
}

