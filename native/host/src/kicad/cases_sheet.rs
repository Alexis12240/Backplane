//! A simulated case on the schematic (docs/kicad-sim.md, "Cases on the schematic"): each sheet's wires coloured by the volts their net is at or by the
//! amps through them, with an arrow the way the current goes, and the board's marks for the fault and what is past a limit. Which wires are one net
//! is what the viewer's own light goes by (`schematic::ties`); which net it is, and what flows, is told by the pins the case has numbers of.
//!
//! The simulation knows the current of each pin, not of each stretch of wire. That follows from the pins where a net branches like a tree. Where it
//! runs in a loop, or by two labels of one name, a schematic has no copper to tell how it divides: it goes the short way more than the long one.
//! A net whose pins on the sheet do not add up, and that leaves the sheet nowhere, is given no currents. Pure, tested.
use super::cases::marks;
use super::copper::map::{bar, colours, shared, step_of, Kind, Range};
use super::copper_plane::{conjugate, oval};
use super::{schematic, sexpr, xprobe};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};

type P = [f64; 2];
/// Half a painted wire's width, a pin's dot across, mm; the shortest wire that gets an arrow, and the arrow's half length and half width.
const HALF: f64 = 0.3;
const DOT: f64 = 1.3;
const ARROW: [f64; 3] = [3.0, 1.4, 1.2];
/// Currents under this are the simulator's rounding; a net's pins add up when what is left is under this share of the most through one.
const NONE_A: f64 = 1e-9;
const LOST: f64 = 0.01;
/// The schematic's layer of wires.
const WIRES: u32 = 14;

/// One net on a sheet: its points, the stretches of wire between them, the pins on them with where each is drawn (points that a name joins are one), and the one point where it goes on elsewhere.
#[derive(Debug, Default)]
struct Net { points: Vec<P>, wires: Vec<(usize, usize, P, P)>, pins: Vec<(String, usize, P)>, exits: BTreeSet<usize> }
pub struct Sheet { path: PathBuf, /** the root, which the viewer shows when no file is picked */ main: bool, nets: Vec<Net>, parts: BTreeMap<String, P> }

/// A sheet's nets that a pin is on. `refs`: each symbol's reference by its id, in small letters.
fn read(path: PathBuf, text: &[u8], ids: &str) -> Option<Sheet> {
    let forms = sexpr::forms(text)?;
    let symbols: Vec<_> = forms.iter().filter(|f| f.starts_with(b"(symbol")).map(|f| sexpr::parse(f)).collect();
    let refs = xprobe::refs_in(&symbols, ids);
    let mut parts = BTreeMap::new();
    for s in &symbols {
        let Some(r) = refs.get(&s.attr("uuid").to_lowercase()) else { continue };
        let at = s.get("at");
        parts.entry(r.clone()).or_insert([at.f(0) as f64, at.f(1) as f64]);
    }
    let mut groups: BTreeMap<String, Vec<schematic::Tie>> = BTreeMap::new();
    for t in schematic::ties(&forms) { groups.entry(t.group.clone()).or_default().push(t) }
    let nets = groups.into_values().map(|ties| net(&ties, &refs)).filter(|n| !n.pins.is_empty()).collect();
    Some(Sheet { path, main: false, nets, parts })
}
fn net(ties: &[schematic::Tie], refs: &HashMap<String, String>) -> Net {
    let key = |p: &P| p.map(|v| (v * 1e3).round() as i64);
    let to = |p: &super::board::Pt| [p.x as f64, p.y as f64];
    let mut n = Net::default();
    // points at one place are one, and so are those that a name joins
    let (mut at, mut named): (HashMap<[i64; 2], usize>, HashMap<&str, usize>) = Default::default();
    let mut up: Vec<usize> = vec![];
    fn root(up: &[usize], mut i: usize) -> usize { while up[i] != i { i = up[i] } i }
    for t in ties { for p in &t.pts {
        let i = *at.entry(key(&to(p))).or_insert_with(|| { n.points.push(to(p)); up.push(up.len()); up.len() - 1 });
        if !t.name.is_empty() { let first = *named.entry(&t.name).or_insert(i); let (a, b) = (root(&up, i), root(&up, first)); up[a] = b }
    } }
    let node = |p: &P| root(&up, at[&key(p)]);
    for t in ties {
        if t.wire {
            for w in t.pts.windows(2) {
                let (a, b) = (to(&w[0]), to(&w[1]));
                let (d, l2) = ([b[0] - a[0], b[1] - a[1]], (b[0] - a[0]).powi(2) + (b[1] - a[1]).powi(2));
                if l2 < 1e-6 { continue }
                // cut where something of the net lies along it
                let mut on: Vec<(f64, P)> = n.points.iter().filter_map(|q| {
                    let (x, y) = (q[0] - a[0], q[1] - a[1]);
                    let f = (x * d[0] + y * d[1]) / l2;
                    ((x * d[1] - y * d[0]).abs() < 1e-3 * l2.sqrt() && f > 1e-4 && f < 1.0 - 1e-4).then_some((f, *q))
                }).collect();
                on.push((0.0, a)); on.push((1.0, b));
                on.sort_by(|p, q| p.0.total_cmp(&q.0));
                for s in on.windows(2) { n.wires.push((node(&s[0].1), node(&s[1].1), s[0].1, s[1].1)) }
            }
            continue
        }
        let p = to(&t.pts[0]);
        let pin = t.id.split_once("/pin/");
        match pin.and_then(|(id, num)| Some((refs.get(&id.to_lowercase())?, num))) {
            Some((r, num)) if !r.starts_with('#') => n.pins.push((format!("{r}.{num}"), node(&p), p)),
            Some(_) => { if !t.name.is_empty() { n.exits.insert(node(&p)); } }
            // a pin of a sheet, or a label that other sheets have
            None => if pin.is_some() || t.name.starts_with("g:") || t.name.starts_with("h:") { n.exits.insert(node(&p)); },
        }
    }
    n
}
/// The sheets under `root`, each file at its first place.
pub fn sheets(root: &Path) -> Vec<Sheet> {
    let Ok(real) = crate::plat::fs::canonicalize(root) else { return vec![] };
    let mut texts = HashMap::new();
    let mut seen = BTreeSet::new();
    let uses = xprobe::sheet_uses(&real, &mut texts);
    uses.into_iter().filter(|u| seen.insert(u.file.clone())).filter_map(|u| {
        // named as the project names its files, through any link in its path
        let path = match (real.parent(), root.parent()) { (Some(r), Some(d)) => u.file.strip_prefix(r).map(|f| d.join(f)).unwrap_or_else(|_| u.file.clone()), _ => u.file.clone() };
        Some(Sheet { main: u.file == real, ..read(path, texts.get(&u.file)?, &u.ids)? })
    }).collect()
}

/// The amps into each pad of a case, the fault's among them.
fn amps(case: &Value) -> BTreeMap<&str, (&str, f64)> {
    let mut by: BTreeMap<&str, (&str, f64)> = BTreeMap::new();
    for p in case["pads"].as_array().into_iter().flatten() { by.entry(p[0].as_str().unwrap_or("")).or_insert((p[1].as_str().unwrap_or(""), 0.0)).1 += p[2].as_f64().unwrap_or(0.0) }
    by
}
/// What a net of a sheet is in a case: its name, its pins with the amps into each, and the amps along each wire from its first point to its second.
struct Flow<'a> { net: &'a str, pins: Vec<(P, f64)>, wires: Option<Vec<f64>>, /** the wires that lead to one of those pins, not only by name */ near: Vec<bool> }
fn flow<'a>(n: &Net, by: &BTreeMap<&str, (&'a str, f64)>) -> Option<Flow<'a>> {
    let known: Vec<(usize, &'a str, f64, P)> = n.pins.iter().filter_map(|(p, i, at)| by.get(p.as_str()).map(|v| (*i, v.0, v.1, *at))).collect();
    let net = known.first()?.1;
    if known.iter().any(|k| k.1 != net) { return None } // (the board has these pins on two nets: it is not of this schematic)
    let pins: Vec<(usize, f64)> = known.iter().map(|k| (k.0, k.2)).collect();
    let key = |p: &P| p.map(|v| (v * 1e3).round() as i64);
    let mut on: BTreeSet<[i64; 2]> = known.iter().map(|k| key(&k.3)).collect();
    let mut near = vec![false; n.wires.len()];
    while let Some(i) = (0..near.len()).find(|&i| !near[i] && (on.contains(&key(&n.wires[i].2)) || on.contains(&key(&n.wires[i].3)))) { near[i] = true; on.extend([key(&n.wires[i].2), key(&n.wires[i].3)]) }
    Some(Flow { net, wires: along(n, &pins), pins: known.iter().map(|k| (k.3, k.2)).collect(), near })
}
fn along(n: &Net, pins: &[(usize, f64)]) -> Option<Vec<f64>> {
    let most = pins.iter().fold(0.0f64, |m, p| m.max(p.1.abs()));
    if most < NONE_A { return Some(vec![0.0; n.wires.len()]) }
    let left: f64 = pins.iter().map(|p| p.1).sum();
    let src = match (left.abs() > most * LOST, n.exits.len()) { (false, _) => n.exits.first().copied().unwrap_or(pins[0].0), (true, 1) => *n.exits.first()?, _ => return None };
    let mut draw: HashMap<usize, f64> = HashMap::new();
    for (i, a) in pins { if *i != src { *draw.entry(*i).or_default() += a } }
    let g: Vec<(usize, usize, f64)> = n.wires.iter().filter(|w| w.0 != w.1).map(|w| (w.0, w.1, 1.0 / (w.3[0] - w.2[0]).hypot(w.3[1] - w.2[1]).max(1e-3))).collect();
    let mut x = vec![0.0; n.points.len()];
    if draw.values().any(|a| *a != 0.0) { conjugate(n.points.len(), &g, src, &draw, 1e-7, &mut x).ok()?; }
    // (what is under the search's own error is nothing)
    let least = most * 1e-6;
    Some(n.wires.iter().map(|w| if w.0 == w.1 { 0.0 } else { (x[w.1] - x[w.0]) / (w.3[0] - w.2[0]).hypot(w.3[1] - w.2[1]).max(1e-3) }).map(|a| if a.abs() < least { 0.0 } else { a }).collect())
}

/// The maps of a case, one for each sheet that has some of it, like the board's (`copper_map`) with their file in `sheet`: volts on the scale of all
/// the project's cases, amps (`unit`) on one of their own that the cases share too.
pub fn draw(sheets: &[Sheet], cases: &[&Value], name: &str, kind: Kind) -> Vec<Value> {
    let Some(case) = cases.iter().find(|c| c["case"] == name) else { return vec![] };
    let mut range = Range { low: 0.0, high: 0.0, dense: 0.0 };
    for c in cases {
        for v in c["nets"].as_object().into_iter().flatten().filter_map(|n| n.1.as_f64()) { range.low = range.low.min(v); range.high = range.high.max(v) }
        if kind == Kind::Voltage { continue }
        let by = amps(c);
        for f in sheets.iter().flat_map(|s| &s.nets).filter_map(|n| flow(n, &by)) { for a in f.wires.iter().flatten().chain(f.pins.iter().map(|p| &p.1)) { range.dense = range.dense.max(a.abs()) } }
    }
    let (at, ticks) = shared(kind, range);
    let by = amps(case);
    let um = |v: f64| (v * 1000.0).round() as i64;
    sheets.iter().filter_map(|s| {
        let mut steps: BTreeMap<usize, Vec<Vec<P>>> = BTreeMap::new();
        let mut names: Vec<Value> = vec![];
        for n in &s.nets {
            let Some(f) = flow(n, &by) else { continue };
            let Some(volts) = case["nets"][f.net].as_f64() else { continue };
            for (i, a) in &f.pins {
                let v = if kind == Kind::Voltage { volts } else { a.abs() };
                steps.entry(step_of(&at, v)).or_default().push(oval(*i, DOT, DOT, 0.0));
            }
            // its number stands over the wire the most goes through, the longest of those; of volts, over the longest. (The drawing says which net it is.)
            let long = |w: &(usize, usize, P, P)| (w.3[0] - w.2[0]).hypot(w.3[1] - w.2[1]);
            let through = |i: usize| f.wires.as_ref().map_or(0.0, |a| a[i].abs());
            let most = if kind == Kind::Current { (0..n.wires.len()).map(through).fold(0.0, f64::max) * 0.99 } else { 0.0 };
            let of = (0..n.wires.len()).filter(|&i| f.near[i] && through(i) >= most).max_by(|&a, &b| long(&n.wires[a]).total_cmp(&long(&n.wires[b])));
            let (p, a) = match of {
                Some(i) if kind == Kind::Voltage || f.wires.is_some() => { let w = &n.wires[i]; ([(w.2[0] + w.3[0]) / 2.0, (w.2[1] + w.3[1]) / 2.0], through(i)) }
                _ => f.pins.iter().map(|p| (p.0, p.1.abs())).fold((f.pins[0].0, 0.0), |m, p| if p.1 > m.1 { p } else { m }),
            };
            names.push(json!({"at": p.map(um), "over_wire": true, "volts": volts, "amps": a}));
            if kind == Kind::Voltage { for w in &n.wires { steps.entry(step_of(&at, volts)).or_default().push(bar(w.2, w.3, HALF, [true; 2])) } continue }
            for ((w, a), near) in n.wires.iter().zip(f.wires.iter().flatten()).zip(&f.near) {
                if !near && *a == 0.0 { continue } // (what is there has no model: nothing is known of it)
                let of = steps.entry(step_of(&at, a.abs())).or_default();
                of.push(bar(w.2, w.3, HALF, [true; 2]));
                let (p, q) = if *a > 0.0 { (w.2, w.3) } else { (w.3, w.2) };
                let len = (q[0] - p[0]).hypot(q[1] - p[1]);
                if a.abs() < NONE_A || len < ARROW[0] { continue }
                let (d, c) = ([(q[0] - p[0]) / len, (q[1] - p[1]) / len], [(p[0] + q[0]) / 2.0, (p[1] + q[1]) / 2.0]);
                let to = |f: f64, r: f64| [c[0] + d[0] * f - d[1] * r, c[1] + d[1] * f + d[0] * r];
                of.push(vec![to(ARROW[1], 0.0), to(-ARROW[1], ARROW[2]), to(-ARROW[1], -ARROW[2])]);
            }
        }
        if steps.is_empty() { return None }
        let mut marks = marks(case, |r| s.parts.get(r).map(|p| p.map(um)));
        marks.extend(names);
        Some(json!({"sheet": s.path.to_string_lossy(), "main": s.main, "net": "", "case": name, "kind": kind.name(), "unit": if kind == Kind::Current { "A" } else { "V" }, "steps": at, "ticks": ticks.iter().map(|(v, p)| json!([v, p])).collect::<Vec<_>>(),
            "colors": colours(at.len()), "peak": if kind == Kind::Current { range.dense } else { range.high }, "marks": marks,
            "layers": [{"layer": WIRES, "name": "Wires", "steps": steps.iter().map(|(k, rs)| json!([k, rs.iter().map(|r| r.iter().flat_map(|p| p.map(um)).collect::<Vec<_>>()).collect::<Vec<_>>()])).collect::<Vec<_>>()}]}))
    }).collect()
}

#[cfg(test)]
#[path = "cases_sheet_tests.rs"]
mod tests;
