//! Estimated temperature of a board's copper and laminate in steady state (docs/kicad-thermal.md): the heat of the parts and of the copper's
//! own loss spreads through the layers and leaves by both faces to the air. The board is cut into square cells, one node per copper layer
//! in each; the copper inside a cell is drawn four times finer, so a gap between two planes is a gap. Every answer is checked: what leaves
//! by the faces must be what was put in, within `LEAK`. Nothing here is measured, so every answer says what it assumes.
use super::copper::{self, barrel, pad_ring};
use super::copper_plane::{conjugate, oval};
use super::formal::extract::Pcb;
use super::pcb3d::geom::{self, Pt, Ring};
use std::collections::HashMap;

/// Watts per metre and kelvin: copper foil, and the laminate along the board and through it (glass and epoxy).
const K_CU: f64 = 390.0;
const K_ALONG: f64 = 0.8;
const K_THROUGH: f64 = 0.3;
/// Still air on a face, convection and radiation together, W/m²K; and the least and the most it is likely to be.
pub const STILL: f64 = 10.0;
pub const STILL_RANGE: (f64, f64) = (7.0, 15.0);
/// How far what leaves may be from what was put in, as a share of it.
pub const LEAK: f64 = 0.01;
/// How finely a cell's copper is drawn, and the most nodes a board is cut into.
const SUB: usize = 4;
const NODES: f64 = 240_000.0;
/// The finest cell, mm.
const FINEST: f64 = 0.1;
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

/// The rise over the air with these `spots`, both faces giving `h` W/m²K, in cells of `pitch` mm.
pub fn solve(b: &Body, spots: &[Spot], h: f64, pitch: f64) -> Result<Field, String> {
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
    let cell = pitch * 1e-3;
    let gap = |l: usize| b.gaps.get(l).copied().unwrap_or(0.0);
    for l in 0..nl {
        let mut metal = vec![false; m];
        for r in &b.copper[l] { fine.draw(std::slice::from_ref(r), &mut metal) }
        // W/K from side to side of a square of this layer: its foil, and half of the laminate on each of its sides
        let bare = K_ALONG * 1e-3 * (if l > 0 { gap(l - 1) / 2.0 } else { 0.0 } + gap(l) / 2.0).max(1e-3);
        let foil = bare + K_CU * 1e-3 * b.thick[l];
        let square = |k: usize| if !laminate[k] { 0.0 } else if metal[k] { foil } else { bare };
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
    let mut f = Field { x0, y0, pitch, nx, ny, rise: vec![share.iter().map(|s| if *s > 0.0 { 0.0 } else { f64::NAN }).collect(); nl], into: spots.iter().map(|s| s.watts).sum(), out: 0.0 };
    for v in &b.barrels {
        let Some(c) = f.cell(v.at) else { continue };
        for l in v.l0..v.l1 { g.push((node(l, c), node(l + 1, c), K_CU * v.area * 1e-6 / (gap(l).max(1e-3) * 1e-3))) }
    }
    if f.into <= 0.0 { return Ok(f) }
    let mut heat: HashMap<usize, f64> = HashMap::new();
    for s in spots.iter().filter(|s| s.watts > 0.0) {
        // copper that reaches past the board's edge heats the nearest of the board
        let c = f.cell(s.at).or_else(|| {
            let d = |i: usize| { let p = f.centre(i); (p[0] - s.at[0]).hypot(p[1] - s.at[1]) };
            (0..n).filter(|i| share[*i] > 0.0).min_by(|a, b| d(*a).total_cmp(&d(*b)))
        }).ok_or("the board is thinner than a cell")?;
        *heat.entry(node(s.layer, c)).or_default() += s.watts;
    }
    let mut t = vec![0.0; air + 1];
    conjugate(air + 1, &g, air, &heat, 1e-8, &mut t).map_err(|_| "the board's temperature did not settle")?;
    f.out = g.iter().filter(|e| e.1 == air).map(|e| e.2 * t[e.0]).sum();
    for (l, r) in f.rise.iter_mut().enumerate() { for (c, v) in r.iter_mut().enumerate() { if v.is_finite() { *v = t[node(l, c)] } } }
    // `!(<=)`: also when either is not a number
    if !((f.into - f.out).abs() <= f.into * LEAK) { return Err(format!("the heat does not balance: {:.4} W in, {:.4} W out; please report this board", f.into, f.out)) }
    Ok(f)
}

#[cfg(test)]
#[path = "thermal_tests.rs"]
mod tests;
