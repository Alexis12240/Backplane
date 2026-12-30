//! Estimated temperature of a board's copper and laminate in steady state (docs/kicad-thermal.md): the heat of the parts and of the copper's
//! own loss spreads through the layers and leaves by both faces to the air. The board is cut into square cells, one node per copper layer
//! in each, and the parts stand on it as bodies of their own (thermal_parts.rs); the copper inside a cell is drawn four times finer, so a gap between two planes is a gap. Every answer is checked: what leaves
//! to the air must be what was put in, within `LEAK`. Nothing here is measured, so every answer says what it assumes.
use super::copper::{self, barrel, map::{magma, round_number}, pad_ring};
use super::copper_plane::{oval, Net};
use super::formal::extract::Pcb;
use super::pcb3d::{geom::{self, Pt, Ring}, mesh, parse};
use serde_json::{json, Value};
use std::collections::HashMap;
#[path = "thermal_parts.rs"]
pub mod bodies;
use bodies::{Faces, Part, Size, Skin, TALL};
#[path = "thermal_advice.rs"]
pub mod advice;

/// Watts per metre and kelvin: copper foil, and the laminate along the board and through it (glass and epoxy).
const K_CU: f64 = 390.0;
const K_ALONG: f64 = 0.8;
const K_THROUGH: f64 = 0.3;
/// Joules to warm a cubic metre by a kelvin: copper, and the laminate (1800 kg/m³ at 940 J/kgK).
const C_CU: f64 = 3.45e6;
const C_LAMINATE: f64 = 1.7e6;
/// Still air: what a surface gives is worked out from how warm it is (`Air::Still`), times 1; and the least and the most it is likely to be,
/// as a share of that: something over the board, or a draught.
pub const STILL_RANGE: (f64, f64) = (0.7, 1.5);
/// Still air at the mean of a warm face and the room (330 K): W/mK, and gβ/(να) of the Rayleigh number, 1/(m³K).
const AIR_K: f64 = 0.0285;
const AIR_RA: f64 = 5.8e7;
/// How well a painted or plastic surface radiates, of the most there can be, and the constant of Stefan and Boltzmann.
const SHINES: f64 = 0.9;
const STEFAN: f64 = 5.670e-8;
/// The rise that the air's answer is first worked out for, K, and how little it may still move when it is taken, as a share.
const FIRST: f64 = 25.0;
const SETTLED: f64 = 2e-3;

/// What the air takes from a surface.
#[derive(Clone, Copy, Debug)]
pub enum Air {
    /// So many W/m²K, everywhere.
    Even(f64),
    /// Still air at `c` °C, `times` what the correlations say.
    Still { c: f64, times: f64 },
}
impl Air {
    /// W/m²K of a surface `rise` K over the air. By convection: Churchill and Chu's for an upright plate (by its height), and Bejan's 7.77 for
    /// a flat one looking up or down (by its area over its edge); and by radiation to a room at the air's temperature.
    pub fn takes(self, s: &Skin, rise: f64) -> f64 {
        let (c, times) = match self { Air::Even(h) => return h, Air::Still { c, times } => (c, times) };
        let rise = rise.max(0.01);
        let quarter = (AIR_RA * rise * s.long.powi(3)).powf(0.25);
        let nu = match s.faces { Faces::Side => (0.825 + 0.324 * (quarter * quarter).cbrt()).powi(2), Faces::Up => 0.54 * quarter, Faces::Down => 0.27 * quarter };
        let (cold, warm) = (c + 273.15, c + 273.15 + rise);
        times * (nu * AIR_K / s.long + SHINES * STEFAN * (warm * warm + cold * cold) * (warm + cold))
    }
}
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
pub struct Body { pub edge: Vec<Ring>, pub copper: Vec<Vec<Ring>>, pub thick: Vec<f64>, pub gaps: Vec<f64>, pub barrels: Vec<Barrel>, /** the parts that stand on it (bodies) */ pub parts: Vec<Part> }

/// The temperature over the air's: `rise[layer][y * nx + x]`, NaN where there is no board.
pub struct Field { pub x0: f64, pub y0: f64, pub pitch: f64, pub nx: usize, pub ny: usize, pub rise: Vec<Vec<f64>>, /** each part's cells (`Part::cell`) */ pub parts: Vec<Vec<f64>>, pub into: f64, pub out: f64 }

impl Field {
    pub fn hottest(&self) -> (f64, usize, Pt) {
        let mut top = (f64::MIN, 0, [0.0, 0.0]);
        for (l, r) in self.rise.iter().enumerate() { for (i, t) in r.iter().enumerate() { if *t > top.0 { top = (*t, l, self.centre(i)) } } }
        top
    }
    /// The hottest cell of a part.
    pub fn part(&self, i: usize) -> f64 { self.parts[i].iter().copied().fold(f64::MIN, f64::max) }
    /// The mean of each layer of a part, from the board up.
    pub fn layers(&self, i: usize) -> [f64; TALL] { let n = self.parts[i].len() / TALL; std::array::from_fn(|k| self.parts[i][k * n..(k + 1) * n].iter().sum::<f64>() / n as f64) }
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
    /// The hottest there is, K over the air: of the board and of the parts.
    fn top(&self) -> f64 { (0..self.parts.len()).map(|i| self.part(i)).fold(self.hottest().0, f64::max) }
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
    Body { edge, copper, thick: thick.iter().map(|t| t / 1e6).collect(), gaps: gaps.iter().map(|g| g / 1e6).collect(), barrels, parts: vec![] }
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

/// The board cut into cells: the ways the heat has between the nodes (`air` comes after the board's, and is the coldest; then the parts' cells), W/K, what the air touches of them, and what each node takes to warm, J/K.
struct Cut { f: Field, g: Vec<(usize, usize, f64)>, skin: Vec<Skin>, by: Air, air: usize, /** where each part's cells begin */ first: Vec<usize>, holds: Vec<f64>, /** the parts' own watts */ own: Vec<(usize, f64)> }

fn cut(b: &Body, by: Air, pitch: f64) -> Result<Cut, String> {
    let (x0, y0, x1, y1) = geom::bounds(&b.edge).ok_or("the board has no edge")?;
    let size = |d: f64| ((d / pitch - 1e-6).ceil() as usize).max(1);
    let (nx, ny, nl) = (size(x1 - x0), size(y1 - y0), b.copper.len());
    if nx * ny * nl > 8_000_000 { return Err("The board is too big to work out its temperature".into()) }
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
    let mut skin: Vec<Skin> = vec![];
    // the length that a flat face's flow goes by: its area over the way about it
    let long = geom::area(&geom::even_odd(&b.edge)) / b.edge.iter().map(|r| (0..r.len()).map(|i| { let (a, b) = (r[i], r[(i + 1) % r.len()]); (a[0] - b[0]).hypot(a[1] - b[1]) }).sum::<f64>()).fold(1e-3, f64::max) * 1e-3;
    let mut next = air + 1;
    let first: Vec<usize> = b.parts.iter().map(|p| { let at = next; next += p.count(); at }).collect();
    let mut holds = vec![0.0; next];
    // how much of each cell's two faces a part stands over: that much of it gives nothing to the air, the part does
    let mut under = [vec![0.0; n], vec![0.0; n]];
    for (i, face) in under.iter_mut().enumerate() {
        let mut on = vec![false; m];
        for p in b.parts.iter().filter(|p| p.back == (i == 1)) { fine.draw(std::slice::from_ref(&p.base), &mut on) }
        for (k, _) in on.iter().enumerate().filter(|p| *p.1 && laminate[p.0]) { face[k / fine.nx / SUB * nx + k % fine.nx / SUB] += 1.0 / (SUB * SUB) as f64 }
    }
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
            for (_, face, faces) in [(l == 0, &under[0], Faces::Up), (l + 1 == nl, &under[1], Faces::Down)].into_iter().filter(|f| f.0) { let open = (share[c] - face[c]).max(0.0) * cell * cell; if open > 0.0 { skin.push(Skin { node: node(l, c), area: open, behind: f64::INFINITY, faces, long }) } }
        }
    }
    let f = Field { x0, y0, pitch, nx, ny, parts: vec![], rise: vec![share.iter().map(|s| if *s > 0.0 { 0.0 } else { f64::NAN }).collect(); nl], into: 0.0, out: 0.0 };
    for v in &b.barrels {
        let Some(c) = f.cell(v.at) else { continue };
        for l in v.l0..v.l1 { g.push((node(l, c), node(l + 1, c), K_CU * v.area * 1e-6 / (gap(l).max(1e-3) * 1e-3))) }
    }
    let mut own = vec![];
    for (i, p) in b.parts.iter().enumerate() {
        let at = first[i];
        holds[at..at + p.count()].fill(p.holds());
        own.extend(p.heat().into_iter().enumerate().filter(|q| q.1 > 0.0).map(|(k, w)| (at + k, w)));
        g.extend(p.within().into_iter().map(|(a, b, wk)| (at + a, at + b, wk)));
        skin.extend(p.skin().into_iter().map(|s| Skin { node: at + s.node, ..s }));
        for w in &p.ways { g.push((at + p.over(w.at, w.from), node(w.layer, near(&f, w.at).ok_or(THIN)?), w.wk)) }
    }
    Ok(Cut { f, g, skin, by, air, first, holds, own })
}

const THIN: &str = "the board is thinner than a cell";
/// The cell of a point; of copper or a part that reaches past the board's edge, the nearest of the board.
fn near(f: &Field, at: Pt) -> Option<usize> {
    f.cell(at).or_else(|| {
        let d = |i: usize| { let p = f.centre(i); (p[0] - at[0]).hypot(p[1] - at[1]) };
        (0..f.nx * f.ny).filter(|i| f.rise[0][*i].is_finite()).min_by(|a, b| d(*a).total_cmp(&d(*b)))
    })
}

impl Cut {
    /// The network between the nodes, without the ways to the air.
    fn net(&self) -> Net { Net::new(self.holds.len(), &self.g, self.air) }
    /// The watts of each node.
    fn heat(&self, spots: &[Spot]) -> Result<Vec<f64>, String> {
        let (f, n) = (&self.f, self.f.nx * self.f.ny);
        let mut heat = vec![0.0; self.holds.len()];
        for s in spots.iter().filter(|s| s.watts > 0.0) {
            let c = near(f, s.at).ok_or(THIN)?;
            heat[s.layer * n + c] += s.watts;
        }
        for (i, w) in &self.own { heat[*i] += w }
        Ok(heat)
    }
    /// The ways to the air with the nodes `t` over it: from which node, W/K.
    fn skins(&self, t: &[f64]) -> Vec<(usize, f64)> { self.skin.iter().map(|s| (s.node, 1.0 / (1.0 / (self.by.takes(s, t[s.node]) * s.area) + 1.0 / s.behind))).collect() }
    /// The board's own time, s: what it and the parts take to warm over what its faces give.
    fn time(&self) -> Result<f64, String> {
        let holds: f64 = self.holds.iter().sum();
        let gives: f64 = self.skins(&vec![FIRST; self.holds.len()]).iter().map(|e| e.1).sum();
        if gives > 0.0 { Ok(holds / gives) } else { Err("the board has no face to cool it".into()) }
    }
    fn field(&self, t: &[f64], into: f64) -> Field {
        let f = &self.f;
        let n = f.nx * f.ny;
        let rise = f.rise.iter().enumerate().map(|(l, r)| r.iter().enumerate().map(|(c, v)| if v.is_finite() { t[l * n + c] } else { f64::NAN }).collect()).collect();
        let ends = self.first.iter().skip(1).copied().chain([t.len()]);
        let parts = self.first.iter().zip(ends).map(|(a, b)| t[*a..b].to_vec()).collect();
        Field { rise, parts, into, out: leaves(&self.skins(t), t), ..*f }
    }
}
/// The watts that leave by the `skins` with the nodes `t` over the air.
fn leaves(skins: &[(usize, f64)], t: &[f64]) -> f64 { skins.iter().map(|e| e.1 * t[e.0]).sum() }

/// The rise over the air with these `spots`, in cells of `pitch` mm. The warmer a surface the more the air takes from it, so the board is
/// worked out again with what the air takes at the temperatures just found, until they stay.
pub fn solve(b: &Body, spots: &[Spot], by: Air, pitch: f64) -> Result<Field, String> {
    let c = cut(b, by, pitch)?;
    let heat = c.heat(spots)?;
    let into: f64 = heat.iter().sum();
    let mut t = vec![0.0; c.holds.len()];
    if into > 0.0 {
        let (mut net, mut skins) = (c.net(), c.skins(&vec![FIRST; t.len()]));
        for _ in 0..20 {
            let was = t.iter().copied().fold(0.0, f64::max);
            net.solve(&skins, &heat, 1e-8, &mut t).map_err(|_| "the board's temperature did not settle")?;
            skins = c.skins(&t);
            let now = t.iter().copied().fold(0.0, f64::max);
            if (now - was).abs() <= now * SETTLED && (leaves(&skins, &t) - into).abs() <= into * SETTLED { break }
        }
    }
    let f = c.field(&t, into);
    // `!(<=)`: also when either is not a number
    if !((f.into - f.out).abs() <= f.into * LEAK) { return Err(format!("the heat does not balance: {:.4} W in, {:.4} W out; please report this board", f.into, f.out)) }
    Ok(f)
}

/// A board warming, from all of it at the air's temperature, after the spots and the parts' own heat start. `to` takes it on to a later second:
/// one step is taken whole and again in halves, and the two together cancel the step's own first error. The air takes what it does at the
/// temperature each step begins with. What the board has taken in must be what it holds and what it has given off, within `LEAK`.
struct March { c: Cut, /** one for the whole step, one for its halves */ nets: [Net; 2], heat: Vec<f64>, into: f64, is: Warmed }
/// How warm each node is after `now` seconds, and the joules that have left by then.
#[derive(Clone)]
struct Warmed { t: Vec<f64>, now: f64, gone: f64 }
impl March {
    fn new(b: &Body, spots: &[Spot], by: Air, pitch: f64) -> Result<March, String> {
        let c = cut(b, by, pitch)?;
        let heat = c.heat(spots)?;
        let is = Warmed { t: vec![0.0; c.holds.len()], now: 0.0, gone: 0.0 };
        let net = c.net();
        Ok(March { into: heat.iter().sum(), nets: [net.clone(), net], c, heat, is })
    }
    /// A step back in time is a network too: each node also leaks what it holds, and is given what it held. With it, the watts that left.
    fn step(c: &Cut, net: &mut Net, heat: &[f64], t: &[f64], dt: f64) -> Result<(Vec<f64>, f64), String> {
        let skins = c.skins(t);
        let (mut more, mut q) = (skins.clone(), heat.to_vec());
        for (i, w) in c.holds.iter().enumerate().filter(|w| *w.1 > 0.0) { more.push((i, w / dt)); q[i] += w / dt * t[i] }
        let mut x = t.to_vec();
        net.solve(&more, &q, 1e-9, &mut x).map_err(|_| "the board's temperature did not settle")?;
        let out = leaves(&skins, &x);
        Ok((x, out))
    }
    fn to(&mut self, then: f64) -> Result<Field, String> {
        let dt = then - self.is.now;
        if dt > 0.0 {
            let (c, heat, t, [one, two]) = (&self.c, &self.heat, &self.is.t, &mut self.nets);
            // the whole step and the halves know nothing of each other
            let (whole, halves) = std::thread::scope(|s| {
                let whole = s.spawn(|| March::step(c, one, heat, t, dt));
                let halves = March::step(c, two, heat, t, dt / 2.0).and_then(|(half, first)| March::step(c, two, heat, &half, dt / 2.0).map(|(two, second)| (two, first + second)));
                (whole.join().unwrap_or_else(|e| std::panic::resume_unwind(e)), halves)
            });
            let ((whole, off), (two, both)) = (whole?, halves?);
            self.is = Warmed { t: two.iter().zip(&whole).map(|(a, b)| 2.0 * a - b).collect(), now: then, gone: self.is.gone + (both - off) * dt };
        }
        let (into, Warmed { t, now, gone }) = (self.into, &self.is);
        let kept: f64 = self.c.holds.iter().zip(t).map(|(w, t)| w * t).sum();
        if !((into * now - kept - gone).abs() <= into * now * LEAK) { return Err(format!("the heat does not balance after {now:.1} s: {:.4} J in, {kept:.4} J held, {gone:.4} J out; please report this board", into * now)) }
        Ok(self.c.field(t, into))
    }
    /// On to `then`, or only to when the hottest point is `most` K over the air, if that is before; and whether it was. `was`: the hottest now.
    fn until(&mut self, then: f64, most: f64, was: f64) -> Result<(Field, bool), String> {
        let from = self.is.clone();
        let f = self.to(then)?;
        let top = f.top();
        if top < most { return Ok((f, false)) }
        if was >= most || then <= from.now { return Ok((f, true)) }
        let at = from.now + (then - from.now) * (most - was) / (top - was);
        self.is = from;
        Ok((self.to(at)?, true))
    }
}
/// The board at each of `at` (seconds, rising).
#[cfg(test)]
pub fn march(b: &Body, spots: &[Spot], by: Air, pitch: f64, at: &[f64]) -> Result<Vec<Field>, String> {
    let mut m = March::new(b, spots, by, pitch)?;
    at.iter().map(|t| m.to(*t)).collect()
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
pub struct Ask { pub ambient_c: Option<f64>, pub parts: Vec<(String, f64)>, pub copper: Vec<Spot>, pub left_out: Vec<String>, /** each part's highest temperature, °C, where it was given */ pub limits: Vec<(String, f64)>, /** what the parts' 3D models say of their size, by reference */ pub sizes: HashMap<String, Size> }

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
/// The board of a file with its parts on it, and the heat that enters at a point of its copper: the nets' loss and the parts' that have no body.
fn stand(file: &[u8], b: &Pcb, ask: &Ask, warnings: &mut Vec<String>) -> Result<(Body, Vec<Spot>), String> {
    let board = parse::board(file)?;
    let mut body = body(b, geom::flat(&mesh::outline(&board).0), warnings);
    let watts = ask.parts.iter().map(|p| (p.0.as_str(), p.1)).collect();
    body.parts = bodies::parts(b, &board.footprints, &ask.sizes, &watts);
    let mut spots = ask.copper.clone();
    spots.extend(bodies::bare(b, &body.parts, &ask.parts));
    if spots.iter().map(|s| s.watts).chain(body.parts.iter().map(|p| p.watts)).sum::<f64>() <= 0.0 { return Err("None of the parts with watts has a pad on the board".into()) }
    Ok((body, spots))
}
/// The parts with watts whose size is taken from their outline, no 3D model saying it.
fn guessed<'a>(body: &'a Body, ask: &'a Ask) -> Vec<&'a str> {
    ask.parts.iter().map(|p| p.0.as_str()).filter(|n| body.parts.iter().any(|p| p.name == *n && !p.sized)).take(LISTED).collect()
}
/// °C over which a part is at risk: the limit it was given, else what is typical of its kind.
fn limit(ask: &Ask, p: &Part) -> Option<(f64, bool)> { ask.limits.iter().find(|l| l.0 == p.name).map(|l| (l.1, true)).or_else(|| p.fails().map(|c| (c, false))) }
/// A part past its limit, as the clients take it: `typical` when the limit is its kind's and not its own.
fn risk(ask: &Ask, p: &Part) -> Option<(f64, Value)> { limit(ask, p).map(|(c, own)| (c, json!({"ref": p.name, "of": p.kind.id(), "limit_c": c, "typical": !own}))) }

/// The film's instants, the most cells it has on a face, and the finest.
const FRAMES: usize = 30;
const FILM_CELLS: f64 = 16_000.0;
const FILM_FINEST: f64 = 0.5;
/// Where lead-free solder (SAC305) begins to melt, °C: a film goes no further.
const MELTS: f64 = 217.0;
/// How much over the air a part is when the film first says that it warms, K.
const WARMS: f64 = 10.0;

/// How the board warms from the air's temperature to its steady state, for the 3D view: the two faces and every part at the same instants.
/// `faces` is base64 of little-endian u16, instant by instant, the front's cells and then the back's, row by row; a cell is `scale` K over the
/// air for each unit. `parts` is each part's hottest cell. `bodies` is each one's inside: the mean of its layers from the board up (`t`), and all of
/// its cells as the faces are, `nx` by `ny` over its `box`, layer by layer from the board up (`cells`); and how far it rises. The parts
/// with watts that no 3D model gives a size are named in `no_mass`. `colors` go evenly from the air's temperature to `high`, and `ticks` are
/// the numbers on the scale. `events` is what happens, in order.
pub fn film(file: &[u8], b: &Pcb, ask: &Ask) -> Result<Value, String> {
    use base64::Engine;
    let air = ask.ambient_c.ok_or("the air's temperature is missing")?;
    let (body, spots) = stand(file, b, ask, &mut vec![])?;
    let pitch = (geom::area(&geom::even_odd(&body.edge)) / FILM_CELLS).sqrt().clamp(FILM_FINEST, 4.0);
    let (at, frames, melted) = instants(&body, &spots, Air::Still { c: air, times: 1.0 }, pitch, MELTS - air)?;
    let end = at[at.len() - 1];
    let warm: Vec<Vec<f64>> = (0..body.parts.len()).map(|i| frames.iter().map(|f| air + f.part(i)).collect()).collect();
    let when = |t: &[f64], c: f64| passes(&at, t, c);
    let all = || body.parts.iter().zip(&warm);
    let mut events: Vec<(f64, Value)> = all().filter_map(|(p, t)| when(t, air + WARMS).map(|s| (s, json!({"kind": "warms", "ref": p.name})))).min_by(|a, b| a.0.total_cmp(&b.0)).into_iter().collect();
    events.extend(all().filter_map(|(p, t)| { let (c, mut v) = risk(ask, p)?; v["kind"] = json!("limit"); Some((when(t, c)?, v)) }));
    events.sort_by(|a, b| a.0.total_cmp(&b.0));
    // the last word: the film ends there. The part that is the hottest then, or none when it is the board
    if melted {
        let last = |t: &[f64]| t.last().copied().unwrap_or(0.0);
        let (p, t) = all().max_by(|a, b| last(a.1).total_cmp(&last(b.1))).ok_or("nothing on the board is hot")?;
        let of = if last(t) >= air + frames[frames.len() - 1].hottest().0 { p.name.as_str() } else { "" };
        events.push((end, json!({"kind": "melts", "ref": of, "limit_c": MELTS})));
    }
    let hottest: Vec<f64> = frames.iter().map(Field::top).collect();
    let top = hottest.iter().copied().fold(0.0, f64::max);
    let (scale, last) = (top.max(1e-6) / 65_535.0, b.layers.len() - 1);
    let mut faces: Vec<u8> = vec![];
    for f in &frames { for l in [0, last] { for v in f.filled(l) { faces.extend(((v / scale).round().max(0.0) as u16).to_le_bytes()) } } }
    let f = &frames[0];
    let by = round_number(top.max(1.0) / 5.0, true);
    let high = ((air + top.max(1.0)) / by).ceil() * by;
    let ticks: Vec<f64> = std::iter::once(air).chain((1..=8).map(|i| ((air / by).floor() + i as f64) * by).filter(|t| t - air > by * 0.4 && *t <= high)).map(tenth).collect();
    let by_name = |v: &dyn Fn(usize, &Part) -> Value| body.parts.iter().enumerate().map(|(i, p)| (p.name.clone(), v(i, p))).collect::<serde_json::Map<_, _>>();
    let layers = |i: usize| frames.iter().map(|f| f.layers(i).map(|t| tenth(air + t))).collect::<Vec<_>>();
    let packed = |i: usize| { let v: Vec<u8> = frames.iter().flat_map(|f| f.parts[i].iter().flat_map(|t| ((t / scale).round().max(0.0) as u16).to_le_bytes())).collect(); base64::engine::general_purpose::STANDARD.encode(v) };
    Ok(json!({"status": "estimated", "ambient_c": air, "at": at.iter().map(|t| tenth(*t)).collect::<Vec<_>>(), "x0": f.x0, "y0": f.y0, "pitch": f.pitch, "nx": f.nx, "ny": f.ny, "scale": scale,
        "high": high, "ticks": ticks, "colors": magma(SHADES, DARKEST, 1.0),
        "faces": base64::engine::general_purpose::STANDARD.encode(&faces), "hottest": hottest.iter().map(|t| tenth(air + t)).collect::<Vec<_>>(),
        "parts": by_name(&|i, _| json!(warm[i].iter().map(|t| tenth(*t)).collect::<Vec<_>>())),
        "bodies": by_name(&|i, p| json!({"back": p.back, "high": milli(p.high), "t": layers(i), "box": sheet(p), "reach": milli(p.reach()), "nx": p.cells.0, "ny": p.cells.1, "cells": packed(i)})),
        "events": events.into_iter().map(|(t, mut e)| { e["at"] = json!(tenth(t)); e }).collect::<Vec<_>>(), "no_mass": guessed(&body, ask)}))
}
/// The film's instants and the board at each, up to when its hottest point is `most` K over the air, where it ends; and whether it came to that.
/// The same board in cells twice as large says first about when that is, if it is, so that the instants are spread over the time there is to see and
/// the fine one, which takes nearly all of the work, is worked out once.
fn instants(body: &Body, spots: &[Spot], still: Air, pitch: f64, most: f64) -> Result<(Vec<f64>, Vec<Field>, bool), String> {
    let mut m = March::new(body, spots, still, pitch)?;
    // the board as one lump is close to steady after six of its own time; each step is longer than the last, for it slows as it goes
    let whole = 6.0 * m.c.time()?;
    let spread = |end: f64| (0..FRAMES).map(move |i| if i + 1 == FRAMES { end } else { end * (1.25f64.powi(i as i32) - 1.0) / (1.25f64.powi(FRAMES as i32 - 1) - 1.0) });
    let rough = || -> Result<f64, String> {
        if solve(body, spots, still, pitch * 2.0)?.top() < most * 0.95 { return Ok(whole) }
        let (mut m, mut was) = (March::new(body, spots, still, pitch * 2.0)?, 0.0);
        for t in spread(whole) { let (f, over) = m.until(t, most, was)?; if over { return Ok(m.is.now) } was = f.top() }
        Ok(whole)
    };
    let end = rough().unwrap_or(whole);
    let (mut at, mut frames, mut was) = (vec![], vec![], 0.0);
    let mut next: std::collections::VecDeque<f64> = spread(end).collect();
    while let Some(t) = next.pop_front() {
        let (f, over) = m.until(t, most, was)?;
        was = f.top();
        at.push(m.is.now); frames.push(f);
        if over { return Ok((at, frames, true)) }
        // the large cells were a little early
        if next.is_empty() && t < whole { next.push_back((t + (t - at[at.len() - 2]).max(end / 50.0)).min(whole)) }
    }
    Ok((at, frames, false))
}
/// When what is `t` at each instant of `at` first reaches `c`.
fn passes(at: &[f64], t: &[f64], c: f64) -> Option<f64> {
    (1..t.len()).find(|i| t[*i] >= c).map(|i| if t[i - 1] >= c { at[i - 1] } else { at[i - 1] + (at[i] - at[i - 1]) * (c - t[i - 1]) / (t[i] - t[i - 1]) })
}
/// A part's outline, mm: left, top, right, bottom.
fn sheet(p: &Part) -> [f64; 4] { [p.base[0][0], p.base[0][1], p.base[2][0], p.base[2][1]].map(milli) }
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
    let mut warnings = vec![];
    let (body, spots) = stand(file, b, ask, &mut warnings)?;
    let mut left_out = ask.left_out.clone();
    left_out.extend(ask.parts.iter().map(|p| &p.0).filter(|n| !body.parts.iter().any(|p| p.name == **n) && part_spots(b, n, 1.0).is_none()).cloned());
    let copper: f64 = ask.copper.iter().map(|s| s.watts).sum();
    // once coarse and once at half the cell: how far the two are apart says how far the cells matter
    let fine = pitch(&body);
    let still = |times: f64| Air::Still { c: air, times };
    let at = |times: f64, pitch: f64| solve(&body, &spots, still(times), pitch);
    // (and the ends of what still air is likely to do, by the coarse cells: the fine ones take as long as all of these)
    let (f, coarse, ends) = std::thread::scope(|s| {
        let f = s.spawn(|| at(1.0, fine));
        let rest = (at(1.0, fine * 2.0), [STILL_RANGE.1, STILL_RANGE.0].map(|times| at(times, fine * 2.0)));
        (f.join().unwrap_or_else(|e| std::panic::resume_unwind(e)), rest.0, rest.1)
    });
    let (f, coarse) = (f?, coarse?);
    let (rise, layer, at) = f.hottest();
    let moved = (coarse.hottest().0 / rise - 1.0).abs();
    if moved > ROUGH { warnings.push(format!("The hottest point moves {:.0} % when the cells are halved: its temperature is rough", moved * 100.0)) }
    // the air cools the more the better: the ends, by the coarse cells' own ratio
    let [low, high] = ends;
    let range = [low?, high?].map(|end| air + rise * end.hottest().0 / coarse.hottest().0);
    let more = left_out.len().saturating_sub(LISTED);
    left_out.truncate(LISTED);
    let mut v = json!({"status": "estimated", "ambient_c": air, "hottest_c": tenth(air + rise), "range_c": range.map(tenth), "at": at.map(milli), "layer": b.layers[layer],
        "cooling_range": [STILL_RANGE.0, STILL_RANGE.1],
        "parts_w": milli(f.into - copper), "copper_w": milli(copper),
        "in_w": milli(f.into), "out_w": milli(f.out), "balance_pct": (f.out / f.into - 1.0).abs() * 100.0, "cell_mm": milli(fine), "mesh_change_pct": tenth(moved * 100.0),
        "left_out": left_out, "left_out_more": more, "warnings": warnings});
    // each part with watts by its own temperature, over the middle of its outline; one with no body by the board's under its pads
    let mut warm: Vec<(&str, Pt, f64)> = body.parts.iter().enumerate().filter(|p| p.1.watts > 0.0).map(|(i, p)| (p.name.as_str(), [(p.base[0][0] + p.base[2][0]) / 2.0, (p.base[0][1] + p.base[2][1]) / 2.0], air + f.part(i))).collect();
    for (name, _) in ask.parts.iter().filter(|p| p.1 > 0.0 && !body.parts.iter().any(|b| b.name == p.0)) {
        let Some(s) = part_spots(b, name, 1.0) else { continue };
        let mean = |of: &dyn Fn(&Spot) -> f64| s.iter().map(|s| of(s) * s.watts).sum::<f64>();
        warm.push((name, [mean(&|s| s.at[0]), mean(&|s| s.at[1])], air + mean(&|s| f.cell(s.at).map_or(rise, |c| f.rise[s.layer][c]))));
    }
    if let Some(p) = warm.iter().max_by(|a, b| a.2.total_cmp(&b.2)) { v["hottest_part"] = json!({"ref": p.0, "celsius": tenth(p.2)}) }
    let mut risks: Vec<(f64, Value)> = body.parts.iter().enumerate().filter_map(|(i, p)| { let (c, mut v) = risk(ask, p)?; let t = air + f.part(i); v["celsius"] = json!(tenth(t)); (t >= c).then_some((t - c, v)) }).collect();
    risks.sort_by(|a, b| b.0.total_cmp(&a.0));
    risks.truncate(LISTED);
    v["risks"] = json!(risks.into_iter().map(|r| r.1).collect::<Vec<_>>());
    v["guessed"] = json!(guessed(&body, ask));
    let m = draw(&f, &body.edge, &b.layers, air, &warm)?;
    Ok((v, m))
}

/// The temperature of the two faces as the clients take a map (kicad/copper_map.rs), but each face a picture in place of outlines: a layer's `png`
/// (base64) and the `box` it fills, µm. It is painted over the whole board, so thin enough to see it through (`opacity`); the marks are the parts, by
/// the mean under their pads, and the hottest point.
fn draw(f: &Field, edge: &[Ring], names: &[String], air: f64, parts: &[(&str, Pt, f64)]) -> Result<Value, String> {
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
