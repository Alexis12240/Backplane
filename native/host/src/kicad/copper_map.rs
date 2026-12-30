//! The map of a solved net (docs/kicad-copper.md, "The map"): its copper as filled shapes in steps of colour too fine to tell apart, by the volts lost on the
//! way from the source or by how dense the current is. The clients only paint what is here, layer by layer and step by step.
//!
//! In a plane each step runs on under the next few, which are painted over it, so no seam shows between two; the first is all of the copper. (Were each
//! all that is higher, a large board's outlines would be in the map sixty times, and be thinned until they strayed a millimetre.) A stretch of track is cut
//! where its volts pass from one step to the next.
use super::super::copper_plane::{oval, sides, thin, Side, FREE};
use super::super::pcb3d::geom::{area2, Pt, Ring};
use super::{sig, Field, Pour, Where, P};
use rayon::prelude::*;
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind { Voltage, Current }
impl Kind {
    pub const ALL: [Kind; 2] = [Kind::Voltage, Kind::Current];
    pub fn name(self) -> &'static str { match self { Kind::Voltage => "voltage", Kind::Current => "current" } }
    pub fn of(s: &str) -> Option<Kind> { Self::ALL.into_iter().find(|k| k.name() == s) }
}

/// The magma colours, low to high, evenly spaced: dark purple, red, pale yellow. Lightness rises all the way, so more reads as more without the hue.
const MAGMA: [[u8; 3]; 9] = [[0x00, 0x00, 0x04], [0x1d, 0x11, 0x47], [0x51, 0x12, 0x7c], [0x82, 0x26, 0x81], [0xb6, 0x36, 0x79], [0xe6, 0x51, 0x64], [0xfb, 0x88, 0x61], [0xfe, 0xc2, 0x87], [0xfc, 0xfd, 0xbf]];
/// `n` colours of it, evenly between two of its places (0 to 1).
pub fn magma(n: usize, from: f64, to: f64) -> Vec<String> {
    (0..n).map(|i| {
        let x = (from + (to - from) * if n < 2 { 1.0 } else { i as f64 / (n - 1) as f64 }) * 8.0;
        let k = (x as usize).min(7);
        let [r, g, b] = [0, 1, 2].map(|c| (MAGMA[k][c] as f64 + (x - k as f64) * (MAGMA[k + 1][c] as f64 - MAGMA[k][c] as f64)).round() as u8);
        format!("#{r:02x}{g:02x}{b:02x}")
    }).collect()
}
/// A map's colours, one a step: what is darkest is left out on the dark ground, what is palest on the light one.
pub fn colours(n: usize) -> Value { json!({"dark": magma(n, 0.25, 1.0), "light": magma(n, 0.08, 0.86)}) }

/// The steps of colour, more than an eye tells apart; the most numbers a legend holds for volts, and for current.
const FINE: usize = 64;
/// How many steps a step of a plane takes in, itself and those over it.
const UNDER: usize = 4;
const TICKS: f64 = 8.0;
const DENSITIES: usize = 6;
/// How far an outline may stray from the mesh's, mm, and the most numbers a map may have before it may stray half as much again.
const SLACK: f64 = 0.01;
const MOST: usize = 250_000;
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
/// Where each step of colour begins, from 0, and the numbers of the legend with their places on it (0 to 1, the peak at 1). Volts go evenly; densities
/// span decades and go by their logarithm, all that is under the first number in the first colour.
fn scale(kind: Kind, peak: f64) -> (Vec<f64>, Vec<(f64, f64)>) {
    if !(peak > 0.0 && peak.is_finite()) { return (vec![0.0], vec![]) }
    let part = |i: usize| i as f64 / FINE as f64;
    if kind == Kind::Voltage {
        let by = round_number(peak / TICKS, true);
        return ((0..FINE).map(|i| peak * part(i)).collect(), topped((0..=TICKS as usize).map(|i| sig(i as f64 * by)).take_while(|t| *t <= peak).map(|t| (t, t / peak)).collect(), peak))
    }
    let mut at = vec![round_number(peak, false)];
    while at.len() < DENSITIES { at.push(round_number(at[at.len() - 1] * 0.999, false)) }
    at.reverse();
    let (low, span) = (at[0], (peak / at[0]).ln());
    ((0..FINE).map(|i| if i == 0 { 0.0 } else { low * (span * part(i)).exp() }).collect(), topped(at.into_iter().map(|t| (t, (t / low).ln() / span)).collect(), peak))
}
/// The peak itself at the top of a legend, unless a number is too near to write both.
fn topped(mut ticks: Vec<(f64, f64)>, peak: f64) -> Vec<(f64, f64)> { if ticks.last().is_none_or(|t| t.1 < 0.9) { ticks.push((peak, 1.0)) } ticks }
pub fn step_of(at: &[f64], v: f64) -> usize { at.iter().rposition(|t| v >= *t).unwrap_or(0) }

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
pub fn bar(a: Pt, b: Pt, half: f64, round: [bool; 2]) -> Ring {
    const N: usize = 6;
    let turn = (b[1] - a[1]).atan2(b[0] - a[0]);
    let end = |c: Pt, from: f64, round: bool| (0..=N).filter(move |i| round || *i == 0 || *i == N).map(move |i| { let t = from + std::f64::consts::PI * i as f64 / N as f64; [c[0] + half * t.cos(), c[1] + half * t.sin()] });
    let quarter = std::f64::consts::FRAC_PI_2;
    end(b, turn - quarter, round[1]).chain(end(a, turn + quarter, round[0])).collect()
}

/// From where to where a plane's step goes: the first is all of the copper.
fn band(at: &[f64], k: usize) -> (f64, f64) { if k == 0 { (f64::NEG_INFINITY, f64::INFINITY) } else { (at[k], at.get(k + UNDER).copied().unwrap_or(f64::INFINITY)) } }
/// The triangles that each step's outlines go by, of those `on`: those that an end of the step cuts, and those at the sheet's edge that have some of it. The
/// rest of a step lies inside, where every side is shared.
fn crossed(p: &Pour, (all, of): &(Vec<Side>, Vec<[u32; 3]>), v: &[f64], on: &[bool], at: &[f64]) -> Vec<Vec<u32>> {
    let mut out = vec![vec![]; at.len()];
    for (t, c) in p.sheet.tris.iter().enumerate().filter(|t| on[t.0]) {
        let (lo, hi) = c.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(l, h), i| (l.min(v[*i as usize]), h.max(v[*i as usize])));
        let edge = of[t].iter().any(|s| all[*s as usize].t[1] == FREE);
        for (k, out) in out.iter_mut().enumerate() {
            let (from, to) = band(at, k);
            if hi >= from && lo < to && (edge || lo < from || hi >= to) { out.push(t as u32) }
        }
    }
    out
}
/// The outlines of the part of a mesh where `v` is at least `from` and under `to`, holes turning the other way: each triangle's part, without the sides
/// it shares with its neighbours. `on`: the triangles to look at (`crossed`).
fn between(p: &Pour, (all, of): &(Vec<Side>, Vec<[u32; 3]>), v: &[f64], on: &[u32], (from, to): (f64, f64)) -> Vec<Ring> {
    type Id = (u32, u32, bool); // a corner twice, or the two ends of the side that is cut, and whether at `to`
    let mut next: HashMap<Id, Vec<Id>> = HashMap::new();
    let mut at: HashMap<Id, Pt> = HashMap::new();
    for t in on.iter().map(|t| *t as usize) {
        let c = &p.sheet.tris[t];
        let q = c.map(|i| p.sheet.pts[i as usize]);
        let order = if area2(&q) >= 0.0 { [0, 1, 2] } else { [0, 2, 1] };
        let place = c.map(|i| { let v = v[i as usize]; if v < from { 0 } else if v < to { 1 } else { 2 } });
        let mut mark = |i: usize, j: usize, end: bool| -> Id { // where an end of the step lies on the side from corner i to corner j
            let id = (c[i].min(c[j]), c[i].max(c[j]), end);
            let (a, b) = (id.0 as usize, id.1 as usize);
            let s = ((if end { to } else { from } - v[a]) / (v[b] - v[a])).clamp(0.0, 1.0);
            let (a, b) = (p.sheet.pts[a], p.sheet.pts[b]);
            at.insert(id, [a[0] + s * (b[0] - a[0]), a[1] + s * (b[1] - a[1])]); id
        };
        // what each side has of the step, in turn; from where one leaves it to where the next comes in goes a cut
        let mut parts: Vec<(Id, Id)> = Vec::with_capacity(3);
        for k in 0..3 {
            let (i, j) = (order[k], order[(k + 1) % 3]);
            if place[i] == place[j] && place[i] != 1 { continue }
            let a = if place[i] == 1 { (c[i], c[i], false) } else { mark(i, j, place[i] == 2) };
            let b = if place[j] == 1 { (c[j], c[j], false) } else { mark(i, j, place[j] == 2) };
            if all[of[t][3 - i - j] as usize].t[1] == FREE { next.entry(a).or_default().push(b) }
            parts.push((a, b));
        }
        for (k, part) in parts.iter().enumerate() { let (a, b) = (part.1, parts[(k + 1) % parts.len()].0); if a != b { next.entry(a).or_default().push(b) } }
    }
    let place = |id: Id| if id.0 == id.1 { p.sheet.pts[id.0 as usize] } else { at[&id] };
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
/// What the triangles have, at their corners: each corner the mean of those round it, by area, and then twice of those means, or the triangles show.
fn at_corners(p: &Pour, of: &[(f64, f64)]) -> Vec<f64> {
    let round = |of: &dyn Fn(usize) -> f64, areas: &[(f64, f64)]| -> Vec<f64> {
        let mut sum = vec![(0.0, 0.0); p.sheet.pts.len()];
        for (k, (t, (a, _))) in p.sheet.tris.iter().zip(areas).enumerate() { let j = of(k); for i in t { let s = &mut sum[*i as usize]; s.0 += a; s.1 += a * j } }
        sum.into_iter().map(|(a, j)| if a > 0.0 { j / a } else { 0.0 }).collect()
    };
    let mut v = round(&|k| of[k].1, of);
    for _ in 0..2 { v = round(&|k| p.sheet.tris[k].iter().map(|i| v[*i as usize]).sum::<f64>() / 3.0, of) }
    v
}

fn to_mm(p: P) -> Pt { [p.0 / 1e6, p.1 / 1e6] }

/// The map as the clients take it, its lengths in whole micrometres as the board's plot has them:
/// `{kind, steps, ticks: [[value, place]], colors: {dark, light}, peak, layers: [{layer, name, steps: [[step, [ring]]]}], marks}`. `steps` are where each colour begins (V or
/// A/mm²) and `ticks` the legend's numbers, 0 at its foot and 1 at its top; a layer's rings are `[x, y, x, y...]`, painted in order with the non-zero rule; `layer` is the plot's own number of it.
pub fn draw(f: &Field, kind: Kind) -> Value {
    let (seen, top) = see(f, kind);
    let (at, ticks) = scale(kind, top.0);
    paint(&[(f, seen)], kind, top, at, ticks)
}
/// Volts and densities that several circuits' maps share, so that one colour means one thing on all of them: from the lowest volts to the highest,
/// ground among them, and up to the densest current. The fields are lifted (`Field::lift`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Range { pub low: f64, pub high: f64, pub dense: f64 }
impl Range {
    pub fn of<'a>(fields: impl Iterator<Item = &'a Field>) -> Range {
        fields.fold(Range { low: 0.0, high: 0.0, dense: 0.0 }, |r, f| {
            let (low, high) = f.pads.iter().fold((r.low, r.high), |(l, h), p| (l.min(p.volts), h.max(p.volts)));
            Range { low, high, dense: r.dense.max(f.dense) }
        })
    }
}
/// The map of a whole circuit: the copper of several nets, by the volts it is at (not those lost in it) or by its current density.
pub fn draw_circuit(fields: &[&Field], kind: Kind, range: Range) -> Value {
    let seen: Vec<_> = fields.iter().map(|f| (*f, see(f, kind))).collect();
    let mut top: Top = (0.0, None);
    for (_, (_, t)) in &seen { if t.0 > top.0 { top = *t } }
    let seen: Vec<_> = seen.into_iter().map(|(f, (s, _))| (f, s)).collect();
    let (at, ticks) = shared(kind, range);
    paint(&seen, kind, top, at, ticks)
}
/// Where each step of colour begins on a range that several maps share, and the legend's numbers with their places on it.
pub fn shared(kind: Kind, range: Range) -> (Vec<f64>, Vec<(f64, f64)>) {
    if kind == Kind::Current { return scale(kind, range.dense) }
    let span = range.high - range.low;
    if !(span > 0.0 && span.is_finite()) { return (vec![0.0], vec![]) }
    let by = round_number(span / TICKS, true);
    let ticks = ((range.low / by - 1e-9).ceil() as i64..=(range.high / by + 1e-9).floor() as i64).map(|i| (sig(i as f64 * by), (i as f64 * by - range.low) / span)).collect();
    ((0..FINE).map(|i| range.low + span * i as f64 / FINE as f64).collect(), topped(ticks, range.high))
}
/// A field's densest current, A/mm².
pub fn densest(f: &Field) -> f64 { see(f, Kind::Current).1.0 }

/// The highest value, and where it is.
type Top = (f64, Option<(Pt, usize)>);
/// What a field's planes have at their corners, and which of their triangles the source reaches.
struct Seen { live: Vec<Vec<bool>>, values: Vec<Vec<f64>> }
fn see(f: &Field, kind: Kind) -> (Seen, Top) {
    let live: Vec<Vec<bool>> = f.sheets.iter().map(reached).collect();
    let mut top: Top = (0.0, None);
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
    (Seen { live, values }, top)
}
fn paint(of: &[(&Field, Seen)], kind: Kind, (peak, place): Top, at: Vec<f64>, ticks: Vec<(f64, f64)>) -> Value {
    // each sheet's outlines, a step at a time, the sheets on cores of their own: they are only thinned below
    let outlines: Vec<Vec<Vec<Vec<Ring>>>> = of.iter().map(|(f, seen)| (0..f.sheets.len()).into_par_iter().map(|i| {
        let (p, v) = (&f.sheets[i], &seen.values[i]);
        let edges = sides(&p.sheet.tris);
        crossed(p, &edges, v, &seen.live[i], &at).into_par_iter().enumerate().map(|(k, on)| between(p, &edges, v, &on, band(&at, k))).collect()
    }).collect()).collect();
    let mut slack = SLACK;
    let shapes = loop {
        let mut s = Shapes::default();
        for ((f, seen), rings) in of.iter().zip(&outlines) { shapes(&mut s, f, kind, &at, &seen.values, rings, slack) }
        if s.numbers() <= MOST * of.len().max(1) || slack > 1.0 { break s }
        slack *= 1.5
    };
    let names = of.first().map(|o| o.0.layers.as_slice()).unwrap_or_default();

    let um = |v: f64| (v * 1000.0).round() as i64;
    let layers: Vec<Value> = shapes.0.iter().rev().map(|(l, by)| json!({"layer": bp_kicad_core::board::layer_id(&names[*l]), "name": names[*l],
        "steps": by.iter().map(|(k, rs)| json!([k, rs.iter().map(|r| r.iter().flat_map(|p| [um(p[0]), um(p[1])]).collect::<Vec<_>>()).collect::<Vec<_>>()])).collect::<Vec<_>>()})).collect();
    // the source, the loads and, for current, where it is densest
    let mut marks: Vec<Value> = vec![];
    for p in of.iter().flat_map(|o| &o.0.pads).filter(|p| p.source || p.amps.is_some()) {
        if marks.iter().any(|m| m["pad"] == p.name.as_str()) { continue }
        marks.push(json!({"at": [um(p.centre[0]), um(p.centre[1])], "pad": p.name, "source": p.source, "amps": p.amps.map(sig), "volts": sig(p.volts)}));
    }
    if let (Kind::Current, Some((p, l))) = (kind, place) { marks.push(json!({"at": [um(p[0]), um(p[1])], "peak": sig(peak), "layer": bp_kicad_core::board::layer_id(&names[l])})) }
    json!({"kind": kind.name(), "steps": at.iter().map(|v| sig(*v)).collect::<Vec<_>>(), "ticks": ticks.iter().map(|(v, p)| json!([sig(*v), sig(*p)])).collect::<Vec<_>>(), "colors": colours(at.len()), "peak": sig(peak), "layers": layers, "marks": marks})
}

fn shapes(out: &mut Shapes, f: &Field, kind: Kind, at: &[f64], values: &[Vec<f64>], outlines: &[Vec<Vec<Ring>>], slack: f64) {
    for ((p, v), rings) in f.sheets.iter().zip(values).zip(outlines) {
        let l = p.sheet.layer;
        for (k, rs) in rings.iter().enumerate() { for r in rs { out.add(l, k, thin(r, slack)) } }
        // the copper that was cut out of the sheet where something feeds it; a pad's own current is not known
        let mut seen = vec![(0.0, 0); p.sheet.contacts.len()];
        for (t, v) in p.sheet.tie.iter().zip(v) { if *t != FREE { let s = &mut seen[*t as usize]; s.0 += v; s.1 += 1 } }
        for ((c, (sum, n)), live) in p.sheet.contacts.iter().zip(seen).zip(&p.live) { if n > 0 && *live && !c.2 { out.outline(l, step_of(at, sum / n as f64), c.1.clone()) } }
    }
    if kind == Kind::Voltage { for g in &f.flats { out.outline(g.layer, step_of(at, g.volts), thin(&g.ring, slack)) } }
    let mut barrels: BTreeMap<(usize, usize), f64> = BTreeMap::new(); // a via on a layer: its volts there, or the denser of its barrel's two sides
    for p in &f.pieces { match p.at {
        Where::Barrel { via, upper } => for (l, v) in [(upper, p.volts.0), (upper + 1, p.volts.1)] { let e = barrels.entry((via, l)).or_insert(f64::NEG_INFINITY); *e = e.max(if kind == Kind::Voltage { v } else { p.density }) },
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
}

#[cfg(test)]
#[path = "copper_map_tests.rs"]
mod tests;
