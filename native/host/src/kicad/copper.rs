//! Voltage drop and loss in a net's tracks and vias at DC (docs/kicad-copper.md): the copper of one net as resistors, one source pad,
//! any number of loads in amps. The board is read by `formal::extract`; nothing here is one of its proved checks.
//!
//! What is modelled: tracks (arcs at their true length), via barrels between the layers they join, pads as single points. What is not:
//! zone fills. Where a fill could carry part of the current the answer is `NotComputed`, never a number that leaves it out.
use super::formal::extract::{self, PadRef, Pcb};
use super::formal::geom::Pt;
use super::formal::polygon::inside_eo;
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet, HashMap};

/// Annealed copper at 20 °C, ohm metres, and its temperature coefficient per kelvin.
const RHO_20: f64 = 1.724e-8;
const ALPHA_20: f64 = 0.00393;
/// 1 oz copper, nm: what a layer without a thickness in the file is taken to be, and a via's barrel is compared with.
const OZ_NM: f64 = 35_000.0;
/// Below this the answer also has the worst drop and the loss with the copper this hot, °C: a warm board, chosen to show how much they move.
const HOT_C: f64 = 60.0;
/// The foil an inner layer starts from and the least that may be left of it, um: IPC-A-600J class 2, as Eurocircuits prints it.
const INNER_LEAST: [(f64, f64); 5] = [(12.0, 9.3), (18.0, 11.4), (35.0, 24.9), (70.0, 55.7), (105.0, 86.6)];
/// Two points this near on a track are one point, nm.
const EPS: f64 = 1_000.0;

/// The question: volts lost from `source` to each of `loads` (pad, amps) on `net`.
#[derive(Clone, Debug)]
pub struct Ask { pub net: String, pub source: String, pub loads: Vec<(String, f64)>, pub copper_c: f64, pub plating_um: f64 }

/// A track or via that carries current: its largest current, what the table allows it, and the watts lost in it.
#[derive(Clone, Debug)]
pub struct Item { pub what: String, pub amps: f64, pub limit: f64, pub watts: f64 }
impl Item { pub fn ratio(&self) -> f64 { self.amps / self.limit } }

#[derive(Clone, Debug, Default)]
pub struct Solved {
    /// volts lost at each load, in the order asked
    pub drops: Vec<f64>,
    pub watts: f64,
    /// the largest current imbalance at a node, amps (rounding only)
    pub imbalance: f64,
    /// what carries current, most loaded first
    pub items: Vec<Item>,
}
#[derive(Clone, Debug)]
pub enum Outcome { Solved(Solved), NotComputed(String) }

#[derive(Clone, Debug)]
pub struct Answer { pub outcome: Outcome, pub warnings: Vec<String>, pub copper: Vec<(String, f64)> }

// ---- resistances and limits

fn rho(c: f64) -> f64 { RHO_20 * (1.0 + ALPHA_20 * (c - 20.0)) }
/// Ohms of `len` nm of copper of cross-section `area` nm².
fn ohms(len: f64, area: f64, c: f64) -> f64 { rho(c) * len * 1e9 / area }
/// The cross-section of a barrel: the plating on the wall of a finished hole.
fn barrel(drill: f64, plating: f64) -> f64 { std::f64::consts::PI * (drill + plating) * plating }
/// Amps for a 10 °C rise in a track `w` by `t` nm (docs/kicad-copper.md, "Current limit"): the lower of IPC-2221's formula and, on an outer
/// layer, Brooks and Adam's fit of IPC-2152's data, which allows less in wide tracks. An inner layer has half of IPC-2221's, as that standard
/// does; IPC-2152 allows more there. Not `formal::power`'s table: that one is over both in wide tracks.
fn limit(w: f64, t: f64, inner: bool) -> f64 {
    const MIL: f64 = 25_400.0;
    const RISE: f64 = 10.0;
    let (w, t) = (w / MIL, t / MIL);
    let i2221 = 0.048 * RISE.powf(0.44) * (w * t).powf(0.725);
    if inner { i2221 / 2.0 } else { i2221.min((RISE * w.powf(1.15) * t / 215.3).sqrt()) }
}

// ---- plane geometry

type P = (f64, f64);
fn fp(p: Pt) -> P { (p.x as f64, p.y as f64) }
fn dist(a: P, b: P) -> f64 { (a.0 - b.0).hypot(a.1 - b.1) }
/// The nearest point of `a b` to `p`: how far along (0 to 1), and its distance.
fn project(a: P, b: P, p: P) -> (f64, f64) {
    let (d, l2) = ((b.0 - a.0, b.1 - a.1), (b.0 - a.0).powi(2) + (b.1 - a.1).powi(2));
    let t = if l2 == 0.0 { 0.0 } else { (((p.0 - a.0) * d.0 + (p.1 - a.1) * d.1) / l2).clamp(0.0, 1.0) };
    (t, dist((a.0 + t * d.0, a.1 + t * d.1), p))
}
fn seg_dist(a: P, b: P, c: P, d: P) -> f64 {
    let side = |p: P, q: P, r: P| (q.0 - p.0) * (r.1 - p.1) - (q.1 - p.1) * (r.0 - p.0);
    if side(a, b, c) * side(a, b, d) < 0.0 && side(c, d, a) * side(c, d, b) < 0.0 { return 0.0 }
    project(a, b, c).1.min(project(a, b, d).1).min(project(c, d, a).1).min(project(c, d, b).1)
}
/// How far a segment (or a point, given twice) is from a pad's copper as drawn: a circle or oval exactly, any other shape as its rectangle.
fn pad_gap(pad: &PadRef, a: Pt, b: Pt) -> f64 {
    let (s, c) = pad.deg.to_radians().sin_cos();
    let local = |p: Pt| { let (x, y) = ((p.x - pad.centre.x) as f64, (p.y - pad.centre.y) as f64); (x * c - y * s, x * s + y * c) };
    let (a, b, hw, hh) = (local(a), local(b), pad.size.0 as f64 / 2.0, pad.size.1 as f64 / 2.0);
    if matches!(pad.shape.as_str(), "circle" | "oval") {
        let hh = if pad.shape == "circle" { hw } else { hh };
        let (r, x, y) = (hw.min(hh), (hw - hh).max(0.0), (hh - hw).max(0.0));
        return (seg_dist(a, b, (-x, -y), (x, y)) - r).max(0.0)
    }
    if a.0.abs() <= hw && a.1.abs() <= hh { return 0.0 }
    let k = [(-hw, -hh), (hw, -hh), (hw, hh), (-hw, hh)];
    (0..4).map(|i| seg_dist(a, b, k[i], k[(i + 1) % 4])).fold(f64::MAX, f64::min)
}
/// Whether it touches the pad, to a nanometre.
fn hits(pad: &PadRef, a: Pt, b: Pt) -> bool { pad_gap(pad, a, b) <= 1.0 }

struct Sets(Vec<usize>);
impl Sets {
    fn node(&mut self) -> usize { self.0.push(self.0.len()); self.0.len() - 1 }
    fn root(&mut self, mut i: usize) -> usize { while self.0[i] != i { self.0[i] = self.0[self.0[i]]; i = self.0[i] } i }
    fn join(&mut self, a: usize, b: usize) { let (a, b) = (self.root(a), self.root(b)); self.0[a.max(b)] = a.min(b) }
}

// ---- the net's copper as resistors

/// A piece of copper between two nodes; `item` is the (kind, id) of `Pcb.what`.
struct Res { a: usize, b: usize, r: f64, limit: f64, item: (usize, usize) }
struct Net { sets: Sets, res: Vec<Res>, pads: Vec<(usize, usize)>, fills: Vec<(usize, Vec<usize>)> }

/// Each copper layer's thickness (nm), and the way from the middle of each layer to the middle of the next.
fn layers(b: &Pcb, warnings: &mut Vec<String>) -> (Vec<f64>, Vec<f64>) {
    let at = |name: &str| b.stack.iter().position(|l| l.0 == name);
    let mut unknown = vec![];
    let t: Vec<f64> = b.layers.iter().map(|n| match at(n).map(|i| b.stack[i].1).filter(|t| *t > 0) { Some(t) => t as f64, None => { unknown.push(n.as_str()); OZ_NM } }).collect();
    if !unknown.is_empty() { warnings.push(format!("the board gives no copper thickness for {}: 35 um (1 oz) is assumed", unknown.join(", "))) }
    let even = b.thickness as f64 / (b.layers.len().max(2) - 1) as f64;
    let gap = |i: usize| -> Option<f64> {
        let (u, v) = (at(&b.layers[i])?, at(&b.layers[i + 1])?);
        let d: i128 = b.stack.get(u + 1..v)?.iter().map(|l| l.1).sum();
        (d > 0).then(|| d as f64 + (t[i] + t[i + 1]) / 2.0)
    };
    let gaps = (0..b.layers.len().saturating_sub(1)).map(|i| gap(i).unwrap_or(even)).collect();
    (t, gaps)
}

fn build(b: &Pcb, net: usize, ask: &Ask, warnings: &mut Vec<String>) -> Result<(Net, Vec<f64>), String> {
    let bd = &b.model.board;
    let (thick, gaps) = layers(b, warnings);
    let last = b.layers.len() - 1;
    let mut n = Net { sets: Sets(vec![]), res: vec![], pads: vec![], fills: vec![] };
    let pads: Vec<(usize, &PadRef)> = b.pads.iter().filter(|p| bd.pads[p.pad].net == net).map(|p| (n.sets.node(), p)).collect();
    let on = |p: &PadRef, l: usize| bd.pads[p.pad].l0 <= l && l <= bd.pads[p.pad].l1;
    // a via is a node on every copper layer it passes, joined by its barrel
    let plating = ask.plating_um * 1000.0;
    let mut vias = vec![];
    for (i, v) in bd.vias.iter().enumerate().filter(|v| v.1.net == net) {
        if b.drills[i] <= 0 { return Err(format!("{} has no drill in the file", b.what[&(1, v.id)])) }
        let nodes: Vec<usize> = (v.l0..=v.l1).map(|_| n.sets.node()).collect();
        let area = barrel(b.drills[i] as f64, plating);
        for (k, w) in nodes.windows(2).enumerate() { n.res.push(Res { a: w[0], b: w[1], r: ohms(gaps[v.l0 + k], area, ask.copper_c), limit: limit(area / OZ_NM, OZ_NM, false), item: (1, v.id) }) }
        vias.push((v, nodes));
    }
    let tracks: Vec<_> = b.raw_tracks.iter().filter(|t| t.net == net).collect();
    let mut ends: BTreeMap<(usize, Pt), (usize, usize, f64)> = BTreeMap::new(); // node, tracks ending there, half a width
    for t in &tracks {
        if t.w <= 0 { return Err(format!("{} has no width in the file", b.what[&(0, t.id)])) }
        for e in [t.a, t.b] { ends.entry((t.layer, e)).or_insert_with(|| (n.sets.node(), 0, t.w as f64 / 2.0)).1 += 1 }
    }
    // what sits on what: a track end in a pad or a via; a via in a pad; a pad over another. Copper that only overlaps by its width
    // joins too, as it does for KiCad, but only where nothing nearer does: a curve of short pieces must keep its length
    let in_via = |v: &super::formal::pcb::Via, l: usize, p: Pt| v.l0 <= l && l <= v.l1 && dist(fp(v.c), fp(p)) <= v.dia as f64 / 2.0;
    let mut loose: HashMap<usize, f64> = HashMap::new(); // a track's free end, and half its width
    let mut joined: BTreeSet<usize> = BTreeSet::new(); // the pads something ends in or crosses
    for (&(l, p), &(node, uses, half)) in &ends {
        let mut alone = uses == 1;
        for (pn, pad) in &pads { if on(pad, l) && hits(pad, p, p) { n.sets.join(node, *pn); joined.insert(*pn); alone = false } }
        for (v, vn) in &vias { if in_via(v, l, p) { n.sets.join(node, vn[l - v.l0]); alone = false } }
        if !alone { continue }
        loose.insert(node, half);
        for (pn, pad) in &pads { if on(pad, l) && pad_gap(pad, p, p) <= half { n.sets.join(node, *pn); joined.insert(*pn); loose.remove(&node); } }
        for (v, vn) in &vias { if v.l0 <= l && l <= v.l1 && dist(fp(v.c), fp(p)) <= v.dia as f64 / 2.0 + half { n.sets.join(node, vn[l - v.l0]); loose.remove(&node); } }
    }
    for (v, vn) in &vias { for (pn, pad) in &pads { for l in v.l0..=v.l1 { if on(pad, l) && hits(pad, v.c, v.c) { n.sets.join(vn[l - v.l0], *pn); joined.insert(*pn); } } } }
    for (i, (pn, p)) in pads.iter().enumerate() { for (qn, q) in &pads[i + 1..] {
        if (0..=last).any(|l| on(p, l) && on(q, l)) && (hits(p, q.centre, q.centre) || hits(q, p.centre, p.centre)) { n.sets.join(*pn, *qn); joined.extend([*pn, *qn]) }
    } }
    // the tracks that cross a pad without ending in it; a pad with nothing else takes the nearest track whose side overlaps it
    let mut across: Vec<(usize, usize, &PadRef)> = vec![];
    for (pn, pad) in &pads {
        let before = across.len();
        across.extend(tracks.iter().filter(|t| on(pad, t.layer) && hits(pad, t.a, t.b) && !hits(pad, t.a, t.a) && !hits(pad, t.b, t.b)).map(|t| (t.id, *pn, *pad)));
        if across.len() > before || joined.contains(pn) { continue }
        let side = tracks.iter().filter(|t| on(pad, t.layer)).map(|t| (pad_gap(pad, t.a, t.b), t)).filter(|(d, t)| *d <= t.w as f64 / 2.0).min_by(|a, b| a.0.total_cmp(&b.0));
        across.extend(side.map(|(_, t)| (t.id, *pn, *pad)));
    }
    // each track, cut wherever something joins it on its way
    let mut along: Vec<Vec<usize>> = vec![];
    for t in &tracks {
        let (a, z, half) = (fp(t.a), fp(t.b), t.w as f64 / 2.0);
        let mut cuts: Vec<(f64, usize)> = vec![(0.0, ends[&(t.layer, t.a)].0), (1.0, ends[&(t.layer, t.b)].0)];
        for (&(_, p), &(node, _, _)) in ends.range((t.layer, Pt { x: i128::MIN, y: i128::MIN })..=(t.layer, Pt { x: i128::MAX, y: i128::MAX })) {
            if p == t.a || p == t.b { continue }
            let (at, d) = project(a, z, fp(p));
            if d <= EPS || loose.get(&node).is_some_and(|own| d <= half + own) { cuts.push((at, node)) }
        }
        for (v, vn) in &vias {
            if t.layer < v.l0 || t.layer > v.l1 || in_via(v, t.layer, t.a) || in_via(v, t.layer, t.b) { continue }
            let (at, d) = project(a, z, fp(v.c));
            if d <= EPS || d <= half + v.dia as f64 / 2.0 && !ends.keys().any(|(l, p)| *l == t.layer && in_via(v, *l, *p)) { cuts.push((at, vn[t.layer - v.l0])) }
        }
        for (id, pn, pad) in &across { if *id == t.id { cuts.push((project(a, z, fp(pad.centre)).0, *pn)) } }
        cuts.sort_by(|p, q| p.0.total_cmp(&q.0));
        let len = b.arc_len.get(&t.id).copied().unwrap_or(dist(a, z));
        let area = t.w as f64 * thick[t.layer];
        for w in cuts.windows(2) {
            let l = (w[1].0 - w[0].0) * len;
            if l < 1.0 { n.sets.join(w[0].1, w[1].1); continue }
            n.res.push(Res { a: w[0].1, b: w[1].1, r: ohms(l, area, ask.copper_c), limit: limit(t.w as f64, thick[t.layer], t.layer != 0 && t.layer != last), item: (0, t.id) });
        }
        along.push(cuts.into_iter().map(|c| c.1).collect());
    }
    // every node a zone fill touches; a teardrop only widens a joint that is there without it
    for f in bd.fills.iter().filter(|f| f.net == net && !b.teardrops.contains(&f.id) && f.poly.len() > 2) {
        let edges = || f.poly.iter().zip(f.poly.iter().cycle().skip(1));
        let mut touch = vec![];
        for (t, nodes) in tracks.iter().zip(&along) { if t.layer == f.layer {
            let (a, z, half) = (fp(t.a), fp(t.b), t.w as f64 / 2.0);
            if inside_eo(&f.poly, t.a) || inside_eo(&f.poly, t.b) || edges().any(|(p, q)| near(a, z, fp(*p), fp(*q), half)) { touch.extend(nodes) }
        } }
        for (v, vn) in &vias { if v.l0 <= f.layer && f.layer <= v.l1 && (inside_eo(&f.poly, v.c) || edges().any(|(p, q)| near(fp(v.c), fp(v.c), fp(*p), fp(*q), v.dia as f64 / 2.0))) { touch.push(vn[f.layer - v.l0]) } }
        for (pn, pad) in &pads { if on(pad, f.layer) && (inside_eo(&f.poly, pad.centre) || edges().any(|(p, q)| hits(pad, *p, *q))) { touch.push(*pn) } }
        n.fills.push((f.id, touch));
    }
    n.pads = pads.iter().map(|(pn, p)| (*pn, p.pad)).collect();
    Ok((n, thick))
}
/// `seg_dist` at most `r`, asked of the boxes first (a fill has many edges).
fn near(a: P, b: P, c: P, d: P, r: f64) -> bool {
    a.0.min(b.0) - r <= c.0.max(d.0) && c.0.min(d.0) <= a.0.max(b.0) + r && a.1.min(b.1) - r <= c.1.max(d.1) && c.1.min(d.1) <= a.1.max(b.1) + r && seg_dist(a, b, c, d) <= r
}

// ---- the solution

/// Volts below `src` at every node reached from it, with `draw` amps taken out at each. Nodes are eliminated fewest neighbours first:
/// exact but for rounding, and every step only adds positive conductances, so nothing cancels.
fn solve(n: usize, res: &[(usize, usize, f64)], src: usize, draw: &HashMap<usize, f64>) -> Vec<f64> {
    let mut g: Vec<BTreeMap<usize, f64>> = vec![BTreeMap::new(); n];
    for &(a, b, r) in res { *g[a].entry(b).or_default() += 1.0 / r; *g[b].entry(a).or_default() += 1.0 / r }
    let mut i: Vec<f64> = (0..n).map(|k| draw.get(&k).copied().unwrap_or(0.0)).collect();
    let mut todo: BTreeSet<(usize, usize)> = (0..n).filter(|k| *k != src && !g[*k].is_empty()).map(|k| (g[k].len(), k)).collect();
    let mut order = vec![];
    while let Some((_, k)) = todo.pop_first() {
        let row: Vec<(usize, f64)> = std::mem::take(&mut g[k]).into_iter().collect();
        let sum: f64 = row.iter().map(|e| e.1).sum();
        for &(j, _) in &row { if j != src { todo.remove(&(g[j].len(), j)); } g[j].remove(&k); }
        for (x, &(p, gp)) in row.iter().enumerate() {
            i[p] += i[k] * gp / sum;
            for &(q, gq) in &row[x + 1..] { let s = gp * gq / sum; *g[p].entry(q).or_default() += s; *g[q].entry(p).or_default() += s }
        }
        for &(j, _) in &row { if j != src { todo.insert((g[j].len(), j)); } }
        order.push((k, row, sum));
    }
    let mut v = vec![0.0; n];
    for (k, row, sum) in order.iter().rev() { v[*k] = (row.iter().map(|(j, gj)| gj * v[*j]).sum::<f64>() + i[*k]) / sum }
    v
}

pub fn drop(b: &Pcb, ask: &Ask) -> Result<Answer, String> {
    if !(-60.0..=200.0).contains(&ask.copper_c) { return Err(format!("copper_c is the copper's temperature, -60 to 200 °C, not {}", ask.copper_c)) }
    if !(5.0..=100.0).contains(&ask.plating_um) { return Err(format!("plating_um is the copper on a via's wall, 5 to 100 um, not {}", ask.plating_um)) }
    if ask.loads.is_empty() { return Err("no loads: give at least one pad and its amps".into()) }
    if let Some((p, a)) = ask.loads.iter().find(|l| !(l.1.is_finite() && l.1 > 0.0)) { return Err(format!("load {p}: {a} A is not a current above zero")) }
    let net = b.net(&ask.net).filter(|n| *n != 0).ok_or_else(|| format!("no net {} on the board", ask.net))?;
    let mut warnings = vec![];
    let (mut n, thick) = build(b, net, ask, &mut warnings)?;
    let copper = b.layers.iter().cloned().zip(thick.iter().map(|t| t / 1000.0)).collect();
    // a named pin is one node, also where a footprint draws it as several pads
    let mut pin = |name: &str| -> Result<usize, String> {
        let of: Vec<usize> = n.pads.iter().filter(|(_, p)| b.pads[*p].name == name).map(|p| p.0).collect();
        let Some(&first) = of.first() else {
            return Err(match b.pad(name) { Some(p) => format!("pad {name} is on net {}, not {}", match b.nets[b.model.board.pads[p.pad].net].as_str() { "" => "(none)", s => s }, ask.net), None => format!("no pad {name} on the board (REF.PIN, as U1.3)") })
        };
        for p in &of[1..] { n.sets.join(first, *p) }
        Ok(first)
    };
    let src = pin(&ask.source)?;
    let loads = ask.loads.iter().map(|l| pin(&l.0)).collect::<Result<Vec<usize>, String>>()?;
    if let Some(i) = ask.loads.iter().position(|l| l.0 == ask.source) { return Err(format!("{} is both the source and a load", ask.loads[i].0)) }
    let done = |outcome, warnings| Ok(Answer { outcome, warnings, copper });
    for p in b.pads.iter().filter(|p| p.shape == "custom" && b.model.board.pads[p.pad].net == net) { warnings.push(format!("pad {} has a custom shape: only its anchor is read", p.name)) }
    for (_, ls) in b.unfilled.iter().filter(|u| u.0 == net) { warnings.push(format!("a zone of {} on {ls} has no fill in the file: fill zones and save, or it is left out", ask.net)) }
    if let Some((_, kind)) = b.shapes.iter().find(|s| s.0 == net) { return done(Outcome::NotComputed(format!("{} has copper drawn as a graphic shape ({kind}), which is not modelled", ask.net)), warnings) }

    // what tracks and vias alone join to the source, and what the fills could join besides
    let count = n.sets.0.len();
    let mut island = Sets((0..count).map(|i| n.sets.root(i)).collect());
    for r in &n.res { island.join(r.a, r.b) }
    let home = island.root(src);
    let mut plane = Sets((0..count + n.fills.len()).collect());
    let mut taps: Vec<(usize, usize)> = vec![]; // (fill, node of the source's island)
    for (k, (_, touch)) in n.fills.iter().enumerate() { for &t in touch { let i = island.root(t); if i == home { taps.push((k, t)) } else { plane.join(count + k, i) } } }
    let named = |plane: &mut Sets, root: usize| -> String {
        let mut v: Vec<&str> = (0..n.fills.len()).filter(|k| plane.root(count + k) == root).map(|k| b.what[&(3, n.fills[k].0)].as_str()).collect();
        v.sort(); v.dedup(); v.join(", ")
    };
    for (l, (name, _)) in loads.iter().zip(&ask.loads) {
        let i = island.root(*l);
        if i == home { continue }
        let root = plane.root(i);
        if taps.iter().any(|(k, _)| plane.root(count + k) == root) { return done(Outcome::NotComputed(format!("the way from {} to {name} goes through a plane ({}); planes are not modelled yet", ask.source, named(&mut plane, root))), warnings) }
        let hint = if b.unfilled.iter().any(|u| u.0 == net) { " (the net has a zone with no fill: fill zones and save)" } else { "" };
        return Err(format!("{} and {name} are not joined by copper on {}{hint}", ask.source, ask.net))
    }

    let at: Vec<usize> = (0..count).map(|i| n.sets.root(i)).collect();
    let res: Vec<&Res> = n.res.iter().filter(|r| at[r.a] != at[r.b] && island.root(r.a) == home).collect();
    let mut draw: HashMap<usize, f64> = HashMap::new();
    for (l, (_, a)) in loads.iter().zip(&ask.loads) { *draw.entry(at[*l]).or_default() += a }
    let v = solve(count, &res.iter().map(|r| (at[r.a], at[r.b], r.r)).collect::<Vec<_>>(), at[src], &draw);
    let most = loads.iter().map(|l| v[at[*l]]).fold(0.0, f64::max);
    // a fill between two points at different volts carries current: the tracks alone are then not the answer
    let mut span: BTreeMap<usize, (f64, f64)> = BTreeMap::new();
    for (k, t) in &taps { let e = span.entry(plane.root(count + k)).or_insert((f64::MAX, f64::MIN)); *e = (e.0.min(v[at[*t]]), e.1.max(v[at[*t]])) }
    if let Some((root, _)) = span.iter().find(|(_, (lo, hi))| hi - lo > most * 1e-9) { return done(Outcome::NotComputed(format!("part of the current goes through a plane ({}); planes are not modelled yet", named(&mut plane, *root))), warnings) }

    let mut out = Solved { drops: loads.iter().map(|l| v[at[*l]]).collect(), ..Default::default() };
    let mut net_in: BTreeMap<usize, f64> = draw.iter().map(|(k, a)| (*k, -a)).collect();
    let total: f64 = ask.loads.iter().map(|l| l.1).sum();
    *net_in.entry(at[src]).or_default() += total;
    let mut items: BTreeMap<(usize, usize), Item> = BTreeMap::new();
    for r in &res {
        let i = (v[at[r.b]] - v[at[r.a]]) / r.r; // amps from a to b
        *net_in.entry(at[r.a]).or_default() -= i; *net_in.entry(at[r.b]).or_default() += i;
        out.watts += i * i * r.r;
        let e = items.entry(r.item).or_insert_with(|| Item { what: b.what[&r.item].clone(), amps: 0.0, limit: r.limit, watts: 0.0 });
        e.amps = e.amps.max(i.abs()); e.watts += i * i * r.r;
    }
    // an inner layer's copper may end thinner than its name
    let last = b.layers.len() - 1;
    let inner: BTreeSet<usize> = n.res.iter().filter(|r| r.item.0 == 0 && items.get(&r.item).is_some_and(|i| i.amps > total * 1e-9)).filter_map(|r| b.raw_tracks.iter().find(|t| t.id == r.item.1).map(|t| t.layer)).collect();
    for l in inner.into_iter().filter(|l| *l != 0 && *l != last) {
        if let Some(&(foil, least)) = INNER_LEAST.iter().find(|f| (thick[l] / 1000.0 - f.0).abs() <= f.0 * 0.05) {
            warnings.push(format!("{} is taken as {} um: etched inner copper of {foil} um may be as thin as {least} um (IPC-A-600 class 2), and its share of the drop up to {:.0} % more", b.layers[l], thick[l] / 1000.0, (thick[l] / 1000.0 / least - 1.0) * 100.0))
        }
    }
    out.imbalance = net_in.values().fold(0.0, |m, x| m.max(x.abs()));
    if !(out.imbalance <= total * 1e-6) { return Err(format!("the solution does not balance ({:.3e} A at a node): please report this board", out.imbalance)) }
    out.items = items.into_values().filter(|i| i.amps > total * 1e-9).collect();
    out.items.sort_by(|a, b| b.ratio().total_cmp(&a.ratio()));
    done(Outcome::Solved(out), warnings)
}

// ---- the tool

pub const TOOL: &str = "kicad_copper";
/// The overloaded tracks and vias an answer lists; it counts the rest.
const LISTED: usize = 10;

pub fn def() -> Value {
    json!({"name": TOOL, "description": "Voltage drop and power lost in a net's tracks and vias at DC, from the saved .kicad_pcb (KiCad need not run): a source pad, and the pads that draw current with their amps. Answers millivolts lost at each load, watts, the most loaded track or via and every one over its current limit (10 °C rise). One way only: ask again on the return net for its share. `not_computed` when a zone fill (plane) or drawn copper shape would carry some of the current: they are not modelled, so report that, never an estimate in its place. An error when the pads are not joined by copper.",
        "inputSchema": {"type": "object", "properties": {
            "path": {"type": "string", "description": "Absolute path of the board (.kicad_pcb)."},
            "net": {"type": "string", "description": "The net's name as on the board (\"+5V\", \"/power/VBUS\")."},
            "source": {"type": "string", "description": "The pad the current comes from, REF.PIN (\"J1.1\")."},
            "loads": {"type": "array", "items": {"type": "object", "properties": {"pad": {"type": "string"}, "amps": {"type": "number"}}, "required": ["pad", "amps"]}, "description": "The pads that draw current: [{pad: \"U1.3\", amps: 0.5}]."},
            "copper_c": {"type": "number", "description": "The copper's temperature in °C (default 20; resistance rises 0.39 % per °C). Below 60 the answer also has `hot`: the worst drop and the loss at 60 °C."},
            "plating_um": {"type": "number", "description": "Copper on the via walls in um (default 20)."},
            "keep": {"type": "boolean", "description": "Default true: the Power panel beside the design keeps this question as the net's row and answers it again after each save. false for a what-if."}},
            "required": ["path", "net", "source", "loads"]}})
}
/// Six significant digits.
pub fn sig(v: f64) -> f64 { if v == 0.0 { 0.0 } else { format!("{v:.5e}").parse().unwrap_or(v) } }

pub fn ask(a: &Value) -> Result<Ask, String> {
    let text = |k: &str| a[k].as_str().map(str::trim).filter(|s| !s.is_empty()).map(str::to_string).ok_or(format!("{k} is missing"));
    let num = |k: &str, d: f64| match &a[k] { Value::Null => Ok(d), v => v.as_f64().ok_or(format!("{k} is not a number")) };
    let loads = a["loads"].as_array().ok_or("loads is missing: [{pad, amps}]")?.iter()
        .map(|l| Ok((l["pad"].as_str().ok_or("a load has no pad")?.trim().to_string(), l["amps"].as_f64().ok_or("a load has no amps")?))).collect::<Result<_, &str>>()?;
    Ok(Ask { net: text("net")?, source: text("source")?, loads, copper_c: num("copper_c", 20.0)?, plating_um: num("plating_um", 20.0)? })
}
pub fn answer(ask: &Ask, r: &Answer) -> Value {
    let mut v = json!({"net": ask.net, "source": ask.source, "warnings": r.warnings,
        "assumed": {"copper_c": ask.copper_c, "plating_um": ask.plating_um, "copper_um": r.copper.iter().map(|(l, t)| (l.clone(), json!(sig(*t)))).collect::<serde_json::Map<_, _>>(), "limit": "10 °C rise: the lower of IPC-2221 and IPC-2152 (inner layers: half of IPC-2221)"}});
    let s = match &r.outcome {
        Outcome::NotComputed(why) => { v["status"] = json!("not_computed"); v["reason"] = json!(why); return v }
        Outcome::Solved(s) => s,
    };
    let item = |i: &Item| json!({"what": i.what, "amps": sig(i.amps), "limit_amps": sig(i.limit), "loss_w": sig(i.watts)});
    let over: Vec<&Item> = s.items.iter().filter(|i| i.ratio() > 1.0).collect();
    v["status"] = json!("computed");
    v["loads"] = ask.loads.iter().zip(&s.drops).map(|((p, a), d)| json!({"pad": p, "amps": a, "drop_mv": sig(d * 1000.0)})).collect();
    v["loss_w"] = json!(sig(s.watts));
    v["most_loaded"] = s.items.first().map_or(Value::Null, item);
    v["over_limit"] = json!(over.len());
    // all of the copper is at one temperature, so every drop and the loss grow alike
    if ask.copper_c < HOT_C {
        let k = rho(HOT_C) / rho(ask.copper_c);
        v["hot"] = json!({"copper_c": HOT_C, "drop_mv": sig(s.drops.iter().fold(0.0, |m: f64, d| m.max(*d)) * k * 1000.0), "loss_w": sig(s.watts * k)});
    }
    if !over.is_empty() { v["over_limit_items"] = over.iter().take(LISTED).map(|i| item(i)).collect() }
    v
}
/// The MCP tool.
pub async fn tool(a: &Value) -> (bool, Value) {
    let path = super::canonical::route(a["path"].as_str().unwrap_or(""));
    if !crate::plat::fs::is_abs(&path) || !path.ends_with(".kicad_pcb") { return (false, json!({"error": "path must be the absolute path of a board (.kicad_pcb)"})) }
    let a = a.clone();
    let r = tokio::task::spawn_blocking(move || -> Result<Value, String> {
        let q = ask(&a)?;
        let b = std::fs::read(&path).map_err(|e| format!("cannot read {path}: {e}"))?;
        let b = extract::pcb(&b).ok_or("not a finished .kicad_pcb")?;
        Ok(answer(&q, &drop(&b, &q)?))
    }).await.unwrap_or_else(|_| Err("the board could not be read".into()));
    match r { Ok(v) => (true, v), Err(e) => (false, json!({"error": e})) }
}

#[cfg(test)]
#[path = "copper_tests.rs"]
mod tests;
