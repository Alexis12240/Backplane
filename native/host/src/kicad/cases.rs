//! Simulated cases on the board (docs/kicad-sim.md, "Cases on the board"): a circuit as it should be, and with a fault. `kicad_sim`'s op `case` runs
//! the operating point with an ammeter in every pin that has a model (ksim.rs), and what it found is kept here as numbers only: the volts of each
//! net, the amps into each pad. The nets' copper is then solved with those currents (kicad/copper.rs), so the board shows where they flow, what
//! volts each net is at, and what is past its limit: tracks and vias by the copper's own, parts by the limits the question brought, each with the
//! source it was read in. Nothing is guessed: a net whose currents do not add up is refused, a limit without a source too. Pure, tested.
use super::copper::{self, map::{self, Kind, Range}, Answer, Field, Outcome};
use super::formal::extract::Pcb;
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

/// Currents of a net that do not add up by more than this share of what flows (or this many amps) are a load nobody named.
const LOST: f64 = 0.01;
const LOST_A: f64 = 1e-4;
/// Under this a net carries nothing: its copper is drawn at its volts alone.
const NONE_A: f64 = 1e-9;
/// The planes' mesh is made finer until halving it moves no pad's volts by more than 1 % of this share of the farthest pad's: a return path that
/// meets on a plane has pads whose volts all but cancel, which no board is read to.
const NEAR: f64 = 0.05;
/// (copper that carries nothing is all at one voltage, whatever its mesh)
const STILL: f64 = 1e9;
/// Under this a voltage is the simulator's rounding.
const NONE_V: f64 = 1e-6;
const TEXT_MAX: usize = 400;
const NOTE_MAX: usize = 1200;

fn s<'a>(v: &'a Value, k: &str) -> &'a str { v[k].as_str().unwrap_or("") }
fn sig(v: f64) -> f64 { if v == 0.0 { 0.0 } else { format!("{v:.4e}").parse().unwrap_or(v) } }
fn list<'a>(v: &'a Value, k: &str) -> impl Iterator<Item = &'a Value> { v[k].as_array().into_iter().flatten() }
/// The part a pad is of: "U3" of "U3.1".
fn part(pad: &str) -> &str { pad.rsplit_once('.').map_or(pad, |p| p.0) }

/// The pads of these parts that are on a net, each once: (pad, net). A pin that a footprint draws as several pads is one.
pub fn pads_of(b: &Pcb, refs: &BTreeSet<String>) -> Vec<(String, String)> {
    let mut seen = BTreeSet::new();
    b.pads.iter().filter(|p| refs.contains(part(&p.name)))
        .map(|p| (p.name.clone(), b.nets[b.model.board.pads[p.pad].net].clone()))
        .filter(|(p, n)| !n.is_empty() && !n.starts_with("unconnected-") && seen.insert(p.clone())).collect()
}

// ---- the question

/// `at: {device: [pad, pad]}`: where the devices of the directives, which are not on the board, touch it; a current through one goes in at the first pad.
pub fn placed(op: &Value, b: &Pcb) -> Result<Vec<(String, [(String, String); 2])>, String> {
    let Some(o) = op["at"].as_object() else { return if op["at"].is_null() { Ok(vec![]) } else { Err("at is {device: [pad, pad]}, e.g. {\"vin\": [\"J1.1\", \"J1.2\"]}".into()) } };
    o.iter().map(|(d, p)| {
        let pad = |i: usize| -> Result<(String, String), String> {
            let name = p[i].as_str().ok_or(format!("at.{d}: two pads, the device's first node and its second, e.g. [\"J1.1\", \"J1.2\"]"))?;
            let at = b.pad(name).ok_or(format!("no pad {name} on the board (REF.PIN, as U1.3)"))?;
            Ok((name.to_string(), b.nets[b.model.board.pads[at.pad].net].clone()))
        };
        Ok((d.clone(), [pad(0)?, pad(1)?]))
    }).collect()
}
/// The limits as they are kept, or what is wrong with them. Each names what it is of (`part` with `amps` or `watts`, or `pad` with `volts: [least, most]`
/// against `to` or ground) and its `source`.
pub fn limits(op: &Value) -> Result<Vec<Value>, String> {
    let all: Vec<&Value> = list(op, "limits").collect();
    all.into_iter().map(|l| {
        let ok = (!s(l, "part").is_empty() && (l["amps"].is_f64() || l["amps"].is_i64() || l["watts"].is_number())) || (!s(l, "pad").is_empty() && (l["volts"][0].is_number() || l["volts"][1].is_number()));
        if !ok { return Err(format!("a limit is {{part: \"D1\", amps | watts: most, source}} or {{pad: \"C2.1\", to?: \"C2.2\", volts: [least, most], source}} (null for the end that has none), not {l}")) }
        if s(l, "source").trim().is_empty() { return Err(format!("the limit {l} has no source: name the datasheet and the line it was read in, or leave the limit out")) }
        let mut k = json!({"source": s(l, "source").chars().take(TEXT_MAX).collect::<String>()});
        for f in ["part", "pad", "to", "amps", "watts", "volts"] { if !l[f].is_null() { k[f] = l[f].clone() } }
        Ok(k)
    }).collect()
}
/// Every net's currents add up, or which net's do not: what flows in or out there that the simulation has and the board was not told of.
pub fn balanced(pads: &[(String, String, f64)]) -> Result<(), String> {
    let mut nets: BTreeMap<&str, (f64, f64)> = BTreeMap::new();
    for (_, n, a) in pads { let e = nets.entry(n).or_default(); e.0 += a; e.1 += a.abs() }
    let off: Vec<String> = nets.iter().filter(|(_, (sum, all))| sum.abs() > LOST_A.max(all / 2.0 * LOST)).map(|(n, (sum, _))| format!("{n} ({} A)", sig(sum.abs()))).collect();
    if off.is_empty() { Ok(()) } else { Err(format!("the currents at the pads do not add up on {}: a device of the directives touches the board there. Say where with `at`: {{device: [pad, pad]}}", off.join(", "))) }
}
/// The nets at a voltage that no current holds there, but for those a device of the directives is on (`held`): what the models leak decides them.
pub fn floating(nets: &BTreeMap<String, f64>, pads: &[(String, String, f64)], held: &BTreeSet<String>) -> Vec<String> {
    nets.iter().filter(|(n, v)| v.abs() > 0.1 && !held.contains(*n) && pads.iter().filter(|p| p.1 == **n).all(|p| p.2.abs() < NONE_A)).map(|(n, v)| format!("{n} ({} V)", sig(*v))).collect()
}
pub fn kept(op: &Value, limits: Vec<Value>, nets: &BTreeMap<String, f64>, pads: &[(String, String, f64)]) -> Value {
    let words = |k: &str| match &op[k] { Value::String(t) => vec![t.clone()], v => v.as_array().into_iter().flatten().filter_map(|x| x.as_str().map(String::from)).collect() };
    let short = |t: &str| t.trim().chars().take(TEXT_MAX).collect::<String>();
    json!({"case": short(s(op, "case")), "fault": words("fault"), "note": s(op, "note").trim().chars().take(NOTE_MAX).collect::<String>(), "limits": limits,
        "how": {"set": op["set"], "directives": op["directives"]},
        "nets": nets.iter().map(|(n, v)| (n.clone(), json!(if v.abs() < NONE_V { 0.0 } else { sig(*v) }))).collect::<serde_json::Map<_, _>>(),
        "pads": pads.iter().map(|(p, n, a)| json!([p, n, if a.abs() < NONE_A { 0.0 } else { *a }])).collect::<Vec<_>>()})
}

// ---- on the copper

/// A case worked out on the board: each net's answer and its copper at the volts it is at, or why there is none.
#[derive(Default)]
pub struct Solved { nets: Vec<(String, Result<(Answer, Option<Field>), String>)>, places: BTreeMap<String, [i64; 2]> }

pub fn solve(b: &Pcb, case: &Value) -> Solved {
    let mut by: BTreeMap<&str, Vec<(&str, f64)>> = BTreeMap::new();
    for p in list(case, "pads") {
        let of = by.entry(p[1].as_str().unwrap_or("")).or_default();
        let (name, a) = (p[0].as_str().unwrap_or(""), p[2].as_f64().unwrap_or(0.0));
        match of.iter_mut().find(|x| x.0 == name) { Some(x) => x.1 += a, None => of.push((name, a)) }
    }
    let mut nets = vec![];
    for (net, mut pads) in by {
        let Some(volts) = case["nets"][net].as_f64() else { continue };
        if pads.len() < 2 { continue }
        // the pad the most goes through is the source; what the others take is asked of it, below zero where they give
        pads.sort_by(|a, b| b.1.abs().total_cmp(&a.1.abs()));
        let still = pads[0].1.abs() < NONE_A;
        let loads = pads[1..].iter().map(|p| (p.0.to_string(), if still { 1e-12 } else { p.1 })).collect();
        let ask = copper::Ask { net: net.into(), source: pads[0].0.into(), loads, copper_c: 20.0, plating_um: 20.0 };
        nets.push((net.to_string(), copper::mapped_signed(b, &ask, if still { STILL } else { NEAR }).map(|(a, f)| (a, f.map(|f| f.lift(volts))))));
    }
    let mut at: BTreeMap<String, (f64, f64, f64)> = BTreeMap::new();
    for p in &b.pads { let e = at.entry(part(&p.name).into()).or_default(); e.0 += p.centre.x as f64; e.1 += p.centre.y as f64; e.2 += 1.0 }
    Solved { nets, places: at.into_iter().map(|(r, (x, y, n))| (r, [(x / n / 1e3).round() as i64, (y / n / 1e3).round() as i64])).collect() }
}

/// What the simulation says of the parts, the most power first: {ref, amps (the most through a pin), watts (what its pins take in)}.
fn parts(case: &Value) -> Vec<(String, f64, f64)> {
    let mut by: BTreeMap<&str, (BTreeMap<&str, f64>, f64)> = BTreeMap::new();
    for p in list(case, "pads") {
        let (pad, a) = (p[0].as_str().unwrap_or(""), p[2].as_f64().unwrap_or(0.0));
        let e = by.entry(part(pad)).or_default();
        *e.0.entry(pad).or_default() += a;
        e.1 += a * case["nets"][p[1].as_str().unwrap_or("")].as_f64().unwrap_or(0.0);
    }
    let mut out: Vec<_> = by.into_iter().map(|(r, (amps, w))| (r.to_string(), amps.values().fold(0.0, |m: f64, a| m.max(a.abs())), w)).collect();
    out.sort_by(|a, b| b.2.total_cmp(&a.2));
    out
}
/// What heats the board in a case: the watts each part turns into heat (a part that gives power has none), and what each net loses in its copper.
pub(super) fn heat(case: &Value, r: &Solved) -> (Vec<(String, f64)>, Vec<super::thermal::Spot>) {
    let spots = r.nets.iter().filter_map(|n| n.1.as_ref().ok()?.1.as_ref()).flat_map(|f| f.spots(super::thermal::FINEST)).collect();
    (parts(case).into_iter().filter(|p| p.2 > 1e-6).map(|p| (p.0, p.2)).collect(), spots)
}
/// A limit read against the case: {what, unit, value, least?, most, source, over}. None when the case has nothing of it.
fn judge(case: &Value, parts: &[(String, f64, f64)], l: &Value) -> Option<Value> {
    let (what, unit, value, least, most) = if let Some(r) = l["part"].as_str() {
        let p = parts.iter().find(|p| p.0 == r)?;
        match l["amps"].as_f64() { Some(m) => (r.to_string(), "A", p.1, None, Some(m)), None => (r.to_string(), "W", p.2, None, Some(l["watts"].as_f64()?)) }
    } else {
        let volts = |pad: &str| -> Option<f64> { let n = list(case, "pads").find(|p| p[0] == pad)?[1].as_str()?; case["nets"][n].as_f64() };
        let (a, to) = (s(l, "pad"), s(l, "to"));
        (part(a).to_string(), "V", volts(a)? - if to.is_empty() { 0.0 } else { volts(to)? }, l["volts"][0].as_f64(), l["volts"][1].as_f64())
    };
    Some(json!({"what": what, "unit": unit, "value": sig(value), "least": least, "most": most, "source": l["source"], "over": most.is_some_and(|m| value > m) || least.is_some_and(|m| value < m)}))
}
/// Every limit is of something the case has.
pub fn readable(case: &Value) -> Result<(), String> {
    let p = parts(case);
    match list(case, "limits").find(|l| judge(case, &p, l).is_none()) { None => Ok(()), Some(l) => Err(format!("the limit {l} is of a part or pad that has no model in this simulation: its value is not known")) }
}
fn judged(case: &Value) -> Vec<Value> { let p = parts(case); list(case, "limits").filter_map(|l| judge(case, &p, l)).collect() }

/// The case's row. `base`: the circuit as it should be, whose volts stand beside this one's. `stale`: the schematic changed since.
/// `tone`: `bad` when a fault takes something past its limit, or the copper cannot carry it; `faint` when the numbers are of an older schematic.
pub fn row(case: &Value, r: &Solved, base: Option<&Value>, stale: bool) -> Value {
    let was = base.filter(|b| b["case"] != case["case"]);
    let nets: Vec<Value> = case["nets"].as_object().into_iter().flatten().map(|(n, v)| {
        let mut o = json!({"net": n, "volts": v});
        if let Some(w) = was.and_then(|b| b["nets"][n].as_f64()) { o["was"] = json!(w) }
        o
    }).collect();
    let find = |c: &Value| parts(c).into_iter().map(|p| (p.0, (p.1, p.2))).collect::<BTreeMap<_, _>>();
    let before = was.map(find).unwrap_or_default();
    let mut rows: Vec<Value> = parts(case).into_iter().filter(|p| p.1 > 1e-6 || before.get(&p.0).is_some_and(|b| b.0 > 1e-6)).map(|(r, a, w)| {
        let mut o = json!({"ref": r, "amps": sig(a), "watts": sig(w)});
        if let Some(b) = before.get(&r) { o["was_amps"] = json!(sig(b.0)); o["was_watts"] = json!(sig(b.1)) }
        o
    }).collect();
    let more = rows.len().saturating_sub(12); rows.truncate(12);
    let limits = judged(case);
    let (mut over, mut worst, mut left): (usize, Option<(f64, Value)>, Vec<Value>) = (0, None, vec![]);
    for (n, a) in &r.nets { match a {
        Ok((Answer { outcome: Outcome::Solved(s), .. }, _)) => {
            over += s.items.iter().filter(|i| i.ratio() > 1.0 && i.amps > NONE_A).count();
            if let Some(i) = s.items.first().filter(|i| i.amps > NONE_A && worst.as_ref().is_none_or(|w| i.ratio() > w.0)) { worst = Some((i.ratio(), json!({"what": i.what, "net": n, "amps": sig(i.amps), "limit_amps": sig(i.limit)}))) }
        }
        Ok((Answer { outcome: Outcome::NotComputed(why), .. }, _)) | Err(why) => left.push(json!({"net": n, "why": why})),
    } }
    let past = limits.iter().filter(|l| l["over"] == true).count() + usize::from(over > 0);
    json!({"case": case["case"], "fault": case["fault"], "base": base.is_some_and(|b| b["case"] == case["case"]), "note": case["note"], "nets": nets, "parts": rows, "more": more, "limits": limits,
        "copper": worst.map_or(Value::Null, |w| w.1), "copper_over": over, "left_out": left, "past": past, "stale": stale,
        "tone": if stale { "faint" } else if past > 0 { "bad" } else { "" }})
}

/// The marks every map of a case has: where the fault is, and each part past a limit. `place`: where a part is on the map, None when it is not.
pub(super) fn marks(case: &Value, place: impl Fn(&str) -> Option<[i64; 2]>) -> Vec<Value> {
    let mut marks: Vec<Value> = vec![];
    let faults: Vec<&str> = list(case, "fault").filter_map(Value::as_str).collect();
    for r in &faults { if let Some(at) = place(r) { marks.push(json!({"at": at, "pad": r, "fault": true})) } }
    let mut named = BTreeSet::new();
    for l in judged(case).into_iter().filter(|l| l["over"] == true) {
        let r = s(&l, "what").to_string();
        let Some(at) = place(&r).filter(|_| named.insert((r.clone(), s(&l, "unit").to_string()))) else { continue };
        let most = if l["least"].as_f64().is_some_and(|m| l["value"].as_f64().is_some_and(|v| v < m)) { l["least"].clone() } else { l["most"].clone() };
        marks.push(json!({"at": at, "pad": r, "over": l["value"], "limit": most, "unit": l["unit"]}));
    }
    marks
}

/// The case's map, on the colours all of the project's cases share. `marks`: where the fault is, each net's volts, and each part past a limit.
pub fn draw(cases: &[(&Value, Arc<Solved>)], name: &str, kind: Kind) -> Option<Value> {
    fn fields(s: &Solved) -> impl Iterator<Item = &Field> { s.nets.iter().filter_map(|n| n.1.as_ref().ok()?.1.as_ref()) }
    let (case, one) = cases.iter().find(|c| c.0["case"] == name)?;
    let range = Range::of(cases.iter().flat_map(|c| fields(&c.1)));
    let of: Vec<&Field> = fields(one).collect();
    if of.is_empty() { return None }
    let mut v = map::draw_circuit(&of, kind, range);
    let mut marks = marks(case, |r| one.places.get(r).copied());
    // a net's volts, or the amps through it, by the pad the most goes through
    for (n, a) in &one.nets {
        if !matches!(a, Ok((_, Some(_)))) { continue }
        let Some(top) = list(case, "pads").filter(|p| p[1] == n.as_str()).max_by(|a, b| a[2].as_f64().unwrap_or(0.0).abs().total_cmp(&b[2].as_f64().unwrap_or(0.0).abs())) else { continue };
        let Some(at) = top[0].as_str().and_then(|p| one.pad(n, p)) else { continue };
        let volts = case["nets"][n].as_f64().unwrap_or(0.0);
        marks.push(json!({"at": at, "pad": n, "volts": sig(volts), "amps": sig(top[2].as_f64().unwrap_or(0.0).abs())}));
    }
    if kind == Kind::Current && range.dense > 1e-6 { marks.extend(v["marks"].as_array().into_iter().flatten().filter(|m| m["peak"].as_f64().is_some_and(|p| p > 1e-6)).cloned()) }
    v["marks"] = json!(marks); v["case"] = json!(name); v["net"] = json!("");
    Some(v)
}
impl Solved { fn pad(&self, net: &str, pad: &str) -> Option<[i64; 2]> {
    let f = self.nets.iter().find(|n| n.0 == net)?.1.as_ref().ok()?.1.as_ref()?;
    f.pad(pad).map(|c| c.map(|v| (v * 1e3).round() as i64))
} }

#[cfg(test)]
#[path = "cases_tests.rs"]
mod tests;
