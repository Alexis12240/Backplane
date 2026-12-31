//! A circuit at work (docs/kicad-sim.md, "A circuit at work"): a case that ran over time instead of settling. `kicad_sim`'s op `case` with a `run`
//! keeps the few instants between which every volt and amp goes evenly, and here the copper is solved at each of them, so the 3D page plays what the
//! simulation found: the volts and the current along the tracks, and each lamp as bright as its current makes it. Nothing moves that was not
//! simulated: a part without a model is named and stands still. Pure, tested.
use super::cases::{self, sig};
use super::copper::map::{self, Kind, Range};
use super::formal::extract::Pcb;
use rayon::prelude::*;
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};

/// The most instants kept, and how far a signal may be from the straight line between two of them, of its unit's whole span.
pub const INSTANTS: usize = 48;
pub const STRAY: f64 = 0.15;
/// Cells along the longer side of the board, and the finest they get, mm.
const CELLS: f64 = 1000.0;
const FINEST: f64 = 0.05;
/// What a lamp is taken to shine fully at where nobody said it: the current most datasheets of a 3 or 5 mm lamp give its light at. An assumption.
pub const LAMP_A: f64 = 0.02;

/// The instants to keep of a run, and how far the worst signal strays between them. Each is where the signals are farthest from the straight line
/// between those already kept. A signal comes over its unit's span, 0 to 1 or so.
pub fn instants(t: &[f64], signals: &[Vec<f64>], most: usize) -> (Vec<usize>, f64) {
    if t.len() < 3 { return ((0..t.len()).collect(), 0.0) }
    let worst = |a: usize, b: usize| -> (f64, usize) {
        let mut at = (0.0, a);
        for i in a + 1..b {
            let f = (t[i] - t[a]) / (t[b] - t[a]).max(f64::MIN_POSITIVE);
            for s in signals { let off = (s[i] - s[a] - f * (s[b] - s[a])).abs(); if off > at.0 { at = (off, i) } }
        }
        at
    };
    let end = t.len() - 1;
    let mut parts = vec![(0, end, worst(0, end))];
    while parts.len() + 1 < most {
        let (k, p) = parts.iter().copied().enumerate().max_by(|a, b| a.1.2.0.total_cmp(&b.1.2.0)).unwrap_or((0, (0, 0, (0.0, 0))));
        if p.2.0 < 0.004 { break }
        let mid = p.2.1;
        parts[k] = (p.0, mid, worst(p.0, mid));
        parts.push((mid, p.1, worst(mid, p.1)));
    }
    let left = parts.iter().fold(0.0, |m: f64, p| m.max(p.2.0));
    let mut out: Vec<usize> = parts.iter().map(|p| p.0).chain([end]).collect();
    out.sort_unstable(); out.dedup();
    (out, left)
}
/// The mean over time of what goes evenly from point to point.
pub fn mean(t: &[f64], y: &[f64]) -> f64 {
    let long = t.last().zip(t.first()).map_or(0.0, |(b, a)| b - a);
    if long <= 0.0 { return y.first().copied().unwrap_or(0.0) }
    t.windows(2).zip(y.windows(2)).map(|(t, y)| (t[1] - t[0]) * (y[0] + y[1]) / 2.0).sum::<f64>() / long
}
/// Every signal of a unit over the unit's own span, so that a volt and a milliamp weigh by what is seen of them.
pub fn spanned(of: &[Vec<f64>]) -> Vec<Vec<f64>> {
    let (lo, hi) = of.iter().flatten().fold((0.0f64, 0.0f64), |(l, h), v| (l.min(*v), h.max(*v)));
    let span = (hi - lo).max(1e-9);
    of.iter().map(|s| s.iter().map(|v| v / span).collect()).collect()
}

/// The lamps of a case: those it names with the current their light is given at, and the board's LEDs at `LAMP_A`. What else a datasheet says of the
/// light (`mcd` along the axis, `deg` across which half of it is left, `nm`) goes with them: the 3D shines by it (lamps.wgsl).
pub fn lamps(op: &Value, leds: &[String], has: &BTreeSet<String>) -> Result<Vec<Value>, String> {
    let mut out = vec![];
    for l in op["lamps"].as_array().into_iter().flatten() {
        let (r, a) = (l["part"].as_str().unwrap_or(""), l["amps"].as_f64().unwrap_or(0.0));
        if r.is_empty() || a <= 0.0 || l["source"].as_str().is_none_or(|t| t.trim().is_empty()) { return Err(format!("a lamp is {{part: \"D2\", amps: the current its datasheet gives its light at, source}}, not {l}")) }
        if !has.contains(r) { return Err(format!("the lamp {r} has no model in this simulation: its current is not known")) }
        let mut lamp = json!({"ref": r, "amps": a, "source": l["source"]});
        for (key, least, most) in [("mcd", 0.1, 1e6), ("deg", 1.0, 170.0), ("nm", 380.0, 780.0)] {
            if l[key].is_null() { continue }
            lamp[key] = json!(l[key].as_f64().filter(|v| (least..=most).contains(v)).ok_or_else(|| format!("the lamp {r}: {key} is {least} to {most}, not {}", l[key]))?);
        }
        out.push(lamp);
    }
    for r in leds { if has.contains(r) && !out.iter().any(|l| l["ref"] == r.as_str()) { out.push(json!({"ref": r, "amps": LAMP_A})) } }
    Ok(out)
}
/// How bright each lamp of a case is, 0 to 1. The light of a lamp goes about evenly with its current up to what it is rated for.
pub fn lit(case: &Value) -> BTreeMap<String, f64> {
    case["lamps"].as_array().into_iter().flatten().filter_map(|l| {
        let (r, full) = (l["ref"].as_str()?, l["amps"].as_f64()?);
        Some((r.to_string(), (cases::amps(case, r) / full).clamp(0.0, 1.0)))
    }).collect()
}

/// The case as it stands at one of its instants.
pub fn at(case: &Value, k: usize) -> Value {
    let run = &case["run"];
    let mut c = case.clone();
    if let Some(o) = c.as_object_mut() { o.remove("run"); }
    c["nets"] = run["nets"].as_object().into_iter().flatten().map(|(n, v)| (n.clone(), v[k].clone())).collect::<serde_json::Map<_, _>>().into();
    c["pads"] = run["pads"].as_array().into_iter().flatten().map(|p| json!([p[0], p[1], p[2][k]])).collect();
    c
}
pub fn long(case: &Value) -> usize { case["run"]["at"].as_array().map_or(0, Vec::len) }

/// A map's outlines put on cells: for each of the two outer faces, row by row, one more than the step of the scale, 0 where there is no copper of it.
struct Grid { x0: f64, y0: f64, pitch: f64, nx: usize, ny: usize }
impl Grid {
    fn over(maps: &[Value]) -> Option<Grid> {
        let mut b = [f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY];
        for m in maps { each(m, |_, _, r| for p in r.chunks_exact(2) { b = [b[0].min(p[0]), b[1].min(p[1]), b[2].max(p[0]), b[3].max(p[1])] }) }
        if !(b[2] > b[0] && b[3] > b[1]) { return None }
        let pitch = FINEST.max((b[2] - b[0]).max(b[3] - b[1]) / CELLS);
        // an empty cell all round, so that nothing runs on past the copper
        let (x0, y0) = (b[0] - 1.5 * pitch, b[1] - 1.5 * pitch);
        Some(Grid { x0, y0, pitch, nx: ((b[2] - x0) / pitch).ceil() as usize + 2, ny: ((b[3] - y0) / pitch).ceil() as usize + 2 })
    }
    fn cells(&self, m: &Value) -> Vec<u8> {
        let one = self.nx * self.ny;
        let mut out = vec![0u8; one * 2];
        // a step's outlines are filled together, by the non-zero rule, over the steps before it
        let mut rows: Vec<Vec<(f64, i32)>> = vec![vec![]; self.ny];
        let mut now: Option<(bool, u8)> = None;
        let mut fill = |rows: &mut Vec<Vec<(f64, i32)>>, (back, v): (bool, u8)| for (j, row) in rows.iter_mut().enumerate() {
            row.sort_by(|a, b| a.0.total_cmp(&b.0));
            let mut wind = 0;
            for w in 0..row.len().saturating_sub(1) {
                wind += row[w].1;
                if wind == 0 { continue }
                let cell = |x: f64| (((x - self.x0) / self.pitch - 0.5).ceil().max(0.0) as usize).min(self.nx);
                let (a, b) = (cell(row[w].0), cell(row[w + 1].0));
                if a < b { let from = usize::from(back) * one + j * self.nx; out[from + a..from + b].fill(v) }
            }
            row.clear();
        };
        each(m, |back, step, r| {
            let key = (back, step as u8 + 1);
            if now != Some(key) { if let Some(k) = now { fill(&mut rows, k) } now = Some(key) }
            let n = r.len() / 2;
            for i in 0..n {
                let (a, b) = ([r[2 * i], r[2 * i + 1]], { let k = (i + 1) % n; [r[2 * k], r[2 * k + 1]] });
                if a[1] == b[1] { continue }
                let row = |y: f64| (((y - self.y0) / self.pitch - 0.5).ceil().max(0.0) as usize).min(self.ny);
                for (j, row) in rows.iter_mut().enumerate().take(row(a[1].max(b[1]))).skip(row(a[1].min(b[1]))) {
                    let y = self.y0 + (j as f64 + 0.5) * self.pitch;
                    row.push((a[0] + (y - a[1]) / (b[1] - a[1]) * (b[0] - a[0]), if b[1] > a[1] { 1 } else { -1 }));
                }
            }
        });
        if let Some(k) = now { fill(&mut rows, k) }
        out
    }
}
/// Each outline of a map on the outer faces, in mm: whether it is on the back, and its step.
fn each(m: &Value, mut take: impl FnMut(bool, usize, &[f64])) {
    let mut ring = vec![];
    for l in m["layers"].as_array().into_iter().flatten() {
        let back = match l["name"].as_str() { Some("F.Cu") => false, Some("B.Cu") => true, _ => continue };
        for s in l["steps"].as_array().into_iter().flatten() { for r in s[1].as_array().into_iter().flatten() {
            ring.clear(); ring.extend(r.as_array().into_iter().flatten().filter_map(|v| v.as_f64().map(|v| v / 1e3)));
            take(back, s[0].as_u64().unwrap_or(0) as usize, &ring);
        } }
    }
}
/// Runs of the same cell, each its value and how many there are, less one: copper is nearly all of one colour from cell to cell.
fn runs(cells: &[u8]) -> String {
    use base64::Engine;
    let mut out = vec![];
    for run in cells.chunk_by(|a, b| a == b) { for r in run.chunks(256) { out.extend([r[0], (r.len() - 1) as u8]) } }
    base64::engine::general_purpose::STANDARD.encode(out)
}

/// The film of a case that ran: `{copper: true, case, kind, at, x0, y0, pitch, nx, ny, frames, steps, ticks, colors, marks, lights, lamps, nets, parts, still}`.
/// `frames`: at each instant the front's cells and then the back's (`runs`); `still`: the parts nobody simulated.
pub fn film(b: &Pcb, case: &Value, kind: Kind) -> Result<Value, String> {
    let n = long(case);
    if n == 0 { return Err("this case is a steady state: it has nothing to play".into()) }
    let frames: Vec<Value> = (0..n).map(|k| at(case, k)).collect();
    let fields = cases::solve_run(b, &frames);
    let range = Range::of(fields.iter().flatten());
    let maps: Vec<Value> = fields.par_iter().map(|f| map::draw_circuit(&f.iter().collect::<Vec<_>>(), kind, range)).collect();
    drop(fields);
    let grid = Grid::over(&maps).ok_or("none of its copper is on the board's outer faces")?;
    let pictures: Vec<String> = maps.par_iter().map(|m| runs(&grid.cells(m))).collect();
    let places = cases::places(b);
    let mut marks = cases::marks(case, |r| places.get(r).copied());
    // a part that was simulated keeps its colour, and the rest steps back
    let refs = cases::refs(case);
    marks.extend(refs.iter().filter_map(|r| Some(json!({"at": places.get(r)?, "pad": r}))));
    let levels: Vec<BTreeMap<String, f64>> = frames.iter().map(lit).collect();
    let lights: serde_json::Map<String, Value> = levels[0].keys().map(|r| (r.clone(), levels.iter().map(|l| json!(sig(l[r]))).collect())).collect();
    let amps: serde_json::Map<String, Value> = refs.iter().map(|r| (r.clone(), frames.iter().map(|c| json!(sig(cases::amps(c, r)))).collect())).collect();
    Ok(json!({"copper": true, "case": case["case"], "kind": kind.name(), "at": case["run"]["at"], "x0": grid.x0, "y0": grid.y0, "pitch": grid.pitch, "nx": grid.nx, "ny": grid.ny, "frames": pictures,
        "steps": maps[0]["steps"], "ticks": maps[0]["ticks"], "colors": maps[0]["colors"], "marks": marks, "lights": lights, "lamps": case["lamps"], "nets": case["run"]["nets"], "parts": amps, "still": case["run"]["still"]}))
}

/// The nets a worked circuit's volts are measured from (acts.rs, `kept`).
pub(super) fn ground(case: &Value) -> std::collections::BTreeSet<&str> {
    case["live"]["nets"].as_array().into_iter().flatten().filter(|n| n[1].is_null()).filter_map(|n| n[0].as_str()).collect()
}

/// The picture of a case whose parts are worked while it runs (livesim.rs): the cells say which net each is of, one more than its place in `nets`, and
/// what changes comes after it, net by net. A net is one colour: what is lost along its copper is far less than what a press changes.
pub fn live(b: &Pcb, case: &Value, made: &cases::Solved) -> Result<Value, String> {
    // The net the volts are measured from never changes, and its plane is most of a board: painted, it hides what does. It stays as the board has it.
    let still = ground(case);
    let of: Vec<_> = made.named().into_iter().filter(|n| !still.contains(n.0)).take(254).collect();
    let volts = case["nets"].as_object().into_iter().flatten().filter_map(|(_, v)| v.as_f64()).fold([0.0f64, 0.0f64], |r, v| [r[0].min(v), r[1].max(v)]);
    let range = Range::of(of.iter().map(|n| n.1));
    let maps: Vec<Value> = of.par_iter().map(|n| map::draw_circuit(&[n.1], Kind::Voltage, range)).collect();
    let grid = Grid::over(&maps).ok_or("none of its copper is on the board's outer faces")?;
    let mut cells = vec![0u8; grid.nx * grid.ny * 2];
    for (i, m) in maps.iter().enumerate() { for (c, v) in cells.iter_mut().zip(grid.cells(m)) { if v > 0 { *c = i as u8 + 1 } } }
    let places = cases::places(b);
    let mut marks = cases::marks(case, |r| places.get(r).copied());
    let refs = cases::refs(case);
    marks.extend(refs.iter().filter_map(|r| Some(json!({"at": places.get(r)?, "pad": r}))));
    let first = maps.first().ok_or("no copper")?;
    let lamps: Vec<Value> = case["lamps"].as_array().into_iter().flatten().cloned().chain(case["live"]["answers"].as_array().into_iter().flatten().filter(|a| !case["lamps"].as_array().into_iter().flatten().any(|l| l["ref"] == a[0])).map(|a| json!({"ref": super::acts::body(a[1].as_str().unwrap_or(""), a[0].as_str().unwrap_or(""))}))).collect();
    Ok(json!({"copper": true, "live": true, "case": case["case"], "kind": "voltage", "at": [0.0], "x0": grid.x0, "y0": grid.y0, "pitch": grid.pitch, "nx": grid.nx, "ny": grid.ny, "frames": [runs(&cells)],
        "range": volts, "nets": of.iter().map(|n| n.0).collect::<Vec<_>>(), "colors": first["colors"], "steps": first["steps"], "ticks": first["ticks"], "marks": marks, "lamps": lamps, "acts": case["live"]["acts"], "screens": super::chips::screens(b, case), "parts": refs}))
}

#[cfg(test)]
#[path = "cases_run_tests.rs"]
mod tests;
