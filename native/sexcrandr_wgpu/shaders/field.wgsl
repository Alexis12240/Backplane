// What a simulation says, as the colour of the surface itself: the board's heat, or the volts or the current of its
// copper. It takes the place of a surface's own colour before the light comes, so that the light, the shadows, the
// gloss and what is mirrored are the scene's. The numbers and the scale are the hub's.
// gbuffer.wgsl and pathtrace.wgsl are compiled with this in front of them; HeatLayer fills the group.

// How much light a lamp at full brightness gives, against its own colour in the studio's light. Not a measurement: the eye's
// range is far more than a screen's, and this is where it reads as lit.
const LAMP_LIGHT : f32 = 5.0;
// Lit from within, a coloured body gives off a deeper colour than it shows by day: the light has gone through it.
fn lampColour(c : vec3<f32>) -> vec3<f32> { return c * c / max(max(c.r, max(c.g, c.b)), 0.001); }

struct Field {
    inv    : mat4x4<f32>, // from the world to the assembly
    cells  : vec4<f32>,   // left and top of the cells, mm; their two pitches, mm
    board  : vec4<f32>,   // bottom and top faces, mm; how much of the map there is, 0 to 1; its kind: 1 heat, 2 copper
    size   : vec4<u32>,   // cells across and down; the part grid across and down
    start  : vec4<u32>,   // where in the numbers begin: the shades' count; the faces; the parts' rows; the part grid
    more   : vec4<u32>,   // where its shades begin; where its displays do; how many
};
// The one shown, and the one it takes the place of while the two change over.
struct Fields { told : array<Field, 2>, over : vec4<f32> }; // over.x: how far the change is, 0 to 1
@group(2) @binding(0) var<uniform> uFields : Fields;
@group(2) @binding(1) var<storage, read> fieldAt : array<f32>;

// The light of an organic display's dots (white), and its glass where none is lit.
const DOT_LIGHT : vec3<f32> = vec3<f32>(0.86, 0.94, 1.0);
// How much of a lamp's light a dot gives: read as white, and an edge that is half lit still as half.
const DOT_SHINE : f32 = 0.24;
const DOT_DARK : vec3<f32> = vec3<f32>(0.006, 0.006, 0.008);

const LUMA : vec3<f32> = vec3<f32>(0.2126, 0.7152, 0.0722);

// A place on the scale, 0 to 1, as a surface's own colour.
fn fieldShade(m : u32, way : f32) -> vec3<f32> {
    let last = uFields.told[m].start.x - 1u;
    let q = clamp(way, 0.0, 1.0) * f32(last);
    let k = uFields.told[m].more.x + min(u32(q), last - 1u) * 3u;
    let a = vec3<f32>(fieldAt[k], fieldAt[k + 1u], fieldAt[k + 2u]);
    let b = vec3<f32>(fieldAt[k + 3u], fieldAt[k + 4u], fieldAt[k + 5u]);
    return mix(a, b, q - floor(min(q, f32(last) - 1.0)));
}

// The four cells round a point of a face. y: how much of them has a value (a cell under 0 has none).
fn fieldFace(m : u32, p : vec2<f32>, side : u32) -> vec2<f32> {
    let last = vec2<f32>(uFields.told[m].size.xy) - 1.0;
    let q = clamp((p - uFields.told[m].cells.xy) / uFields.told[m].cells.zw - 0.5, vec2<f32>(0.0), last);
    let a = vec2<u32>(q);
    let b = min(a + 1u, vec2<u32>(last));
    let f = q - vec2<f32>(a);
    let w = uFields.told[m].size.x;
    let at = uFields.told[m].start.y + side * w * uFields.told[m].size.y;
    let v = vec4<f32>(fieldAt[at + a.y * w + a.x], fieldAt[at + a.y * w + b.x], fieldAt[at + b.y * w + a.x], fieldAt[at + b.y * w + b.x]);
    let g = vec4<f32>((1.0 - f.x) * (1.0 - f.y), f.x * (1.0 - f.y), (1.0 - f.x) * f.y, f.x * f.y) * step(vec4<f32>(0.0), v);
    let all = dot(g, vec4<f32>(1.0));
    return vec2<f32>(dot(g, v) / max(all, 1e-6), all);
}

// How far one step across and one down the picture go over what is drawn, in the world: dots smaller than that are averaged, or a number a moment on
// the glass cannot be read. Only a pass with neighbours can say; the path tracer averages by its samples.
var<private> stepAcross : vec3<f32> = vec3<f32>(0.0);
var<private> stepDown : vec3<f32> = vec3<f32>(0.0);

// What a display shows at a point of its glass: under 0 where there is none, and else how much of it is lit; y: how bright it is set.
fn fieldDot(m : u32, p : vec2<f32>, side : u32) -> vec2<f32> {
    var at = uFields.told[m].more.y;
    for (var i = 0u; i < uFields.told[m].more.z; i++) {
        let off = p - vec2<f32>(fieldAt[at], fieldAt[at + 1u]);
        let across = vec2<f32>(fieldAt[at + 2u], fieldAt[at + 3u]);
        let down = vec2<f32>(fieldAt[at + 4u], fieldAt[at + 5u]);
        let q = vec2<f32>(dot(off, across) / dot(across, across), dot(off, down) / dot(down, down));
        let n = vec2<u32>(u32(fieldAt[at + 7u]), u32(fieldAt[at + 8u]));
        if (all(q >= vec2<f32>(0.0)) && all(q < vec2<f32>(1.0)) && (fieldAt[at + 6u] > 0.5) == (side == 1u)) {
            let bright = (0.25 + 0.75 * fieldAt[at + 9u]) * step(1e-4, fieldAt[at + 9u]);
            if (bright <= 0.0) { return vec2<f32>(0.0); }
            let u = (uFields.told[m].inv * vec4<f32>(stepAcross, 0.0)).xz * 1000.0;
            let v = (uFields.told[m].inv * vec4<f32>(stepDown, 0.0)).xz * 1000.0;
            let qu = vec2<f32>(dot(u, across) / dot(across, across), dot(u, down) / dot(down, down));
            let qv = vec2<f32>(dot(v, across) / dot(across, across), dot(v, down) / dot(down, down));
            let still = dot(u, u) + dot(v, v) == 0.0;
            let tries = select(16u, 1u, still);
            var lit = 0u;
            for (var k = 0u; k < tries; k++) {
                let o = select((vec2<f32>(f32(k % 4u), f32(k / 4u)) + 0.5) / 4.0 - 0.5, vec2<f32>(0.0), still);
                let d = min(vec2<u32>(clamp(q + qu * o.x + qv * o.y, vec2<f32>(0.0), vec2<f32>(1.0)) * vec2<f32>(n)), n - 1u);
                lit += (u32(fieldAt[at + 10u + d.y * (n.x / 16u) + d.x / 16u]) >> (15u - d.x % 16u)) & 1u;
            }
            return vec2<f32>(f32(lit) / f32(tries), bright);
        }
        at += 10u + n.x / 16u * n.y;
    }
    return vec2<f32>(-1.0);
}
// The same for a surface: only what faces away from the board and stands off it is the glass.
fn dotBy(m : u32, world : vec3<f32>, normal : vec3<f32>, role : i32) -> vec2<f32> {
    if (uFields.told[m].more.z == 0u || role != 3) { return vec2<f32>(-1.0); }
    let p = (uFields.told[m].inv * vec4<f32>(world, 1.0)).xyz * 1000.0;
    let front = p.y > (uFields.told[m].board.x + uFields.told[m].board.y) * 0.5;
    let up = normalize((uFields.told[m].inv * vec4<f32>(normal, 0.0)).xyz).y * select(-1.0, 1.0, front);
    if (up < 0.9) { return vec2<f32>(-1.0); }
    return fieldDot(m, p.xz, select(1u, 0u, front));
}

// How bright the lamp at a point is, 0 to 1: a part whose light the circuit's current makes.
fn glowBy(m : u32, world : vec3<f32>, normal : vec3<f32>, role : i32) -> f32 {
    if (uFields.told[m].board.w < 1.5 || role != 3) { return 0.0; }
    let shown = dotBy(m, world, normal, role);
    if (shown.x >= 0.0) { return shown.x * shown.y * DOT_SHINE * uFields.told[m].board.z; }
    let p = (uFields.told[m].inv * vec4<f32>(world, 1.0)).xyz * 1000.0;
    let side = select(1u, 0u, p.y > (uFields.told[m].board.x + uFields.told[m].board.y) * 0.5);
    let say = fieldSays(m, p.xz, side);
    return select(0.0, (say - 4.0) * uFields.told[m].board.z, say >= 4.0 && say < 5.5);
}
fn fieldGlow(world : vec3<f32>, normal : vec3<f32>, role : i32) -> f32 {
    let t = uFields.over.x;
    let now = glowBy(0u, world, normal, role);
    if (t >= 1.0) { return now; }
    return mix(glowBy(1u, world, normal, role), now, t);
}

// The row of the part that stands over a point on a side of the board (of copper: what the map says of it), -1 for none.
fn fieldSays(m : u32, p : vec2<f32>, side : u32) -> f32 {
    let wide = vec2<f32>(uFields.told[m].size.xy) * uFields.told[m].cells.zw;
    let last = vec2<i32>(uFields.told[m].size.zw) - 1;
    let q = vec2<u32>(clamp(vec2<i32>(floor((p - uFields.told[m].cells.xy) / wide * vec2<f32>(uFields.told[m].size.zw))), vec2<i32>(0), last));
    return fieldAt[uFields.told[m].start.w + (side * uFields.told[m].size.w + q.y) * uFields.told[m].size.z + q.x];
}
fn fieldPart(m : u32, p : vec2<f32>, side : u32) -> i32 { return i32(floor(fieldSays(m, p, side))); }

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
fn fieldBody(m : u32, p : vec3<f32>, side : u32, row : u32) -> f32 {
    let o = uFields.told[m].start.z + row * 10u;
    let box = vec4<f32>(fieldAt[o], fieldAt[o + 1u], fieldAt[o + 2u], fieldAt[o + 3u]);
    let back = fieldAt[o + 5u] > 0.5;
    let up = select(p.y - uFields.told[m].board.y, uFields.told[m].board.x - p.y, back);
    // a lead's end on the other side of the board
    if (up < -0.02) { return fieldFace(m, p.xz, select(1u, 0u, back)).x; }
    let n = vec2<u32>(u32(fieldAt[o + 7u]), u32(fieldAt[o + 8u]));
    let at = u32(fieldAt[o + 9u]);
    let q = clamp((p.xz - box.xy) / max(box.zw - box.xy, vec2<f32>(1e-3)) * vec2<f32>(n) - 0.5, vec2<f32>(0.0), vec2<f32>(n - 1u));
    let l = clamp(up / fieldAt[o + 4u] * 6.0 - 0.5, 0.0, 5.0);
    let k = min(u32(l), 4u);
    let body = mix(fieldLayer(at, n, q, k), fieldLayer(at, n, q, k + 1u), l - f32(k));
    let off = length(max(max(box.xy - p.xz, p.xz - box.zw), vec2<f32>(0.0)));
    let lead = clamp((off - 0.15) / max(fieldAt[o + 6u], 0.3), 0.0, 1.0);
    if (lead <= 0.0) { return body; }
    return mix(body, fieldFace(m, p.xz, side).x, lead);
}

// The other face's, through the board: over a cell and a half, or the cells' own edges are seen, and the glass scatters it as much.
fn fieldThrough(m : u32, p : vec2<f32>, side : u32) -> vec2<f32> {
    let d = uFields.told[m].cells.zw * 0.75;
    var all = vec2<f32>(0.0);
    for (var i = 0u; i < 4u; i++) {
        let c = fieldFace(m, p + d * (vec2<f32>(f32(i & 1u), f32(i >> 1u)) * 2.0 - 1.0), side);
        all += vec2<f32>(c.x * c.y, c.y);
    }
    return vec2<f32>(all.x / max(all.y, 1e-6), all.y * 0.25);
}

// How much copper the board's own picture has where a face is drawn, under 0 where that is not known (a reflection). The map's cells are
// coarser than that picture: with it they only say which copper is coloured, and the track's edge is the drawn one.
var<private> copperHere : f32 = -1.0;
// How much of a surface the scale colours, from how much of the cells round it have a value.
fn colouredBy(cells : f32, role : i32) -> f32 {
    if (role < 2 && copperHere >= 0.0) { return smoothstep(0.0, 0.1, cells) * copperHere; }
    return smoothstep(0.35, 0.65, cells);
}

// Whether heat has taken the surfaces over: then a body's skin says how hot it is, and nothing is seen through it. Over a map of the copper
// the parts are as they are.
fn fieldOn() -> bool {
    let m = select(1u, 0u, uFields.over.x > 0.5);
    return uFields.told[m].board.w > 0.5 && uFields.told[m].board.w < 1.5 && uFields.told[m].board.z > 0.5;
}

// rgb: the surface's colour by the map, a: how much of it is the map's.
fn mappedBy(m : u32, world : vec3<f32>, normal : vec3<f32>, role : i32, base : vec3<f32>) -> vec4<f32> {
    if (uFields.told[m].board.w < 0.5 || role > 4) { return vec4<f32>(0.0); }
    let p = (uFields.told[m].inv * vec4<f32>(world, 1.0)).xyz * 1000.0;
    let side = select(1u, 0u, p.y > (uFields.told[m].board.x + uFields.told[m].board.y) * 0.5);
    // what the surface has of its own: print, copper and bands still show, by how light they are
    let own = sqrt(clamp(dot(base, LUMA), 0.0, 1.0));
    if (uFields.told[m].board.w > 1.5) {
        // copper: what carries has the scale's colour, and the rest steps back
        let grey = vec3<f32>(dot(base, LUMA));
        let rest = mix(grey, base, 0.35) * 0.55;
        var c = vec2<f32>(0.0);
        var o = vec2<f32>(0.0);
        if (role < 2 || role == 4) {
            c = fieldFace(m, p.xz, side);
            // the other face's copper shows through the board, fainter; not through what is soldered on this one
            if (role < 2) { o = fieldThrough(m, p.xz, 1u - side); }
        }
        var out = mix(rest, fieldShade(m, o.x) * 0.55 + 0.012, 0.8 * smoothstep(0.1, 0.9, o.y));
        out = mix(out, fieldShade(m, c.x), colouredBy(c.y, role));
        let shown = dotBy(m, world, normal, role);
        if (shown.x >= 0.0) { out = mix(DOT_DARK, DOT_LIGHT, min(1.0, shown.x * 4.0)); }
        else if (role == 3) {
            // a part at fault is red and one past a limit amber, and one that feeds or draws keeps its own colour
            let say = fieldPart(m, p.xz, side);
            if (say == 1 || say == 4) { out = base; }
            if (say == 6) { out = vec3<f32>(0.05, 0.42, 0.14) * (0.35 + 0.8 * own); }
            if (say == 2) { out = vec3<f32>(0.90, 0.36, 0.03) * (0.35 + 0.8 * own); }
            if (say == 3) { out = vec3<f32>(0.80, 0.035, 0.03) * (0.35 + 0.8 * own); }
        }
        return vec4<f32>(out, uFields.told[m].board.z);
    }
    var way = 0.0;
    if (role == 2) { way = mix(fieldFace(m, p.xz, 1u).x, fieldFace(m, p.xz, 0u).x, clamp((p.y - uFields.told[m].board.x) / max(uFields.told[m].board.y - uFields.told[m].board.x, 1e-3), 0.0, 1.0)); }
    else {
        way = fieldFace(m, p.xz, side).x;
        if (role == 3) { let row = fieldPart(m, p.xz, side); if (row >= 0) { way = fieldBody(m, p, side, u32(row)); } }
    }
    return vec4<f32>(fieldShade(m, way) * (0.72 + 0.5 * own) + 0.02 * own * own, uFields.told[m].board.z);
}

// How much of a metal is still one under the map. Heat paints everything over, and so do the scale's colours on copper and a part's fault;
// what a map of the copper only sets back, a shell or a pad that carries nothing, goes on looking like the metal it is.
fn metalBy(m : u32, world : vec3<f32>, role : i32) -> f32 {
    let on = uFields.told[m].board.z;
    if (uFields.told[m].board.w < 0.5 || role > 4) { return 1.0; }
    if (uFields.told[m].board.w < 1.5) { return 1.0 - on; }
    let p = (uFields.told[m].inv * vec4<f32>(world, 1.0)).xyz * 1000.0;
    let side = select(1u, 0u, p.y > (uFields.told[m].board.x + uFields.told[m].board.y) * 0.5);
    if (role == 3) {
        let say = fieldPart(m, p.xz, side);
        return select(1.0, 1.0 - on, say == 2 || say == 3 || say == 6);
    }
    if (role == 2) { return 1.0; }
    return 1.0 - on * colouredBy(fieldFace(m, p.xz, side).y, role);
}
fn metalLeft(world : vec3<f32>, role : i32, metal : f32) -> f32 {
    if (metal <= 0.0) { return 0.0; }
    let now = metalBy(0u, world, role);
    let t = uFields.over.x;
    if (t >= 1.0) { return metal * now; }
    return metal * mix(metalBy(1u, world, role), now, t);
}

// The surface's colour with the map's on it. A metal that is still one (left) keeps its own: dimmed, a mirror goes black.
fn painted(base : vec3<f32>, map : vec4<f32>, left : f32) -> vec3<f32> {
    return mix(base, map.rgb, map.a * (1.0 - smoothstep(0.5, 0.95, left)));
}

// The same, with what was shown before going as this comes.
fn mapped(world : vec3<f32>, normal : vec3<f32>, role : i32, base : vec3<f32>) -> vec4<f32> {
    let now = mappedBy(0u, world, normal, role, base);
    let t = uFields.over.x;
    if (t >= 1.0) { return now; }
    let was = mappedBy(1u, world, normal, role, base);
    let a = mix(was.a, now.a, t);
    return vec4<f32>(mix(was.rgb * was.a, now.rgb * now.a, t) / max(a, 1e-6), a);
}
