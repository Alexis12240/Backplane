//! Estimated temperature of a board's copper and laminate in steady state (docs/kicad-thermal.md): the heat of the parts and of the copper's
//! own loss spreads through the layers and leaves by both faces to the air. The board is cut into square cells, one node per copper layer
//! in each; the copper inside a cell is drawn four times finer, so a gap between two planes is a gap. Every answer is checked: what leaves
//! by the faces must be what was put in, within `LEAK`. Nothing here is measured, so every answer says what it assumes.
use super::copper::{self, barrel, map::{above, round_number}, pad_ring};
use super::copper_plane::{conjugate, oval, thin};
use super::formal::extract::Pcb;
use super::pcb3d::{geom::{self, Pt, Ring}, mesh, parse};
use serde_json::{json, Value};
use std::collections::HashMap;

/// Watts per metre and kelvin: copper foil, and the laminate along the board and through it (glass and epoxy).
const K_CU: f64 = 390.0;
const K_ALONG: f64 = 0.8;
const K_THROUGH: f64 = 0.3;
/// Joules to warm a cubic metre by a kelvin: copper, and the laminate (1850 kg/m³ at 1000 J/kgK).
const C_CU: f64 = 3.45e6;
const C_LAMINATE: f64 = 1.85e6;
/// Still air on a face, convection and radiation together, W/m²K; and the least and the most it is likely to be.
pub const STILL: f64 = 10.0;
pub const STILL_RANGE: (f64, f64) = (7.0, 15.0);
/// How far what leaves may be from what was put in, as a share of it.
pub const LEAK: f64 = 0.01;
/// How finely a cell's copper is drawn, and the most nodes a board is cut into.
const SUB: usize = 4;
const NODES: f64 = 120_000.0;
/// The finest cell, mm.
pub const FINEST: f64 = 0.1;
/// Copper on the wall of a plated hole, nm, as `kicad_copper` takes it.
const PLATING: f64 = 20_000.0;

/// Watts that enter at a point of a copper layer.
#[derive(Clone, Copy, Debug)]
pub struct Spot { pub layer: usize, pub at: Pt, pub watts: f64 }
/// A plated hole: copper of `area` mm² through the layers `l0` to `l1`.
pub struct Barrel { pub at: Pt, pub area: f64, pub l0: usize, pub l1: usize }
/// The board as the heat sees it, mm: its edge (cut-outs by even-odd), each layer's copper (each a ring, its holes on seams) and thickness,
/// and the way from the middle of each layer to the middle of the next.
pub struct Body { pub edge: Vec<Ring>, pub copper: Vec<Vec<Ring>>, pub thick: Vec<f64>, pub gaps: Vec<f64>, pub barrels: Vec<Barrel> }

/// The temperature over the air's: `rise[layer][y * nx + x]`, NaN where there is no board.
pub struct Field { pub x0: f64, pub y0: f64, pub pitch: f64, pub nx: usize, pub ny: usize, pub rise: Vec<Vec<f64>>, pub into: f64, pub out: f64 }

impl Field {
    pub fn hottest(&self) -> (f64, usize, Pt) {
        let mut top = (f64::MIN, 0, [0.0, 0.0]);
        for (l, r) in self.rise.iter().enumerate() { for (i, t) in r.iter().enumerate() { if *t > top.0 { top = (*t, l, self.centre(i)) } } }
        top
    }
    pub fn centre(&self, i: usize) -> Pt { [self.x0 + ((i % self.nx) as f64 + 0.5) * self.pitch, self.y0 + ((i / self.nx) as f64 + 0.5) * self.pitch] }
    /// The cell a point is in, if the board is there.
    pub fn cell(&self, p: Pt) -> Option<usize> {
        let (x, y) = (((p[0] - self.x0) / self.pitch).floor(), ((p[1] - self.y0) / self.pitch).floor());
        if x < 0.0 || y < 0.0 || x >= self.nx as f64 || y >= self.ny as f64 { return None }
        Some(y as usize * self.nx + x as usize).filter(|i| self.rise[0][*i].is_finite())
    }
}

/// The board of a file: `edge` from its Edge.Cuts, by the 3D view's reader.
pub fn body(b: &Pcb, edge: Vec<Ring>, warnings: &mut Vec<String>) -> Body {
    let (bd, mm) = (&b.model.board, |v: i128| v as f64 / 1e6);
    let (thick, gaps) = copper::layers(b, warnings);
    let mut copper: Vec<Vec<Ring>> = vec![vec![]; b.layers.len()];
    for t in &b.raw_tracks { copper[t.layer].push(geom::capsule([mm(t.a.x), mm(t.a.y)], [mm(t.b.x), mm(t.b.y)], mm(t.w))) }
    for f in &bd.fills { copper[f.layer].push(f.poly.iter().map(|p| [mm(p.x), mm(p.y)]).collect()) }
    for p in &b.pads { let q = &bd.pads[p.pad]; for l in q.l0..=q.l1 { copper[l].push(pad_ring(p)) } }
    let mut barrels = vec![];
    for (v, d) in bd.vias.iter().zip(&b.drills) {
        let at = [mm(v.c.x), mm(v.c.y)];
        for l in v.l0..=v.l1 { copper[l].push(oval(at, mm(v.dia), mm(v.dia), 0.0)) }
        if *d > 0 { barrels.push(Barrel { at, area: barrel(*d as f64, PLATING) / 1e12, l0: v.l0, l1: v.l1 }) }
    }
    Body { edge, copper, thick: thick.iter().map(|t| t / 1e6).collect(), gaps: gaps.iter().map(|g| g / 1e6).collect(), barrels }
}

/// Points spread evenly over a ring, about `step` apart: at least its middle.
pub fn spread(r: &Ring, step: f64) -> Vec<Pt> {
    let Some((x0, y0, x1, y1)) = geom::bounds(std::slice::from_ref(r)) else { return vec![] };
    let (nx, ny) = (((x1 - x0) / step).ceil().clamp(1.0, 200.0) as usize, ((y1 - y0) / step).ceil().clamp(1.0, 200.0) as usize);
    let (dx, dy) = ((x1 - x0) / nx as f64, (y1 - y0) / ny as f64);
    let mut out = vec![];
    for j in 0..ny { let y = y0 + (j as f64 + 0.5) * dy; for (a, b) in spans(std::slice::from_ref(r), y) { for i in 0..nx { let x = x0 + (i as f64 + 0.5) * dx; if a <= x && x < b { out.push([x, y]) } } } }
    if out.is_empty() { out.push([(x0 + x1) / 2.0, (y0 + y1) / 2.0]) }
    out
}
/// Where the line at `y` is inside the rings, by even-odd.
fn spans(rs: &[Ring], y: f64) -> Vec<(f64, f64)> {
    let mut xs: Vec<f64> = vec![];
    for r in rs { for i in 0..r.len() {
        let (a, b) = (r[i], r[(i + 1) % r.len()]);
        if (a[1] <= y) != (b[1] <= y) { xs.push(a[0] + (y - a[1]) / (b[1] - a[1]) * (b[0] - a[0])) }
    } }
    xs.sort_by(f64::total_cmp);
    xs.chunks_exact(2).map(|c| (c[0], c[1])).collect()
}

/// The fine drawing: which of its squares lie in the rings.
struct Fine { x0: f64, y0: f64, d: f64, nx: usize, ny: usize }
impl Fine {
    fn draw(&self, rs: &[Ring], on: &mut [bool]) {
        let Some((_, y0, _, y1)) = geom::bounds(rs) else { return };
        let row = |y: f64| ((y - self.y0) / self.d - 0.5).ceil().clamp(0.0, self.ny as f64) as usize;
        let col = |x: f64| ((x - self.x0) / self.d - 0.5).ceil().clamp(0.0, self.nx as f64) as usize;
        for j in row(y0)..row(y1) { for (a, b) in spans(rs, self.y0 + (j as f64 + 0.5) * self.d) { on[j * self.nx + col(a)..j * self.nx + col(b).max(col(a))].fill(true) } }
    }
}

/// The cell that cuts a board of this size into about as many nodes as it may have, and never coarser than 2 mm.
pub fn pitch(b: &Body) -> f64 {
    let area = geom::area(&geom::even_odd(&b.edge));
    (area * b.copper.len() as f64 / NODES).sqrt().clamp(FINEST, 2.0)
}

/// The board cut into cells: the ways the heat has between the nodes (`air` is the last, and the coldest), W/K, and what each node takes to warm, J/K.
struct Cut { f: Field, g: Vec<(usize, usize, f64)>, air: usize, holds: Vec<f64> }

fn cut(b: &Body, h: f64, pitch: f64) -> Result<Cut, String> {
    let (x0, y0, x1, y1) = geom::bounds(&b.edge).ok_or("the board has no edge")?;
    let size = |d: f64| ((d / pitch - 1e-6).ceil() as usize).max(1);
    let (nx, ny, nl) = (size(x1 - x0), size(y1 - y0), b.copper.len());
    if nx * ny * nl > 8_000_000 { return Err("the board is too big to work out its temperature".into()) }
    let fine = Fine { x0, y0, d: pitch / SUB as f64, nx: nx * SUB, ny: ny * SUB };
    let (n, m) = (nx * ny, fine.nx * fine.ny);
    let mut laminate = vec![false; m];
    fine.draw(&b.edge, &mut laminate);
    // each cell's share of board; the cells with any are the nodes
    let mut share = vec![0.0; n];
    for (k, _) in laminate.iter().enumerate().filter(|p| *p.1) { share[k / fine.nx / SUB * nx + k % fine.nx / SUB] += 1.0 / (SUB * SUB) as f64 }
    let node = |l: usize, c: usize| l * n + c;
    let air = nl * n;
    let mut g: Vec<(usize, usize, f64)> = vec![];
    let mut holds = vec![0.0; air];
    let cell = pitch * 1e-3;
    let gap = |l: usize| b.gaps.get(l).copied().unwrap_or(0.0);
    for l in 0..nl {
        let mut metal = vec![false; m];
        for r in &b.copper[l] { fine.draw(std::slice::from_ref(r), &mut metal) }
        // W/K from side to side of a square of this layer: its foil, and half of the laminate on each of its sides
        let half = 1e-3 * (if l > 0 { gap(l - 1) / 2.0 } else { 0.0 } + gap(l) / 2.0).max(1e-3);
        let bare = K_ALONG * half;
        let foil = bare + K_CU * 1e-3 * b.thick[l];
        let square = |k: usize| if !laminate[k] { 0.0 } else if metal[k] { foil } else { bare };
        let dot = (cell / SUB as f64).powi(2);
        for k in (0..m).filter(|k| laminate[*k]) { holds[node(l, k / fine.nx / SUB * nx + k % fine.nx / SUB)] += dot * (C_LAMINATE * half + if metal[k] { C_CU * 1e-3 * b.thick[l] } else { 0.0 }) }
        // between two cells: each fine row from middle to middle in series, the rows side by side
        let link = |c: usize, along: usize, across: usize| -> f64 {
            let from = (c / nx * SUB) * fine.nx + c % nx * SUB;
            (0..SUB).map(|row| {
                let r: f64 = (SUB / 2..SUB + SUB / 2).map(|i| 1.0 / square(from + row * across + i * along)).sum();
                if r.is_finite() { 1.0 / r } else { 0.0 }
            }).sum()
        };
        for c in 0..n {
            if share[c] == 0.0 { continue }
            if c % nx + 1 < nx && share[c + 1] > 0.0 { let s = link(c, 1, fine.nx); if s > 0.0 { g.push((node(l, c), node(l, c + 1), s)) } }
            if c + nx < n && share[c + nx] > 0.0 { let s = link(c, fine.nx, 1); if s > 0.0 { g.push((node(l, c), node(l, c + nx), s)) } }
            let area = share[c] * cell * cell;
            if l + 1 < nl { g.push((node(l, c), node(l + 1, c), K_THROUGH * area / (gap(l).max(1e-3) * 1e-3))) }
            for _ in 0..(l == 0) as usize + (l + 1 == nl) as usize { g.push((node(l, c), air, h * area)) }
        }
    }
    let f = Field { x0, y0, pitch, nx, ny, rise: vec![share.iter().map(|s| if *s > 0.0 { 0.0 } else { f64::NAN }).collect(); nl], into: 0.0, out: 0.0 };
    for v in &b.barrels {
        let Some(c) = f.cell(v.at) else { continue };
        for l in v.l0..v.l1 { g.push((node(l, c), node(l + 1, c), K_CU * v.area * 1e-6 / (gap(l).max(1e-3) * 1e-3))) }
    }
    Ok(Cut { f, g, air, holds })
}

impl Cut {
    /// The watts of each node.
    fn heat(&self, spots: &[Spot]) -> Result<HashMap<usize, f64>, String> {
        let (f, n) = (&self.f, self.f.nx * self.f.ny);
        let mut heat: HashMap<usize, f64> = HashMap::new();
        for s in spots.iter().filter(|s| s.watts > 0.0) {
            // copper that reaches past the board's edge heats the nearest of the board
            let c = f.cell(s.at).or_else(|| {
                let d = |i: usize| { let p = f.centre(i); (p[0] - s.at[0]).hypot(p[1] - s.at[1]) };
                (0..n).filter(|i| f.rise[0][*i].is_finite()).min_by(|a, b| d(*a).total_cmp(&d(*b)))
            }).ok_or("the board is thinner than a cell")?;
            *heat.entry(s.layer * n + c).or_default() += s.watts;
        }
        Ok(heat)
    }
    /// The watts that leave by the faces with the nodes `t` over the air.
    fn leaves(&self, t: &[f64]) -> f64 { self.g.iter().filter(|e| e.1 == self.air).map(|e| e.2 * t[e.0]).sum() }
    fn field(&self, t: &[f64], into: f64) -> Field {
        let f = &self.f;
        let n = f.nx * f.ny;
        let rise = f.rise.iter().enumerate().map(|(l, r)| r.iter().enumerate().map(|(c, v)| if v.is_finite() { t[l * n + c] } else { f64::NAN }).collect()).collect();
        Field { rise, into, out: self.leaves(t), ..*f }
    }
}

/// The rise over the air with these `spots`, both faces giving `h` W/m²K, in cells of `pitch` mm.
pub fn solve(b: &Body, spots: &[Spot], h: f64, pitch: f64) -> Result<Field, String> {
    let c = cut(b, h, pitch)?;
    let into: f64 = spots.iter().map(|s| s.watts).sum();
    let mut t = vec![0.0; c.air + 1];
    if into > 0.0 { conjugate(c.air + 1, &c.g, c.air, &c.heat(spots)?, 1e-8, &mut t).map_err(|_| "the board's temperature did not settle")? }
    let f = c.field(&t, into);
    // `!(<=)`: also when either is not a number
    if !((f.into - f.out).abs() <= f.into * LEAK) { return Err(format!("the heat does not balance: {:.4} W in, {:.4} W out; please report this board", f.into, f.out)) }
    Ok(f)
}

/// The board at each of `at` (seconds, rising) after the `spots` start, from all of it at the air's temperature. `parts` is what the parts
/// themselves take to warm, J/K in place of watts, at the pads they warm through. Between two instants one step
/// is taken whole and again in halves, and the two together cancel the step's own first error. What the board has taken in must be what it holds
/// and what it has given off, within `LEAK`.
pub fn march(b: &Body, spots: &[Spot], parts: &[Spot], h: f64, pitch: f64, at: &[f64]) -> Result<Vec<Field>, String> {
    let mut c = cut(b, h, pitch)?;
    let into: f64 = spots.iter().map(|s| s.watts).sum();
    let heat = c.heat(spots)?;
    for (i, w) in c.heat(parts)? { c.holds[i] += w }
    // a step back in time is a network too: each node also leaks what it holds, and is given what it held
    let step = |t: &[f64], dt: f64| -> Result<Vec<f64>, String> {
        let (mut g, mut q) = (c.g.clone(), heat.clone());
        for (i, w) in c.holds.iter().enumerate().filter(|w| *w.1 > 0.0) { g.push((i, c.air, w / dt)); if t[i] != 0.0 { *q.entry(i).or_default() += w / dt * t[i] } }
        let mut x = t.to_vec();
        if !q.is_empty() { conjugate(c.air + 1, &g, c.air, &q, 1e-9, &mut x).map_err(|_| "the board's temperature did not settle")? }
        Ok(x)
    };
    let (mut t, mut now, mut gone, mut out) = (vec![0.0; c.air + 1], 0.0, 0.0, vec![]);
    for &then in at {
        let dt = then - now;
        if dt > 0.0 {
            let whole = step(&t, dt)?;
            let half = step(&t, dt / 2.0)?;
            let two = step(&half, dt / 2.0)?;
            gone += (c.leaves(&half) + c.leaves(&two)) * dt - c.leaves(&whole) * dt;
            t = two.iter().zip(&whole).map(|(a, b)| 2.0 * a - b).collect();
            now = then;
        }
        let kept: f64 = c.holds.iter().zip(&t).map(|(w, t)| w * t).sum();
        if !((into * now - kept - gone).abs() <= into * now * LEAK) { return Err(format!("the heat does not balance after {now:.1} s: {:.4} J in, {kept:.4} J held, {gone:.4} J out; please report this board", into * now)) }
        out.push(c.field(&t, into));
    }
    Ok(out)
}

// ---- the question and its answer

/// What `mgmt.power.map` calls this map.
pub const KIND: &str = "temperature";
/// Low to high, on the dark ground and on the light one, and how much of the board shows through.
const COLOURS: [[u32; 9]; 2] = [[0x420a68, 0x6a176e, 0x932667, 0xbc3754, 0xdd513a, 0xf37819, 0xfca50a, 0xf6d746, 0xfcffa4], [0xffffcc, 0xffeda0, 0xfed976, 0xfeb24c, 0xfd8d3c, 0xfc4e2a, 0xe31a1c, 0xbd0026, 0x800026]];
const OPACITY: f64 = 0.72;
/// The most steps of colour, the names an answer lists, and the numbers a map may have before its outlines are drawn coarser.
const STEPS: f64 = 9.0;
const LISTED: usize = 12;
const MOST: usize = 60_000;
/// How much halving the cells may move the hottest point's rise before the answer warns.
const ROUGH: f64 = 0.05;

/// The heat: each part's watts, the copper's own loss, and what has no watts to count (parts and nets, by name).
#[derive(Default)]
pub struct Ask { pub ambient_c: Option<f64>, pub parts: Vec<(String, f64)>, pub copper: Vec<Spot>, pub left_out: Vec<String> }

/// A part's watts, spread over the copper of its pads on the board's two faces.
pub fn part_spots(b: &Pcb, name: &str, watts: f64) -> Option<Vec<Spot>> {
    let last = b.layers.len() - 1;
    let mut at: Vec<(usize, Pt, f64)> = vec![]; // layer, point, mm²
    for p in b.pads.iter().filter(|p| p.name.rsplit_once('.').is_some_and(|n| n.0 == name)) {
        let (q, ring) = (&b.model.board.pads[p.pad], pad_ring(p));
        let (points, area) = (spread(&ring, 0.1), geom::area2(&ring).abs() / 2.0);
        for l in [0, last].into_iter().filter(|l| q.l0 <= *l && *l <= q.l1) { at.extend(points.iter().map(|x| (l, *x, area / points.len() as f64))) }
    }
    let all: f64 = at.iter().map(|a| a.2).sum();
    (all > 0.0).then(|| at.into_iter().map(|(layer, at, a)| Spot { layer, at, watts: watts * a / all }).collect())
}
fn tenth(v: f64) -> f64 { (v * 10.0).round() / 10.0 }
fn milli(v: f64) -> f64 { (v * 1e3).round() / 1e3 + 0.0 }

/// What the panel says of the board's temperature, and its map. Without the air's temperature, or without any watts, there is no number.
pub fn answer(file: &[u8], b: &Pcb, ask: &Ask) -> (Value, Option<Value>) {
    let mut missing = vec![];
    if ask.ambient_c.is_none() { missing.push("ambient") }
    if ask.parts.iter().all(|p| p.1 <= 0.0) && ask.copper.is_empty() { missing.push("power") }
    let (Some(air), true) = (ask.ambient_c, missing.is_empty()) else { return (json!({"status": "missing_data", "missing": missing}), None) };
    match work(file, b, ask, air) { Ok((v, m)) => (v, Some(m)), Err(e) => (json!({"status": "error", "reason": e}), None) }
}

fn work(file: &[u8], b: &Pcb, ask: &Ask, air: f64) -> Result<(Value, Value), String> {
    let edge = geom::flat(&mesh::outline(&parse::board(file)?).0);
    let mut warnings = vec![];
    let body = body(b, edge, &mut warnings);
    let (mut spots, mut left_out, mut parts) = (ask.copper.clone(), ask.left_out.clone(), vec![]);
    for (name, w) in &ask.parts {
        match part_spots(b, name, *w) { Some(s) => { parts.push((name, s.clone())); spots.extend(s) } None => left_out.push(name.clone()) }
    }
    let given: f64 = spots.iter().map(|s| s.watts).sum();
    if given <= 0.0 { return Err("none of the parts with watts has a pad on the board".into()) }
    // once coarse and once at half the cell: how far the two are apart says how far the cells matter
    let fine = pitch(&body);
    let (coarse, f) = (solve(&body, &spots, STILL, fine * 2.0)?, solve(&body, &spots, STILL, fine)?);
    let (rise, layer, at) = f.hottest();
    let moved = (coarse.hottest().0 / rise - 1.0).abs();
    if moved > ROUGH { warnings.push(format!("the hottest point moves {:.0} % when the cells are halved: its temperature is rough", moved * 100.0)) }
    // the air cools the more the better: the ends of what still air is likely to do, by the coarse cells' own ratio
    let end = |h: f64| -> Result<f64, String> { Ok(air + rise * solve(&body, &spots, h, fine * 2.0)?.hottest().0 / coarse.hottest().0) };
    let range = [end(STILL_RANGE.1)?, end(STILL_RANGE.0)?];
    let more = left_out.len().saturating_sub(LISTED);
    left_out.truncate(LISTED);
    let v = json!({"status": "estimated", "ambient_c": air, "hottest_c": tenth(air + rise), "range_c": range.map(tenth), "at": at.map(milli), "layer": b.layers[layer],
        "cooling_w_m2k": STILL, "cooling_range": [STILL_RANGE.0, STILL_RANGE.1],
        "parts_w": milli(given - ask.copper.iter().map(|s| s.watts).sum::<f64>()), "copper_w": milli(ask.copper.iter().map(|s| s.watts).sum()),
        "in_w": milli(f.into), "out_w": milli(f.out), "balance_pct": (f.out / given - 1.0).abs() * 100.0, "cell_mm": milli(fine), "mesh_change_pct": tenth(moved * 100.0),
        "left_out": left_out, "left_out_more": more, "warnings": warnings});
    let warm: Vec<(&String, Pt, f64)> = parts.iter().map(|(name, s)| {
        let w: f64 = s.iter().map(|s| s.watts).sum();
        let mean = |of: &dyn Fn(&Spot) -> f64| if w > 0.0 { s.iter().map(|s| of(s) * s.watts).sum::<f64>() / w } else { s.iter().map(of).sum::<f64>() / s.len() as f64 };
        (*name, [mean(&|s| s.at[0]), mean(&|s| s.at[1])], air + mean(&|s| f.cell(s.at).map_or(rise, |c| f.rise[s.layer][c])))
    }).collect();
    Ok((v, draw(&f, &body.edge, &b.layers, air, &warm)))
}

/// The temperature of the two faces as the clients take a map (kicad/copper_map.rs): bands of colour, each only its own part of the board, so that
/// they can be painted thin enough to see the board through (`opacity`); the marks are the parts, by the mean under their pads, and the hottest point.
fn draw(f: &Field, edge: &[Ring], names: &[String], air: f64, parts: &[(&String, Pt, f64)]) -> Value {
    let (top, layer, at) = f.hottest();
    let faces: Vec<usize> = if names.len() > 1 { vec![0, names.len() - 1] } else { vec![0] };
    let low = air + faces.iter().flat_map(|l| &f.rise[*l]).copied().filter(|v| v.is_finite()).fold(f64::MAX, f64::min);
    let high = air + top;
    let by = round_number((high - low).max(0.1) / (STEPS - 1.0), true);
    let first = (low / by).floor();
    let at_c: Vec<f64> = (0..=STEPS as usize).map(|i| ((first + i as f64) * by * 1e6).round() / 1e6).take_while(|t| *t < high).collect();
    let um = |v: f64| (v * 1000.0).round() as i64;
    // the corners of the cells, one row of cells further than the board so that its own edge is what cuts the bands
    let (w, h) = (f.nx + 3, f.ny + 3);
    let pts: Vec<Pt> = (0..w * h).map(|i| [f.x0 + ((i % w) as f64 - 1.0) * f.pitch, f.y0 + ((i / w) as f64 - 1.0) * f.pitch]).collect();
    let mut layers = vec![];
    for l in faces {
        let mut v: Vec<f64> = (0..w * h).map(|i| {
            let (x, y) = (i % w, i / w);
            let near = [(x.wrapping_sub(2), y.wrapping_sub(2)), (x.wrapping_sub(1), y.wrapping_sub(2)), (x.wrapping_sub(2), y.wrapping_sub(1)), (x.wrapping_sub(1), y.wrapping_sub(1))];
            mean(near.into_iter().filter(|c| c.0 < f.nx && c.1 < f.ny).map(|c| air + f.rise[l][c.1 * f.nx + c.0]))
        }).collect();
        let bare = v.clone();
        for (i, v) in v.iter_mut().enumerate().filter(|v| !v.1.is_finite()) {
            let (x, y) = ((i % w) as i64, (i / w) as i64);
            *v = mean((-1..=1).flat_map(|dy| (-1..=1).map(move |dx| (x + dx, y + dy))).filter(|c| (0..w as i64).contains(&c.0) && (0..h as i64).contains(&c.1)).map(|c| bare[c.1 as usize * w + c.0 as usize]));
        }
        let tris: Vec<[u32; 3]> = (0..(w - 1) * (h - 1)).flat_map(|c| { let i = (c / (w - 1) * w + c % (w - 1)) as u32; let w = w as u32; [[i, i + 1, i + w + 1], [i, i + w + 1, i + w]] }).filter(|t| t.iter().all(|i| v[*i as usize].is_finite())).collect();
        let on = vec![true; tris.len()];
        let mut slack = f.pitch / 8.0;
        let steps = loop {
            let over: Vec<Vec<Ring>> = at_c.iter().enumerate().map(|(k, t)| above(&pts, &tris, &v, &on, if k == 0 { f64::NEG_INFINITY } else { *t }).iter().map(|r| thin(r, slack)).filter(|r| r.len() > 2).collect()).collect();
            let bands: Vec<Vec<Ring>> = (0..over.len()).map(|k| {
                let mut band = over[k].clone();
                // the next step's outlines turned the other way cut it out
                if let Some(next) = over.get(k + 1) { band.extend(next.iter().map(|r| r.iter().rev().copied().collect())) }
                geom::flat(&geom::intersect(&band, edge))
            }).collect();
            if bands.iter().flatten().map(|r| r.len() * 2).sum::<usize>() <= MOST || slack > 1.0 { break bands }
            slack *= 2.0;
        };
        layers.push(json!({"layer": bp_kicad_core::board::layer_id(&names[l]), "name": names[l],
            "steps": steps.iter().enumerate().filter(|s| !s.1.is_empty()).map(|(k, rs)| json!([k, rs.iter().map(|r| r.iter().flat_map(|p| [um(p[0]), um(p[1])]).collect::<Vec<_>>()).collect::<Vec<_>>()])).collect::<Vec<_>>()}));
    }
    let mut marks: Vec<Value> = parts.iter().map(|(name, p, c)| json!({"at": p.map(um), "pad": name, "celsius": tenth(*c)})).collect();
    marks.push(json!({"at": at.map(um), "peak": tenth(high), "layer": bp_kicad_core::board::layer_id(&names[layer])}));
    let pick = |c: [u32; 9]| -> Vec<String> { (0..at_c.len()).map(|i| format!("#{:06x}", c[if at_c.len() < 2 { 4 } else { (i * 8 + (at_c.len() - 1) / 2) / (at_c.len() - 1) }])).collect() };
    json!({"kind": KIND, "steps": at_c, "colors": {"dark": pick(COLOURS[0]), "light": pick(COLOURS[1])}, "opacity": OPACITY, "ambient_c": air, "peak": tenth(high), "layers": layers, "marks": marks})
}
/// The mean of those that are numbers; NaN when none is.
fn mean(v: impl Iterator<Item = f64>) -> f64 { let (s, n) = v.filter(|v| v.is_finite()).fold((0.0, 0.0), |a, v| (a.0 + v, a.1 + 1.0)); s / n }

#[cfg(test)]
#[path = "thermal_tests.rs"]
mod tests;
