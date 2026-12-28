//! Estimated temperature of a board's copper and laminate in steady state (docs/kicad-thermal.md): the heat of the parts and of the copper's
//! own loss spreads through the layers and leaves by both faces to the air. The board is cut into square cells, one node per copper layer
//! in each; the copper inside a cell is drawn four times finer, so a gap between two planes is a gap. Every answer is checked: what leaves
//! by the faces must be what was put in, within `LEAK`. Nothing here is measured, so every answer says what it assumes.
use super::copper::{self, barrel, map::{magma, round_number}, pad_ring};
use super::copper_plane::{conjugate, oval};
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
    /// A layer's cells, each off the board as its neighbours are (0 when it has none), so that the edge is not blended with nothing.
    fn filled(&self, l: usize) -> Vec<f64> {
        let r = &self.rise[l];
        (0..r.len()).map(|i| {
            if r[i].is_finite() { return r[i] }
            let (x, y) = ((i % self.nx) as i64, (i / self.nx) as i64);
            let v = mean((-1..=1).flat_map(|dy| (-1..=1).map(move |dx| (x + dx, y + dy))).filter(|c| (0..self.nx as i64).contains(&c.0) && (0..self.ny as i64).contains(&c.1)).map(|c| r[c.1 as usize * self.nx + c.0 as usize]));
            if v.is_finite() { v } else { 0.0 }
        }).collect()
    }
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
    /// The board's own time, s: what it and the parts take to warm over what its faces give.
    fn time(&self, parts: &[Spot]) -> Result<f64, String> {
        let holds: f64 = self.holds.iter().sum::<f64>() + parts.iter().map(|s| s.watts).sum::<f64>();
        let gives: f64 = self.g.iter().filter(|e| e.1 == self.air).map(|e| e.2).sum();
        if gives > 0.0 { Ok(holds / gives) } else { Err("the board has no face to cool it".into()) }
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
/// How much of the board shows through the map, and where on the magma scale it starts: light enough to tell a shape on.
const OPACITY: f64 = 0.72;
const DARKEST: f64 = 0.16;
/// The colours of the scale, the numbers beside it, the names an answer lists, and the longer side of the map's picture, in pixels.
const SHADES: usize = 65;
const TICKS: f64 = 6.0;
const LISTED: usize = 12;
const PIXELS: f64 = 900.0;
/// How much halving the cells may move the hottest point's rise before the answer warns.
const ROUGH: f64 = 0.05;

/// The heat: each part's watts, the copper's own loss, and what has no watts to count (parts and nets, by name).
#[derive(Default)]
pub struct Ask { pub ambient_c: Option<f64>, pub parts: Vec<(String, f64)>, pub copper: Vec<Spot>, pub left_out: Vec<String>, /** each part's highest temperature, °C, where it was given */ pub limits: Vec<(String, f64)> }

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
/// What a part takes to warm for each mm³ of its 3D model, J/K: between epoxy's 1.7 and steel's or copper's 3.5, most of a package being the first.
const HOLDS_MM3: f64 = 2e-3;
/// The film's instants, the most cells it has on a face, and the finest.
const FRAMES: usize = 30;
const FILM_CELLS: f64 = 16_000.0;
const FILM_FINEST: f64 = 0.5;
/// How much over the air a part is when the film first says that it warms, K.
const WARMS: f64 = 10.0;

/// How the board warms from the air's temperature to its steady state, for the 3D view: the two faces and every part at the same instants.
/// `volumes`: mm³ of each part's 3D model, for what the part itself takes to warm; the parts with watts that have none are named, for they
/// are shown warming sooner than they would. `faces` is base64 of little-endian u16, instant by instant, the front's cells and then the
/// back's, row by row; a cell is `scale` K over the air for each unit. `colors` go evenly from the air's temperature to `high`, and `ticks` are
/// the numbers on the scale. `events` is what happens, in order.
pub fn film(file: &[u8], b: &Pcb, ask: &Ask, volumes: &HashMap<String, f64>) -> Result<Value, String> {
    use base64::Engine;
    let air = ask.ambient_c.ok_or("the air's temperature is missing")?;
    let edge = geom::flat(&mesh::outline(&parse::board(file)?).0);
    let body = body(b, edge, &mut vec![]);
    let mut spots = ask.copper.clone();
    for (name, w) in &ask.parts { spots.extend(part_spots(b, name, *w).unwrap_or_default()) }
    if spots.iter().map(|s| s.watts).sum::<f64>() <= 0.0 { return Err("none of the parts with watts has a pad on the board".into()) }
    let mut names: Vec<&str> = b.pads.iter().filter_map(|p| p.name.rsplit_once('.')).map(|n| n.0).collect();
    names.sort(); names.dedup();
    let pads: Vec<(&str, Vec<Spot>)> = names.into_iter().filter_map(|n| part_spots(b, n, 1.0).map(|s| (n, s))).collect();
    let parts: Vec<Spot> = pads.iter().filter_map(|(n, s)| volumes.get(*n).map(|v| s.iter().map(move |s| Spot { watts: s.watts * v * HOLDS_MM3, ..*s }))).flatten().collect();
    let pitch = (geom::area(&geom::even_odd(&body.edge)) / FILM_CELLS).sqrt().clamp(FILM_FINEST, 4.0);
    // the board as one lump is close to steady after six of its own time; each step is longer than the last, for it slows as it goes
    let end = 6.0 * cut(&body, STILL, pitch)?.time(&parts)?;
    let mut at: Vec<f64> = (0..FRAMES).map(|i| end * (1.25f64.powi(i as i32) - 1.0) / (1.25f64.powi(FRAMES as i32 - 1) - 1.0)).collect();
    at[FRAMES - 1] = end;
    let frames = march(&body, &spots, &parts, STILL, pitch, &at)?;
    let of = |s: &[Spot]| -> Vec<f64> { frames.iter().map(|f| air + s.iter().map(|s| s.watts * f.cell(s.at).map_or(0.0, |c| f.rise[s.layer][c])).sum::<f64>()).collect() };
    let warm: Vec<(&str, Vec<f64>)> = pads.iter().map(|(n, s)| (*n, of(s))).collect();
    let when = |t: &[f64], c: f64| (1..t.len()).find(|i| t[*i] >= c).map(|i| if t[i - 1] >= c { at[i - 1] } else { at[i - 1] + (at[i] - at[i - 1]) * (c - t[i - 1]) / (t[i] - t[i - 1]) });
    let mut events: Vec<(f64, Value)> = warm.iter().filter_map(|(n, t)| when(t, air + WARMS).map(|s| (s, json!({"kind": "warms", "ref": n})))).min_by(|a, b| a.0.total_cmp(&b.0)).into_iter().collect();
    for (n, limit) in &ask.limits { if let Some(s) = warm.iter().find(|w| w.0 == n).and_then(|w| when(&w.1, *limit)) { events.push((s, json!({"kind": "limit", "ref": n, "limit_c": limit}))) } }
    events.sort_by(|a, b| a.0.total_cmp(&b.0));
    let top = frames.iter().map(|f| f.hottest().0).fold(0.0, f64::max);
    let (scale, last) = (top.max(1e-6) / 65_535.0, b.layers.len() - 1);
    let mut faces: Vec<u8> = vec![];
    for f in &frames { for l in [0, last] { for v in f.filled(l) { faces.extend(((v / scale).round() as u16).to_le_bytes()) } } }
    let f = &frames[0];
    let by = round_number(top.max(1.0) / 5.0, true);
    let high = ((air + top.max(1.0)) / by).ceil() * by;
    let ticks: Vec<f64> = std::iter::once(air).chain((1..=8).map(|i| ((air / by).floor() + i as f64) * by).filter(|t| t - air > by * 0.4 && *t <= high)).map(tenth).collect();
    let no_mass: Vec<&String> = ask.parts.iter().map(|p| &p.0).filter(|n| !volumes.contains_key(*n) && pads.iter().any(|p| p.0 == *n)).take(LISTED).collect();
    Ok(json!({"status": "estimated", "ambient_c": air, "at": at.iter().map(|t| tenth(*t)).collect::<Vec<_>>(), "x0": f.x0, "y0": f.y0, "pitch": f.pitch, "nx": f.nx, "ny": f.ny, "scale": scale,
        "high": high, "ticks": ticks, "colors": magma(SHADES, DARKEST, 1.0),
        "faces": base64::engine::general_purpose::STANDARD.encode(&faces), "hottest": frames.iter().map(|f| tenth(air + f.hottest().0)).collect::<Vec<_>>(),
        "parts": warm.iter().map(|(n, t)| (n.to_string(), json!(t.iter().map(|t| tenth(*t)).collect::<Vec<_>>()))).collect::<serde_json::Map<_, _>>(),
        "events": events.into_iter().map(|(t, mut e)| { e["at"] = json!(tenth(t)); e }).collect::<Vec<_>>(), "no_mass": no_mass}))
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
    let m = draw(&f, &body.edge, &b.layers, air, &warm)?;
    Ok((v, m))
}

/// The temperature of the two faces as the clients take a map (kicad/copper_map.rs), but each face a picture in place of outlines: a layer's `png`
/// (base64) and the `box` it fills, µm. It is painted over the whole board, so thin enough to see it through (`opacity`); the marks are the parts, by
/// the mean under their pads, and the hottest point.
fn draw(f: &Field, edge: &[Ring], names: &[String], air: f64, parts: &[(&String, Pt, f64)]) -> Result<Value, String> {
    use base64::Engine;
    let (top, layer, at) = f.hottest();
    let faces: Vec<usize> = if names.len() > 1 { vec![0, names.len() - 1] } else { vec![0] };
    let high = air + top;
    let low = (air + faces.iter().flat_map(|l| &f.rise[*l]).copied().filter(|v| v.is_finite()).fold(f64::MAX, f64::min)).min(high - 0.1);
    let by = round_number((high - low) / TICKS, true);
    let ticks: Vec<(f64, f64)> = (0..=TICKS as i64 + 1).map(|i| ((low / by).ceil() + i as f64) * by).filter(|t| *t <= high).map(|t| (milli(t), milli((t - low) / (high - low)))).collect();
    let colors = magma(SHADES, DARKEST, 1.0);
    let um = |v: f64| (v * 1000.0).round() as i64;
    let mut layers = vec![];
    for l in faces {
        let (png, b) = picture(f, l, edge, |rise| (air + rise - low) / (high - low), &colors)?;
        layers.push(json!({"layer": bp_kicad_core::board::layer_id(&names[l]), "name": names[l], "steps": [], "png": base64::engine::general_purpose::STANDARD.encode(png), "box": b.map(um)}));
    }
    let mut marks: Vec<Value> = parts.iter().map(|(name, p, c)| json!({"at": p.map(um), "pad": name, "celsius": tenth(*c)})).collect();
    marks.push(json!({"at": at.map(um), "peak": tenth(high), "layer": bp_kicad_core::board::layer_id(&names[layer])}));
    let steps: Vec<f64> = (0..SHADES).map(|i| milli(low + (high - low) * i as f64 / SHADES as f64)).collect();
    Ok(json!({"kind": KIND, "steps": steps, "ticks": ticks, "colors": {"dark": colors, "light": colors}, "opacity": OPACITY, "ambient_c": air, "peak": tenth(high), "layers": layers, "marks": marks}))
}
/// A face as a PNG and the box it fills, mm. Between the middles of the cells the temperature goes evenly, so no cell shows; the board's own edge
/// cuts it, softened. `way`: a rise's place on the scale, 0 to 1.
fn picture(f: &Field, l: usize, edge: &[Ring], way: impl Fn(f64) -> f64, colors: &[String]) -> Result<(Vec<u8>, [f64; 4]), String> {
    let (x0, y0, x1, y1) = geom::bounds(edge).ok_or("the board has no edge")?;
    let d = (x1 - x0).max(y1 - y0) / PIXELS;
    let (w, h) = ((((x1 - x0) / d).ceil() as usize).max(1), (((y1 - y0) / d).ceil() as usize).max(1));
    let shades: Vec<[f64; 3]> = colors.iter().map(|c| { let v = u32::from_str_radix(&c[1..], 16).unwrap_or(0); [16, 8, 0].map(|s| (v >> s & 255) as f64) }).collect();
    let cells = f.filled(l);
    const ROWS: usize = 4;
    let mut px = vec![0u8; w * h * 4];
    for y in 0..h {
        // how much of each pixel is board: along four lines of it, by the length inside
        let mut on = vec![0.0; w];
        for r in 0..ROWS { for (a, b) in spans(edge, y0 + (y as f64 + (r as f64 + 0.5) / ROWS as f64) * d) {
            let (a, b) = (((a - x0) / d).max(0.0), ((b - x0) / d).min(w as f64));
            for x in a as usize..(b.ceil() as usize).min(w) { on[x] += ((x as f64 + 1.0).min(b) - (x as f64).max(a)).max(0.0) / ROWS as f64 }
        } }
        let v = ((y0 + (y as f64 + 0.5) * d - f.y0) / f.pitch - 0.5).clamp(0.0, (f.ny - 1) as f64);
        for x in (0..w).filter(|x| on[*x] > 0.0) {
            let u = ((x0 + (x as f64 + 0.5) * d - f.x0) / f.pitch - 0.5).clamp(0.0, (f.nx - 1) as f64);
            let (i, j) = (u as usize, v as usize);
            let (i1, j1, s, t) = ((i + 1).min(f.nx - 1), (j + 1).min(f.ny - 1), u - i as f64, v - j as f64);
            let c = |i: usize, j: usize| cells[j * f.nx + i];
            let rise = (c(i, j) * (1.0 - s) + c(i1, j) * s) * (1.0 - t) + (c(i, j1) * (1.0 - s) + c(i1, j1) * s) * t;
            let q = way(rise).clamp(0.0, 1.0) * (shades.len() - 1) as f64;
            let (k, q) = ((q as usize).min(shades.len() - 2), q);
            let p = &mut px[(y * w + x) * 4..][..4];
            for n in 0..3 { p[n] = (shades[k][n] + (shades[k + 1][n] - shades[k][n]) * (q - k as f64)).round() as u8 }
            p[3] = (on[x].min(1.0) * 255.0).round() as u8;
        }
    }
    let mut out = vec![];
    let mut e = png::Encoder::new(&mut out, w as u32, h as u32);
    e.set_color(png::ColorType::Rgba); e.set_depth(png::BitDepth::Eight);
    e.write_header().and_then(|mut e| e.write_image_data(&px)).map_err(|e| e.to_string())?;
    Ok((out, [x0, y0, x0 + w as f64 * d, y0 + h as f64 * d]))
}
/// The mean of those that are numbers; NaN when none is.
fn mean(v: impl Iterator<Item = f64>) -> f64 { let (s, n) = v.filter(|v| v.is_finite()).fold((0.0, 0.0), |a, v| (a.0 + v, a.1 + 1.0)); s / n }

#[cfg(test)]
#[path = "thermal_tests.rs"]
mod tests;
