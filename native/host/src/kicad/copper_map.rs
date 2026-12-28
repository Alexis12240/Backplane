//! The map of a solved net (docs/kicad-copper.md, "The map"): its copper as filled shapes in a few steps of colour, by the volts lost on the
//! way from the source or by how dense the current is. The clients only paint what is here, layer by layer and step by step.
//!
//! In a plane each step is everything at least that high, painted over the step below, so no seam shows between two. A stretch of track is cut
//! where its volts pass from one step to the next.
use super::super::copper_plane::{oval, sides, thin, FREE};
use super::super::pcb3d::geom::{area2, Pt, Ring};
use super::{sig, Field, Pour, Where, P};
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind { Voltage, Current }
impl Kind {
    pub const ALL: [Kind; 2] = [Kind::Voltage, Kind::Current];
    pub fn name(self) -> &'static str { match self { Kind::Voltage => "voltage", Kind::Current => "current" } }
    pub fn of(s: &str) -> Option<Kind> { Self::ALL.into_iter().find(|k| k.name() == s) }
    /// One hue each, low to high: towards white on the dark ground, towards black on the light one.
    fn colours(self) -> [[u32; 9]; 2] {
        match self {
            Kind::Voltage => [[0x014b96, 0x015db4, 0x0870d0, 0x2584e6, 0x3a99fb, 0x65affe, 0x8dc3ff, 0xb2d7ff, 0xd7eafe], [0x8bc2ff, 0x67affe, 0x3d9bfe, 0x2988ea, 0x1275d6, 0x0164be, 0x0153a3, 0x004388, 0x01336d]],
            Kind::Current => [[0x7e3302, 0x964303, 0xae5401, 0xc66604, 0xdd7906, 0xf58d08, 0xfea950, 0xffc78d, 0xfee3c5], [0xfea84d, 0xf68e0a, 0xe07b03, 0xca6a04, 0xb45904, 0x9e4903, 0x883a01, 0x722c02, 0x5d1f01]],
        }
    }
}

/// The most steps of volts, and the steps of current: what a legend can hold and an eye tell apart.
const STEPS: f64 = 8.0;
const DENSITIES: usize = 7;
/// How far an outline may stray from the mesh's, mm, and the most numbers a map may have before that is doubled.
const SLACK: f64 = 0.01;
const MOST: usize = 60_000;
/// The share of a plane's copper that may be denser than the peak the map names: at the corner of a contact the density has no end, and a finer mesh only
/// finds more of it.
const CORNERS: f64 = 0.001;

/// The next of 1, 2, 5, 10, 20... at or above `v` (`up`), or at or below it.
pub fn round_number(v: f64, up: bool) -> f64 {
    let ten = 10f64.powf(v.log10().floor());
    let near = [1.0, 2.0, 5.0, 10.0].map(|k| k * ten);
    let r = if up { near.into_iter().find(|n| *n >= v * (1.0 - 1e-9)) } else { near.into_iter().rev().find(|n| *n <= v * (1.0 + 1e-9)) };
    sig(r.unwrap_or(v))
}
/// Where each step of colour begins, from 0: volts in even steps, densities in steps of 1, 2, 5 below the peak (they span decades).
fn steps(kind: Kind, peak: f64) -> Vec<f64> {
    if !(peak > 0.0 && peak.is_finite()) { return vec![0.0] }
    if kind == Kind::Voltage {
        let by = round_number(peak / STEPS, true);
        return (0..STEPS as usize).map(|i| sig(i as f64 * by)).take_while(|t| *t < peak).collect()
    }
    let mut out = vec![round_number(peak, false)];
    while out.len() < DENSITIES - 1 { out.push(round_number(out[out.len() - 1] * 0.999, false)) }
    out.push(0.0); out.reverse(); out
}
fn step_of(at: &[f64], v: f64) -> usize { at.iter().rposition(|t| v >= *t).unwrap_or(0) }

/// The shapes of a map: by layer, by step, outlines that turn one way (and holes the other).
#[derive(Default)]
struct Shapes(BTreeMap<usize, BTreeMap<usize, Vec<Ring>>>);
impl Shapes {
    fn add(&mut self, layer: usize, step: usize, r: Ring) { if r.len() > 2 { self.0.entry(layer).or_default().entry(step).or_default().push(r) } }
    /// A shape without holes of its own: turned the way outlines turn.
    fn outline(&mut self, layer: usize, step: usize, mut r: Ring) { if area2(&r) < 0.0 { r.reverse() } self.add(layer, step, r) }
    fn numbers(&self) -> usize { self.0.values().flat_map(|l| l.values()).flatten().map(|r| r.len() * 2).sum() }
}

/// A stretch of track from `a` to `b`, `half` as wide to each side, with a round end where `round` says.
fn bar(a: Pt, b: Pt, half: f64, round: [bool; 2]) -> Ring {
    const N: usize = 6;
    let turn = (b[1] - a[1]).atan2(b[0] - a[0]);
    let end = |c: Pt, from: f64, round: bool| (0..=N).filter(move |i| round || *i == 0 || *i == N).map(move |i| { let t = from + std::f64::consts::PI * i as f64 / N as f64; [c[0] + half * t.cos(), c[1] + half * t.sin()] });
    let quarter = std::f64::consts::FRAC_PI_2;
    end(b, turn - quarter, round[1]).chain(end(a, turn + quarter, round[0])).collect()
}

/// The outlines of the part of a mesh where `v` is at least `least`, holes turning the other way: each triangle's part, without the sides it
/// shares with its neighbours. `on` leaves triangles out.
pub fn above(pts: &[Pt], tris: &[[u32; 3]], v: &[f64], on: &[bool], least: f64) -> Vec<Ring> {
    type Id = (u32, u32); // a corner twice, or the two ends of the side that is cut
    let (all, of) = sides(tris);
    let mut next: HashMap<Id, Vec<Id>> = HashMap::new();
    let mut at: HashMap<Id, Pt> = HashMap::new();
    for (t, c) in tris.iter().enumerate().filter(|t| on[t.0]) {
        let q = c.map(|i| pts[i as usize]);
        let order = if area2(&q) >= 0.0 { [0, 1, 2] } else { [0, 2, 1] };
        let inside = |k: usize| v[c[k] as usize] >= least;
        if !order.iter().any(|k| inside(*k)) { continue }
        let mut mark = |i: usize, j: usize| -> Id { // where the step lies on the side from corner i to corner j
            let id = (c[i].min(c[j]), c[i].max(c[j]));
            let (a, b) = (id.0 as usize, id.1 as usize);
            let s = ((least - v[a]) / (v[b] - v[a])).clamp(0.0, 1.0);
            let (a, b) = (pts[a], pts[b]);
            at.insert(id, [a[0] + s * (b[0] - a[0]), a[1] + s * (b[1] - a[1])]); id
        };
        let (mut enters, mut leaves) = (None, None);
        for k in 0..3 {
            let (i, j) = (order[k], order[(k + 1) % 3]);
            let edge = all[of[t][3 - i - j] as usize].t[1] == FREE;
            let (a, b) = match (inside(i), inside(j)) {
                (true, true) => ((c[i], c[i]), (c[j], c[j])),
                (true, false) => { let m = mark(i, j); leaves = Some(m); ((c[i], c[i]), m) }
                (false, true) => { let m = mark(i, j); enters = Some(m); (m, (c[j], c[j])) }
                _ => continue,
            };
            if edge && a != b { next.entry(a).or_default().push(b) }
        }
        if let (Some(a), Some(b)) = (leaves, enters) { next.entry(a).or_default().push(b) }
    }
    let place = |id: Id| if id.0 == id.1 { pts[id.0 as usize] } else { at[&id] };
    let mut starts: Vec<Id> = next.keys().copied().collect();
    starts.sort_unstable();
    let mut out = vec![];
    for s in starts {
        while let Some(first) = next.get_mut(&s).and_then(Vec::pop) {
            let (mut ring, mut i) = (vec![place(s)], first);
            while i != s { ring.push(place(i)); let Some(n) = next.get_mut(&i).and_then(Vec::pop) else { break }; i = n }
            out.push(ring);
        }
    }
    out
}

/// The triangles of the copper the source reaches; the rest of a fill is not part of the net's way.
fn reached(p: &Pour) -> Vec<bool> {
    let mut up: Vec<u32> = (0..p.sheet.pts.len() as u32).collect();
    fn root(up: &mut [u32], mut i: u32) -> u32 { while up[i as usize] != i { up[i as usize] = up[up[i as usize] as usize]; i = up[i as usize] } i }
    for t in &p.sheet.tris { for k in 1..3 { let (a, b) = (root(&mut up, t[0]), root(&mut up, t[k])); up[a.max(b) as usize] = a.min(b) } }
    let mut live = vec![false; up.len()];
    for (i, t) in p.sheet.tie.iter().enumerate() { if *t != FREE && p.live[*t as usize] { let r = root(&mut up, i as u32); live[r as usize] = true } }
    p.sheet.tris.iter().map(|t| live[root(&mut up, t[0]) as usize]).collect()
}
/// Each triangle's area (mm²) and current density (A/mm²).
fn densities(p: &Pour) -> Vec<(f64, f64)> {
    p.sheet.tris.iter().map(|t| {
        let (q, u) = (t.map(|i| p.sheet.pts[i as usize]), t.map(|i| p.volts[i as usize]));
        let (ax, ay, bx, by) = (q[1][0] - q[0][0], q[1][1] - q[0][1], q[2][0] - q[0][0], q[2][1] - q[0][1]);
        let (d, s, r) = (ax * by - bx * ay, u[1] - u[0], u[2] - u[0]);
        (d.abs() / 2.0, p.sheet.siemens / p.thick * ((s * by - r * ay) / d).hypot((r * ax - s * bx) / d))
    }).collect()
}
/// What the triangles have, at their corners: each corner the mean of those round it, by area.
fn at_corners(p: &Pour, of: &[(f64, f64)]) -> Vec<f64> {
    let mut sum = vec![(0.0, 0.0); p.sheet.pts.len()];
    for (t, (a, j)) in p.sheet.tris.iter().zip(of) { for i in t { let s = &mut sum[*i as usize]; s.0 += a; s.1 += a * j } }
    sum.into_iter().map(|(a, j)| if a > 0.0 { j / a } else { 0.0 }).collect()
}

fn to_mm(p: P) -> Pt { [p.0 / 1e6, p.1 / 1e6] }

/// The map as the clients take it, its lengths in whole micrometres as the board's plot has them:
/// `{kind, steps, colors: {dark, light}, peak, layers: [{layer, name, steps: [[step, [ring]]]}], marks}`. `steps` are where each colour begins (V or
/// A/mm²); a layer's rings are `[x, y, x, y...]`, painted in order with the non-zero rule; `layer` is the plot's own number of it.
pub fn draw(f: &Field, kind: Kind) -> Value {
    let live: Vec<Vec<bool>> = f.sheets.iter().map(reached).collect();
    // the highest value, and where it is
    let mut top: (f64, Option<(Pt, usize)>) = (0.0, None);
    let mut higher = |v: f64, p: Pt, l: usize| if v > top.0 { top = (v, Some((p, l))) };
    let mut values: Vec<Vec<f64>> = vec![];
    match kind {
        Kind::Voltage => {
            for p in &f.pieces { higher(p.volts.0.max(p.volts.1), [0.0, 0.0], 0) }
            for p in &f.pads { higher(p.volts, [0.0, 0.0], 0) }
            for (p, on) in f.sheets.iter().zip(&live) {
                for (t, _) in p.sheet.tris.iter().zip(on).filter(|t| *t.1) { for i in t { higher(p.volts[*i as usize], [0.0, 0.0], 0) } }
                values.push(p.volts.clone());
            }
        }
        Kind::Current => {
            for p in &f.pieces { match p.at {
                Where::Track { layer, a, b, .. } => higher(p.density, to_mm(((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0)), layer),
                Where::Barrel { via, upper } => higher(p.density, f.vias[via].0, upper),
            } }
            for (p, on) in f.sheets.iter().zip(&live) {
                let of = densities(p);
                let mut by: Vec<usize> = (0..of.len()).filter(|t| on[*t]).collect();
                by.sort_unstable_by(|a, b| of[*b].1.total_cmp(&of[*a].1));
                let mut left = by.iter().map(|t| of[*t].0).sum::<f64>() * CORNERS;
                if let Some(t) = by.into_iter().find(|t| { left -= of[*t].0; left < 0.0 }) {
                    let q = p.sheet.tris[t].map(|i| p.sheet.pts[i as usize]);
                    higher(of[t].1, [(q[0][0] + q[1][0] + q[2][0]) / 3.0, (q[0][1] + q[1][1] + q[2][1]) / 3.0], p.sheet.layer);
                }
                values.push(at_corners(p, &of));
            }
        }
    }
    let (peak, place) = top;
    let at = steps(kind, peak);
    let mut slack = SLACK;
    let shapes = loop { let s = shapes(f, kind, &at, &live, &values, slack); if s.numbers() <= MOST || slack > 1.0 { break s } slack *= 2.0 };

    let um = |v: f64| (v * 1000.0).round() as i64;
    let layers: Vec<Value> = shapes.0.iter().rev().map(|(l, by)| json!({"layer": bp_kicad_core::board::layer_id(&f.layers[*l]), "name": f.layers[*l],
        "steps": by.iter().map(|(k, rs)| json!([k, rs.iter().map(|r| r.iter().flat_map(|p| [um(p[0]), um(p[1])]).collect::<Vec<_>>()).collect::<Vec<_>>()])).collect::<Vec<_>>()})).collect();
    // the source, the loads and, for current, where it is densest
    let mut marks: Vec<Value> = vec![];
    for p in f.pads.iter().filter(|p| p.source || p.amps.is_some()) {
        if marks.iter().any(|m| m["pad"] == p.name.as_str()) { continue }
        marks.push(json!({"at": [um(p.centre[0]), um(p.centre[1])], "pad": p.name, "source": p.source, "amps": p.amps.map(sig), "volts": sig(p.volts)}));
    }
    if let (Kind::Current, Some((p, l))) = (kind, place) { marks.push(json!({"at": [um(p[0]), um(p[1])], "peak": sig(peak), "layer": bp_kicad_core::board::layer_id(&f.layers[l])})) }
    let pick = |c: [u32; 9]| -> Vec<String> { (0..at.len()).map(|i| format!("#{:06x}", c[if at.len() < 2 { 4 } else { (i * 8 + (at.len() - 1) / 2) / (at.len() - 1) }])).collect() };
    let [dark, light] = kind.colours();
    json!({"kind": kind.name(), "steps": at, "colors": {"dark": pick(dark), "light": pick(light)}, "peak": sig(peak), "layers": layers, "marks": marks})
}

fn shapes(f: &Field, kind: Kind, at: &[f64], live: &[Vec<bool>], values: &[Vec<f64>], slack: f64) -> Shapes {
    let mut out = Shapes::default();
    for ((p, on), v) in f.sheets.iter().zip(live).zip(values) {
        let l = p.sheet.layer;
        for (k, t) in at.iter().enumerate() { for r in above(&p.sheet.pts, &p.sheet.tris, v, on, if k == 0 { f64::NEG_INFINITY } else { *t }) { out.add(l, k, thin(&r, slack)) } }
        // the copper that was cut out of the sheet where something feeds it; a pad's own current is not known
        let mut seen = vec![(0.0, 0); p.sheet.contacts.len()];
        for (t, v) in p.sheet.tie.iter().zip(v) { if *t != FREE { let s = &mut seen[*t as usize]; s.0 += v; s.1 += 1 } }
        for ((c, (sum, n)), live) in p.sheet.contacts.iter().zip(seen).zip(&p.live) { if n > 0 && *live && !c.2 { out.outline(l, step_of(at, sum / n as f64), c.1.clone()) } }
    }
    if kind == Kind::Voltage { for g in &f.flats { out.outline(g.layer, step_of(at, g.volts), thin(&g.ring, slack)) } }
    let mut barrels: BTreeMap<(usize, usize), f64> = BTreeMap::new(); // a via on a layer: its volts there, or the denser of its barrel's two sides
    for p in &f.pieces { match p.at {
        Where::Barrel { via, upper } => for (l, v) in [(upper, p.volts.0), (upper + 1, p.volts.1)] { let e = barrels.entry((via, l)).or_insert(0.0); *e = e.max(if kind == Kind::Voltage { v } else { p.density }) },
        Where::Track { layer, a, b, half } => {
            let (a, b, half) = (to_mm(a), to_mm(b), half / 1e6);
            if kind == Kind::Current { out.outline(layer, step_of(at, p.density), bar(a, b, half, [true; 2])); continue }
            // from its low end to its high end, a stretch for each step; each runs a little on, under the next
            let (a, b, lo, hi) = if p.volts.0 <= p.volts.1 { (a, b, p.volts.0, p.volts.1) } else { (b, a, p.volts.1, p.volts.0) };
            let along = |s: f64| [a[0] + s * (b[0] - a[0]), a[1] + s * (b[1] - a[1])];
            let len = (b[0] - a[0]).hypot(b[1] - a[1]);
            let (first, last) = (step_of(at, lo), step_of(at, hi));
            for k in first..=last {
                let s = if k == first { 0.0 } else { (at[k] - lo) / (hi - lo) };
                let e = if k == last { 1.0 } else { ((at[k + 1] - lo) / (hi - lo) + half / 5.0 / len).min(1.0) };
                if e > s { out.outline(layer, k, bar(along(s), along(e), half, [k == first, k == last])) }
            }
        }
    } }
    for ((via, l), v) in barrels { let (c, d) = f.vias[via]; out.outline(l, step_of(at, v), oval(c, d, d, 0.0)) }
    if kind == Kind::Voltage { for p in &f.pads { for l in p.layers.0..=p.layers.1 { out.outline(l, step_of(at, p.volts), p.ring.clone()) } } }
    out
}

#[cfg(test)]
#[path = "copper_map_tests.rs"]
mod tests;
