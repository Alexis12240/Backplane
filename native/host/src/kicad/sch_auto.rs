//! A schematic plan drawn for the caller: blocks whose parts carry no `at` are laid out from the netlist (docs/kicad-edit.md,
//! "Schematic capture"). In each block the part with the most pins stands in the middle; two-pin parts go to the pins they serve
//! (pull-ups above their line, series parts on it, decoupling as a bank wired to its supply pin), and what is left gets a power
//! symbol, a local label or a no-connect. Every item is tried against the same checks `plan_check` makes (sch_plan.rs) and kept only
//! where it adds no finding, so what comes out is an ordinary plan that the caller can read, change and draw again.
use super::sch_audit::{self as au, power_down};
use super::sch_plan::{self as sp, Plan};
use super::sch_sym::{Libs, LibSym, U};
use serde_json::{json, Map, Value};
use std::collections::{BTreeMap, BTreeSet, HashMap};

type Net = (String, Vec<String>);
/// Keys of a part only this layout reads: the part it belongs beside ("U1").
const NEAR: &str = "near";

/// Whether any block leaves its drawing to this layout: parts without `at`, and nothing drawn.
pub fn wants(d: &Value) -> bool { d["blocks"].as_array().into_iter().flatten().any(undrawn) }
fn undrawn(b: &Value) -> bool {
    b["parts"].as_array().is_some_and(|p| !p.is_empty() && p.iter().all(|q| q["at"].is_null())) && ["wires", "power", "labels"].iter().all(|k| b[*k].is_null())
}

/// `lib` and `fp` in short: "R" is Device:R_Small_US, "0603" its footprint.
fn short(p: &mut Value) {
    let lib = match p["lib"].as_str().unwrap_or("") { "R" => "Device:R_Small_US", "C" => "Device:C_Small", "L" => "Device:L_Small", "D" => "Device:D_Small", "LED" => "Device:LED_Small", "FB" => "Device:FerriteBead_Small", x => x }.to_string();
    let size = p["fp"].as_str().or(p["footprint"].as_str()).unwrap_or("").to_string();
    if size.len() == 4 && size.bytes().all(|b| b.is_ascii_digit()) {
        let metric = match size.as_str() { "0201" => "0603", "0402" => "1005", "0603" => "1608", "0805" => "2012", "1206" => "3216", "1210" => "3225", _ => "" };
        let kind = lib.strip_prefix("Device:").map(|n| if n.starts_with("R") { ("Resistor_SMD", "R") } else if n.starts_with("LED") { ("LED_SMD", "LED") } else if n.starts_with("L") || n.starts_with("FerriteBead") { ("Inductor_SMD", "L") } else if n.starts_with("D") { ("Diode_SMD", "D") } else { ("Capacitor_SMD", "C") });
        if let (Some((l, k)), false) = (kind, metric.is_empty()) { p["fp"] = json!(format!("{l}:{k}_{size}_{metric}Metric")); if let Some(o) = p.as_object_mut() { o.remove("footprint"); } }
    }
    p["lib"] = json!(lib);
}

/// The net a power symbol draws: grounds, and the names boards give supplies.
fn rail(net: &str) -> bool {
    let u = net.to_ascii_uppercase();
    power_down(net) || u.starts_with('+') || ["VBUS", "VCC", "VDD", "VIN", "VBAT", "VSYS", "AVDD", "DVDD", "VREF"].iter().any(|p| u.strip_prefix(p).is_some_and(|r| r.is_empty() || r.starts_with('_') || r.starts_with(|c: char| c.is_ascii_digit())))
}

#[derive(Clone)]
struct End { num: String, net: String }
#[derive(Clone)]
struct Part { refd: String, unit: u32, spec: Value, two: bool, pins: usize, ends: Vec<End>, near: String }
impl Part {
    fn end(&self, i: usize) -> String { format!("{}.{}", self.refd, self.ends[i].num) }
}
/// One placed pin of a drawing: whole units.
#[derive(Clone)]
struct Tip { id: String, x: i64, y: i64, side: &'static str, hidden: bool }

/// A block being drawn.
#[derive(Clone, Default)]
struct Draw { parts: Vec<Value>, wires: Vec<Value>, power: Vec<Value>, labels: Vec<Value>, nc: Vec<Value>, flags: Vec<Value> }
impl Draw {
    fn json(&self) -> Value { json!({"parts": self.parts, "wires": self.wires, "power": self.power, "labels": self.labels, "nc": self.nc, "flags": self.flags}) }
    fn put(&mut self, o: &Draw, dx: i64, dy: i64) {
        let mv = |v: &Value| -> Value { if v.is_array() { json!([v[0].as_i64().unwrap_or(0) + dx, v[1].as_i64().unwrap_or(0) + dy]) } else { v.clone() } };
        let at = |v: &Value| { let mut v = v.clone(); if v["at"].is_array() { v["at"] = mv(&v["at"]) } v };
        self.parts.extend(o.parts.iter().map(at)); self.power.extend(o.power.iter().map(at)); self.labels.extend(o.labels.iter().map(at));
        self.wires.extend(o.wires.iter().map(|w| json!(w.as_array().unwrap().iter().map(|p| if p.is_array() { mv(p) } else { p.clone() }).collect::<Vec<_>>())));
        self.nc.extend(o.nc.iter().cloned()); self.flags.extend(o.flags.iter().map(|f| if f.is_array() { mv(f) } else { f.clone() }));
    }
}

/// Findings that only say the drawing is not finished yet, or that are the circuit's and not the drawing's.
const LATER: &[&str] = &["pin_unconnected", "label_once", "needs_pwr_flag", "flag_not_needed", "no_mpn", "no_footprint", "pin_conflict", "out_of_bounds", "dangling", "nc_connected", "no_blocks"];

struct Ctx<'a> { libs: &'a Libs, net: &'a HashMap<String, String> }
struct Seen { cost: i64, /** nothing to remark on */ clean: bool, ext: (i64, i64, i64, i64), tips: Vec<Tip>, /** each drawn net's pins and whether it has its name */ nets: Vec<(BTreeSet<String>, bool)> }

impl Ctx<'_> {
    fn of(&self, pin: &str) -> &str { self.net.get(pin).map(String::as_str).unwrap_or("") }
    /// The drawing checked: None when it joins what the netlist keeps apart or draws over itself.
    fn see(&self, d: &Draw) -> Option<Seen> {
        let mut plan = Plan::new(&d.json(), self.libs, true);
        if !plan.errors.is_empty() { return None }
        let (f, nets) = sp::findings(&mut plan, None, true);
        if f.iter().any(|x| !x.advice && !LATER.contains(&x.kind.as_str())) { return None }
        let mut out = vec![];
        for (name, pins) in &nets {
            let mut want: Vec<&str> = pins.iter().map(|p| self.of(p)).collect(); want.sort(); want.dedup();
            if want.len() > 1 || (want == [""] && pins.len() > 1 && pins.iter().map(|p| p.split('.').next()).collect::<BTreeSet<_>>().len() > 1) { return None }
            let named = !au::auto_name(name);
            if named && want.first().is_some_and(|w| *w != name) { return None }
            out.push((pins.iter().cloned().collect(), named));
        }
        let ext = plan.extent().unwrap_or((0, 0, 0, 0)); let u = |v: f64| (v / U).round() as i64;
        let tips = plan.m.symbols.iter().filter(|s| !s.power).flat_map(|s| s.pins.iter().map(|p| Tip { id: format!("{}.{}", s.refd, p.number), x: u(p.at.0), y: u(p.at.1), side: p.side, hidden: p.hidden })).collect();
        let advice = f.iter().filter(|x| x.advice).map(|x| match x.kind.as_str() { "wire_cross" => 40, "text_tight" => 60, _ => 15 }).sum::<i64>();
        // a pin's number stands above its line: a text on it reads as one word with it
        let mut numbers: Vec<au::B> = plan.m.symbols.iter().filter(|s| !s.power && s.pins.len() > 2).flat_map(|s| s.pins.iter().filter(|p| !p.hidden)).map(|p| { let (c, w) = (((p.at.0 + p.inner.0) / 2.0, (p.at.1 + p.inner.1) / 2.0), 0.55 * p.number.len() as f64);
            if p.side == "left" || p.side == "right" { au::B::new(c.0 - w, c.1 - 1.6, c.0 + w, c.1 - 0.2) } else { au::B::new(c.0 - 1.6, c.1 - w, c.0 - 0.2, c.1 + w) } }).collect();
        numbers.extend(plan.m.noconn.iter().map(|p| au::B::new(p.0 - 0.7, p.1 - 0.7, p.0 + 0.7, p.1 + 0.7)));
        let advice = advice + 60 * plan.m.texts.iter().map(|t| &t.bx).chain(plan.m.labels.iter().map(|l| &l.bx)).map(|b| numbers.iter().filter(|n| n.hits(b, 0.1)).count() as i64).sum::<i64>();
        let wire: i64 = plan.m.wires.iter().map(|w| u((w.a.0 - w.b.0).abs() + (w.a.1 - w.b.1).abs())).sum();
        Some(Seen { clean: advice == 0, cost: advice + wire / 2 + (ext.2 - ext.0) + (ext.3 - ext.1), ext, tips, nets: out })
    }
    /// The cheapest drawing of `tries`; an unfinished search ends early at one without advice that is as cheap as the first.
    fn best(&self, tries: impl IntoIterator<Item = Draw>, enough: usize) -> Option<Draw> {
        let mut best: Option<(i64, Draw)> = None; let mut good = 0;
        for d in tries { if let Some(s) = self.see(&d) { good += s.clean as usize; if best.as_ref().map_or(true, |b| s.cost < b.0) { best = Some((s.cost, d)) } if good >= enough { break } } }
        best.map(|b| b.1)
    }
}

/// The turns of a two-pin part that bring pin `num` to `side`.
fn turn(ls: &LibSym, num: &str, side: &str) -> Option<i64> {
    [0, 180, 90, 270].into_iter().find(|r| ls.pins.iter().any(|p| p.number == num && super::sch_sym::side_of(p.dir, *r, "") == side))
}
fn load(libs: &Libs, lib: &str) -> Option<LibSym> { let (l, n) = lib.split_once(':')?; libs.load(l, n) }

/// One main part with the two-pin parts that serve it.
struct Group<'a> { cx: &'a Ctx<'a>, main: Option<Part>, rest: Vec<Part>, /** downwards first */ flip: bool }
impl Group<'_> {
    /// `part` with its pin `i` at (x, y), leaving it toward `side`'s opposite: side "bottom" puts the pin below the body.
    fn put(&self, d: &mut Draw, p: &Part, i: usize, side: &str, x: i64, y: i64, text: Option<&str>) -> Option<(i64, i64)> {
        let ls = load(self.cx.libs, p.spec["lib"].as_str()?)?; let rot = turn(&ls, &p.ends[i].num, side)?;
        let off = |num: &str| -> Option<(i64, i64)> { let q = ls.pins.iter().find(|q| q.number == num)?; let o = super::sch_sym::xf(q.at, rot, ""); Some(((o.0 / U).round() as i64, (o.1 / U).round() as i64)) };
        let (a, z) = (off(&p.ends[i].num)?, off(&p.ends[1 - i].num)?); let at = (x - a.0, y - a.1);
        let mut s = p.spec.clone(); s["at"] = json!([at.0, at.1]); if rot != 0 { s["rot"] = json!(rot) } if let Some(t) = text { s["text"] = json!(t) }
        d.parts.push(s); Some((at.0 + z.0, at.1 + z.1))
    }
    fn end_symbol(&self, d: &mut Draw, p: &Part, i: usize) { d.power.push(json!({"pin": p.end(i), "net": p.ends[i].net})) }

    /// The parts of `left` that have an end on `net`, which end, parts to a rail first, then those that go on to another net.
    fn on(&self, left: &[Part], net: &str) -> Vec<(usize, usize)> {
        let mut v: Vec<(usize, usize)> = left.iter().enumerate().filter_map(|(k, p)| p.ends.iter().position(|e| e.net == net).filter(|i| p.ends[1 - i].net != net).map(|i| (k, i))).collect();
        v.sort_by_key(|(k, i)| !rail(&left[*k].ends[1 - i].net)); v
    }

    /// A line leaving (x, y) toward `dir` (-1 left, 1 right) on `net`: the parts that hang on it, the series part that goes on, its label.
    fn line(&self, d: &Draw, from: Value, x: i64, y: i64, dir: i64, net: &str, left: &mut Vec<Part>, depth: u32) -> Draw {
        let mut d = d.clone(); let (mut from, mut x) = (from, x);
        for _ in 0..8 {
            let Some((k, i)) = self.on(left, net).into_iter().find(|(k, i)| rail(&left[*k].ends[1 - i].net) && !is_light(&left[*k])) else { break };
            let p = left[k].clone(); let down = power_down(&p.ends[1 - i].net); let side = if down { "top" } else { "bottom" };
            let tries = (2..=34).flat_map(|q| [None, Some("left"), Some("right")].into_iter().map(move |t| (q * 2, t))).filter_map(|(q, t)| {
                let mut n = d.clone(); self.put(&mut n, &p, i, side, x + dir * q, y, t)?; n.wires.push(json!([from, p.end(i)])); self.end_symbol(&mut n, &p, 1 - i); Some(n) });
            let Some(n) = self.cx.best(tries, 3) else { break };
            let s = self.cx.see(&n).unwrap(); let t = s.tips.iter().find(|t| t.id == p.end(i)).unwrap();
            x = t.x; from = json!(p.end(i)); d = n; left.remove(k);
        }
        // a part in the line: the line goes on behind it
        if let Some((k, i)) = self.on(left, net).into_iter().next().filter(|_| depth < 4) {
            let p = left[k].clone(); let far = p.ends[1 - i].net.clone(); let side = if dir > 0 { "left" } else { "right" };
            // the net needs its name here only when more pins are on it than this line joins
            let tries = (1..=30).flat_map(|q| [None, Some("above"), Some("below")].into_iter().map(move |t| (q * 2, t))).filter_map(|(q, t)| {
                let mut n = d.clone(); let end = self.put(&mut n, &p, i, side, x + dir * q, y, t)?; n.wires.push(json!([from, p.end(i)]));
                if rail(&far) { self.end_symbol(&mut n, &p, 1 - i) } Some((n, end)) });
            let mut best: Option<(i64, Draw, (i64, i64))> = None; let mut good = 0;
            for (n, e) in tries { if let Some(s) = self.cx.see(&n) { good += s.clean as usize; if best.as_ref().map_or(true, |b| s.cost < b.0) { best = Some((s.cost, n, e)) } if good > 2 { break } } }
            if let Some((_, n, e)) = best {
                left.remove(k); d = n;
                if !rail(&far) { d = self.line(&d, json!(p.end(1 - i)), e.0, e.1, dir, &far, left, depth + 1) }
            }
        }
        self.named(&d, &from, x, y, dir, net)
    }
    /// `net` named at (x, y) when the drawing does not hold all its pins on one wire, or when there is room for its name anyway.
    fn named(&self, d: &Draw, from: &Value, x: i64, y: i64, dir: i64, net: &str) -> Draw {
        let whole = |d: &Draw| self.cx.see(d).is_some_and(|s| { let all: BTreeSet<&String> = self.cx.net.iter().filter(|(_, n)| n.as_str() == net).map(|(p, _)| p).collect(); s.nets.iter().any(|(ps, _)| all.iter().all(|p| ps.contains(*p))) });
        let whole = whole(d);
        if self.cx.see(d).is_some_and(|s| s.nets.iter().any(|(ps, named)| *named && from.as_str().is_some_and(|f| ps.contains(f)))) { return d.clone() }
        let side = if dir > 0 { "right" } else { "left" };
        let tries = (if whole { 0..=3 } else { 0..=24 }).map(|q| { let mut n = d.clone(); let e = json!([x + dir * q * 2, y]); if q > 0 { n.wires.push(json!([from, e])) } n.labels.push(json!({"at": e, "net": net, "dir": side})); n });
        self.cx.best(tries, 2).unwrap_or_else(|| d.clone())
    }

    /// The capacitors between `hi` and `lo` as one bank on the supply pin at `tip`, or standing free with their own symbols.
    fn bank(&self, d: &Draw, caps: &[(Part, usize)], hi: &str, tip: Option<&Tip>, beside: &[Tip]) -> Option<Draw> {
        let row = |d: &Draw, x: i64, y: i64, dir: i64, text: Option<&str>| -> Option<Draw> {
            let mut n = d.clone();
            for (k, (p, i)) in caps.iter().enumerate() { self.put(&mut n, p, *i, "top", x + dir * 8 * k as i64, y, text)?;
                if k > 0 { let (q, j) = &caps[k - 1]; n.wires.push(json!([q.end(*j), p.end(*i)])); n.wires.push(json!([q.end(1 - j), p.end(1 - i)])) } }
            self.end_symbol(&mut n, &caps[0].0, 1 - caps[0].1); Some(n) };
        let (near, far) = (&caps[0], &caps[caps.len() - 1]);
        let mut tries: Vec<Draw> = vec![];
        if let Some(t) = tip {
            let id = json!(t.id);
            if t.side == "top" { for h in [2, 4, 6, 8, 10] { for dir in [1, -1] { for q in 3..=14 {
                if let Some(mut n) = row(d, t.x + dir * 2 * q, t.y - h, dir, None) { n.wires.push(json!([id, [t.x, t.y - h], near.0.end(near.1)])); n.power.push(json!({"at": [t.x, t.y - h], "net": hi})); tries.push(n) } } } } }
            if t.side == "left" || t.side == "right" { let dir = if t.side == "left" { -1 } else { 1 }; for q in 2..=26 { for text in [None, Some("left")] {
                if let Some(mut n) = row(d, t.x + dir * 2 * q, t.y, dir, text) { for o in beside { n.wires.push(json!([o.id, [t.x + dir * 2, o.y], [t.x + dir * 2, t.y]])) } n.wires.push(json!([id, near.0.end(near.1)])); n.power.push(json!({"pin": far.0.end(far.1), "net": hi})); tries.push(n) } } } }
        }
        if let Some(n) = self.cx.best(tries, 6) { return Some(n) }
        let e = self.cx.see(d).map(|s| s.ext).unwrap_or((0, 0, 0, 0));
        let spots = (0..12).flat_map(|k| { let g = 6 + 2 * k; [(e.2 + g, e.1 + 6, 1), (e.0 - g, e.1 + 6, -1), (e.2 + g, 0, 1), (e.0 - g, 0, -1), (e.0 + 2, e.3 + g, 1)] });
        self.cx.best(spots.filter_map(|(x, y, dir)| { let mut n = row(d, x & !1, y & !1, dir, None)?; n.power.push(json!({"pin": near.0.end(near.1), "net": hi})); Some(n) }), 5)
    }

    /// The parts that serve no pin here, upright beside the drawing: those in series (a resistor and its LED) as one column, each open
    /// end with its symbol or label.
    fn loose(&self, d: &Draw, left: &[Part]) -> Draw {
        let mut d = d.clone(); let mut left = left.to_vec();
        let high = |n: &str| rail(n) && !power_down(n);
        while !left.is_empty() {
            let k = left.iter().position(|p| p.ends.iter().any(|e| high(&e.net))).unwrap_or(0); let p = left.remove(k);
            let top = (0..2).find(|i| high(&p.ends[*i].net)).or_else(|| (0..2).find(|i| power_down(&p.ends[1 - i].net))).unwrap_or(0);
            let mut col = vec![(p, top)];
            while col.len() < 4 { let (q, i) = &col[col.len() - 1]; let n = q.ends[1 - i].net.clone(); if rail(&n) { break } let on = self.on(&left, &n); let Some((k, i)) = on.into_iter().next() else { break }; col.push((left.remove(k), i)) }
            loop { if let Some(n) = self.column(&d, &col) { d = n; break } if col.len() == 1 { break } left.push(col.pop().unwrap().0) }
        }
        d
    }
    fn column(&self, d: &Draw, col: &[(Part, usize)]) -> Option<Draw> {
        let e = self.cx.see(d).map(|s| s.ext).unwrap_or((0, 0, 0, 0)); let w = e.2 - e.0;
        let spots = (0..14).flat_map(move |k| (0..=(w / 6).max(0)).map(move |c| (e.0 + 4 + c * 6, e.3 + 6 + k * 2)).chain([(e.2 + 6 + 2 * k, e.1 + 8), (e.2 + 6 + 2 * k, e.1 + 24)]));
        let spots: Vec<(i64, i64)> = if d.parts.is_empty() { vec![(0, 0)] } else { spots.collect() };
        let tries = spots.into_iter().flat_map(|(x, y)| ["right", "left"].into_iter().map(move |t| (x & !1, y & !1, t))).filter_map(|(x, mut y, dir)| {
            let mut n = d.clone(); let text = Some(if dir == "right" { "left" } else { "right" });
            for (k, (p, i)) in col.iter().enumerate() {
                let z = self.put(&mut n, p, *i, "top", x, y, text)?; y = z.1 + 2;
                let mut mark = |j: usize| { if rail(&p.ends[j].net) { self.end_symbol(&mut n, p, j) } else { n.labels.push(json!({"pin": p.end(j), "net": p.ends[j].net, "dir": dir})) } };
                if k == 0 { mark(*i) }
                if k + 1 == col.len() { mark(1 - i) } else {
                    let (q, j) = &col[k + 1]; let net = &p.ends[1 - i].net; let wire = json!([p.end(1 - i), q.end(*j)]);
                    if self.cx.net.values().filter(|n| *n == net).count() > 2 { let e = json!([x + if dir == "right" { 2 } else { -2 }, z.1 + 1]); n.wires.push(json!([[x, z.1 + 1], e])); n.labels.push(json!({"at": e, "net": net, "dir": dir})) }
                    n.wires.push(wire) }
            } Some(n) });
        self.cx.best(tries, 6)
    }

    /// The drawing, started again with a pin first when the others left it no room.
    fn draw(&self) -> Option<(Draw, usize)> {
        let mut first: Vec<String> = vec![]; let mut best: Option<(Draw, usize)> = None;
        for _ in 0..5 { let (d, short) = self.attempt(&first)?; if short.is_empty() { return Some((d, 0)) } if best.as_ref().map_or(true, |b| short.len() < b.1) { best = Some((d, short.len())) } let n = first.len(); first.extend(short.into_iter().filter(|p| !first.contains(p)).collect::<Vec<_>>()); if first.len() == n { break } }
        best
    }
    fn attempt(&self, first: &[String]) -> Option<(Draw, Vec<String>)> {
        let mut d = Draw::default(); let mut left: Vec<Part> = self.rest.clone();
        let Some(m) = &self.main else { d = self.loose(&d, &left); return Some((d, vec![])) };
        let mut s = m.spec.clone(); s["at"] = json!([0, 0]); if m.unit > 1 { s["unit"] = json!(m.unit) } d.parts.push(s);
        let seen = self.cx.see(&d); let seen = seen?;
        let tips: Vec<Tip> = { let mut at = BTreeSet::new(); let mut v: Vec<Tip> = seen.tips.iter().filter(|t| !t.hidden).cloned().collect(); v.sort_by_key(|t| (t.y, t.x)); v.retain(|t| at.insert((t.x, t.y))); if self.flip { v.reverse() } v.sort_by_key(|t| first.iter().position(|f| *f == t.id).unwrap_or(usize::MAX)); v };
        // a pin beside one of its own net joins that one's wire
        let net = |t: &Tip| self.cx.of(&t.id).to_string();
        let mut done: BTreeSet<String> = BTreeSet::new(); let mut banks: Vec<(String, String, Vec<(Part, usize)>)> = vec![];
        left.retain(|p| { let (a, b) = (&p.ends[0].net, &p.ends[1].net); if !(rail(a) && rail(b)) || a == b || is_light(p) || !p.refd.starts_with('C') { return true }
            let i = if power_down(a) || (!power_down(b) && b.starts_with('+')) { 1 } else { 0 }; let (hi, lo) = (p.ends[i].net.clone(), p.ends[1 - i].net.clone());
            match banks.iter_mut().find(|b| b.0 == hi && b.1 == lo && b.2.len() < 6) { Some(b) => b.2.push((p.clone(), i)), None => banks.push((hi, lo, vec![(p.clone(), i)])) } false });
        // pins that go to one of their own net next to them
        let joined = |d: &Draw, t: &Tip, done: &BTreeSet<String>| -> Option<Draw> {
            let n = net(t); let dir = if t.side == "left" { -1 } else if t.side == "right" { 1 } else { return None };
            let to = tips.iter().filter(|o| o.side == t.side && o.id != t.id && done.contains(&o.id) && net(o) == n && (o.y - t.y).abs() <= 6).min_by_key(|o| (o.y - t.y).abs())?;
            self.cx.best([2, 4].into_iter().map(|q| { let mut c = d.clone(); c.wires.push(json!([t.id, [t.x + dir * q, t.y], [t.x + dir * q, to.y]])); c }), 1) };
        let served = |left: &[Part], t: &Tip| { let n = net(t); !n.is_empty() && !rail(&n) && !self.on(left, &n).is_empty() };
        // grounds and rails first without their banks, then names, so that what hangs on a line goes outside them
        for pass in 0..4 {
            for t in &tips {
                if done.contains(&t.id) { continue }
                let n = net(t); let dir = if t.side == "left" { -1 } else { 1 };
                if n.is_empty() { d.nc.push(json!(t.id)); done.insert(t.id.clone()); continue }
                if rail(&n) {
                    let has = if first.contains(&t.id) { None } else { banks.iter().position(|b| b.0 == n) };
                    if pass == 0 && has.is_some() { continue } if pass < 2 && has.is_some() { continue }
                    if let Some(b) = has { let (hi, _, caps) = banks[b].clone();
                        let beside: Vec<Tip> = tips.iter().filter(|o| o.id != t.id && o.side == t.side && (t.side == "left" || t.side == "right") && !done.contains(&o.id) && net(o) == n && (o.y - t.y).abs() <= 6).cloned().collect();
                        let c = self.bank(&d, &caps, &hi, Some(t), &beside);
                        if let Some(c) = c { d = c; banks.remove(b); let on = self.cx.see(&d)?; if on.nets.iter().any(|(ps, named)| *named && ps.contains(&t.id)) { done.insert(t.id.clone()); for o in &beside { if on.nets.iter().any(|(ps, named)| *named && ps.contains(&o.id)) { done.insert(o.id.clone()); } } continue } } }
                    if let Some(c) = joined(&d, t, &done) { d = c; done.insert(t.id.clone()); continue }
                    // neighbours on the same rail share one symbol
                    let mut near: Vec<&Tip> = vec![t]; loop { let n0 = near.len(); for o in &tips { if (o.side == "left" || o.side == "right") && o.side == t.side && net(o) == n && !done.contains(&o.id) && near.iter().all(|p| p.id != o.id) && near.iter().any(|p| (p.y - o.y).abs() <= 2) { near.push(o) } } if near.len() == n0 { break } }
                    if near.len() > 1 {
                        let down = power_down(&n); let (lo, hi) = (near.iter().map(|o| o.y).min().unwrap(), near.iter().map(|o| o.y).max().unwrap());
                        let c = self.cx.best((1..=14).flat_map(|q| [2, 4, 6].into_iter().map(move |r| (q * 2, r))).map(|(q, r)| { let mut c = d.clone(); let x = t.x + dir * q;
                            let (from, to) = if down { (lo, hi + r) } else { (hi, lo - r) };
                            for o in &near { c.wires.push(json!([o.id, [x, o.y]])) } c.wires.push(json!([[x, from], [x, to]])); c.power.push(json!({"at": [x, to], "net": n})); c }), 4);
                        if let Some(c) = c { d = c; done.extend(near.iter().map(|o| o.id.clone())); continue }
                    }
                    let want = if power_down(&n) { "bottom" } else { "top" };
                    let c = if t.side == want { self.cx.best([0, 2, 4, 6].into_iter().map(|q| { let mut c = d.clone(); c.power.push(json!({"pin": t.id, "net": n, "stub": q})); c }), 1) }
                        else if t.side == "left" || t.side == "right" { self.cx.best({
                            // one that found no room stands past the pins next to it
                            let past = if !first.contains(&t.id) { 2 } else { let s = if want == "top" { -1 } else { 1 }; let mut r = 2; while r < 10 && tips.iter().any(|o| o.side == t.side && o.y == t.y + s * r) { r += 2 } r };
                            (1..=14).flat_map(move |q| [0, 2, 4].into_iter().map(move |r| (q * 2, r + past))) }.map(|(q, r)| { let mut c = d.clone(); c.power.push(json!({"pin": t.id, "net": n, "stub": q, "drop": r})); c }), 4) }
                        else { let up = if t.side == "top" { -1 } else { 1 }; self.cx.best((1..=8).flat_map(|q| [2, 4].into_iter().flat_map(move |h| [1, -1].into_iter().map(move |s| (q * 2 * s, h)))).map(|(q, h)| { let mut c = d.clone(); let e = json!([t.x + q, t.y + up * h]); c.wires.push(json!([t.id, [t.x, t.y + up * h], e])); c.power.push(json!({"at": e, "net": n})); c }), 4) };
                    if let Some(c) = c { d = c; done.insert(t.id.clone()); }
                    continue
                }
                if served(&left, t) { if pass < 1 { continue }
                    if t.side == "left" || t.side == "right" { d = self.line(&d, json!(t.id), t.x, t.y, dir, &n, &mut left, 0) }
                    else { let up = if t.side == "top" { -1 } else { 1 }; let e = (t.x, t.y + up * 4); let mut c = d.clone(); c.wires.push(json!([t.id, [e.0, e.1], [e.0 + 2, e.1]])); d = self.line(&c, json!([e.0 + 2, e.1]), e.0 + 2, e.1, 1, &n, &mut left, 0) }
                    let on = self.cx.see(&d)?; if on.nets.iter().any(|(ps, _)| ps.len() > 1 && ps.contains(&t.id)) || d.labels.iter().any(|l| l["net"] == n.as_str()) { done.insert(t.id.clone()); }
                    continue
                }
                if let Some(c) = joined(&d, t, &done) { d = c; done.insert(t.id.clone()); continue }
                if let Some(c) = self.cx.best([2, 4, 6, 8, 10, 12].into_iter().map(|q| { let mut c = d.clone(); c.labels.push(json!({"pin": t.id, "net": n, "stub": q})); c }), 1) { d = c; done.insert(t.id.clone()); }
            }
        }
        for (hi, _, caps) in &banks { match self.bank(&d, caps, hi, None, &[]) { Some(n) => d = n, None => left.extend(caps.iter().map(|c| c.0.clone())) } }
        d = self.loose(&d, &left);
        Some((d, tips.iter().filter(|t| !done.contains(&t.id)).map(|t| t.id.clone()).collect()))
    }
}
/// An LED, diode or ferrite stands in its line, not as a shunt.
fn is_light(p: &Part) -> bool { let l = p.spec["lib"].as_str().unwrap_or(""); l.starts_with("Device:LED") || l.starts_with("Device:FerriteBead") }

/// Draws side by side or under each other, whichever makes the squarer block.
fn pack(cx: &Ctx, ds: Vec<Draw>) -> Draw {
    let es: Vec<(i64, i64, i64, i64)> = ds.iter().map(|d| cx.see(d).map(|s| s.ext).unwrap_or((0, 0, 0, 0))).collect();
    let n = ds.len(); let mut best: Option<(i64, Draw)> = None;
    for cols in 1..=n {
        let mut out = Draw::default(); let (mut x, mut y, mut row, mut wide) = (0, 0, 0, 0);
        for (k, (d, e)) in ds.iter().zip(&es).enumerate() {
            if k > 0 && k % cols == 0 { y += row + 4; x = 0; row = 0 }
            let dx = (x - e.0 + 1) & !1; let dy = (y - e.1 + 1) & !1; out.put(d, dx, dy); x += e.2 - e.0 + 4; row = row.max(e.3 - e.1); wide = wide.max(x) }
        let (w, h) = (wide, y + row); let rate = w * h + (w - h * 3 / 2).abs() * 30;
        if cx.see(&out).is_some() && best.as_ref().map_or(true, |b| rate < b.0) { best = Some((rate, out)) }
    }
    best.map(|b| b.1).unwrap_or_else(|| ds.into_iter().fold(Draw::default(), |mut a, d| { let y = cx.see(&a).map_or(0, |s| s.ext.3 + 8); a.put(&d, 0, y); a }))
}

fn block(cx: &Ctx, parts: &[Part]) -> Draw {
    let mut mains: Vec<Part> = parts.iter().filter(|p| !p.two).cloned().collect();
    mains.sort_by_key(|p| std::cmp::Reverse(p.pins));
    let mut rest: Vec<Vec<Part>> = vec![vec![]; mains.len().max(1)];
    let on = |m: &Part, n: &str| m.ends.iter().any(|e| e.net == n);
    let mut wait: Vec<Part> = parts.iter().filter(|p| p.two).cloned().collect();
    for round in 0..4 {
        wait.retain(|p| {
            let sig = |n: &str| !rail(n); let (a, b) = (&p.ends[0].net, &p.ends[1].net);
            let hit = mains.iter().position(|m| m.refd == p.near)
                .or_else(|| mains.iter().position(|m| (sig(a) && on(m, a)) || (sig(b) && on(m, b))))
                .or_else(|| if round < 1 || sig(a) || sig(b) { None } else { let hi = if power_down(a) { b } else { a }; mains.iter().position(|m| on(m, hi)) })
                .or_else(|| if round < 1 { None } else { rest.iter().position(|r| r.iter().any(|q| [&q.ends[0].net, &q.ends[1].net].into_iter().any(|n| sig(n) && (n == a || n == b)))) })
                .or(if round == 3 { Some(0) } else { None });
            if let Some(k) = hit { rest[k].push(p.clone()) } hit.is_none() });
    }
    let draw = |main: Option<Part>, rest: Vec<Part>| -> Draw {
        [false, true].into_iter().filter_map(|flip| { let g = Group { cx, main: main.clone(), rest: rest.clone(), flip }; let (d, short) = g.draw()?; let s = cx.see(&d)?; Some((2000 * short as i64 + s.cost - 200 * s.nets.iter().filter(|(ps, _)| ps.len() > 1).count().min(1) as i64 + 1000 * (rest.len() + 1).saturating_sub(d.parts.len()) as i64, d)) }).min_by_key(|x| x.0).map(|x| x.1).unwrap_or_default() };
    let ds: Vec<Draw> = if mains.is_empty() { vec![draw(None, rest.remove(0))] } else { mains.into_iter().zip(rest).map(|(m, r)| draw(Some(m), r)).collect() };
    if ds.len() == 1 { ds.into_iter().next().unwrap() } else { pack(cx, ds) }
}

/// "U1.EN" and "J1.VBUS" name pins by what the symbol calls them: the numbers of every pin so named, and of the pins stacked on them.
fn numbers(ls: &LibSym, refd: &str, pin: &str) -> Result<Vec<String>, String> {
    let bare = |n: &str| n.replace("~{", "").replace('}', "").to_ascii_uppercase(); let want = bare(pin);
    let mut got: Vec<&super::sch_sym::LibPin> = ls.pins.iter().filter(|p| p.number == pin).collect();
    if got.is_empty() { got = ls.pins.iter().filter(|p| bare(&p.name) == want).collect() }
    if got.is_empty() { got = ls.pins.iter().filter(|p| bare(&p.name).split(['/', ' ']).any(|n| n == want)).collect() }
    if got.is_empty() {
        let mut have: Vec<String> = ls.pins.iter().map(|p| if p.name.is_empty() || p.name == "~" || p.name == p.number { p.number.clone() } else { format!("{} {}", p.number, p.name) }).collect(); have.dedup();
        return Err(format!("{refd} has no pin {pin} (its pins: {})", have.join(", ")))
    }
    let at: Vec<_> = got.iter().map(|p| (p.at, p.unit)).collect();
    let mut out: Vec<String> = ls.pins.iter().filter(|p| at.iter().any(|a| super::sch_sym::same(a.0, p.at) && a.1 == p.unit)).map(|p| p.number.clone()).collect(); out.sort(); out.dedup();
    Ok(out)
}

/// The plan with every undrawn block drawn, and the netlist with pin names resolved. Blocks the caller drew stay as they are. `Err`: what
/// the parts or the netlist get wrong, all of it at once.
pub fn complete(d: &Value, expect: Option<&[Net]>, libs: &Libs) -> Result<(Value, Vec<Net>, Value), Vec<String>> {
    let Some(expect) = expect.filter(|e| !e.is_empty()) else { return Err(vec!["blocks without `at` are drawn from the netlist: give `expect`, one net per line, `NAME: REF.PIN REF.PIN ...` (pins by number or name)".into()]) };
    let mut errs = vec![]; let mut out = d.clone(); let mut syms: BTreeMap<String, LibSym> = BTreeMap::new();
    for b in out["blocks"].as_array_mut().into_iter().flatten() { for p in b["parts"].as_array_mut().into_iter().flatten() {
        if p.is_object() { short(p) }
        let (r, lib) = (p["ref"].as_str().unwrap_or("").to_string(), p["lib"].as_str().unwrap_or("").to_string());
        if r.is_empty() || !lib.contains(':') { errs.push(format!("a part needs ref and lib (\"Library:Symbol\", or R, C, L, D, LED, FB): {p}")); continue }
        match load(libs, &lib) { Some(s) => { syms.insert(r, s); } None => { let mut near = libs.find(&lib, 5); if near.is_empty() { let (l, n) = lib.split_once(':').unwrap(); near = libs.near(l, n).iter().map(|n| format!("{l}:{n}")).collect() } errs.push(format!("{r}: symbol {lib} not found{}", if near.is_empty() { String::new() } else { format!("; near it: {}", near.join(", ")) })); continue } }
        let fp = p["fp"].as_str().or(p["footprint"].as_str()).map(str::to_string).unwrap_or_else(|| syms[p["ref"].as_str().unwrap()].prop("Footprint").map(|p| p.value.clone()).unwrap_or_default());
        if fp.is_empty() { errs.push(format!("{}: no footprint (give \"fp\", \"Library:Name\")", p["ref"].as_str().unwrap())) }
        else if let Some(Err(near)) = libs.footprint(&fp) { errs.push(format!("{}: footprint {fp} not found{}", p["ref"].as_str().unwrap(), if near.is_empty() { String::new() } else { format!("; near it: {}", near.join(", ")) })) }
    } }
    let mut nets: Vec<Net> = vec![]; let mut net: HashMap<String, String> = HashMap::new();
    for (i, (name, pins)) in expect.iter().enumerate() {
        let name = if au::auto_name(name) { format!("N{}", i + 1) } else { name.trim_start_matches('/').to_string() }; let mut ids = vec![];
        for q in pins { let Some((r, p)) = q.split_once('.') else { errs.push(format!("{name}: {q} is not REF.PIN")); continue };
            let Some(ls) = syms.get(r) else { if !errs.iter().any(|e| e.starts_with(&format!("{r}:"))) { errs.push(format!("{name}: {q}: no part {r} in the blocks")) } continue };
            match numbers(ls, r, p) { Ok(ns) => ids.extend(ns.into_iter().map(|n| format!("{r}.{n}"))), Err(e) => errs.push(format!("{name}: {e}")) } }
        ids.sort(); ids.dedup();
        for id in &ids { if let Some(o) = net.insert(id.clone(), name.clone()).filter(|o| *o != name) { errs.push(format!("{id} is on two nets: {o} and {name}")) } }
        nets.push((name, ids));
    }
    for (r, s) in &syms { for p in &s.pins { let id = format!("{r}.{}", p.number); if p.ty == "power_in" && !net.contains_key(&id) { errs.push(format!("{id} ({}) is a supply pin and on no net", p.name)) } } }
    if !errs.is_empty() { errs.dedup(); return Err(errs) }
    let cx = Ctx { libs, net: &net }; let mut free: Map<String, Value> = Map::new();
    for b in out["blocks"].as_array_mut().into_iter().flatten().filter(|b| undrawn(b)) {
        let parts: Vec<Part> = b["parts"].as_array().into_iter().flatten().flat_map(|q| {
            let r = q["ref"].as_str().unwrap().to_string(); let ls = &syms[&r]; let mut spec = q.clone(); let near = spec[NEAR].as_str().unwrap_or("").split('.').next().unwrap_or("").to_string(); if let Some(o) = spec.as_object_mut() { o.remove(NEAR); o.remove("at"); }
            let none: Vec<&str> = ls.pins.iter().filter(|p| !p.hidden && !net.contains_key(&format!("{r}.{}", p.number))).map(|p| if p.name.is_empty() || p.name == "~" { p.number.as_str() } else { p.name.as_str() }).collect();
            if !none.is_empty() { free.insert(r.clone(), json!(none.join(" "))); }
            ls.units().into_iter().map(|u| { let g = ls.geom(u, 1); let mut ends: Vec<End> = vec![];
                for p in g.pins.iter().filter(|p| !p.hidden) { if !ends.iter().any(|e| e.num == p.number) { ends.push(End { num: p.number.clone(), net: net.get(&format!("{r}.{}", p.number)).cloned().unwrap_or_default() }) } }
                let two = ls.two_pin() && ends.len() == 2 && ends.iter().all(|e| !e.net.is_empty());
                Part { refd: r.clone(), unit: u, spec: spec.clone(), two, pins: ends.len(), ends, near: near.clone() } }).collect::<Vec<_>>() }).collect();
        let d = block(&cx, &parts).json(); for (k, v) in d.as_object().unwrap() { b[k] = v.clone() }
    }
    colours(&mut out, &nets);
    flags(&mut out, libs);
    // a net joined by wire alone keeps the name KiCad gives it
    let plan = Plan::new(&out, libs, false); let (drawn, _) = plan.nets();
    for (n, ids) in nets.iter_mut() { if let Some((k, _)) = drawn.iter().find(|(_, ps)| ids.first().is_some_and(|i| ps.contains(i))) { if au::auto_name(k) { *n = "-".into() } } }
    Ok((out, nets, Value::Object(free)))
}

/// Rails and groups of signals in colours of their own, when the plan names none.
fn colours(d: &mut Value, nets: &[Net]) {
    if !d["netclasses"].is_null() { return }
    let mut cls: Vec<(String, Vec<String>)> = vec![];
    for (n, _) in nets { if rail(n) { if !power_down(n) { cls.push((n.clone(), vec![n.clone()])) } continue }
        let Some(pre) = n.split_once('_').map(|x| x.0).filter(|p| p.len() > 1) else { continue };
        let w = format!("{pre}_*"); match cls.iter_mut().find(|c| c.0 == pre) { Some(c) => c.1.push(n.clone()), None => cls.push((pre.to_string(), vec![w, n.clone()])) } }
    let list: Vec<(String, String)> = cls.into_iter().filter(|(k, v)| rail(k) || v.len() > 2).map(|(k, v)| (k, v[0].clone())).collect();
    let wheel = ["red", "orange", "purple", "blue", "green", "teal", "magenta", "brown"];
    if !list.is_empty() { d["netclasses"] = json!(list.iter().take(8).enumerate().map(|(i, (k, w))| json!({"name": k, "color": wheel[i], "nets": [w]})).collect::<Vec<_>>()) }
}

/// A PWR_FLAG for each net ERC wants one on, beside what the first block that has the net draws.
fn flags(d: &mut Value, libs: &Libs) {
    for _ in 0..12 {
        let mut plan = Plan::new(d, libs, false); let (f, _) = sp::findings(&mut plan, None, false);
        let Some(net) = f.iter().filter(|x| x.kind == "needs_pwr_flag").filter_map(|x| x.message.strip_prefix("net ")?.split(':').next().map(str::to_string)).find(|n| rail(n)) else { return };
        let Some(i) = d["blocks"].as_array().and_then(|bs| bs.iter().position(|b| b["power"].as_array().is_some_and(|p| p.iter().any(|e| e["net"] == net.as_str())))) else { return };
        let b = d["blocks"][i].clone(); let sub = Plan::new(&b_json(&b), libs, true); let Some(e) = sub.extent() else { return };
        let was = hard(&b, libs); let w = if power_down(&net) { 6 } else { 10 };
        let mut spots: Vec<(i64, i64)> = vec![]; for y in (e.1..=e.3).step_by(2) { for x in (e.0..=e.2).step_by(2) { spots.push((x & !1, y & !1)) } } for x in (e.0..=e.2).step_by(2) { spots.push((x & !1, (e.3 + 6) & !1)) } spots.push(((e.2 + 6) & !1, ((e.1 + e.3) / 2) & !1));
        let room = |x: i64, y: i64| -> Value { let mut n = b.clone(); push(&mut n, "power", json!({"at": [x, y], "net": net})); push(&mut n, "wires", json!([[x, y], [x + w, y]])); push(&mut n, "flags", json!([x + w, y])); n };
        let Some(n) = spots.into_iter().map(|(x, y)| room(x, y)).find(|n| hard(n, libs) <= was) else { return };
        d["blocks"][i] = n;
    }
}
fn b_json(b: &Value) -> Value { json!({"parts": b["parts"], "wires": b["wires"], "power": b["power"], "labels": b["labels"], "nc": b["nc"], "flags": b["flags"]}) }
fn push(b: &mut Value, k: &str, v: Value) { match b[k].as_array_mut() { Some(a) => a.push(v), None => b[k] = json!([v]) } }
/// Findings and advice of a block on its own that are about its drawing.
fn hard(b: &Value, libs: &Libs) -> usize { let mut p = Plan::new(&b_json(b), libs, true); if !p.errors.is_empty() { return usize::MAX } let (f, _) = sp::findings(&mut p, None, true); f.iter().filter(|x| !LATER.contains(&x.kind.as_str())).count() }
